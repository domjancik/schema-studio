use super::*;
use crate::panel_kit::width;
fn center(c: &mut Canvas, r: Box2, t: &str, h: f32, tone: u32) {
    let dx = ((r.w - width(t, h)) * 0.5).max(0.);
    c.caption(r.part(dx, 0., r.w - dx, r.h), t, h, tone);
}
fn arrow(c: &mut Canvas, b: Box2, key: &str, label: &str, v: P, active: bool) {
    let hot = b.has(c.at);
    let m = b.center();
    c.outline(
        b.inset(1.),
        8.,
        if hot && active { 0x23443f } else { 0x192535 },
        if active { 0x33465c } else { EDGE },
    );
    for side in [-1., 1.] {
        c.line(
            m + v * 3.,
            m - v * 2. + v.perp() * side * 5.,
            2.,
            if active { MINT } else { 0x506075 },
        )
    }
    if active {
        c.hit(b, format!("dial:{key}"), label)
    }
}
// Related controls share a single surface. Each segment keeps its own
// full-height touch target, independent of the length of the label.
fn stepper(c: &mut Canvas, r: Box2, key: &str, label: &str, more: bool, side: f32) -> Box2 {
    c.outline(r, 9., 0x172334, 0x304056);
    for (prefix, x, sign) in [("prev", 0., -1.), ("next", r.w - side, 1.)] {
        let b = r.part(x, 0., side, r.h);
        if more && b.has(c.at) {
            c.fill(b.inset(2.), 7., HOVER)
        }
        let at = b.center() + p(sign * 2., 0.);
        for dy in [-4., 4.] {
            c.line(
                at,
                at + p(-sign * 4., dy),
                1.8,
                if more { MINT } else { 0x53657c },
            )
        }
        let line = b.center().x - sign * b.w * 0.5;
        c.line(
            p(line, r.y + r.h * 0.24),
            p(line, r.end().y - r.h * 0.24),
            1.,
            0x38495c,
        );
        if more {
            let id = if key.is_empty() {
                prefix.to_owned()
            } else {
                format!("{prefix}-{key}")
            };
            c.hit(
                b,
                format!("dial:{id}"),
                format!("{} {label}", if sign < 0. { "Previous" } else { "Next" }),
            )
        }
    }
    r.part(side, 0., r.w - 2. * side, r.h)
}
fn dropdown(c: &mut Canvas, b: Box2) {
    if b.has(c.at) {
        c.fill(b.inset(2.), 5., HOVER)
    }
    c.icon(
        p(b.end().x - 19., b.center().y - 7.),
        "chevron-down",
        14.,
        DIM,
    );
}
fn pair(c: &mut Canvas, q: Box2, text: &str, key: &str, enabled: bool) {
    let room = if key == "layer" { 44. } else { 78. };
    let side = ((q.w - room) * 0.5).round().clamp(26., q.h.min(44.));
    let b = stepper(c, q, key, key, enabled, side);
    let font = if q.w < 140. { 12. } else { 13. };
    let mut t = b.part(3., 0., b.w - 6., b.h);
    if width(text, font) + 22. <= b.w {
        dropdown(c, b);
        t.w -= 15.;
    }
    center(c, t, text, font, WHITE);
    c.hit(
        b,
        format!("refs:dial-{key}"),
        format!("Choose {key} · {text}"),
    );
}

impl Studio {
    fn paint_hand_header(
        &self,
        c: &mut Canvas,
        g: &grid::Grid,
        key: &str,
        name: &str,
        label: &str,
        property: &str,
        driven: bool,
    ) {
        let fixture = self
            .doc
            .fixture_index()
            .map(|i| self.doc.project.fixtures[i].name.as_str())
            .unwrap_or("Director");
        pair(
            c,
            g.fixture,
            fixture,
            "fixture",
            !self.doc.project.fixtures.is_empty(),
        );
        let layer = self.doc.layer + 1;
        pair(
            c,
            g.layer,
            &format!("L{layer}"),
            "layer",
            self.doc.layers().len() > 1,
        );
        c.action(g.close, "dial:close", "x", "Close Handheld", WHITE);

        if self.doc.node().is_none() {
            return;
        }
        let row = g.parameter;
        let driver = self.hand_driver().is_some();
        let color = self.wheel_rgb(
            key,
            self.drag
                .as_ref()
                .filter(|d| d.encoder.is_some())
                .map(|d| d.change),
        );
        // Keep step targets fixed as the chosen property gains or loses a
        // driver, color swatch or other contextual action.
        let middle = if self.hand_fields().len() > 1 {
            let edge = (row.w * 0.12).round().clamp(30., 44.).min(row.h);
            stepper(c, row, "", "parameter", true, edge)
        } else {
            c.outline(row, 9., 0x172334, 0x304056);
            row
        };
        let full = if row.w >= 312. { 88. } else { 78. };
        let icon_only =
            driver && !driven && color.is_none() && width(label, 13.) + full + 36. > middle.w;
        let extra = if icon_only {
            40.
        } else if driver {
            full
        } else if color.is_some() {
            row.h
        } else {
            0.
        };
        let accessory = middle.part(middle.w - extra - 4., 0., extra, row.h);
        let b = middle.part(
            0.,
            0.,
            middle.w - extra - if extra > 0. { 8. } else { 0. },
            row.h,
        );
        let has_field = self.hand_field().is_some();
        if has_field {
            dropdown(c, b);
            c.hit(b, "refs:dial-params", format!("Choose parameter · {label}"));
        }
        let text = b.part(9., 0., b.w - if has_field { 31. } else { 18. }, b.h);
        let compact = row.h < 43.;
        let inset = if compact { 2. } else { 4. };
        let line = if compact { 15. } else { 18. };
        let start = (text.h * 0.5 - line).round();
        c.caption(
            text.part(0., start, text.w, line),
            name,
            if compact { 11. } else { 12. },
            DIM,
        );
        let font = if compact {
            13.
        } else {
            ((text.w - 1.) / width(label, 1.).max(1.))
                .floor()
                .clamp(12., 15.)
        };
        let primary = text.part(0., start + line, text.w, line);
        c.bold(
            primary.at() + p(0., (line - font * 1.15) * 0.5),
            crate::panel_kit::fit(label, text.w - 2., font),
            font,
            WHITE,
        );

        if driver {
            let b = if color.is_some() {
                accessory.part(0., 0., (extra - 4.) * 0.5, row.h)
            } else {
                accessory
            };
            if driven && color.is_none() {
                c.outline(
                    b.part(0., inset, b.w, b.h - 2. * inset),
                    7.,
                    0x25213a,
                    0x554b75,
                );
                let caption = b.part(2., start, b.w - 4., line);
                center(c, caption, "Driver", if compact { 11. } else { 12. }, LILAC);
                let live = self.driven_label(self.doc.node().unwrap(), property);
                let number = caption.shift(p(0., line));
                if live.parse::<f64>().is_ok() {
                    let anchor = number.center().x + readout::width("0.000", font, true) * 0.5;
                    c.parameter(
                        number.part(0., 0., (anchor - number.x + 1.).min(number.w), number.h),
                        &live,
                        font,
                        MINT,
                        true,
                    );
                } else {
                    center(c, number, &live, font, MINT);
                }
                c.hit(b, "dial:edit-driver", format!("Manage driver · {property}"));
            } else {
                c.action(
                    b.part(0., inset, b.w, b.h - 2. * inset),
                    "dial:edit-driver",
                    "cable",
                    if driven { "Driver" } else { "+ Driver" },
                    if driven { LILAC } else { WHITE },
                );
                if (color.is_some() || icon_only) && !driven {
                    c.icon(p(b.end().x - 14., b.y + inset + 3.), "plus", 11., MINT)
                }
            }
        }
        if let Some((_, tint, _)) = color {
            let sw = if driver {
                accessory.part((extra + 4.) * 0.5, 0., (extra - 4.) * 0.5, row.h)
            } else {
                accessory
            };
            c.fill(
                sw.inset(inset + 1.),
                5.,
                color_input::parse(&tint).unwrap_or(WHITE),
            );
            c.hit(sw, "dial:color", "Open color picker");
        }
    }
}
// The value and the moving surface have separate hit boxes. Leave room
// above the drum for a thumb, even on a short phone with browser chrome.
fn paint_encoder(
    c: &mut Canvas,
    r: Box2,
    val: f64,
    s: Scale,
    fine: bool,
    active: Option<&Encoder>,
    choice: Option<&str>,
    hue: bool,
) {
    let tone = if fine { LILAC } else { MINT };
    let norm = ((val - s.min) / (s.max - s.min)).clamp(0., 1.);
    let height = (r.h * 0.35).round().clamp(32., 50.);
    let display = r.part(0., 0., r.w, height);
    let drum_h = (r.h - height - 6.).min((r.h * 0.53).round().clamp(44., 78.));
    let drum = r.part(0., r.h - drum_h, r.w, drum_h);
    let t = if let Some(label) = choice {
        label.to_owned()
    } else if hue {
        format!("{val:.0}°")
    } else if val.abs() < 0.0000001 {
        "0".into()
    } else {
        format!("{val:.5}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    let text = display.part(7., 0., display.w - 34., height - 3.);
    c.outline(
        display,
        8.,
        if display.has(c.at) { HOVER } else { 0x101926 },
        EDGE,
    );
    let icon = if choice.is_some() {
        "chevron-down"
    } else if hue {
        "palette"
    } else {
        "pencil"
    };
    c.icon(
        p(display.end().x - 22., text.center().y - 7.),
        icon,
        14.,
        tone,
    );
    if hue || choice.is_some() {
        let font = (text.w / width(&t, 1.).max(1.)).clamp(11., 20.);
        center(c, text, &t, font, WHITE);
    } else {
        // Reserve fractional places so the decimal doesn't move with every tick.
        let places = if s.quantum >= 1. {
            0
        } else if s.quantum < 0.001 {
            5
        } else {
            3
        };
        let sample = format!("{:.*}", places, s.min.abs().max(s.max.abs()));
        let font = ((text.w - 2.) / readout::width(&sample, 1., true).max(1.)).clamp(12., 21.);
        let pad = sample
            .find('.')
            .map_or(0., |i| readout::width(&sample[i..], font, true));
        let point = (display.center().x + readout::width(&sample, font, true) * 0.5 - pad)
            .min(text.end().x - pad);
        let suffix = t
            .find('.')
            .map_or(0., |i| readout::width(&t[i..], font, true));
        let w = (point - text.x + suffix + 1.)
            .min(text.w)
            .max((readout::width(&t, font, true) + 1.).min(text.w));
        c.readout(text.part(0., 0., w, text.h), &t, font, WHITE, true);
    }
    c.hit(display, "dial:exact", format!("Edit value · {t}"));
    let rail = display.part(8., display.h - 4., display.w - 16., 2.);
    c.fill(rail, 1., 0x344760);
    if hue {
        for i in 0..36 {
            let w = rail.w / 36.;
            c.fill(
                rail.part(w * i as f32, 0., w + 0.2, rail.h),
                0.,
                color_input::from_hsv([i as f64 * 10., 80., 95.]),
            );
        }
    } else if norm > 0. {
        c.fill(rail.part(0., 0., rail.w * norm as f32, rail.h), 1., tone);
    }
    c.dot(
        p(rail.x + rail.w * norm as f32, rail.center().y),
        2.7,
        if hue { WHITE } else { tone },
    );

    // Project the knurling onto the visible half of a cylinder. The spacing
    // contracts toward the edges. The center moves one pixel per swipe pixel.
    let face = drum;
    c.outline(
        face,
        10.,
        0x0a121e,
        if active.is_some() { tone } else { 0x36495f },
    );
    let barrel = face.part(17., 4., face.w - 34., face.h - 8.);
    let m = barrel.center();
    let radius = barrel.w * 0.5;
    let pitch = std::f32::consts::PI / 26.;
    let fraction = active.map_or(norm, Encoder::fraction);
    let travel = fraction * 2. * r.w as f64 * if fine { 10. } else { 1. };
    let offset = (travel / (radius * pitch) as f64).rem_euclid(5.) as f32;
    let tint = if active.is_some() { 0x4a766e } else { 0x405570 };
    c.fill(barrel, 5., 0x101a29);
    for i in -18..=13 {
        let angle = (i as f32 + offset) * pitch;
        if angle.abs() >= std::f32::consts::FRAC_PI_2 {
            continue;
        }
        let light = angle.cos();
        let x = m.x + radius * angle.sin();
        let w = (radius * pitch * light * 0.78).max(0.55);
        let h = (barrel.h - 6.) + light * 5.;
        let rib = rect(x - w * 0.5, m.y - h * 0.5, w, h);
        c.fill(
            rib,
            1.5,
            crate::panel_kit::blend(0x132031, tint, (light * 100.) as u32),
        );
        if w > 2. {
            c.fill(
                rib.part(0., 2., 1., h - 4.),
                0.5,
                crate::panel_kit::blend(0x182638, WHITE, (light * 32.) as u32),
            );
            if i % 5 == 0 {
                c.fill(
                    rib.part(0., h * 0.33, w, h * 0.34),
                    1.,
                    crate::panel_kit::blend(tint, tone, (light * 90.) as u32),
                );
            }
        }
    }
    for dir in [-1., 1.] {
        let tip = m + p(dir * (face.w * 0.5 - 6.), 0.);
        for dy in [-4., 4.] {
            c.line(tip, tip + p(-dir * 4., dy), 1.6, tone);
        }
    }
    c.hit(
        drum,
        "dial:turn",
        format!("Swipe left or right to adjust · {t}"),
    );
}
impl Studio {
    pub fn paint_dial(&self, c: &mut Canvas) {
        if !self.dial.open || self.picker.is_some() || self.live_open() || !has_room(self.size) {
            return;
        }
        let hand = self.dial.hand;
        let b = sheet(self.size, hand);
        if b.h < 180. {
            return;
        }
        c.scope = self.active;
        c.pane = 0;
        c.fill(b.shift(p(0., 4.)), 15., 0x070a12);
        c.outline(b, 14., BASE, 0x425974);
        c.hit(b, "dial:body", "Precision controls");
        let q = if hand { grid::content(b) } else { b.inset(8.) };
        if self.editing_hand() {
            self.paint_hand_edit(c, q);
            return;
        }
        let key = self.dial_target().unwrap_or_default();
        let field = self.hand_field();
        let block = hand
            || matches!(key.split(':').next(), Some("prop" | "min" | "max" | "rgb"))
            || key.is_empty();
        let node = self.doc.node();
        let name = if block {
            node.map(|n| title(&n.behavior))
                .unwrap_or_else(|| "Empty layer".into())
        } else {
            "Precision wheel".into()
        };
        let mut label = match key.split_once(':') {
            Some(("rgb", c)) => format!("{} · 0–255", c.split(':').next().unwrap()),
            Some(("min", k)) => format!("{k} · From"),
            Some(("max", k)) => format!("{k} · To"),
            Some(("prop", k)) if node.is_some_and(|n| n.drivers.contains_key(k)) => {
                format!("{k} · Fallback")
            }
            Some((_, k)) => k.to_owned(),
            _ if key.is_empty() => "No numeric controls".into(),
            _ => key.clone(),
        };
        if key.starts_with("bind:")
            && let Some(pin) = self.binding(&key)
        {
            label = pin.key
        }
        let property = field
            .map(|p| p.property.as_str())
            .unwrap_or_else(|| key.split_once(':').map(|(_, k)| k).unwrap_or(""));
        if let Some(p) = field {
            label = if node.is_some_and(|n| n.drivers.contains_key(&p.property))
                && !key.starts_with("min:")
                && !key.starts_with("max:")
            {
                format!("{} · Fallback", p.name)
            } else {
                p.name.clone()
            }
        } else if hand && node.is_some() {
            label = "No parameters".into()
        }
        let driven = block && node.is_some_and(|n| n.drivers.contains_key(property));
        let (space, wheel, buttons) = if hand {
            let g = grid::Grid::new(q);
            self.paint_hand_header(c, &g, &key, &name, &label, property, driven);
            if node.is_none() {
                let area = q.part(0., g.parameter.y - q.y, q.w, g.pad.end().y - g.parameter.y);
                let m = area.center();
                c.icon(m - p(12., 34.), "layers", 24., DIM);
                center(
                    c,
                    area.part(0., area.h * 0.5 - 3., area.w, 24.),
                    "Empty layer",
                    16.,
                    WHITE,
                );
                center(
                    c,
                    area.part(0., area.h * 0.5 + 22., area.w, 18.),
                    "Add the first Block to this layer.",
                    13.,
                    DIM,
                );
                c.action(g.edit, "dial:edit", "pencil", "Edit layer", WHITE);
                c.action(g.adjust, "dial:edit-start", "plus", "Start Stack", MINT);
                return;
            }
            c.action(g.edit, "dial:edit", "pencil", "Edit Block", MINT);
            (g.pad, g.wheel, g.adjust)
        } else {
            let header = 41.;
            let y = 0.;
            let gap = 5.;
            let info = q.part(6., y, q.w - header - 97., header);
            let extra = q.part(q.w - header - 90., y, 84., header);
            if driven && !key.starts_with("rgb:") {
                let v = self.driven_label(node.unwrap(), property);
                center(c, extra.part(0., 0., extra.w, 18.), "Live", 12., DIM);
                center(c, extra.part(0., 18., extra.w, 23.), &v, 14., MINT);
            } else if let Some((_, color, _)) = self.wheel_rgb(
                &key,
                self.drag
                    .as_ref()
                    .filter(|d| d.encoder.is_some())
                    .map(|d| d.change),
            ) {
                c.outline(
                    extra.inset(2.),
                    7.,
                    color_input::parse(&color).unwrap_or(WHITE),
                    EDGE,
                );
                c.hit(extra, "dial:color", "Open color picker");
            } else if block && !self.desk.open {
                c.btn(extra, "dial:hand", "Handheld", false);
            }
            c.caption(info.part(0., 0., info.w, 18.), &name, 12., DIM);
            c.caption(info.part(0., 18., info.w, 23.), &label, 14., WHITE);
            if !key.is_empty() {
                c.hit(info, "dial:exact", format!("Edit {label}"))
            }
            c.action(
                q.part(q.w - header, y, header, header),
                "dial:close",
                "x",
                "Close precision controls",
                WHITE,
            );
            let y = header + gap;
            let ctrl_h = q.h - y;
            let rail = if block { header + gap } else { 0. };
            let side = (q.w * 0.49).min(185.);
            let wheel = q.part(q.w - side - 5., y, side, ctrl_h - rail);
            let left = q.part(0., y, q.w - side - 8., ctrl_h);
            let buttons = if block {
                let count = 5.;
                let slot = ((q.w - 4.) / count).min(65.);
                let b = q.part(
                    (q.w - count * slot) * 0.5,
                    q.h - header,
                    count * slot,
                    header,
                );
                let more = self.hand_fields().len() > 1;
                arrow(
                    c,
                    b.part(0., 0., slot - 4., header),
                    "prev",
                    "Previous parameter",
                    -P::X,
                    more,
                );
                arrow(
                    c,
                    b.part(slot * 4. + 4., 0., slot - 4., header),
                    "next",
                    "Next parameter",
                    P::X,
                    more,
                );
                b.part(slot, 0., slot * 3., header)
            } else {
                left.part(0., ctrl_h - header, left.w, header)
            };
            let space = left.part(0., 0., left.w, ctrl_h - header - gap);

            (space, wheel, buttons)
        };
        let header = buttons.h;
        if hand {
            let stride = space.size() / 3.;
            let cell = stride - P::splat(if space.h < 105. { 2. } else { 4. });
            let m = space.center();
            let all = self.stack_order();
            for (id, text, step, dir) in [
                ("parent", "Parent", Step::Parent, P::Y),
                ("child", "Child", Step::Child, -P::Y),
                ("left", "Previous Block in row", Step::Previous, -P::X),
                ("right", "Next Block in row", Step::Next, P::X),
            ] {
                let at = m + dir * stride - cell * 0.5;
                let enabled = tree_step_from(&all, self.doc.selection, step, None).is_some()
                    || id == "parent" && !self.doc.route.is_empty()
                    || id == "child" && node.is_some_and(|n| !n.children.is_empty());
                arrow(c, rect(at.x, at.y, cell.x, cell.y), id, text, dir, enabled)
            }
            if driven || !self.doc.route.is_empty() {
                let b = rect(m.x - cell.x * 0.5, m.y - cell.y * 0.5, cell.x, cell.y);
                c.outline(b.inset(2.), 9., 0x2a2540, 0x5c5084);
                c.icon(
                    m - P::splat(9.),
                    if driven { "cable" } else { "undo-2" },
                    18.,
                    LILAC,
                );
                c.hit(
                    b,
                    "dial:driver",
                    if driven {
                        "Enter driver"
                    } else {
                        "Return to owner"
                    },
                );
            } else if let Some(n) = node {
                block::chip(c, m - P::splat(12.), &n.behavior, 24.)
            }
        } else {
            let top = space.h * 0.5 - 36.;
            c.caption(
                space.part(5., top, space.w - 5., 21.),
                "Swipe the wheel",
                14.,
                WHITE,
            );
            c.caption(
                space.part(5., top + 22., space.w - 5., 20.),
                "Left or right",
                12.,
                DIM,
            );
            c.caption(
                space.part(5., top + 46., space.w - 5., 21.),
                "Tap value to edit",
                11.,
                DIM,
            );
        }
        if let Some(f) = field.filter(|f| !f.numeric()) {
            let on = f.kind == Kind::Toggle && self.read(&key) == true;
            let (verb, icon) = match f.kind {
                Kind::Toggle => (if on { "Turn off" } else { "Turn on" }, "power"),
                Kind::Swatch => ("Pick color", "palette"),
                Kind::Reference => ("Choose", "chevron-down"),
                Kind::Case => ("Edit input", "pencil"),
                _ => ("Edit value", "pencil"),
            };
            let tile = wheel;
            c.outline(
                tile,
                12.,
                if on { 0x183d36 } else { 0x131f2f },
                if on { MINT } else { 0x38516a },
            );
            let text = f.display(self);
            let value = if text.is_empty() { "Empty" } else { &text };
            center(
                c,
                tile.part(5., tile.h * 0.50, tile.w - 10., tile.h * 0.45),
                value,
                14.,
                if on { MINT } else { WHITE },
            );
            if f.kind == Kind::Swatch {
                let sw = tile.part(10., tile.h * 0.12, tile.w - 20., tile.h * 0.32);
                c.outline(sw, 6., color_input::parse(value).unwrap_or(WHITE), EDGE);
            } else if f.kind == Kind::Toggle {
                let rail = tile.part(tile.w / 2. - 24., tile.h * 0.29 - 11., 48., 22.);
                c.fill(rail, 11., if on { MINT } else { EDGE });
                c.dot(
                    p(rail.x + if on { 37. } else { 11. }, rail.center().y),
                    8.,
                    if on { BG } else { WHITE },
                );
            } else {
                c.icon(
                    tile.at() + p(tile.w / 2. - 9., tile.h * 0.29 - 9.),
                    icon,
                    18.,
                    MINT,
                );
            }
            c.hit(tile, "dial:exact", format!("{verb} · {label} · {value}"));
            c.action(buttons, "dial:activate", icon, verb, MINT);
        } else if let Some(v) = self.read(&key).as_f64().filter(|_| !key.is_empty()) {
            let active = self.drag.as_ref().filter(|d| d.encoder.is_some());
            let bounds = active
                .map(|d| d.bounds)
                .unwrap_or_else(|| self.range(&key, v));
            let s = self.wheel_scale(&key, bounds);
            let value = active.map_or(v, |d| d.change);
            let choice = key
                .strip_prefix("choice:")
                .map(|k| self.choice_name(k, value as usize));
            let hue = key.starts_with("rgb:Hue:");
            if s.valid() {
                paint_encoder(
                    c,
                    wheel,
                    value,
                    s,
                    self.dial.fine && choice.is_none(),
                    active.and_then(|d| d.encoder.as_ref()),
                    choice.as_deref(),
                    hue,
                );
                // Keep Fine and List legible when the deck is beside the Stack.
                let width = ((buttons.w - 8.) / 3.).min((buttons.w - 57.) * 0.5).floor();
                for (x, k, label, icon) in [
                    (0., "minus", "Decrease", "minus"),
                    (buttons.w - width, "plus", "Increase", "plus"),
                ] {
                    let b = buttons.part(x, 0., width, header);
                    c.outline(b, 7., if b.has(c.at) { HOVER } else { 0x192535 }, 0x33465c);
                    c.icon(b.center() - P::splat(8.), icon, 16., WHITE);
                    c.hit(b, format!("dial:{k}"), label);
                }
                c.btn(
                    buttons.part(width + 4., 0., buttons.w - 2. * width - 8., header),
                    if choice.is_some() {
                        "dial:exact"
                    } else {
                        "dial:fine"
                    },
                    if choice.is_some() { "List" } else { "Fine" },
                    choice.is_none() && self.dial.fine,
                );
            } else if let Some(choice) = choice {
                c.btn(wheel, "dial:exact", &choice, false);
            }
        } else {
            center(c, wheel, "No dial available", 13., DIM)
        }
    }
}
