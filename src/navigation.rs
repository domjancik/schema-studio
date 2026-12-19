use crate::*;
#[derive(Default)]
pub(crate) struct Navigation {
    pub arrange: Option<crate::smart::Arrange>,
    pub carry: Option<crate::keyboard::Carry>,
    pub guide: crate::guide::Guide,
    pub keyboard: bool,
    pub enter_region: Option<u32>,
    pub windows: ui_core::Windows<u32>,
    pub focus: u32,
    pub trail: ui_core::Trail<Location>,
}
pub(crate) struct Location {
    view: fixture_views::FixtureView,
    active: u32,
    pane: u32,
    key: String,
    scroll: BTreeMap<u32, f32>,
    temporary: Option<(String, Box2, u32, String)>,
}
impl Studio {
    pub(crate) fn persistent_layout(&self) -> Layout {
        let mut l = self.layout.clone();
        for &id in self.nav.windows.transient.keys() {
            if (l.float_root(id).is_none() || l.floats.iter().any(|f| f.0 == id))
                && !l.float_trees.contains_key(&id)
                && !l.views.contains_key(&id)
            {
                l.remove(id);
                l.items.remove(&id);
            }
        }
        l
    }
    pub(crate) fn location(&self) -> Location {
        let pane = self.nav.focus;
        let temporary = self
            .nav
            .windows
            .transient
            .get(&pane)
            .and_then(|(parent, key)| {
                Some((
                    self.layout.kind(pane)?.into(),
                    self.layout
                        .tiles(self.size)
                        .panes
                        .iter()
                        .find(|f| f.0 == pane)?
                        .1,
                    *parent,
                    key.clone(),
                ))
            });
        Location {
            view: self.view_state(),
            active: self.active,
            pane,
            key: self.focus.clone(),
            scroll: self.scroll.clone(),
            temporary,
        }
    }
    pub(crate) fn navigate(&mut self, forward: bool) {
        let here = self.location();
        let Some(mut loc) = self.nav.trail.go(here, forward) else {
            self.say("No further navigation");
            return;
        };
        if loc.pane != self.nav.focus && self.nav.windows.transient.contains_key(&self.nav.focus) {
            self.action(&format!("close:{}", self.nav.focus))
        }
        let mut id = loc.pane;
        if let Some((kind, q, parent, key)) = loc.temporary
            && !self.layout.items.contains_key(&id)
        {
            let next = self.layout.next;
            self.layout.add(&kind, q);
            if self.layout.next != next {
                self.nav.windows.remember(next, parent, key);
                id = next;
                if let Some(v) = loc.scroll.remove(&loc.pane) {
                    loc.scroll.insert(id, v);
                }
                if loc.key == format!("pane:{}", loc.pane) {
                    loc.key = format!("pane:{id}")
                }
            }
        }
        self.activate_view(if self.layout.views.contains_key(&loc.active) {
            loc.active
        } else {
            0
        });
        loc.view.exchange(self);
        self.scroll = loc.scroll;
        self.focus = loc.key;
        self.nav.focus = id;
        self.raise_widget(id);
        self.publish(false)
    }
    pub(crate) fn raise_widget(&mut self, id: u32) {
        if self.layout.maximized.is_some_and(|a| a != id) {
            self.layout.maximized = None;
        }
        if let Some(root) = self.layout.float_root(id)
            && let Some(i) = self.layout.floats.iter().position(|f| f.0 == root)
        {
            let pair = self.layout.floats.remove(i);
            self.layout.floats.push(pair);
        }
    }
    pub(crate) fn reuse_widget(&mut self, kind: &str, parent: u32) -> bool {
        let existing = self.nav.windows.reuse(
            parent,
            self.layout.items.iter().rev().map(|(&id, k)| {
                (
                    id,
                    k == kind
                        && !self.layout.views.contains_key(&id)
                        && !self.layout.pins.contains_key(&id),
                )
            }),
        );
        let Some(id) = existing else { return false };
        self.raise_widget(id);
        self.nav.focus = id;
        self.focus = format!("pane:{id}");
        if parent != 0 && self.nav.windows.transient.contains_key(&id) {
            self.nav
                .windows
                .remember(id, parent, format!("open:{kind}"));
        }
        self.say(format!("{kind} · already open"));
        true
    }
    pub(crate) fn dismiss_window(&mut self) -> bool {
        if self.desk.open || phone::compact(self.size) {
            return false;
        }
        if let Some(id) = self
            .nav
            .windows
            .transient
            .contains_key(&self.nav.focus)
            .then_some(self.nav.focus)
            .or_else(|| self.nav.windows.transient.keys().next_back().copied())
        {
            self.action(&format!("close:{id}"));
            return true;
        }
        false
    }
    pub(crate) fn paint_focus(&self, c: &mut Canvas) {
        if self.focus.is_empty()
            || self.field.is_some()
            || self.popup.is_some()
            || self.drag.is_some()
        {
            return;
        }
        if let Some(h) = c
            .hits
            .iter()
            .find(|h| h.key == self.focus && h.pane == self.nav.focus)
        {
            let r = h.r.inset(1.);
            if r.w > 3. && r.h > 3. {
                for (a, b) in [
                    (r.at(), p(r.x, r.end().y)),
                    (r.at(), p(r.end().x, r.y)),
                    (p(r.end().x, r.y), r.end()),
                ] {
                    c.line(a, b, 1., MINT)
                }
            }
        }
    }
    pub(crate) fn navigate_key(&mut self, key: &str, ctrl: bool, alt: bool, shift: bool) -> bool {
        if alt && matches!(key, "arrowleft" | "arrowright") {
            if let Some(t) = commands::Trigger::chord(key, ctrl, shift, alt) {
                self.trigger(t, false)
            }
            return true;
        }
        let focus = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == self.focus && h.pane == self.nav.focus)
            .or_else(|| self.canvas.hits.iter().find(|h| h.key == self.focus));
        let Some(f) = focus else { return false };
        if !ctrl
            && !shift
            && !alt
            && matches!(key, " " | "space")
            && !self.desk.open
            && !f.key.starts_with("pane:")
            && !f.key.starts_with("block:")
            && !matches!(f.key.as_str(), "body" | "pan" | "map" | "orbit")
        {
            self.keyboard_activate();
            return true;
        }
        let dir = match key {
            "arrowleft" => [-1., 0.],
            "arrowright" => [1., 0.],
            "arrowup" => [0., -1.],
            "arrowdown" => [0., 1.],
            _ => return false,
        };
        if !ctrl
            && ((f.key.starts_with("slider:") || f.key.contains(":slider:")) && dir[0] != 0.
                || operator::vertical_gain(&f.key) && dir[1] != 0.)
        {
            return false;
        }
        let pane = f.pane;
        let targets = self
            .canvas
            .hits
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                !matches!(
                    h.key.as_str(),
                    "" | "body" | "pan" | "map" | "orbit" | "mapsweep"
                ) && !h.key.starts_with("bar:")
                    && !h.key.starts_with("resize:")
                    && if ctrl {
                        h.pane != pane && h.key.starts_with("pane:")
                    } else {
                        h.pane == pane && !h.key.starts_with("pane:")
                    }
            })
            .filter(|(_, h)| {
                self.canvas
                    .find(h.r.center())
                    .is_some_and(|a| a.pane == h.pane)
            })
            .map(|(i, h)| (i, h.r.center().to_array()));
        if let Some(i) = ui_core::spatial(f.r.center().to_array(), dir, targets) {
            self.focus_hit(i);
        }
        true
    }
}
