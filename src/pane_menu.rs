//! Header actions keep layout edits separate from the show and its undo stack.
use crate::*;

const REPLACE: u8 = 4;
impl Studio {
    pub fn split_bars(&self, c: &mut Canvas, tiles: &Tiles, root: u32) {
        c.pane = root;
        c.scope = 0;
        for &(id, x, _, r) in &tiles.bars {
            if (id >> 32) as u32 != root {
                continue;
            }
            let hot = r.has(self.at);
            let dir = if x { P::Y } else { P::X };
            let m = r.center();
            c.fill(r, 0., BG);
            c.line(
                m - dir * 14.,
                m + dir * 14.,
                if hot { 3. } else { 2. },
                if hot { MINT } else { 0x344356 },
            );
            c.hit(r, format!("bar:{id}"), "Resize split");
        }
    }
    pub fn pane_menu(&mut self, id: u32, side: u8) -> Result<(), String> {
        let tiles = self.layout.tiles(self.size);
        let (_, q) = tiles
            .panes
            .iter()
            .find(|(i, _)| *i == id)
            .ok_or("Widget no longer visible")?;
        let mobile = crate::phone::compact(self.size);
        let wide = self.size.x >= 625. && self.size.x > self.size.y;
        let mut rows = Vec::new();
        for (d, title) in [
            (REPLACE, "Replace"),
            (0, "Left"),
            (1, "Right"),
            (2, "Above"),
            (3, "Below"),
        ] {
            if mobile
                && d != REPLACE
                && (tiles.panes.len() > 1 || (d < 2) != wide || !wide && q.h < 452.)
            {
                continue;
            }
            rows.push((format!("direction:{id}:{d}"), title.into()));
        }
        if !mobile {
            rows.push((format!("arrangeopen:{id}"), "Arrange".into()));
        }
        rows.extend(
            crate::menu::widget_rows()
                .into_iter()
                .map(|(_, name)| (format!("placewidget:{id}:{side}:{name}"), name)),
        );
        self.popup = Some(Popup::new(q.at() + p(4., 39.), rows));
        self.focus.clear();
        Ok(())
    }
    pub fn panel_target(&self) -> Option<u32> {
        let tiles = self.layout.tiles(self.size);
        if self.nav.keyboard && tiles.panes.iter().any(|(i, _)| *i == self.nav.focus) {
            return Some(self.nav.focus);
        }
        let focused = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == self.focus && h.pane != 0);
        tiles
            .panes
            .iter()
            .rev()
            .find(|(_, r)| r.has(self.at))
            .or_else(|| {
                tiles
                    .panes
                    .iter()
                    .find(|(i, _)| focused.is_some_and(|h| h.pane == *i))
            })
            .or_else(|| tiles.panes.iter().find(|(i, _)| *i == self.active))
            .or_else(|| {
                tiles
                    .panes
                    .iter()
                    .find(|(i, _)| self.layout.kind(*i) == Some("Stack"))
            })
            .or_else(|| tiles.panes.first())
            .map(|t| t.0)
    }
    pub fn maximized_panel(&self) -> Option<u32> {
        if phone::compact(self.size) {
            self.layout.phone.maximized
        } else {
            self.layout.maximized
        }
    }
    pub fn toggle_panel(&mut self, requested: Option<u32>) -> Result<(), String> {
        if self.desk.open || self.drag.is_some() {
            return Ok(());
        }
        let visible = self.layout.tiles(self.size);
        let id = requested
            .or_else(|| self.panel_target())
            .ok_or("No panel in view")?;
        if !visible.panes.iter().any(|t| t.0 == id) {
            return Err("Panel no longer visible".into());
        }
        let slot = if phone::compact(self.size) {
            &mut self.layout.phone.maximized
        } else {
            &mut self.layout.maximized
        };
        if slot.is_some() {
            *slot = None;
        } else if visible.panes.len() > 1 {
            *slot = Some(id);
        } else {
            self.say("Panel already fills the workspace");
            return Ok(());
        }
        self.show_quick(false);
        self.focus.clear();
        Ok(())
    }
    pub fn panel_button(&self, c: &mut Canvas, r: Box2, id: u32, key: String) {
        let restore = self.maximized_panel() == Some(id);
        let hint = self.bindings.hint("maximize");
        let mut label = format!(
            "{} {}",
            if restore { "Restore" } else { "Maximize" },
            self.layout.kind(id).unwrap_or("panel")
        );
        if !hint.is_empty() {
            label.push_str(&format!("  ·  {hint}"))
        }
        let hot = r.has(c.at);
        if hot {
            c.port_hint = Some(label.clone())
        }
        if hot || restore {
            c.fill(r.inset(2.), 6., if restore { 0x193c3b } else { HOVER });
        }
        let tone = if hot || restore { MINT } else { DIM };
        if restore {
            // Overlapping windows distinguish restore from the close control.
            let a = r.center() - p(4., 7.);
            c.outline(rect(a.x, a.y, 11., 11.), 2., 0x193c3b, tone);
            c.outline(rect(a.x - 3., a.y + 3., 11., 11.), 2., 0x193c3b, tone);
        } else {
            c.icon(r.center() - P::splat(8.), "scan", 16., tone);
        }
        c.hit(r, key, label);
    }
    pub fn pane_action(&mut self, op: &str, x: &str) -> Result<(), String> {
        let mut a = x.splitn(3, ':');
        let id: u32 = a
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or("Unknown pane")?;
        let side: u8 = a
            .next()
            .and_then(|s| s.parse().ok())
            .filter(|s| *s <= REPLACE)
            .ok_or("Unknown placement")?;
        if op == "direction" {
            return self.pane_menu(id, side);
        }
        let kind = a
            .next()
            .filter(|s| KINDS.contains(s))
            .ok_or("Unknown widget")?;
        let panes = self.layout.tiles(self.size).panes;
        if !panes.iter().any(|(i, _)| *i == id) {
            return Err("Widget no longer visible".into());
        }
        let old = self.layout.kind(id).ok_or("Widget unavailable")?.to_owned();
        self.nav.windows.keep(id);
        if side == REPLACE && old == kind {
            return Ok(());
        }
        if crate::phone::compact(self.size) {
            let new = self.layout.phone_id(kind);
            let ratio = self.layout.phone.ratio;
            let pair = if side == REPLACE {
                if panes.len() == 2 {
                    let other = panes.iter().find(|t| t.0 != id).unwrap().0;
                    Some(if panes[0].0 == id {
                        (new, other)
                    } else {
                        (other, new)
                    })
                } else {
                    None
                }
            } else if panes.len() == 1 {
                Some(if side % 2 == 0 { (new, id) } else { (id, new) })
            } else {
                return Err("Maximize a widget before splitting".into());
            };
            if pair.is_some_and(|(a, b)| a == b) {
                return Err("Already visible · choose another widget".into());
            }
            self.phone_open(kind);
            self.layout.phone.pair = pair;
            self.layout.phone.full = true;
            self.layout.phone.ratio = if side == REPLACE { ratio } else { Some(0.5) };
        } else if side == REPLACE {
            if !crate::fixture_views::supported(kind) {
                if self.active == id {
                    self.activate_view(0);
                }
                if self.layout.views.remove(&id).is_some() {
                    self.publish(false);
                }
            }
            self.scroll.remove(&id);
            self.channel_banks.remove(&id);
            self.motions.remove(&id);
            self.layout.pins.remove(&id);
            if old == "Block library" {
                self.browser.editing = false;
            }
            self.layout.items.insert(id, kind.to_string());
        } else {
            self.layout.split_widget(id, side, kind)?;
        }
        if kind == "Projects" {
            self.refresh_names();
        }
        self.show_quick(false);
        self.quick.pane = None;
        self.focus.clear();
        self.say(if side == REPLACE {
            format!("{old} → {kind}")
        } else {
            format!("Split   /   {kind}")
        });
        Ok(())
    }
    pub fn paint_pane_menu(&self, c: &mut Canvas, m: &Popup) {
        let count = m.rows.len() - KINDS.len();
        let mut key = m.rows[count].0.split(':').skip(1);
        let id = key.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let side = key
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(REPLACE);
        let Some((_, q)) = self
            .layout
            .tiles(self.size)
            .panes
            .into_iter()
            .find(|(i, _)| *i == id)
        else {
            return;
        };
        let mobile = crate::phone::compact(self.size);
        let w = 424_f32.min(self.size.x - 16.);
        let cols = if mobile && self.size.x >= 625. { 4 } else { 2 };
        let step = if mobile {
            ((self.size.y - 84.) / KINDS.len().div_ceil(cols) as f32).min(46.)
        } else {
            36.
        };
        let h = if mobile {
            step * KINDS.len().div_ceil(cols) as f32 + 68.
        } else {
            510.
        };
        let x = if !mobile && q.end().x + w + 16. < self.size.x {
            q.end().x + 7.
        } else if !mobile && q.x > w + 16. {
            q.x - w - 7.
        } else {
            m.pos.x
        };
        let w = if cols == 4 {
            (self.size.x - 16.).min(820.)
        } else {
            w
        };
        let pos = p(x, m.pos.y)
            .min(self.size - p(w + 8., h + 8.))
            .max(P::splat(8.));
        let r = rect(pos.x, pos.y, w, h);
        // Use the same minimum sizes and reflow as the final split.
        let target = if side == REPLACE {
            q
        } else {
            let mut preview = self.layout.clone();
            let new = if mobile {
                let other = preview.phone_id(if self.layout.kind(id) == Some("Stack") {
                    "Stage"
                } else {
                    "Stack"
                });
                preview.phone.maximized = None;
                preview.phone.pair = Some(if side % 2 == 0 {
                    (other, id)
                } else {
                    (id, other)
                });
                preview.phone.ratio = Some(0.5);
                Some(other)
            } else {
                preview.split_widget(id, side, "Stack").ok()
            };
            preview
                .tiles(self.size)
                .panes
                .into_iter()
                .find(|(i, _)| Some(*i) == new)
                .map_or(q, |t| t.1)
        }
        .inset(2.);
        let a = target.at();
        let b = target.end();
        for (u, v) in [
            (a, p(b.x, a.y)),
            (p(b.x, a.y), b),
            (b, p(a.x, b.y)),
            (p(a.x, b.y), a),
        ] {
            c.line(u, v, 2., MINT);
        }
        c.fill(r.shift(p(0., 4.)).inset(-2.), 12., BG);
        c.outline(r, 10., BASE, 0x46627c);
        c.hit(r, "body", "Change or split widget");
        let tab = (w - 16.) / count as f32;
        for (i, (key, title)) in m.rows[..count].iter().enumerate() {
            let active = key.starts_with("direction:") && key.ends_with(&format!(":{side}"));
            c.btn(
                r.part(10. + tab * i as f32, 9., tab - 4., 37.),
                format!("menu:{key}"),
                title,
                active,
            );
        }
        c.fill(r.part(10., 54., w - 20., 1.), 0., EDGE);
        let rows = &m.rows[count..];
        if mobile {
            let stride = (w - 12.) / cols as f32;
            for (i, (key, title)) in rows.iter().enumerate() {
                self.menu_row(
                    c,
                    r.part(
                        6. + (i % cols) as f32 * stride,
                        60. + (i / cols) as f32 * step,
                        stride,
                        step,
                    ),
                    key,
                    title,
                );
            }
        } else {
            self.widget_grid(c, r.part(0., 56., w, 454.), rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maximize_is_a_temporary_projection_of_the_workspace() {
        let mut s = Studio::new();
        let size = p(1440., 900.);
        s.layout.add("Map", rect(110., 180., 720., 440.));
        let id = s.layout.split_widget(7, 1, "Stack").unwrap();
        s.frame(size);
        let before = serde_json::to_string(&s.layout).unwrap();
        let q = s
            .layout
            .tiles(size)
            .panes
            .into_iter()
            .find(|t| t.0 == id)
            .unwrap()
            .1;
        s.at = q.center();
        s.key_event("space", false, true, false, false);
        assert_eq!(s.maximized_panel(), Some(id));
        let full = s.layout.tiles(size);
        assert!(full.bars.is_empty() && full.float_bounds.is_empty());
        assert_eq!(full.panes.len(), 1);
        assert_eq!(full.panes[0].0, id);
        assert_eq!(serde_json::to_string(&s.layout).unwrap(), before);
        s.key_event("space", false, true, false, true);
        assert_eq!(s.maximized_panel(), Some(id));
        s.key("escape", false);
        assert_eq!(s.maximized_panel(), None);
        assert_eq!(serde_json::to_string(&s.layout).unwrap(), before);
        assert!(s.undo.is_empty());
        assert_eq!(s.serial, 0);
    }
    #[test]
    fn maximize_yields_to_structure_edits_and_modal_input() {
        let mut s = Studio::new();
        s.frame(p(1340., 900.));
        s.action("solo:4");
        s.open_palette(false);
        s.key("escape", false);
        assert_eq!(s.maximized_panel(), Some(4));
        s.show("Map");
        assert_eq!(s.maximized_panel(), None);
        s.action("solo:7");
        s.action("close:7");
        assert_eq!(s.layout.tiles(s.size).panes.len(), 6);
        s.action("solo:4");
        s.layout.split_widget(4, 0, "Layers").unwrap();
        assert_eq!(s.maximized_panel(), None);
        assert_eq!(s.layout.tiles(s.size).panes.len(), 7);
    }
    #[test]
    fn split_order_and_workspace_limit() {
        for side in 0..4 {
            let mut layout = Layout::default();
            let id = layout.split_widget(4, side, "Stack").unwrap();
            let tiles = layout.tiles(p(1600., 960.));
            let pos = |id| tiles.panes.iter().find(|t| t.0 == id).unwrap().1.center();
            let d = pos(id) - pos(4);
            assert_eq!(d.x != 0., side < 2);
            assert_eq!(d.y != 0., side >= 2);
            assert_eq!(d.x + d.y < 0., side % 2 == 0);
            while layout.items.len() < 24 {
                layout.split_widget(4, side, "Inspector").unwrap();
            }
            layout.check().unwrap();
            let before = serde_json::to_string(&layout).unwrap();
            assert!(layout.split_widget(4, side, "Stage").is_err());
            assert_eq!(before, serde_json::to_string(&layout).unwrap());
        }
    }
    #[test]
    fn nested_float_survives_new_first_leaf_drag_and_reload() {
        let mut layout = Layout::default();
        layout.add("Output", rect(150., 120., 630., 450.));
        let left = layout.split_widget(7, 0, "Stack").unwrap();
        let top = layout.split_widget(left, 2, "Layers").unwrap();
        assert_eq!(layout.float_root(7), Some(top));
        let tiles = layout.tiles(p(1450., 920.));
        let bar = tiles
            .bars
            .iter()
            .find(|b| b.0 >> 32 == top as u64)
            .unwrap()
            .0;
        layout.adjust_bar(bar, 0.65);
        let mut layout: Layout =
            serde_json::from_str(&serde_json::to_string(&layout).unwrap()).unwrap();
        layout.check().unwrap();
        let tiles = layout.tiles(p(1450., 920.));
        assert!(tiles.panes.iter().find(|t| t.0 == top).unwrap().1.w > 390.);
        layout.place(top, Some((3, 3)), rect(40., 40., 300., 200.));
        assert_eq!(layout.float_root(7), Some(left));
        assert_eq!(layout.float_root(top), None);
        layout.check().unwrap();
    }
}
