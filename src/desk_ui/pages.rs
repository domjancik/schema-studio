use super::*;
use operator::pages::Kind;
impl Studio {
    pub(super) fn page_panel(&mut self, c: &mut Canvas, r: Box2) {
        c.outline(r, 10., BASE, EDGE);
        let b = r.inset(10.);
        let can = self.page_editable();
        let editing = can && self.desk.surface.edit;
        let w = b.w;
        c.action(b.part(0., 0., 64., 32.), "page:cues", "cues", "Cues", WHITE);
        let Some(page) = self.doc.show.pages.get(self.desk.surface.page) else {
            c.section(
                b.part(0., 45., w, 28.),
                "sliders-horizontal",
                "Perform pages",
                "",
            );
            c.caption(
                b.part(0., 75., w, 26.),
                "Pin looks, effects and fixture controls.",
                12.,
                DIM,
            );
            if can {
                c.action(
                    b.part(0., 108., w, 36.),
                    "page:new",
                    "plus",
                    "Create a page",
                    MINT,
                )
            } else {
                c.caption(
                    b.part(0., 108., w, 30.),
                    "Stop playback and unlock to build",
                    12.,
                    GOLD,
                )
            }
            return;
        };
        let tools = if can { 72. } else { 0. };
        c.action(
            b.part(70., 0., w - 70. - tools, 32.),
            "page:choose",
            "chevron-down",
            &page.name,
            MINT,
        );
        if can {
            c.action(
                b.part(w - 66., 0., 66., 32.),
                "page:edit",
                "settings-2",
                if editing { "Done" } else { "Edit" },
                if editing { MINT } else { WHITE },
            )
        }
        let strip = b.part(0., 39., w, 32.);
        if editing {
            c.action(
                strip,
                "page:add",
                "plus",
                &format!("Add control · {} selected", self.program_ids().len()),
                MINT,
            )
        } else if self.live_fields().is_some() {
            c.action(
                strip,
                "page:clear",
                "rotate-ccw",
                &format!("Release overrides · {}", self.live_source()),
                GOLD,
            )
        } else {
            c.caption(strip, "Live controls · hold flash to light", 12., DIM)
        }
        let view = b.part(0., 79., w, (b.h - 79.).max(0.));
        let mut y = 0.;
        let mut second = false;
        let mut parts = vec![];
        for pad in &page.pads {
            let wide = pad.wide || w < 315.;
            if wide && second {
                y += 96.;
                second = false
            }
            let pw = if wide { w } else { (w - 8.) * 0.5 };
            parts.push(view.part(if second { pw + 8. } else { 0. }, y, pw, 88.));
            if wide || second {
                y += 96.;
                second = false
            } else {
                second = true
            }
        }
        let limit = (y + if second { 96. } else { 0. } - view.h).max(0.);
        let offset = self
            .scroll
            .get(&CONTROLS)
            .copied()
            .unwrap_or_default()
            .clamp(0., limit);
        c.scroll_limits.insert(CONTROLS, limit);
        self.scroll.insert(CONTROLS, offset);
        self.desk.controls_box = r;
        c.clip(view);
        for (i, pad) in page.pads.iter().enumerate() {
            let q = parts[i].shift(p(0., -offset));
            if !q.intersects(view) {
                continue;
            }
            let a = q.inset(8.);
            let tone = match pad.kind {
                Kind::Look(_) => BLUE,
                Kind::Flash => GOLD,
                Kind::Gain => MINT,
                _ => LILAC,
            };
            let live = self.desk.surface.held == Some(i)
                || matches!(pad.kind,Kind::Look(index) if self.playing_index()==Some(index));
            c.outline(
                q,
                8.,
                if live { 0x254449 } else { 0x192435 },
                if live || q.has(c.at) { tone } else { EDGE },
            );
            if editing {
                c.caption(a.part(0., 0., a.w - 25., 28.), &pad.label, 14., tone);
                c.icon(a.at() + p(a.w - 18., 5.), "settings-2", 16., DIM);
                c.caption(
                    a.part(0., 32., a.w, 26.),
                    &format!("{:?} · {} fixtures", pad.kind, pad.fixtures.len()),
                    12.,
                    DIM,
                );
                c.hit(
                    q,
                    format!("page:options:{i}"),
                    format!("Configure {}", pad.label),
                );
                continue;
            }
            match pad.kind {
                Kind::Look(_) | Kind::Flash => {
                    let (icon, key, hint) = if let Kind::Look(index) = pad.kind {
                        ("looks", format!("op:jump:{index}"), "Recall cue")
                    } else {
                        ("sun", format!("flash:{i}"), "Hold · white")
                    };
                    c.icon(a.at() + p(1., 4.), icon, 16., tone);
                    c.caption(a.part(24., 0., a.w - 25., 24.), hint, 12., tone);
                    c.caption(a.part(0., 27., a.w, 38.), &pad.label, 16., WHITE);
                    c.hit(q, key, &pad.label)
                }
                _ => {
                    let (key, val) = if let Kind::Macro(id) = pad.kind {
                        (
                            format!("look:play:{id}"),
                            self.look_value(&format!("play:{id}")),
                        )
                    } else {
                        (
                            format!("pad:value:{i}"),
                            self.pad_value(&format!("value:{i}")),
                        )
                    };
                    if val.is_null() {
                        c.caption(a.part(0., 0., a.w, 26.), &pad.label, 14., WHITE);
                        c.caption(
                            a.part(0., 28., a.w, 32.),
                            if matches!(pad.kind, Kind::Macro(_)) {
                                "Missing macro source"
                            } else {
                                "Run a spatial pulse"
                            },
                            12.,
                            DIM,
                        );
                        continue;
                    }
                    let hint = match pad.kind {
                        Kind::Gain => format!("Gain · {}", pad.fixtures.len()),
                        Kind::Speed => format!("{:.2}×", 0.25 + 3.75 * val.as_f64().unwrap_or(0.)),
                        Kind::Spread => format!("{:.2} cycles", 4. * val.as_f64().unwrap_or(0.)),
                        _ => "Macro".into(),
                    };
                    c.caption(a.part(0., -4., a.w - 32., 24.), &hint, 11., tone);
                    c.action(
                        a.part(a.w - 27., -4., 28., 25.),
                        format!("page:reset:{i}"),
                        "rotate-ccw",
                        "Release",
                        WHITE,
                    );
                    self.value_row(c, a.part(0., 23., a.w, 49.), &key, &pad.label, val)
                }
            }
        }
        c.pop();
        scroll_mark(c, view, limit, offset)
    }
}
