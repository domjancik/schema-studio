//! A view stores navigation only. Every view reads and edits the same Project.
use crate::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FixtureView {
    pub fixture: String,
    pub(crate) layer: usize,
    route: Vec<(u64, String)>,
    selection: u64,
    pan: P,
    zoom: f32,
    folded: BTreeSet<u64>,
    inline: bool,
    drivers: bool,
    other: (P, f32),
    #[serde(skip)]
    pub(crate) group: BTreeSet<String>,
}

impl FixtureView {
    pub(crate) fn upgrade_route(&mut self, project: &Project) {
        storage::compat::upgrade_route(project, &self.fixture, self.layer, &mut self.route);
    }
    pub(crate) fn shift_layer(
        &mut self,
        fixture: &str,
        index: usize,
        compact: bool,
        forward: bool,
        original: Option<usize>,
    ) {
        if self.fixture != fixture {
            return;
        }
        if forward && self.layer == index {
            self.route.clear();
            self.selection = 0;
            self.folded.clear();
        } else if compact {
            if forward && self.layer > index {
                self.layer -= 1
            } else if !forward && self.layer >= index && self.layer < 31 && original != Some(index)
            {
                self.layer += 1
            }
        }
    }
    pub fn valid(&self) -> bool {
        self.layer < 32
            && !self.fixture.is_empty()
            && self.pan.is_finite()
            && self.other.0.is_finite()
            && (0.18..=300.).contains(&self.zoom)
            && (0.18..=300.).contains(&self.other.1)
    }
    pub fn save_live(&self, d: &mut Doc) {
        d.fixture.clone_from(&self.fixture);
        d.layer = self.layer;
        d.route.clone_from(&self.route);
        d.selection = self.selection;
        d.repair();
    }
    pub fn exchange(&mut self, s: &mut Studio) {
        use std::mem::swap;
        swap(&mut self.fixture, &mut s.doc.fixture);
        swap(&mut self.layer, &mut s.doc.layer);
        swap(&mut self.selection, &mut s.doc.selection);
        swap(&mut self.route, &mut s.doc.route);
        swap(&mut self.pan, &mut s.pan);
        swap(&mut self.zoom, &mut s.zoom);
        swap(&mut self.folded, &mut s.folded);
        swap(&mut self.inline, &mut s.inline);
        swap(&mut self.drivers, &mut s.inline_drivers);
        swap(&mut self.other, &mut s.other_view);
        swap(&mut self.group, &mut s.group);
        s.doc.repair();
    }
}

pub fn supported(k: &str) -> bool {
    matches!(
        k,
        "Stack"
            | "Inspector"
            | "Fixture setup"
            | "Layers"
            | "Pixel map"
            | "DMX models"
            | "Transport"
    )
}
impl Studio {
    pub(crate) fn view_state(&self) -> FixtureView {
        FixtureView {
            fixture: self.doc.fixture.clone(),
            layer: self.doc.layer,
            selection: self.doc.selection,
            route: self.doc.route.clone(),
            pan: self.pan,
            zoom: self.zoom,
            folded: self.folded.clone(),
            inline: self.inline,
            drivers: self.inline_drivers,
            other: self.other_view,
            group: self.group.clone(),
        }
    }

    pub fn view_scope(&self, pane: u32) -> u32 {
        if crate::phone::compact(self.size) {
            return 0;
        }
        if self.layout.views.contains_key(&pane) {
            return pane;
        }
        match self.layout.kind(pane) {
            Some(
                "Stack" | "Fixtures" | "Map" | "Stage" | "Overview" | "Fixture setup" | "Projects",
            ) => 0,
            _ => self.active,
        }
    }
    pub fn sync_view(&mut self) {
        if self.active != 0 && self.layout.views.contains_key(&self.active) {
            self.layout.views.insert(self.active, self.view_state());
        }
    }
    pub fn activate_view(&mut self, id: u32) {
        if id == self.active {
            return;
        }
        self.sync_view();
        if let Some(mut live) = self.follow.take() {
            live.exchange(self);
        }
        self.active = 0;
        if let Some(mut target) = self.layout.views.get(&id).cloned() {
            target.exchange(self);
            self.follow = Some(target);
            self.active = id;
        }
        self.focus.clear();
        self.last_click.1.clear();
        if !self.quick.bounds.is_some_and(|b| b.has(self.at)) {
            self.quick.enabled = false;
            self.quick.bounds = None;
        }
        self.publish(false);
    }
    pub fn swap_for_draw(&mut self, id: u32) -> Option<FixtureView> {
        if self.active == id {
            return None;
        }
        let mut target = if id == 0 {
            self.follow.clone()
        } else {
            self.layout.views.get(&id).cloned()
        }?;
        target.exchange(self);
        Some(target)
    }
    pub fn view_sources(&self) -> BTreeSet<String> {
        self.layout
            .views
            .values()
            .chain(self.follow.iter())
            .map(|v| v.fixture.clone())
            .collect()
    }
    pub fn view_gesture(&mut self, at: P) {
        if self.selector.is_some()
            || self.picker.is_some()
            || self.field.is_some()
            || self.popup.is_some()
        {
            return;
        }
        if let Some(h) = self.canvas.find(at)
            && self.layout.kind(h.pane) == Some("Stack")
        {
            self.activate_view(h.scope);
        }
    }
    pub fn pin_view(&mut self, pane: u32, compare: bool) -> Result<(), String> {
        if !self.layout.kind(pane).is_some_and(supported) {
            return Err("Cannot pin this widget".into());
        }
        if compare && self.layout.items.len() >= 24 {
            return Err("Workspace is full".into());
        }
        if !self.layout.views.contains_key(&pane) {
            self.activate_view(self.view_scope(pane));
        }
        self.sync_view();
        if !compare && self.layout.views.contains_key(&pane) {
            if self.active == pane {
                self.activate_view(0);
            }
            self.layout.views.remove(&pane);
            self.say("Following selection");
        } else {
            let mut view = self.view_state();
            view.group.clear();
            self.layout.views.entry(pane).or_insert(view);
            if compare {
                self.layout.split_widget(pane, 1, "Stack")?;
                self.say("Left Stack pinned   /   Choose another fixture");
            } else {
                self.say("Pinned to fixture");
            }
            self.activate_view(0);
        }
        self.publish(false);
        Ok(())
    }
    pub(crate) fn open_director(&mut self) -> Result<(), String> {
        if self.desk.open && self.desk.locked {
            return Err("Unlock Perform to open the Director stack".into());
        }
        self.desk.open = false;
        let mobile = crate::phone::compact(self.size);
        if mobile || self.layout.kind(self.active) != Some("Stack") {
            self.activate_view(0);
        }
        // Director is a project scope. Never add its ID to a fixture selection.
        self.group.clear();
        if self.doc.fixture != DIR {
            self.doc.switch(DIR.into(), 0);
            self.folded.clear();
            self.pan = P::ZERO;
            self.other_view.0 = P::ZERO;
            self.show_quick(false);
            self.sync_view();
        }
        if self.stack_pane().is_none() {
            if !mobile {
                self.layout.maximized = None;
            }
            if self.stack_pane().is_none() {
                self.show("Stack");
            }
        }
        if let Some(id) = self.stack_pane() {
            self.layer_pages.remove(&id);
            if !mobile {
                self.raise_widget(id);
            }
        }
        self.publish(false);
        Ok(())
    }

    pub(crate) fn director_button(&self, c: &mut Canvas, r: Box2) {
        let tone = if self.doc.fixture == DIR { MINT } else { WHITE };
        c.action(r, "director", "clapperboard", "Director", tone);
        if r.has(c.at) {
            c.port_hint = Some("Open the project’s Director stack".into());
        }
    }

    // Keep the target and Director side by side, shrinking labels before controls.
    pub(crate) fn stack_controls(&self, c: &mut Canvas, h: Box2, end: f32, pinned: bool) {
        let mut start = if h.w >= 236. { 95. } else { 38. };
        if end - start >= 70. {
            let w = if end - start >= 390. { 128. } else { 31. };
            self.drivers_button(c, h.part(start, 6., w, 26.));
            start += w + 5.;
        }
        let room = end - start - 5.;
        if room < 24. {
            return;
        }
        let reserve = if room >= 98. { 67. } else { 0. };
        let width = match room - reserve {
            n if n >= 86. => 86.,
            n if n >= 61. => 61.,
            n => n.min(31.),
        };
        let x = start + (room - width - 164.).max(0.);
        self.director_button(c, h.part(x, 6., width, 26.));
        let w = end - x - width - 10.;
        if w < 62. {
            return;
        }
        let q = h.part(end - w - 5., 6., w, 26.);
        let layer = format!("L{}", self.doc.layer + 1);
        let name = self
            .doc
            .fixture_index()
            .map(|i| self.doc.project.fixtures[i].name.as_str());
        let label = format!("Layers · {} / {layer}", name.unwrap_or("Director"));
        c.outline(
            q,
            6.,
            if pinned { 0x183735 } else { 0x182333 },
            if q.has(c.at) {
                MINT
            } else if pinned {
                0x35615d
            } else {
                EDGE
            },
        );
        let tone = if pinned { MINT } else { WHITE };
        let left = q.part(7., 0., w - 41., 26.);
        c.caption(left, name.unwrap_or("Layers"), 12., tone);
        c.right(q.part(w - 33., 0., 26., 26.), &layer, 12., tone);
        if q.has(c.at) {
            c.port_hint = Some(label.clone());
        }
        c.hit(q, "open:Layers", label);
    }

    pub fn view_header(&self, c: &mut Canvas, h: Box2, id: u32, k: &str) {
        let pinned = self.layout.views.contains_key(&id);
        let stack = k == "Stack";
        let compare = stack && h.w >= 326.;
        let mut end = h.w
            - if k == "Inspector" {
                if h.w < 150. { 70. } else { 78. }
            } else {
                39.
            };
        if compare {
            end -= 32.;
            c.action(
                h.part(end, 6., 29., 26.),
                format!("compare:{id}"),
                "columns",
                "Pin and compare Stacks",
                WHITE,
            );
        }
        end -= 32.;
        let name = self
            .doc
            .fixture_index()
            .map(|j| self.doc.project.fixtures[j].name.as_str())
            .unwrap_or("Director");
        let label = format!("{name}  /  L{}", self.doc.layer + 1);
        c.action(
            h.part(end, 6., 29., 26.),
            format!("viewpin:{id}"),
            "pin",
            &if pinned {
                format!("Unpin {label}")
            } else {
                format!("Pin to {label}")
            },
            if pinned { MINT } else { WHITE },
        );
        if k=="Inspector" && h.w>265. {end-=34.;}
        let start = crate::panel_kit::width(k, 15.) + 51.;
        let w = (end - start - 5.).min(159.);
        if stack {
            self.stack_controls(c, h, end, pinned);
        } else if pinned && w >= 62. {
            let q = h.part(end - w - 5., 6., w, 26.);
            c.outline(q, 6., 0x183735, 0x35615d);
            c.caption(q.part(8., 0., w - 14., 26.), &label, 12., MINT);
        }
        if pinned {
            c.fill(h.part(9., h.h - 2., (h.w - 18.).min(68.), 2.), 1., MINT);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn press(s: &mut Studio, pane: u32, key: &str) {
        let q = s
            .canvas
            .hits
            .iter()
            .find(|hit| hit.pane == pane && hit.key == key)
            .unwrap_or_else(|| panic!("Missing {key} in pane {pane}"))
            .r
            .center();
        assert_eq!(s.canvas.find(q).unwrap().key, key);
        s.down(q, false);
        s.up(q);
        s.frame(s.size);
    }

    #[test]
    fn director_is_navigation_from_fixtures_and_stack() {
        let mut s = Studio::new();
        s.frame(p(1440., 900.));
        let original = s.doc.project.clone();
        let serial = s.serial;
        let fixtures = s.layout.phone_id("Fixtures");
        s.multi = true;
        s.group.insert(s.doc.fixture.clone());
        press(&mut s, fixtures, "director");
        assert_eq!(s.doc.fixture, DIR);
        assert!(s.group.is_empty() && s.targets().is_empty());
        assert_eq!(s.doc.layers(), &original.director);
        press(&mut s, fixtures, "fixturepick:fixture-2");
        assert_eq!(s.doc.fixture, "fixture-2");
        assert!(!s.group.contains(DIR));
        press(&mut s, 4, "director");
        assert_eq!(s.doc.fixture, DIR);
        s.action("stacklayer:1");
        let layer = s.doc.layer;
        press(&mut s, 4, "director");
        assert_eq!(s.doc.layer, layer);
        assert!(s.undo.is_empty());
        assert_eq!(s.serial, serial);
        assert_eq!(s.doc.project, original);
    }

    #[test]
    fn director_respects_stack_pins_and_show_lock() {
        let mut s = Studio::new();
        s.frame(p(1600., 1000.));
        let other = s.layout.next;
        s.pin_view(4, true).unwrap();
        s.action("fixturepick:fixture-2");
        s.frame(s.size);
        press(&mut s, 4, "director");
        assert_eq!(s.layout.views[&4].fixture, DIR);
        s.activate_view(0);
        assert_eq!(s.doc.fixture, "fixture-2");
        s.frame(s.size);
        press(&mut s, other, "director");
        assert_eq!(s.doc.fixture, DIR);
        s.action("fixturepick:fixture-3");
        s.action("op:open");
        s.desk.locked = true;
        s.frame(s.size);
        assert!(s.canvas.hits.iter().all(|h| h.key != "director"));
        assert!(s.open_director().is_err());
        assert_eq!(s.doc.fixture, "fixture-3");
        s.desk.locked = false;
        s.frame(s.size);
        let pane = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "director")
            .unwrap()
            .pane;
        press(&mut s, pane, "director");
        assert!(!s.desk.open);
        assert_eq!(s.doc.fixture, DIR);
        assert!(s.undo.is_empty());
    }

    #[test]
    fn director_reachable_in_phone_stack_and_fixture_list() {
        for size in [p(320., 568.), p(390., 844.), p(844., 390.)] {
            let mut s = Studio::new();
            s.frame(size);
            let stack = s.layout.phone_id("Stack");
            press(&mut s, stack, "director");
            assert_eq!(s.doc.fixture, DIR);
            s.action("fixturepick:fixture-2");
            s.phone_open("Fixtures");
            s.frame(size);
            let list = s.layout.phone_id("Fixtures");
            press(&mut s, list, "director");
            assert_eq!(s.doc.fixture, DIR);
            assert_eq!(s.stack_pane(), Some(stack));
        }
    }

    #[test]
    fn pinned_navigation_keeps_the_live_route_and_zoom() {
        let mut s = Studio::new();
        s.pin_view(4, true).unwrap();
        s.action("fixturepick:fixture-2");
        s.activate_view(4);
        assert_eq!(s.doc.fixture, "fixture-1");
        assert_eq!(s.doc.route.len(), 1);
        s.zoom = 1.8;
        s.action("block:5");
        s.activate_view(0);
        assert_eq!(s.doc.fixture, "fixture-2");
        assert_eq!(s.zoom, 1.);
        s.activate_view(4);
        assert_eq!(s.doc.selection, 5);
        assert_eq!(s.zoom, 1.8);
        assert!(s.undo.is_empty());
        s.action("viewpin:4");
        assert_eq!(s.doc.fixture, "fixture-2");
        assert!(s.layout.views.is_empty());
    }
}
