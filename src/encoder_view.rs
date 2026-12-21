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
fn pair(c: &mut Canvas, q: Box2, text: &str, key: &str, enabled: bool) {
    let side = q.h.min(42.).min((q.w - 48.) * 0.5);
    for (a, x, v) in [("prev", 0., -P::X), ("next", q.w - side, P::X)] {
        arrow(
            c,
            q.part(x, 0., side, q.h),
            &format!("{a}-{key}"),
            &format!("{} {key}", if a == "prev" { "Previous" } else { "Next" }),
            v,
            enabled,
        )
    }
    let b = q.part(side, 0., q.w - 2. * side, q.h);
    c.fill(b.inset(2.), 7., if b.has(c.at) { HOVER } else { 0x162331 });
    center(c, b.part(3., 0., b.w - 18., b.h), text, 12., WHITE);
    let tip = p(b.end().x - 10., b.center().y + 2.);
    for dx in [-3., 3.] {
        c.line(tip, tip + p(dx, -3.), 1.5, MINT);
    }
    c.hit(
        b,
        format!("refs:dial-{key}"),
        format!("Choose {key} · {text}"),
    );
}
fn paint_encoder(c: &mut Canvas, r: Box2, val: f64, s: Scale, fine: bool, active: bool) {
    let tone = if fine { LILAC } else { MINT };
    let m = r.center();
    let radius = r.w * 0.5;
    let norm = ((val - s.min) / (s.max - s.min)).clamp(0., 1.) as f32;
    let unit = |n: f32| P::from_angle((n * 0.75 + 0.375) * std::f32::consts::TAU);
    c.dot(m, radius, if active { tone } else { 0x3b5064 });
    c.dot(m, radius - 1., 0x0b121e);
    for i in 0..=48 {
        let n = i as f32 / 48.;
        let v = unit(n);
        c.line(
            m + v * (radius - 5.),
            m + v * (radius - if i % 6 == 0 { 14. } else { 9. }),
            if i % 6 == 0 { 2.3 } else { 1.5 },
            if n <= norm { tone } else { 0x485870 },
        );
    }
    c.dot(m, radius - 17., 0x233144);
    c.dot(m, radius - 19., if active { 0x203848 } else { BASE });
    c.dot(m + unit(norm) * (radius - 11.), 4., tone);
    let t = if val.abs() < 0.0000001 {
        "0".into()
    } else {
        format!("{val:.5}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    let font = ((r.w - 35.) / width(&t, 1.).max(1.)).clamp(11., 21.);
    center(c, r.part(1., radius - 21., r.w - 2., 30.), &t, font, WHITE);
    center(
        c,
        r.part(0., radius + 8., r.w, 17.),
        if fine { "FINE" } else { "TAP TO TYPE" },
        10.,
        tone,
    );
    c.hit(
        r,
        "dial:turn",
        format!("Value {t} · Rotate rim or slide across center. Tap to type"),
    );
}
impl Studio {
    pub fn paint_dial(&self, c: &mut Canvas) {
        if !self.dial.open || self.picker.is_some() || self.live_open() {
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
        let q = b.inset(8.);
        if self.editing_hand() {
            self.paint_hand_edit(c, q);
            return;
        }
        let compact = q.h < 259. && hand;
        let header = if compact { 31. } else { 41. };
        let gap = if compact { 1. } else { 5. };
        let mut y = 0.;
        if hand {
            let f = self
                .doc
                .fixture_index()
                .map(|i| self.doc.project.fixtures[i].name.as_str())
                .unwrap_or("Director");
            let fw = q.w - 128.;
            pair(
                c,
                q.part(0., y, fw, header),
                f,
                "fixture",
                !self.doc.project.fixtures.is_empty(),
            );
            pair(
                c,
                q.part(fw + 5., y, 123., header),
                &format!("L{}", self.doc.layer + 1),
                "layer",
                self.doc.layers().len() > 1,
            );
            y += header + gap;
        }
        let key = self.dial_target().unwrap_or_default();
        let block =
            matches!(key.split(':').next(), Some("prop" | "min" | "max" | "rgb")) || key.is_empty();
        let node = self.doc.node();
        let name = if block {
            node.map(|n| title(&n.behavior))
                .unwrap_or_else(|| "Empty layer".into())
        } else {
            "Precision wheel".into()
        };
        let mut label = match key.split_once(':') {
            Some(("rgb", c)) => format!("{} · 0–255", c.split(':').next().unwrap()),
            Some(("min", k)) => format!("{k} · Low"),
            Some(("max", k)) => format!("{k} · High"),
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
        let property = key.split_once(':').map(|(_, k)| k).unwrap_or("");
        let driven = block && node.is_some_and(|n| n.drivers.contains_key(property));
        let info = q.part(6., y, q.w - header - 97., header);
        let extra = q.part(q.w - header - 90., y, 84., header);
        if driven {
            let v = self.driven_label(node.unwrap(), property);
            c.caption(extra.part(0., 0., extra.w, header * 0.44), "LIVE", 10., DIM);
            c.caption(
                extra.part(0., header * 0.44, extra.w, header * 0.56),
                &v,
                14.,
                MINT,
            );
        } else if let Some((_, color, _)) = self.wheel_rgb(
            &key,
            self.drag
                .as_ref()
                .filter(|d| d.encoder.is_some())
                .map(|d| d.change),
        ) {
            let tint = color_input::parse(&color).unwrap_or(WHITE);
            c.outline(extra.inset(2.), 7., tint, EDGE);
            c.hit(extra, "dial:color", "Open color picker");
        } else if !hand && block && !self.desk.open {
            c.btn(extra, "dial:hand", "Handheld", false);
        }
        c.caption(info.part(0., 0., info.w, header * 0.44), &name, 11., DIM);
        c.caption(
            info.part(0., header * 0.44, info.w, header * 0.56),
            &label,
            14.,
            WHITE,
        );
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
        y += header + gap;
        let ctrl_h = q.h - y;
        let rail = if block { header + gap } else { 0. };
        let side = (q.w * 0.49).min(ctrl_h - rail).min(172.);
        let wheel = q.part(
            q.w - side - 5.,
            y + (ctrl_h - rail - side) * 0.5,
            side,
            side,
        );
        let left = q.part(0., y, q.w - side - 8., ctrl_h);
        let buttons = if block {
            let count = if hand { 6. } else { 5. };
            let slot = ((q.w - 4.) / count).min(65.);
            let b = q.part(
                (q.w - count * slot) * 0.5,
                q.h - header,
                count * slot,
                header,
            );
            if hand {
                c.btn(
                    b.part(slot * 5. + 4., 0., slot - 4., header),
                    "dial:edit",
                    "Edit",
                    true,
                );
            }
            let more = self.dial_options().len() > 1;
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
        if hand {
            let cell = (space.h / 3.).min(space.w / 3.);
            let m = space.center();
            let all = self.stack_order();
            for (id, text, step, dir) in [
                ("parent", "Parent", Step::Parent, P::Y),
                ("child", "Child", Step::Child, -P::Y),
                ("left", "Previous sibling", Step::Previous, -P::X),
                ("right", "Next sibling", Step::Next, P::X),
            ] {
                let at = m + dir * cell - P::splat(cell * 0.5);
                let enabled = tree_step_from(&all, self.doc.selection, step, None).is_some()
                    || id == "parent" && !self.doc.route.is_empty()
                    || id == "child" && node.is_some_and(|n| !n.children.is_empty());
                arrow(c, rect(at.x, at.y, cell, cell), id, text, dir, enabled)
            }
            if driven || !self.doc.route.is_empty() {
                let b = rect(m.x - cell * 0.5, m.y - cell * 0.5, cell, cell);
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
                "Turn the rim",
                14.,
                WHITE,
            );
            c.caption(
                space.part(5., top + 22., space.w - 5., 20.),
                "or swipe the center",
                12.,
                DIM,
            );
            c.caption(
                space.part(5., top + 46., space.w - 5., 21.),
                "Pull out for precision",
                11.,
                DIM,
            );
        }
        if let Some(v) = self.read(&key).as_f64().filter(|_| !key.is_empty()) {
            let active = self.drag.as_ref().filter(|d| d.encoder.is_some());
            let bounds = active
                .map(|d| d.bounds)
                .unwrap_or_else(|| self.range(&key, v));
            let s = scale(&key, bounds);
            if s.valid() {
                paint_encoder(
                    c,
                    wheel,
                    active.map_or(v, |d| d.change),
                    s,
                    self.dial.fine,
                    active.is_some(),
                );
                let width = buttons.w / 3.;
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
                    buttons.part(width + 3., 0., buttons.w - 2. * width - 6., header),
                    "dial:fine",
                    "Fine",
                    self.dial.fine,
                );
            }
        } else {
            center(
                c,
                wheel,
                if node.is_some() {
                    "No dial available"
                } else {
                    "Edit to start"
                },
                13.,
                DIM,
            )
        }
    }
}
