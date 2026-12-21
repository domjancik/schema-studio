use crate::*;
impl Studio {
    pub fn panel(&mut self, c: &mut Canvas, id: u32, r: Box2, kind: &str) {
        let offset = *self.scroll.get(&id).unwrap_or(&0.);
        let w = r.w - 24.;
        if kind == "Block library" {
            self.refresh_suggestions();
            let search = r.part(12., 9., w, 33.);
            let editing = self.browser.editing;
            let query = &self.browser.filter.query;
            c.outline(search, 6., BG, if editing { MINT } else { EDGE });
            c.icon(search.at() + p(9., 9.), "search", 15., DIM);
            let hotkey = self.bindings.hint("field:query");
            let trail = if query.is_empty() {
                (crate::panel_kit::width(&hotkey, 11.5) + 14.).min(w * 0.45)
            } else {
                29.
            };
            let text = search.part(29., 0., w - 31. - trail, 33.);
            let hint = "Find a Block…";
            if editing {
                self.browser.editor.draw(c, text, query, 13., hint);
            } else {
                crate::text_edit::Editor::preview(c, text, query, 13., hint);
            }
            c.hit(search, "field:query", "Search Blocks");
            if query.is_empty() {
                c.right(
                    search.part(w - trail, 0., trail - 8., 33.),
                    &hotkey,
                    11.5,
                    MINT,
                )
            } else {
                let clear = search.part(w - 29., 2., 27., 29.);
                c.icon(clear.at() + p(6., 7.), "x", 15., DIM);
                c.hit(clear, "clearquery", "Clear Block search");
            }
            crate::browser::category_button(
                c,
                r.part(12., 48., w, 29.),
                &self.browser.filter,
                "categories",
            );
            let viewport = r.part(0., 83., r.w, r.h - 83.);
            c.clip(viewport);
            let count = self.browser.choices.len();
            let max = (count as f32 * 38. + 6. - viewport.h).max(0.);
            c.scroll_limits.insert(id, max);
            let offset = offset.clamp(0., max);
            self.scroll.insert(id, offset);
            let first = (offset / 38.) as usize;
            let visible = (viewport.h / 38.).ceil() as usize + 1;
            for (index, &k) in self
                .browser
                .choices
                .iter()
                .enumerate()
                .skip(first)
                .take(visible)
            {
                let name = select_block::result_title(k,&self.browser.filter.query);
                let a = viewport.part(12., index as f32 * 38. - offset, w, 38.);
                let hovered = a.has(self.at) && viewport.has(self.at) && self.at.y < a.end().y;
                if hovered {
                    c.fill(a.inset(1.), 6., HOVER)
                }
                block::chip(c, a.at() + p(0., 5.), k, 28.);
                c.heading(
                    a.at() + p(38., 2.),
                    short(
                        &name,
                        ((w - if w >= 225. { 134. } else { 99. }) / 7.5) as usize,
                    ),
                    13.8,
                    WHITE,
                );
                c.label(
                    a.part(38., 20., w - if w >= 190. { 130. } else { 99. }, 16.),
                    select_block::subtitle(k,&self.browser.filter.query),
                    10.7,
                    DIM,
                );
                if w >= 190. {
                    let out = crate::ports::Ports::get(k).output;
                    let pt = a.at() + p(w - 75., if w >= 225. { 21. } else { 32. });
                    crate::ports::Joint::miniature(c, pt, out);
                    if hovered {
                        c.port_hint = Some(format!("{}   /   {} output", name, out.name()));
                    }
                }
                c.hit(a, format!("add:{k}"), k);
                self.browser.bookmark_button(c,a.part(w-58.,0.,29.,38.),k,"shelf");
                if hovered && w>=190. && !self.touch_input && !self.nav.keyboard && self.drag.is_none() {
                    let help=if w>=225. {a.part(w-89.,4.,28.,30.)} else {a.part(w-89.,18.,28.,20.)};
                    c.fill(help,6.,HOVER);
                    c.icon(help.at()+p(6.,(help.h-16.)*0.5),"help",16.,if help.has(c.at){MINT}else{DIM});
                    c.hit(help,format!("guide:{k}"),format!("Help for {name}"));
                }
                let more=a.part(w-29.,0.,29.,38.);
                c.icon(more.at()+p(6.,10.),"ellipsis",17.,if more.has(c.at){MINT}else{DIM});
                c.hit(more,format!("shelf:more:{k}"),format!("{name} · Project groups and help"));
            }
            if count == 0 {
                c.label(
                    viewport.part(13., 4., w, 30.),
                    self.browser.filter.empty(),
                    13.,
                    DIM,
                )
            }
            if max > 0. {
                let h = (viewport.h * viewport.h / (viewport.h + max)).max(20.);
                c.fill(
                    viewport.part(viewport.w - 4., (viewport.h - h) * offset / max, 2., h),
                    1.,
                    0x475975,
                );
            }
            c.pop();

            return;
        }
        let (offset, max) = c.scroll_rows(id, offset, |c, offset| {
            let y = match kind {
                "Fixtures" | "Fixture setup" | "Map" | "Layers" => {
                    self.rig_panel(c, id, r, kind, offset)
                }
                "Output" | "Signals" | "Diagnostics" => self.monitor_panel(c, id, r, kind, offset),
                "Projects" | "History" | "Overview" => self.session_panel(c, id, r, kind, offset),
                "Inspector" | "Control" => self.inspector_panel(c, id, r, kind, offset),
                "Block guide" => self.guide_panel(c, r, offset),
                "Node" => self.node_panel(c, r, offset),
                "Transport" => self.transport_panel(c, r, offset),
                "Schedule" => self.schedule_panel(c, r, offset),
                "DMX models" => self.models_panel(c, r, offset),
                "Channel test" => self.probe_panel(c, r, offset),
                "Event input" => self.event_panel(c, r, offset),
                "Pixel map" => self.pixel_panel(c, r, offset),
                _ => return 0.,
            };
            y + offset - r.h + 8.
        });
        self.scroll.insert(id, offset);
        if max > 0. {
            let h = (r.h * r.h / (r.h + max)).max(20.);
            c.fill(
                r.part(r.w - 4., (r.h - h) * offset.min(max) / max, 2., h),
                1.,
                0x475975,
            )
        }
    }
}
