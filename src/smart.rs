use crate::*;
use ui_core::interaction::{Placement, Space};

impl Studio {
    // A temporary split only changes the launching leaf. Never split a user's
    // floating group implicitly or hide a maximized pane behind a new one.
    pub(crate) fn smart_place(&mut self, kind: &str, launch: Launch, desired: P) -> bool {
        let id = launch.pane;
        let tiles = self.layout.tiles(self.size);
        let Some((_, r)) = tiles.panes.iter().find(|t| t.0 == id) else {
            return false;
        };
        let available = self.layout.items.iter().any(|(&j, k)| {
            j != id
                && k == kind
                && !self.layout.views.contains_key(&j)
                && !self.layout.pins.contains_key(&j)
        });
        let placement = Space {
            inline: false,
            compact: phone::compact(self.size),
            reuse: available,
            allow_split: self.layout.float_root(id).is_none()
                && self.layout.maximized.is_none()
                && !self.nav.windows.transient.contains_key(&id)
                && self.layout.kind(id) != Some(kind),
            available: r.size().to_array(),
            minimum: [358., 336.],
            origin: (launch.point - r.at()).to_array(),
        }
        .choose();
        let next = self.layout.next;
        match placement {
            Placement::Reuse => return self.reuse_widget(kind, id),
            Placement::Split(side) => {
                if self.layout.split_widget(id, side, kind).is_err() {
                    self.say("Workspace full");
                    return true;
                }
                self.say("Temporary split · Keep to save · Esc to close");
            }
            Placement::Float => self.add_float(kind, desired, Some(launch)),
            _ => return false,
        }
        if next != self.layout.next {
            self.nav.windows.remember(next, id, self.focus.clone());
            self.nav.focus = next;
            self.focus = format!("pane:{next}");
        }
        true
    }
    pub(crate) fn adapt_edit(&mut self) -> Result<(), String> {
        let id = self.doc.selection;
        let key = format!("block:{id}");
        let hit = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == key && h.scope == self.active)
            .cloned()
            .ok_or("Reveal a Block in Stack first")?;
        let inline = self
            .canvas
            .hits
            .iter()
            .find(|h| {
                h.pane == hit.pane
                    && h.key.starts_with(&format!("inline:{id}:"))
                    && (h.key.contains(":slider:")
                        || h.key.contains(":field:")
                        || h.key.contains(":enum:")
                        || h.key.contains(":swatch:"))
            })
            .cloned();
        let mode = Space::immediate(inline.is_some(), phone::compact(self.size));
        if let (Some(Placement::Inline), Some(control)) = (mode, inline) {
            self.nav.focus = control.pane;
            self.focus = control.key;
            self.say("Inline · arrows adjust · Enter edits");
        } else if mode == Some(Placement::Compact) {
            self.show_quick(true)
        } else {
            self.focus = key;
            self.show_from("Inspector", Launch::new(hit.pane, hit.r, hit.r.center()))
        }
        Ok(())
    }
    pub(crate) fn focused_pane(&self) -> Option<u32> {
        let tiles = self.layout.tiles(self.size);
        tiles
            .panes
            .iter()
            .find(|(i, _)| *i == self.nav.focus)
            .map(|p| p.0)
            .or_else(|| self.panel_target())
    }
    pub(crate) fn arrange_menu(&mut self) -> Result<(), String> {
        let id = self.focused_pane().ok_or("Focus a panel first")?;
        let mut rows = vec![
            (format!("pane:{id}"), "Split or replace".into()),
            (format!("solo:{id}"), "Maximize / restore".into()),
        ];
        if self.nav.windows.transient.contains_key(&id) {
            rows.push((format!("keep:{id}"), "Keep in workspace".into()))
        }
        if !phone::compact(self.size) && self.layout.maximized.is_none() {
            rows.push((format!("arrange:adjust:{id}"), "Move or resize…".into()));
            if self.layout.float_root(id).is_none()
                && self
                    .layout
                    .items
                    .keys()
                    .any(|i| *i != id && self.layout.float_root(*i).is_none())
            {
                rows.push((format!("arrange:float:{id}"), "Detach".into()))
            }
            if self
                .layout
                .items
                .keys()
                .any(|i| *i != id && self.layout.float_root(*i).is_none())
            {
                rows.push((format!("arrange:dock:{id}"), "Dock beside…".into()))
            }
            rows.push((format!("close:{id}"), "Close panel".into()))
        }
        let anchor = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == format!("pane:{id}"))
            .map_or(self.at, |h| h.r.at() + p(0., 36.));
        self.focus = format!("menu:{}", rows[0].0);
        self.popup = Some(Popup::new(anchor, rows));
        Ok(())
    }
    pub(crate) fn begin_arrange(&mut self, x: &str) -> Result<(), String> {
        let (op, id) = x.split_once(':').ok_or("Missing pane")?;
        let id = id.parse::<u32>().map_err(|_| "Unknown pane")?;
        let panes = self.layout.tiles(self.size).panes;
        let q = panes.iter().find(|p| p.0 == id).ok_or("Panel closed")?.1;
        self.nav.focus = id;
        self.focus = format!("pane:{id}");
        if op == "float" {
            self.layout.place(
                id,
                None,
                rect(
                    q.x + 10.,
                    q.y + 10.,
                    q.w.clamp(330., 520.),
                    q.h.clamp(310., 580.),
                ),
            );
            self.nav.windows.keep(id);
            return Ok(());
        }
        let targets: Vec<_> = panes
            .iter()
            .filter(|p| p.0 != id && self.layout.float_root(p.0).is_none())
            .map(|p| p.0)
            .collect();
        if op == "dock" && targets.is_empty() {
            return Err("No dock target".into());
        }
        self.nav.arrange = Some(Arrange {
            before: self.layout.clone(),
            id,
            targets,
            index: 0,
            dock: op == "dock",
            side: 1,
        });
        Ok(())
    }
    pub(crate) fn arrange_key(&mut self, k: &str, shift: bool) {
        let Some(a) = self.nav.arrange.as_mut() else {
            return;
        };
        let id = a.id;
        if k == "escape" {
            self.layout = a.before.clone();
            self.nav.arrange = None;
            return;
        }
        if k == "enter" {
            if a.dock {
                let target = a.targets[a.index];
                self.layout
                    .place(id, Some((target, a.side)), rect(32., 90., 400., 400.));
                self.nav.windows.keep(target)
            }
            self.nav.windows.keep(id);
            self.nav.arrange = None;
            return;
        }
        let side = match k {
            "arrowleft" => 0,
            "arrowright" => 1,
            "arrowup" => 2,
            "arrowdown" => 3,
            "tab" if a.dock => {
                a.index =
                    ui_core::interaction::next(a.targets.len(), Some(a.index), shift).unwrap();
                return;
            }
            _ => return,
        };
        if a.dock {
            a.side = side;
            return;
        }
        let step = if side % 2 == 0 { -20. } else { 20. };
        let horizontal = side < 2;
        let tiles = self.layout.tiles(self.size);
        if let Some(root) = self.layout.float_root(id)
            && let Some((_, q)) = self.layout.floats.iter_mut().find(|t| t.0 == root)
        {
            let max = self.size - p(20., 101.);
            match (horizontal, shift) {
                (true, true) => q.w = (q.w + step).clamp(248., max.x.max(248.)),
                (false, true) => q.h = (q.h + step).clamp(180., max.y.max(180.)),
                (true, false) => q.x += step,
                (false, false) => q.y += step,
            }
            q.x = q.x.clamp(10., (self.size.x - q.w - 10.).max(10.));
            q.y = q.y.clamp(68., (self.size.y - q.h - 33.).max(68.));
        } else if let Some((_, pane)) = tiles.panes.iter().find(|p| p.0 == id) {
            let mut bars = tiles
                .bars
                .iter()
                .filter(|(key, x, parent, _)| {
                    key >> 32 == 0 && *x == horizontal && parent.has(pane.center())
                })
                .collect::<Vec<_>>();
            if !shift {
                bars.reverse()
            }
            if let Some((key, _, parent, bar)) = bars.first() {
                let axis = usize::from(!horizontal);
                let ratio = (bar.center()[axis] - parent.at()[axis] + step) / parent.size()[axis];
                self.layout.adjust_bar(*key, ratio);
            }
        }
    }
    pub(crate) fn paint_arrange(&self, c: &mut Canvas) {
        let Some(a) = &self.nav.arrange else { return };
        let mut plan = self.layout.clone();
        if a.dock {
            plan.place(
                a.id,
                Some((a.targets[a.index], a.side)),
                rect(0., 0., 300., 300.),
            )
        }
        if let Some((_, q)) = plan.tiles(self.size).panes.iter().find(|p| p.0 == a.id) {
            let r = q.inset(3.);
            let pts = [r.at(), p(r.end().x, r.y), r.end(), p(r.x, r.end().y)];
            for i in 0..4 {
                c.line(pts[i], pts[(i + 1) % 4], 2., MINT)
            }
            if a.dock {
                c.pill(
                    r.part(8., 8., 160., 30.),
                    self.layout.kind(a.id).unwrap_or("Panel"),
                    MINT,
                )
            }
        }
        let msg = if a.dock {
            "Dock    Tab target    Arrows side    Enter dock    Esc cancel"
        } else if self.layout.float_root(a.id).is_some() {
            "Float    Arrows move    Shift + arrows resize    Enter keep    Esc cancel"
        } else {
            "Divider    Arrows adjust    Shift outer    Enter keep    Esc cancel"
        };
        self.key_strip(c, msg, MINT);
    }
}
pub(crate) struct Arrange {
    before: Layout,
    id: u32,
    targets: Vec<u32>,
    index: usize,
    dock: bool,
    side: u8,
}
