use crate::{
    commands::{Trigger, catalog},
    palette::Palette,
    *,
};
fn keycaps(c: &mut Canvas, r: Box2, keys: &str, tone: u32) -> f32 {
    let mut x = r.w;
    for part in keys.rsplit('+') {
        let w = (crate::panel_kit::width(part, 12.) + 15.).max(24.);
        x -= w;
        let b = r.part(x, (r.h - 24.) / 2., w, 24.);
        c.outline(b, 5., 0x141e2e, 0x39495d);
        c.caption(
            b.part((w - crate::panel_kit::width(part, 12.)) / 2., 0., w, 24.),
            part,
            12.,
            tone,
        );
        x -= 4.;
    }
    r.w - x
}
impl Studio {
    pub fn paint_palette(&self, c: &mut Canvas, m: &Palette) {
        let screen = rect(0., 0., self.size.x, self.size.y);
        c.ops.push(Shape::Fade(screen, 0.71, P::ZERO));
        c.fill(screen, 0., 0x050912);
        c.ops.push(Shape::Pop);
        c.hits.clear();
        c.scope = self.active;
        c.pane = 0;
        c.hit(screen, "cmd:close", "Dismiss command palette");
        let cap = Palette::capacity(self.size);
        let w = (self.size.x - 22.).min(656.);
        let detail = m.editing || m.reset_all;
        let h = (if detail {
            296.
        } else {
            150. + m.rows.len().max(2).min(cap) as f32 * 43.
        })
        .min(self.size.y - 12.);
        // Filtering collapses empty space while the search field stays anchored.
        let anchor = if detail {
            h
        } else {
            (150. + cap as f32 * 43.).min(self.size.y - 12.)
        };
        let b = rect((self.size.x - w) * 0.5, (self.size.y - anchor) * 0.36, w, h);
        c.outline(b, 14., BASE, 0x41576a);
        c.hit(b, "cmd:body", "Command palette");
        c.clip(b);
        if detail {
            self.paint_binding(c, m, b);
            c.pop();
            return;
        }
        let small = w < 465.;
        let tab = if small { (w - 68.) * 0.5 } else { 138. };
        for (i, (key, icon, label)) in [
            ("cmd:commands", "commands", "Commands"),
            ("cmd:settings", "settings-2", "Shortcuts"),
        ]
        .iter()
        .enumerate()
        {
            let a = b.part(12. + i as f32 * (tab + 4.), 11., tab, 34.);
            let active = m.settings == (i == 1);
            let tone = if active { MINT } else { DIM };
            if active || a.has(c.at) {
                c.fill(a, 7., if active { 0x1c393a } else { HOVER })
            }
            if tab > 109. {
                c.icon(a.at() + p(11., 9.), icon, 16., tone)
            }
            let x = if tab > 109. { 34. } else { 10. };
            c.caption(a.part(x, 0., tab - x - 2., 34.), label, 13., tone);
            c.hit(a, *key, *label);
        }
        if !small {
            let label = if m.settings {
                "LOCAL SETTINGS"
            } else if self.desk.open {
                "SHOW"
            } else {
                "EDITOR"
            };
            c.right(b.part(w - 187., 11., 132., 34.), label, 11., MUTED)
        }
        c.action(
            b.part(w - 44., 11., 32., 32.),
            "cmd:close",
            "x",
            "Close",
            DIM,
        );
        let search = b.part(13., 55., w - 26., 42.);
        c.outline(search, 8., BG, MINT);
        c.icon(search.at() + p(12., 12.), "search", 18., MINT);
        let tip = if m.settings {
            "Find a command or shortcut"
        } else {
            "Search commands and widgets"
        };
        let field = search.part(40., 0., search.w - 82., 42.);
        m.editor.draw(c, field, &m.query, 15., tip);
        c.hit(search, "cmd:search", tip);
        if !m.query.is_empty() {
            c.action(
                search.part(search.w - 36., 6., 30., 30.),
                "cmd:clear",
                "x",
                "Clear search",
                DIM,
            )
        }
        let viewport = b.part(0., 105., w, (h - 147.).min(43. * cap as f32));
        c.clip(viewport);
        if m.rows.is_empty() {
            c.caption(
                b.part(24., 108., w - 48., 36.),
                "No matching commands",
                15.,
                WHITE,
            );
            if h > 220. {
                c.caption(
                    b.part(24., 141., w - 48., 24.),
                    "Try fewer letters or a widget name.",
                    13.,
                    DIM,
                )
            }
        }
        for i in m.window.range() {
            let e = &catalog()[m.rows[i]];
            let row = viewport.part(10., 43. * i as f32 - m.window.offset, w - 20., 41.);
            let current = i == m.index;
            let hot = !self.touch_input && viewport.has(c.at) && row.has(c.at);
            if current || hot {
                c.fill(row, 7., if current { 0x1a373b } else { HOVER })
            }
            if current {
                c.fill(row.part(0., 8., 3., 25.), 2., MINT)
            }
            let accent = if current {
                MINT
            } else if e.group == "Stage" {
                BLUE
            } else if e.group == "Widgets" {
                LILAC
            } else {
                DIM
            };
            let icon = match self.action_icon(&e.id) {
                "chevron-right" => match e.group {
                    "Operator" | "Show" | "Perform" => "clapperboard",
                    "Block" | "Stack" => "blocks",
                    "Layers" => "layers",
                    "Project" => "folder",
                    _ => "commands",
                },
                v => v,
            };
            c.icon(row.at() + p(12., 12.), icon, 17., accent);
            let keys = self.bindings.triggers(e);
            let text = keys
                .iter()
                .map(Trigger::label)
                .collect::<Vec<_>>()
                .join(" · ");
            let end = row.w - 12.;
            let trail = if !text.is_empty() {
                if !small && keys.len() == 1 && text.len() < 22 && !text.ends_with('+') {
                    keycaps(
                        c,
                        row.part(0., 0., end, 41.),
                        &text,
                        if current { MINT } else { WHITE },
                    )
                } else {
                    let max = if small { row.w * 0.36 } else { 178. };
                    c.right(row.part(end - max, 0., max, 41.), &text, 12., accent);
                    max
                }
            } else if m.settings {
                c.right(row.part(end - 58., 0., 58., 41.), "Assign", 12., MUTED);
                58.
            } else {
                0.
            };
            if m.settings && keys != e.defaults {
                c.dot(row.at() + p(32., 10.), 2.7, GOLD)
            }
            let category = if m.settings {
                e.context()
            } else if m.query.is_empty() && self.recent.contains(&e.id) {
                "Recent"
            } else {
                e.group
            };
            let label = row.part(40., 0., end - 47. - trail, 41.);
            if small {
                c.caption(label.part(0., 2., label.w, 21.), &e.name, 13., WHITE);
                c.caption(label.part(0., 21., label.w, 17.), category, 11., DIM)
            } else {
                c.caption(label.part(0., 0., 105., 41.), category, 12., accent);
                c.caption(
                    label.part(110., 0., label.w - 110., 41.),
                    &e.name,
                    14.,
                    WHITE,
                );
            }
            c.hit(
                row,
                format!("cmd:run:{}", e.id),
                format!("{} · {category} {text}", e.name),
            );
        }
        c.pop();
        m.window.thumb(c, viewport);
        c.fill(b.part(1., h - 41., w - 2., 1.), 0., EDGE);
        let footer = b.part(16., h - 40., w - 32., 39.);
        let count = format!(
            "{} / {}",
            if m.rows.is_empty() { 0 } else { m.index + 1 },
            m.rows.len()
        );
        let text = if !m.notice.is_empty() {
            m.notice.as_str()
        } else if small {
            if m.settings {
                "Tap to change"
            } else {
                "Tap to run"
            }
        } else if m.settings {
            "↑ ↓  Select     Enter  Change     Tab  Commands"
        } else {
            "↑ ↓  Select     Enter  Run     Tab  Shortcuts     Esc  Close"
        };
        c.caption(
            footer.part(0., 0., footer.w - 104., 39.),
            text,
            12.,
            if m.notice.is_empty() { DIM } else { MINT },
        );
        if m.settings {
            c.action(
                footer.part(footer.w - 95., 5., 95., 29.),
                "cmd:resetall",
                "rotate-ccw",
                "Reset all",
                DIM,
            )
        } else {
            c.right(footer, &count, 12., DIM)
        }
        c.pop();
    }
    fn paint_binding(&self, c: &mut Canvas, m: &Palette, b: Box2) {
        let w = b.w - 36.;
        let a = b.inset(18.);
        let h = a.h;
        let e = m.selected();
        c.section(
            a.part(0., 0., w, 22.),
            "settings-2",
            "Keyboard shortcuts",
            if m.reset_all {
                "Local settings"
            } else {
                e.map_or("", |e| e.context())
            },
        );
        let title = if m.reset_all {
            "Reset all shortcuts?"
        } else {
            e.map_or("", |e| &e.name)
        };
        c.caption(a.part(0., 25., w, 32.), title, 20., WHITE);
        let mut confirm = m.reset_all;
        let mut conflict = false;
        if m.reset_all {
            c.caption(
                a.part(0., 68., w, 30.),
                "This removes your custom mappings.",
                14.,
                GOLD,
            );
            c.caption(
                a.part(0., 100., w, 26.),
                "Show files stay unchanged.",
                13.,
                DIM,
            );
        } else if let Some(e) = e {
            let labels = |keys: &[Trigger]| {
                keys.iter()
                    .map(Trigger::label)
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            let current = labels(self.bindings.triggers(e));
            c.caption(
                a.part(0., 56., w, 22.),
                &format!(
                    "Current   {}",
                    if current.is_empty() {
                        "Unassigned"
                    } else {
                        &current
                    }
                ),
                12.,
                DIM,
            );
            let box2 = a.part(0., 84., w, 43.);
            c.outline(box2, 7., BG, MINT);
            c.icon(box2.at() + p(12., 13.), "commands", 17., MINT);
            let mut prompt = if m.alternate {
                "Press an additional shortcut".to_owned()
            } else {
                "Press a new shortcut".to_owned()
            };
            let mut note = if w > 440. {
                "Enter to save   ·   Tab to switch mode   ·   Esc to cancel".into()
            } else {
                "Use a hardware keyboard.".into()
            };
            if let Some(next) = &m.pending {
                confirm = true;
                prompt = labels(next);
                let others = self.bindings.conflicts(e, next);
                if !others.is_empty() {
                    conflict = true;
                    note = format!(
                        "In use by {}",
                        others
                            .iter()
                            .map(|v| v.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
            }
            if !m.notice.is_empty() {
                note = m.notice.clone()
            }
            c.caption(box2.part(39., 0., w - 45., 43.), &prompt, 14., WHITE);
            c.caption(
                a.part(0., 130., w, 25.),
                &note,
                12.5,
                if conflict || !m.notice.is_empty() {
                    GOLD
                } else {
                    DIM
                },
            );
            let step = (w + 6.) / 3.;
            for (i, (key, label)) in [
                (
                    "cmd:alternate",
                    if m.alternate { "Replace" } else { "Add key" },
                ),
                ("cmd:unbind", "Unbind"),
                ("cmd:restore", "Default"),
            ]
            .iter()
            .enumerate()
            {
                c.action(
                    a.part(step * i as f32, 161., step - 6., 32.),
                    *key,
                    "",
                    label,
                    DIM,
                );
            }
        }
        c.action(
            a.part(0., h - 36., (w - 8.) * 0.5, 36.),
            "cmd:back",
            "",
            "Cancel",
            WHITE,
        );
        if confirm {
            c.action(
                a.part((w + 8.) * 0.5, h - 36., (w - 8.) * 0.5, 36.),
                "cmd:confirm",
                "",
                if m.reset_all {
                    "Reset all"
                } else if conflict {
                    "Reassign"
                } else {
                    "Save shortcut"
                },
                if conflict || m.reset_all { GOLD } else { MINT },
            );
        }
    }
}
