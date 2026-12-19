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
        if stack && h.w >= 203. {
            self.drivers_button(c, h.part(0., 0., (end - 35.).max(0.), 39.));
        }
        let start = if stack {
            if end >= 479. { 229. } else { 132. }
        } else {
            crate::panel_kit::width(k, 15.) + 51.
        };
        let w = (end - start - 5.).min(159.);
        if (stack || pinned) && w >= 62. {
            let q = h.part(end - w - 5., 6., w, 26.);
            if stack {
                c.hit(q, "open:Layers", format!("Layers · {label}"));
            }
            c.outline(
                q,
                6.,
                if pinned { 0x183735 } else { 0x182333 },
                if pinned { 0x35615d } else { EDGE },
            );
            c.caption(
                q.part(8., 0., w - 14., 26.),
                &label,
                12.,
                if pinned { MINT } else { WHITE },
            );
        }
        if pinned {
            c.fill(h.part(9., h.h - 2., (h.w - 18.).min(68.), 2.), 1., MINT);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
