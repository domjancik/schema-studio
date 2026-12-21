//! Adapt semantic actions and actual Stack targets to the shared interaction policies.
use crate::*;
use ui_core::interaction::{Step, cycle, focus_order, next, tree_step};

pub(crate) struct Carry {
    targets: Vec<Target>,
    index: usize,
    pointer: P,
    serial: u64,
    single: bool,
}
fn focusable(h: &Hit) -> bool {
    !matches!(
        h.key.as_str(),
        "" | "body" | "dial:body" | "pan" | "map" | "mapsweep" | "orbit" | "quick:body"
    ) && !h.key.starts_with("bar:")
        && !h.key.starts_with("resize:")
}

impl Studio {
    pub(crate) fn focus_hit(&mut self, index: usize) {
        let h = self.canvas.hits[index].clone();
        if self.layout.views.contains_key(&h.pane) || self.layout.kind(h.pane) == Some("Stack") {
            self.activate_view(h.scope)
        }
        self.nav.focus = h.pane;
        self.focus = h.key;
        self.nav.keyboard = true;
    }
    fn keyboard_hit(&self) -> Option<&Hit> {
        self.canvas
            .hits
            .iter()
            .find(|h| h.pane == self.nav.focus && h.key == self.focus)
            .or_else(|| self.canvas.hits.iter().find(|h| h.key == self.focus))
    }
    fn show_region(&self, h: &Hit) -> u32 {
        let pt = h.r.center();
        if self.desk.controls_box.has(pt) {
            operator::CONTROLS
        } else if self.desk.list_box.has(pt) {
            operator::FIXTURES
        } else if self.stage.has(pt) {
            1
        } else {
            0
        }
    }
    pub(crate) fn cycle_panel(&mut self, reverse: bool) {
        if self.desk.open {
            let region = self.keyboard_hit().map_or(0, |h| self.show_region(h));
            let available = |h: &Hit| {
                focusable(h)
                    && self
                        .canvas
                        .find(h.r.center())
                        .is_some_and(|top| top.key == h.key)
            };
            let groups = self
                .canvas
                .hits
                .iter()
                .filter(|h| available(h))
                .map(|h| self.show_region(h));
            if let Some(next) = cycle(groups, &region, reverse)
                && let Some(index) = self
                    .canvas
                    .hits
                    .iter()
                    .position(|h| available(h) && self.show_region(h) == next)
            {
                self.focus_hit(index)
            }
            return;
        }
        let ids = self
            .canvas
            .hits
            .iter()
            .filter(|h| h.key.starts_with("pane:"))
            .map(|h| h.pane);
        if let Some(id) = cycle(ids, &self.nav.focus, reverse)
            && let Some(index) = self
                .canvas
                .hits
                .iter()
                .position(|h| h.pane == id && h.key.starts_with("pane:"))
        {
            self.focus_hit(index);
            self.raise_widget(id);
        }
    }
    pub(crate) fn tab_control(&mut self, reverse: bool) {
        let items = self.canvas.hits.iter().filter(|h| {
            focusable(h)
                && self
                    .canvas
                    .find(h.r.center())
                    .is_some_and(|top| top.pane == h.pane)
        });
        let controls = focus_order(
            items.map(|h| (h.pane, h.key.starts_with("pane:"), (h.pane, h.key.as_str()))),
        );
        let current = (self.nav.focus, self.focus.as_str());
        let Some(target) = cycle(controls.into_iter(), &current, reverse) else {
            return;
        };
        if let Some(i) = self
            .canvas
            .hits
            .iter()
            .position(|h| h.pane == target.0 && h.key == target.1)
        {
            self.focus_hit(i)
        }
    }
    pub(crate) fn enter_show_region(&mut self, c: &Canvas) {
        if let Some(group) = self.nav.enter_region.take()
            && let Some(h) = c.hits.iter().find(|h| {
                focusable(h)
                    && self.show_region(h) == group
                    && c.find(h.r.center()).is_some_and(|top| top.key == h.key)
            })
        {
            self.focus = h.key.clone();
            self.nav.focus = h.pane;
        }
    }
    pub(crate) fn keyboard_activate(&mut self) {
        let Some(h) = self.keyboard_hit().cloned() else {
            return;
        };
        self.nav.focus = h.pane;
        self.activate_view(h.scope);
        self.focus = h.key.clone();
        if h.key.starts_with("inline:") {
            match self.inline_action(&h.key) {
                Ok(k) => self.action(&k),
                Err(e) => self.say(e),
            }
        } else {
            self.invoke(&h.key);
            if self.desk.open && h.key.starts_with("op:tab:") {
                self.nav.enter_region = Some(operator::CONTROLS);
            }
        }
    }
    pub(crate) fn stack_pane(&self) -> Option<u32> {
        let panes = self.layout.tiles(self.size);
        panes
            .panes
            .iter()
            .filter(|(i, _)| {
                self.layout.kind(*i) == Some("Stack") && self.view_scope(*i) == self.active
            })
            .min_by_key(|(i, _)| *i != self.nav.focus)
            .map(|a| a.0)
    }
    pub(crate) fn stack_order(&self)->Vec<(u64,Option<u64>)>{
        let mut all = Vec::new();
        fn walk(
            n: &Node,
            parent: Option<u64>,
            all: &mut Vec<(u64, Option<u64>)>,
            folded: &BTreeSet<u64>,
            drivers: bool,
        ) {
            all.push((n.id, parent));
            // Folding hides inputs. Inline drivers still occupy their own columns.
            if !folded.contains(&n.id) {
                for child in &n.children {
                    walk(child, Some(n.id), all, folded, drivers)
                }
            }
            if drivers {
                for d in n.drivers.values() {
                    walk(d, Some(n.id), all, folded, true)
                }
            }
        }
        if let Some(root) = self.visible_root() {
            walk(root, None, &mut all, &self.folded, self.inline_drivers)
        }
        all
    }
    fn focus_block(&mut self, pane: u32, id: u64) {
        self.nav.focus = pane;
        self.focus = format!("block:{id}");
        self.nav.keyboard = true;
        if !self
            .canvas
            .hits
            .iter()
            .any(|h| h.pane == pane && h.key == self.focus)
        {
            self.action("fit");
        }
        self.action(&format!("block:{id}"));
    }
    pub(crate) fn stack_key_action(&mut self, op: &str) -> Result<(), String> {
        if phone::compact(self.size) && self.stack_pane().is_none() {
            self.phone_open("Stack")
        }
        let pane = self.stack_pane().ok_or("Open the Stack panel first")?;
        if op != "keystack"
            && let Some(id) = self
                .focus
                .strip_prefix("block:")
                .and_then(|s| s.parse().ok())
        {
            self.select_visible(id);
        }
        let id = self.doc.selection;
        match op {
            "keystack" => {
                if self.doc.node().is_none() {
                    self.focus = format!("pane:{pane}");
                    self.nav.focus = pane;
                    return Ok(());
                }
                self.focus_block(pane, id)
            }
            "keymove" => self.lift_block(pane, id)?,
            _ => {
                let target = self
                    .slots
                    .iter()
                    .filter(|t| {
                        t.pane == pane
                            && !t.replace
                            && t.slot.owner == id
                            && t.slot.wrap == (op == "keywrap")
                    })
                    .max_by_key(|t| t.slot.index)
                    .ok_or("No visible connector · fit Stack or unfold the Block")?;
                self.open_picker(&target.socket_key())
            }
        }
        Ok(())
    }
    fn lift_block(&mut self, pane: u32, id: u64) -> Result<(), String> {
        let key = format!("block:{id}");
        let hit = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == key && h.pane == pane)
            .cloned()
            .ok_or("Fit Stack and select a visible Block")?;
        let targets: Vec<_> = self
            .slots
            .iter()
            .filter(|t| t.pane == pane && t.slot.owner != id)
            .cloned()
            .collect();
        if targets.is_empty() {
            return Err("No other visible Block to connect to".into());
        }
        let index = targets
            .iter()
            .position(|t| !t.replace && t.slot.wrap)
            .unwrap_or(0);
        let pointer = self.at;
        let at = hit.r.center();
        self.down_hit(at, false, hit);
        let Some(d) = &mut self.drag else {
            return Err("Finish the active edit first".into());
        };
        d.moved = true;
        self.nav.keyboard = true;
        self.nav.carry = Some(Carry {
            targets,
            index,
            pointer,
            serial: self.serial,
            single: self.single,
        });
        self.preview_carry();
        Ok(())
    }
    fn preview_carry(&mut self) {
        let Some(a) = &self.nav.carry else { return };
        let t = a.targets[a.index].clone();
        let mut candidate = self.doc.clone();
        let result = t.apply(
            &mut candidate,
            self.inline_drivers,
            None,
            self.doc.selection,
            self.single,
        );
        let Some(d) = self.drag.as_mut() else { return };
        d.slot = Some(t.clone());
        d.snapped_at = self.time;
        d.blocked = result.err();
        d.preview = if d.blocked.is_some() {
            None
        } else {
            candidate.visible_root(self.inline_drivers).cloned()
        };
        self.at = t.mark;
    }
    pub(crate) fn stop_carry(&mut self) {
        if let Some(a) = self.nav.carry.take() {
            self.at = a.pointer;
            self.single = a.single;
            self.drag = None
        }
    }
    pub(crate) fn carry_key(&mut self, k: &str, shift: bool) {
        let Some(a) = &mut self.nav.carry else { return };
        if k == "escape" || a.serial != self.serial || self.drag.is_none() {
            self.stop_carry();
            return;
        }
        if k == "enter" {
            if self.drag.as_ref().is_some_and(|d| d.blocked.is_some()) {
                return;
            }
            let pointer = a.pointer;
            self.up(self.at);
            self.nav.carry = None;
            self.at = pointer;
            self.focus = format!("block:{}", self.doc.selection);
            return;
        }
        let items = &a.targets;
        match k {
            "tab" => a.index = next(items.len(), Some(a.index), shift).unwrap(),
            "home" => a.index = 0,
            "end" => a.index = items.len() - 1,
            " " | "space" => self.single = !self.single,
            "arrowleft" | "arrowright" | "arrowup" | "arrowdown" => {
                let dir = match k {
                    "arrowleft" => [-1., 0.],
                    "arrowright" => [1., 0.],
                    "arrowup" => [0., -1.],
                    _ => [0., 1.],
                };
                if let Some(to) = ui_core::spatial(
                    items[a.index].mark.to_array(),
                    dir,
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, t)| (i, t.mark.to_array())),
                ) {
                    a.index = to
                }
            }
            _ => return,
        }
        self.preview_carry();
    }
    pub(crate) fn keyboard_extras(&mut self, k: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        if alt {
            return false;
        }
        let pane = self.nav.focus;
        if !ctrl && !self.desk.open {
            if matches!(k, " " | "space") {
                if shift {
                    return false;
                }
                if self.focus.starts_with("pane:") {
                    self.action("arrange");
                    return true;
                }
            }
            if shift {
                let dir = match k {
                    "arrowup" => p(0., -1.),
                    "arrowdown" => p(0., 1.),
                    "arrowleft" => p(-1., 0.),
                    "arrowright" => p(1., 0.),
                    _ => P::ZERO,
                };
                if dir != P::ZERO {
                    match self.layout.kind(pane) {
                        Some("Stack") => self.pan += dir * 36.,
                        Some("Map") => self.map_pan += dir * 36.,
                        Some("Stage") => {
                            self.camera_for(pane);
                            self.camera.yaw -= dir.x * 0.1;
                            self.camera.pitch =
                                (self.camera.pitch + dir.y * 0.1).clamp(-1.568, 1.568);
                        }
                        _ => return false,
                    }
                    return true;
                }
            }
            if matches!(k, "+" | "=" | "-") {
                let factor = if k == "-" { 1. / 1.12 } else { 1.12 };
                match self.layout.kind(pane) {
                    Some("Map") => self.map_scale = (self.map_scale * factor).clamp(6., 110.),
                    Some("Stage") => {
                        self.camera_for(pane);
                        self.camera.distance = (self.camera.distance / factor).clamp(0.08, 1.0e6)
                    }
                    _ => return false,
                }
                return true;
            }
        }
        if let Some(id) = self
            .focus
            .strip_prefix("block:")
            .and_then(|s| s.parse().ok())
            && !ctrl
            && matches!(
                k,
                "arrowup"
                    | "arrowdown"
                    | "arrowleft"
                    | "arrowright"
                    | "home"
                    | "end"
                    | " "
                    | "space"
                    | "contextmenu"
            )
        {
            self.select_visible(id);
            if matches!(k, " " | "space") {
                if let Err(e) = self.lift_block(pane, id) {
                    self.say(e)
                }
                return true;
            }
            if k == "contextmenu" {
                self.action("blockmenu");
                return true;
            }
            let all = self.stack_order();
            let target = match k {
                "home" => all.first().map(|n| n.0),
                "end" => all.last().map(|n| n.0),
                _ => tree_step(
                    &all,
                    id,
                    match k {
                        "arrowup" => Step::Child,
                        "arrowdown" => Step::Parent,
                        "arrowleft" => Step::Previous,
                        _ => Step::Next,
                    },
                ),
            };
            if let Some(id) = target {
                self.focus_block(pane, id)
            }
            return true;
        }
        if !ctrl
            && matches!(k, "arrowup" | "arrowdown" | "home" | "end")
            && let Some(key) = self.focus.strip_prefix("add:")
            && let Some(i) = self.browser.choices.iter().position(|&v| v == key)
        {
            let len = self.browser.choices.len();
            let i = match k {
                "home" => 0,
                "end" => len - 1,
                "arrowup" => i.saturating_sub(1),
                _ => (i + 1).min(len - 1),
            };
            self.focus = format!("add:{}", self.browser.choices[i]);
            let limit = self.canvas.scroll_limits.get(&pane).copied().unwrap_or(0.);
            let height = (len as f32 * 38. + 6. - limit).max(38.);
            let offset = self.scroll.entry(pane).or_default();
            *offset = offset
                .min(i as f32 * 38.)
                .max((i + 1) as f32 * 38. - height)
                .clamp(0., limit);
            return true;
        }
        if self.desk.open && !ctrl && !shift && matches!(k, "pageup" | "pagedown" | "home" | "end")
        {
            let group = self.keyboard_hit().map(|h| self.show_region(h));
            let (id, bounds) = if group == Some(operator::FIXTURES) {
                (operator::FIXTURES, self.desk.list_box)
            } else {
                (operator::CONTROLS, self.desk.controls_box)
            };
            let max = self.canvas.scroll_limits.get(&id).copied().unwrap_or(0.);
            if max > 0. {
                self.scroll_by(
                    id,
                    match k {
                        "home" => -max,
                        "end" => max,
                        "pageup" => -bounds.h * 0.65,
                        _ => bounds.h * 0.65,
                    },
                );
                self.nav.enter_region = Some(id);
                return true;
            }
        }
        if !self.desk.open
            && matches!(k, "pageup" | "pagedown" | "home" | "end")
            && let Some(&max) = self.canvas.scroll_limits.get(&pane)
            && max > 0.
        {
            let h = self
                .layout
                .tiles(self.size)
                .panes
                .iter()
                .find(|t| t.0 == pane)
                .map_or(200., |t| t.1.h * 0.65);
            self.scroll_by(
                pane,
                match k {
                    "home" => -max,
                    "end" => max,
                    "pageup" => -h,
                    _ => h,
                },
            );
            self.focus = format!("pane:{pane}");
            return true;
        }
        if matches!(k, "arrowleft" | "arrowright") && !ctrl && self.focus.contains(":slider:") {
            self.bump(&self.focus.clone(), if k == "arrowleft" { -1. } else { 1. });
            return true;
        }
        false
    }
    pub(crate) fn key_strip(&self, c: &mut Canvas, text: &str, color: u32) {
        let w = (panel_kit::width(text, 12.) + 34.).min(self.size.x - 12.);
        let q = rect((self.size.x - w) / 2., self.size.y - 66., w, 33.);
        c.outline(q, 8., BASE, color);
        c.caption(q.inset(8.), text, 12., color);
    }
    pub(crate) fn paint_keyboard(&self, c: &mut Canvas) {
        if let (Some(a), Some(d)) = (&self.nav.carry, &self.drag) {
            let t = &a.targets[a.index];
            let dest = if t.replace {
                "Replace".into()
            } else if t.slot.wrap {
                "Wrap below".into()
            } else {
                "Insert".to_owned()
            };
            let hint = d
                .blocked
                .clone()
                .unwrap_or_else(|| format!("{dest} · Enter drop"));
            self.key_strip(
                c,
                &format!(
                    "{}    {}/{}    {hint}    Tab target    Space mode    Esc cancel",
                    if self.single { "Block" } else { "Branch" },
                    a.index + 1,
                    a.targets.len()
                ),
                if d.blocked.is_some() { GOLD } else { MINT },
            )
        }
    }
}
