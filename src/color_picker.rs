//! Transient preview runs in EngineSession. Apply goes through
//! the owning field's normal route (Block, Show, live control, marker, ...).
use crate::*;
pub(crate) mod preview;
use color_input::{from_hsv, hex, name, normalize, parse, to_hsv};
use vello::peniko::{Color, Gradient};

pub fn is_color(key: &str, text: &str) -> bool {
    matches!(
        key,
        "fixture:marker_color" | "op:Color" | "op:Tint" | "event:Color"
    ) || (text.starts_with('#')
        && ["prop:", "bind:", "sample:", "nodeparam:", "look:play:"]
            .iter()
            .any(|s| key.starts_with(s))
        && !matches!(
            key.rsplit(':').next(),
            Some("Name" | "Label" | "Text" | "Title")
        )
        && parse(text).is_ok())
}

pub fn is_drag(key: &str) -> bool {
    matches!(
        key,
        "color:sv" | "color:hue" | "color:r" | "color:g" | "color:b" | "color:compare"
    )
}

#[cfg(test)]
mod tests;

pub struct Draft {
    original: String,
    // Keep hue at zero saturation, and hue + saturation at zero value.
    hsv: [f64; 3],
    pub(crate) anchor: P,
    marker: bool,
    alpha_source: String,
    dragging: Option<Hit>,
    pub(crate) pinned: bool,
    comparing: bool,
    #[cfg(target_arch = "wasm32")]
    select: bool,
}

impl Draft {
    pub fn new(key: &str, text: &str, anchor: P) -> Option<Self> {
        is_color(key, text).then(|| Self {
            original: text.into(),
            hsv: to_hsv(parse(text).unwrap_or(MINT)),
            anchor,
            marker: key == "fixture:marker_color",
            alpha_source: text.into(),
            dragging: None,
            pinned: false,
            comparing: false,
            #[cfg(target_arch = "wasm32")]
            select: false,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub fn input_key(&self) -> &'static str {
        if self.select {
            "edit:color1"
        } else {
            "edit:color0"
        }
    }

    pub fn value(&self, text: &str) -> Result<String, String> {
        if self.marker && text.trim().is_empty() {
            return Ok(String::new());
        }
        normalize(text, &self.alpha_source)
    }

    fn current(&self, text: &str) -> (u32, [f64; 3]) {
        if let Some(hsv) = color_input::typed_hsv(text) {
            return (from_hsv(hsv), hsv);
        }
        let last = from_hsv(self.hsv);
        let rgb = parse(text).unwrap_or(last);
        if rgb == last {
            return (last, self.hsv);
        }
        let mut hsv = to_hsv(rgb);
        if hsv[1] == 0. {
            hsv[0] = self.hsv[0];
        }
        if hsv[2] == 0. {
            hsv[1] = self.hsv[1];
        }
        (rgb, hsv)
    }

    fn update(&mut self, text: &str, hit: &Hit, at: P) -> Option<String> {
        if let Ok(value) = self.value(text) {
            self.alpha_source = value;
        }
        let (mut rgb, mut hsv) = self.current(text);
        let pos = ((at - hit.r.at()) / hit.r.size()).clamp(P::ZERO, P::ONE);
        let key = hit.key.as_str();
        let mut mode = key;
        match key {
            "color:reset" => {
                self.hsv = to_hsv(parse(&self.original).unwrap_or(MINT));
                self.alpha_source = self.original.clone();
                return Some(self.original.clone());
            }
            "color:suggest" => {
                let (label, color) = color_input::suggest(text)?;
                self.hsv = to_hsv(color);
                return Some(label.into());
            }
            "color:sv" => {
                hsv[1] = pos.x as f64 * 100.;
                hsv[2] = (1. - pos.y as f64) * 100.;
                rgb = from_hsv(hsv);
            }
            "color:hue" => {
                hsv[0] = pos.x as f64 * 360.;
                rgb = from_hsv(hsv);
            }
            "color:r" | "color:g" | "color:b" => {
                let shift = match key {
                    "color:r" => 16,
                    "color:g" => 8,
                    _ => 0,
                };
                rgb = (rgb & !(255 << shift)) | (((pos.x * 255.).round() as u32) << shift);
                let mut next = to_hsv(rgb);
                if next[1] == 0. {
                    next[0] = hsv[0]
                }
                hsv = next;
            }
            "color:hex" | "color:rgb" | "color:hsv" => {}
            _ => return None,
        }
        self.hsv = hsv;
        if is_drag(key) {
            mode = format_key(text);
        }
        let [_, r, g, b] = rgb.to_be_bytes();
        let [h, s, v] = hsv;
        Some(match mode {
            "color:rgb" => format!("rgb({r}, {g}, {b})"),
            "color:hsv" => {
                // Keep enough precision for an exact round trip through 8-bit RGB.
                let n = |x: f64| ((x * 1000.).round() / 1000.).to_string();
                let label = |h, s, v| format!("hsv({}, {}%, {}%)", n(h), n(s), n(v));
                let result = label(h, s, v);
                if parse(&result) == Ok(rgb) {
                    result
                } else {
                    let [h, s, v] = to_hsv(rgb);
                    label(h, s, v)
                }
            }
            _ => self.value(&hex(rgb)).ok()?,
        })
    }
}

fn format_key(text: &str) -> &'static str {
    let s = text.trim().to_ascii_lowercase();
    if s.starts_with("hsv") {
        "color:hsv"
    } else if s.starts_with("rgb") || s.contains(',') {
        "color:rgb"
    } else if s.starts_with('#') || s.bytes().all(|b| b.is_ascii_hexdigit()) {
        "color:hex"
    } else {
        ""
    }
}

fn color(v: u32) -> Color {
    let [_, r, g, b] = v.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

fn gradient<const N: usize>(c: &mut Canvas, r: Box2, vertical: bool, stops: [Color; N]) {
    let start = (r.x as f64, r.y as f64);
    let end = if vertical {
        (start.0, r.end().y as f64)
    } else {
        (r.end().x as f64, start.1)
    };
    c.ops.push(Shape::Gradient(
        r,
        5.,
        Arc::new(Gradient::new_linear(start, end).with_stops(stops)),
    ));
}

fn marker(c: &mut Canvas, at: P, rgb: u32) {
    c.dot(at, 8., BG);
    c.dot(at, 6.8, 0xffffff);
    c.dot(at, 4.8, rgb);
}

impl Studio {
    pub fn stop_color_drag(&mut self) {
        if let Some(draft) = self.field.as_mut().and_then(|f| f.color.as_mut()) {
            draft.dragging = None;
            draft.comparing = false;
        }
    }

    pub fn color_motion(&mut self, at: P) -> bool {
        let Some(hit) = self
            .field
            .as_ref()
            .and_then(|f| f.color.as_ref())
            .and_then(|draft| draft.dragging.clone())
        else {
            return false;
        };
        self.color_press(&hit, at);
        true
    }

    pub fn color_press(&mut self, hit: &Hit, at: P) {
        let Some(f) = &mut self.field else { return };
        let Some(draft) = &mut f.color else { return };
        if hit.key == "color:pin" {
            draft.pinned = !draft.pinned;
            return;
        }
        if hit.key == "color:compare" {
            draft.comparing = true;
            draft.dragging = Some(hit.clone());
            return;
        }
        let Some(text) = draft.update(&f.text, hit, at) else {
            return;
        };
        draft.dragging = is_drag(&hit.key).then(|| hit.clone());
        #[cfg(target_arch = "wasm32")]
        if draft.dragging.is_none() {
            draft.select = !draft.select;
        }
        f.text = text;
        f.editor = text_edit::Editor::new(&f.text, true);
    }

    pub fn paint_color(&self, c: &mut Canvas, f: &Field, d: &Draft) {
        let w = (self.size.x - 16.).clamp(210., 414.);
        let h = (self.size.y - 16.).clamp(90., 512.);
        let size = p(w, h);
        let center = (self.size - size) * 0.5;
        let pos = if d.pinned && self.size.x >= w + 320. {
            p(self.size.x - w - 12., center.y)
        } else if self.size.x < w + 120. || !d.anchor.is_finite() || d.anchor.min_element() < 0. {
            center
        } else {
            let x = if d.anchor.x > self.size.x * 0.5 {
                d.anchor.x - w - 20.
            } else {
                d.anchor.x + 20.
            };
            p(x, d.anchor.y - h * 0.5)
                .min(self.size - size - P::splat(8.))
                .max(P::splat(8.))
        };
        let r = rect(pos.x, pos.y, w, h);
        let (rgb, hsv) = d.current(&f.text);
        let [hue, sat, val] = hsv;
        let old = parse(&d.original).ok();
        let result = d.value(&f.text);
        let ok = result.is_ok();
        let cleared = matches!(&result, Ok(v) if v.is_empty());
        let behind = if d.pinned {
            c.hits
                .iter()
                .filter(|h| h.key.starts_with("fixturepick:") && h.scope == 0)
                .cloned()
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let safety = c
            .hits
            .iter()
            .filter(|h| matches!(h.key.as_str(), "tx:output:stop" | "black" | "op:black"))
            .cloned()
            .collect::<Vec<_>>();
        c.hits.clear();
        c.scope = self.active;
        c.hit(
            rect(0., 0., self.size.x, self.size.y),
            "body",
            "Color editor",
        );
        c.hits.extend(behind);
        c.hits.extend(safety);
        c.hit(r, "body", "Color editor");
        c.fill(r.shift(p(0., 5.)).inset(-3.), 14., BG);
        c.outline(r, 12., BASE, 0x465f72);
        let body = r.inset(if h < 211. { 7. } else { 14. });
        let width = body.w;
        let row = |y, height| body.part(0., y, width, height);
        // The soft keyboard can leave less space than the picker header.
        if h < 211. {
            let input = row(0., 36.);
            c.outline(input, 6., BG, if ok { MINT } else { ROSE });
            c.hit(input, "edit:text", "Color name, hex, RGB or HSV");
            c.outline(input.part(6., 6., 24., 24.), 4., rgb, EDGE);
            f.editor.draw(
                c,
                input.part(36., 5., width - 42., 26.),
                &f.text,
                15.,
                "Name, hex, RGB or HSV",
            );
            if body.h >= 100. {
                let hint = result.as_deref().unwrap_or_else(|err| err.as_str());
                c.caption(row(38., 22.), hint, 12., if ok { WHITE } else { ROSE });
            }
            let actions = row(body.h - 35., 35.);
            let half = (width - 6.) * 0.5;
            c.btn(actions.part(0., 0., half, 35.), "cancel", "Cancel", false);
            if ok {
                c.action(
                    actions.part(half + 6., 0., half, 35.),
                    "done",
                    "check",
                    "Apply",
                    MINT,
                );
            }
            return;
        }

        let before = row(0., 30.).part(0., 0., 36., 30.);
        let after = before.shift(p(40., 0.));
        c.outline(
            before,
            6.,
            old.unwrap_or(BG),
            if d.comparing || before.has(c.at) {
                MINT
            } else {
                EDGE
            },
        );
        if old.is_none() {
            c.line(before.at() + p(5., 24.), before.at() + p(31., 6.), 1.3, DIM);
        }
        c.hit(
            before,
            "color:compare",
            "Hold to compare with the running color",
        );
        c.outline(
            after,
            6.,
            if cleared { BG } else { rgb },
            if ok { WHITE } else { ROSE },
        );
        if cleared {
            c.line(after.at() + p(5., 24.), after.at() + p(31., 6.), 1.3, DIM);
        }
        let mut title = row(0., 30.).part(87., 0., width - 87., 30.);
        if let Some(driven) = self.field_driver().filter(|_| ok) {
            let button = if width > 306. { 124. } else { 32. };
            let label = if result
                .as_ref()
                .is_ok_and(|s| !d.original.eq_ignore_ascii_case(s))
            {
                "Apply + driver"
            } else if driven {
                "Open driver"
            } else {
                "Add driver"
            };
            c.action(
                row(0., 30.).part(width - button, 0., button, 30.),
                "fielddrive",
                "cable",
                label,
                LILAC,
            );
            title.w -= button + 6.;
        }
        let heading = match f.key.as_str() {
            "fixture:marker_color" => "Marker",
            "op:Tint" => "Effect tint",
            _ => "Color",
        };
        let heading = if d.pinned {
            self.doc
                .project
                .fixtures
                .iter()
                .find(|f| f.id == self.doc.fixture)
                .map_or(heading, |f| f.name.as_str())
        } else {
            heading
        };
        c.caption(title.part(0., -1., title.w, 16.), heading, 13., WHITE);
        let label = if cleared {
            "None".into()
        } else {
            result.clone().unwrap_or_else(|_| "Invalid color".into())
        };
        c.caption(
            title.part(0., 15., title.w, 16.),
            &label,
            12.,
            if ok { MINT } else { ROSE },
        );

        let planes = h >= 290.;
        let channels = h >= 405.;
        let channel_h = if channels { 96. } else { 0. };
        let footer = h - 28. - 142.;
        if planes {
            let sv = row(42., footer - 42. - 62. - channel_h);
            gradient(
                c,
                sv,
                false,
                [color(0xffffff), color(from_hsv([hue, 100., 100.]))],
            );
            gradient(c, sv, true, [Color::from_rgba8(0, 0, 0, 0), color(0)]);
            marker(
                c,
                sv.at() + sv.size() * p(sat as f32 / 100., 1. - val as f32 / 100.),
                rgb,
            );
            c.hit(sv, "color:sv", "Drag right to saturate and up to brighten");
            let strip = row(footer - 62. - channel_h, 34.);
            let rail = strip.part(0., 9., width, 16.);
            gradient(
                c,
                rail,
                false,
                [
                    0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
                ]
                .map(color),
            );
            marker(
                c,
                rail.at() + p(rail.w * hue as f32 / 360., 8.),
                from_hsv([hue, 100., 100.]),
            );
            c.hit(strip, "color:hue", "Hue in degrees");
            let line = row(footer - 28. - channel_h, 22.);
            c.caption(
                line,
                &format!("H {hue:.0}°    S {sat:.0}%    V {val:.0}%"),
                12.,
                WHITE,
            );
            if width > 260. {
                c.right(line, "HSV", 11.5, DIM);
            }
        }
        if channels {
            for (i, (key, label, shift)) in [
                ("color:r", "R", 16),
                ("color:g", "G", 8),
                ("color:b", "B", 0),
            ]
            .into_iter()
            .enumerate()
            {
                let q = row(footer - 96. + i as f32 * 31., 31.);
                let val = (rgb >> shift) & 255;
                let hit = q.part(24., 0., width - 68., q.h);
                let rail = hit.part(0., 10.5, hit.w, 10.);
                c.caption(q, label, 12., WHITE);
                c.right(q, &val.to_string(), 13., WHITE);
                gradient(
                    c,
                    rail,
                    false,
                    [color(rgb & !(255 << shift)), color(rgb | (255 << shift))],
                );
                marker(c, rail.at() + p(rail.w * val as f32 / 255., 5.), rgb);
                c.hit(hit, key, format!("{label} {val} of 255"));
            }
        }
        let mode = format_key(&f.text);
        let button = (width / 5.).min(57.);
        for (i, (key, label)) in [
            ("color:hex", "Hex"),
            ("color:rgb", "RGB"),
            ("color:hsv", "HSV"),
        ]
        .into_iter()
        .enumerate()
        {
            c.btn(
                row(footer, 31.).part(i as f32 * button, 0., button - 4., 31.),
                key,
                label,
                mode == key,
            );
        }
        let tag = row(footer, 31.).part(button * 3., 0., width - button * 3., 31.);
        if let Some((label, swatch)) = color_input::suggest(&f.text).filter(|_| !ok) {
            c.outline(tag, 5., if tag.has(c.at) { HOVER } else { BG }, EDGE);
            c.dot(tag.at() + p(12., 15.5), 6., swatch);
            c.caption(tag.part(23., 0., tag.w - 26., tag.h), label, 12., WHITE);
            c.hit(tag, "color:suggest", format!("Use {label}"));
        } else if let Some(label) = name(rgb).filter(|_| ok && !cleared) {
            c.right(tag, label, 12., MINT);
        } else {
            c.right(tag, "or type a name", 11.5, DIM);
        }
        let mut input = row(footer + 38., 38.);
        input.w -= 40.;
        c.action(
            row(footer + 38., 38.).part(width - 34., 0., 34., 38.),
            "color:reset",
            "rotate-ccw",
            "Restore original color",
            WHITE,
        );
        c.outline(input, 6., BG, if ok { MINT } else { ROSE });
        c.hit(input, "edit:text", "Color name, hex, RGB or HSV");
        f.editor
            .draw(c, input.inset(6.), &f.text, 15., "Name, hex, RGB or HSV");
        let hint = match &result {
            Err(e) => e.as_str(),
            _ if d.comparing => "Comparing · release to preview",
            _ if d.marker => "Color name, hex, RGB or HSV  ·  Clear for none",
            _ if let Some(hint) = self.node.color_hint() => hint,
            _ if !self.rig.color_error.is_empty() => &self.rig.color_error,
            _ if self.audition.is_some() && self.output_state().busy() => {
                "Live output · Apply to keep"
            }
            _ if d.pinned => "Apply to keep · pick a fixture to switch",
            _ if self.audition.is_some() => "Stage preview · Apply to keep",
            _ if mode == "color:rgb" => "RGB channels from 0 to 255",
            _ if mode == "color:hsv" => "Hue 0–360°  ·  Saturation and value 0–100%",
            _ => "Type a name, hex, RGB or HSV",
        };
        c.caption(
            row(footer + 78., 22.),
            hint,
            11.7,
            if ok { DIM } else { ROSE },
        );
        let mut actions = row(footer + 106., 36.);
        if self.pin_color_available(f) {
            c.action(
                actions.part(0., 0., 36., 36.),
                "color:pin",
                "pin",
                if d.pinned {
                    "Unpin picker"
                } else {
                    "Keep picker open"
                },
                if d.pinned { MINT } else { WHITE },
            );
            actions.x += 42.;
            actions.w -= 42.;
        }
        let half = (actions.w - 8.) / 2.;
        c.btn(actions.part(0., 0., half, 36.), "cancel", "Cancel", false);
        let apply = actions.part(half + 8., 0., half, 36.);
        if ok {
            c.action(apply, "done", "check", "Apply", MINT);
        } else {
            c.fill(apply, 6., BG);
            c.caption(
                apply.part(half / 2. - 17., 0., half / 2. + 16., 36.),
                "Apply",
                13.,
                MUTED,
            );
        }
    }
}
