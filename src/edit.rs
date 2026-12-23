use crate::*;
pub const SWATCH: [u32; 8] = [
    0x72dec2, 0x58caff, 0x778dff, 0xb693ff, 0xff88bf, 0xff8067, 0xffce70, 0xffffff,
];
#[derive(Serialize, Deserialize, Clone)]
pub struct Doc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) layer_change: Option<crate::layers::LayerChange>,
    #[serde(default, deserialize_with = "crate::storage::compat::show")]
    pub show: crate::operator::Book,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub led: BTreeMap<String, crate::pixel::Recipe>,
    #[serde(default, deserialize_with = "crate::storage::compat::extras")]
    pub extras: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source: Option<Arc<schema_rs::model::Authoring>>,
    pub project: Project,
    pub fixture: String,
    pub layer: usize,
    pub selection: u64,
    pub route: Vec<(u64, String)>,
}
impl Doc {
    pub fn new(project: Project) -> Self {
        let fixture = project
            .fixtures
            .first()
            .map(|x| x.id.clone())
            .unwrap_or(DIR.into());
        let mut s = Self {
            source: None,
            layer_change: None,
            show: Default::default(),
            led: Default::default(),
            extras: None,
            project,
            fixture,
            layer: 0,
            selection: 0,
            route: vec![],
        };
        let _ = s.read_authoring();
        s.repair();
        s
    }
    pub fn layers(&self) -> &[Option<Stack>] {
        if self.fixture == DIR {
            &self.project.director
        } else {
            self.project
                .content
                .get(&self.fixture)
                .map(Vec::as_slice)
                .unwrap_or_default()
        }
    }
    pub fn layers_mut(&mut self) -> &mut Vec<Option<Stack>> {
        if self.fixture == DIR {
            &mut self.project.director
        } else {
            self.project
                .content
                .entry(self.fixture.clone())
                .or_insert_with(|| vec![None; 3])
        }
    }
    pub fn stack(&self) -> Option<&Stack> {
        self.layers().get(self.layer)?.as_ref()
    }
    pub fn root(&self) -> Option<&Node> {
        let mut n = &self.stack()?.root;
        for (id, key) in &self.route {
            n = n.find(*id)?.drivers.get(key)?
        }
        Some(n)
    }
    pub fn root_mut(&mut self) -> Option<&mut Node> {
        let l = self.layer;
        let route = self.route.clone();
        let mut n = &mut self.layers_mut().get_mut(l)?.as_mut()?.root;
        for (id, key) in route {
            n = n.find_mut(id)?.drivers.get_mut(&key)?
        }
        Some(n)
    }
    pub fn node(&self) -> Option<&Node> {
        self.root()?.find(self.selection)
    }
    pub fn selected(&mut self) -> Option<&mut Node> {
        let id = self.selection;
        self.root_mut()?.find_mut(id)
    }
    pub fn repair(&mut self) {
        if self.fixture != DIR && !self.project.fixtures.iter().any(|f| f.id == self.fixture) {
            self.fixture = self
                .project
                .fixtures
                .first()
                .map(|x| x.id.clone())
                .unwrap_or(DIR.into());
            self.route.clear()
        }
        self.layer = self.layer.min(self.layers().len().saturating_sub(1));
        while self.root().is_none() && !self.route.is_empty() {
            self.route.pop();
        }
        if self.node().is_none() {
            self.selection = self.root().map(|n| n.id).unwrap_or(0)
        }
    }
    pub fn switch(&mut self, f: String, l: usize) {
        self.fixture = f;
        self.layer = l;
        self.route.clear();
        self.selection = 0;
        self.repair()
    }
    pub fn fresh(&self) -> u64 {
        self.stack().map(|s| s.root.max_id() + 1).unwrap_or(1)
    }
    pub fn watch(&self) -> Option<DebugFocus> {
        self.node().map(|_| DebugFocus {
            fixture: self.fixture.clone(),
            layer: self.layer,
            node: self.selection,
        })
    }
    pub fn set_root(&mut self, node: Option<Node>) -> Result<(), String> {
        if let Some((id, key)) = self.route.last().cloned() {
            self.route.pop();
            let n = self
                .root_mut()
                .and_then(|x| x.find_mut(id))
                .ok_or("Owner unavailable")?;
            if let Some(root) = node {
                n.drivers.insert(key.clone(), root);
                self.route.push((id, key))
            } else {
                n.drivers.remove(&key);
                n.driver_ranges.remove(&key);
                self.selection = id
            }
        } else {
            let l = self.layer;
            let layers = self.layers_mut();
            if layers.len() <= l {
                layers.resize(l + 1, None)
            }
            let old = layers[l].take();
            layers[l] = node.map(|root| Stack {
                enabled: old.as_ref().map_or(true, |s| s.enabled),
                name: old.map(|s| s.name).unwrap_or_else(|| "New stack".into()),
                root,
            })
        }
        Ok(())
    }
    pub fn detach(&mut self, id: u64, single: bool) -> Result<Node, String> {
        fn take(n: &mut Node, id: u64, one: bool) -> Option<Node> {
            if let Some(i) = n.children.iter().position(|x| x.id == id) {
                let mut a = n.children.remove(i);
                if one {
                    n.children.splice(i..i, std::mem::take(&mut a.children));
                }
                return Some(a);
            }
            n.children.iter_mut().find_map(|c| take(c, id, one))
        }
        let r = self.root_mut().ok_or("No stack")?;
        if r.id == id {
            let mut n = r.clone();
            if single && n.children.len() > 1 {
                return Err("A root needs one successor".into());
            }
            let child = if single { n.children.pop() } else { None };
            self.set_root(child)?;
            Ok(n)
        } else {
            take(r, id, single).ok_or("Block unavailable".into())
        }
    }
    pub fn insert(&mut self, n: Node, slot: Slot) -> Result<(), String> {
        self.selection = n.id;
        if self.root().is_none() {
            return self.set_root(Some(n));
        }
        let owner = self
            .root_mut()
            .and_then(|r| r.find_mut(slot.owner))
            .ok_or("Cannot place inside this branch")?;
        if slot.wrap {
            if n.behavior == LOOK_MODIFIER && !n.children.is_empty() {
                return Err("Look Modifier takes one input".into());
            }
            let old = std::mem::replace(owner, n);
            owner.children.push(old)
        } else {
            if owner.behavior == LOOK_MODIFIER && !owner.children.is_empty() {
                return Err("Look Modifier takes one input · wrap the source instead".into());
            }
            let at = slot.index.min(owner.children.len());
            owner.children.insert(at, n)
        }
        Ok(())
    }
    pub fn move_to(&mut self, id: u64, one: bool, mut slot: Slot) -> Result<(), String> {
        let from = self
            .root()
            .and_then(|n| n.find(id))
            .ok_or("Missing source")?;
        if id == slot.owner || (!one && from.find(slot.owner).is_some()) {
            return Err("A branch cannot contain itself".into());
        }
        if !slot.wrap {
            if let Some(i) = self
                .root()
                .and_then(|r| r.find(slot.owner))
                .and_then(|n| n.children.iter().position(|a| a.id == id))
            {
                if i < slot.index {
                    slot.index = slot.index - 1 + if one { from.children.len() } else { 0 }
                }
            }
        }
        let node = self.detach(id, one)?;
        self.insert(node, slot)
    }
    pub fn fixture_index(&self) -> Option<usize> {
        self.project
            .fixtures
            .iter()
            .position(|f| f.id == self.fixture)
    }
    pub fn validate(&mut self) -> Result<(), String> {
        self.project.output.enabled = false;
        self.repair();
        self.project.validate()?;
        self.led.retain(|id, recipe| {
            recipe.valid_settings() && self.project.fixtures.iter().any(|f| &f.id == id)
        });
        if self.project.authoring.is_some() {
            self.read_authoring()?
        }
        Ok(())
    }
}
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Slot {
    pub owner: u64,
    pub index: usize,
    pub wrap: bool,
}
#[derive(Clone)]
pub struct Target {
    pub replace: bool,
    pub receiver: Option<crate::ports::Ports>,
    pub slot: Slot,
    pub zone: Box2,
    pub area: Box2,
    pub pane: u32,
    pub mark: P,
    pub open: bool,
    pub connection: P,
}
pub struct Studio {
    pub(crate) dial: handheld::Deck,
    #[cfg(not(target_arch="wasm32"))]
    pub(crate) sharing: crate::node::sharing::Sharing,
    pub(crate) node: crate::node::Connection,
    pub(crate) nav: crate::navigation::Navigation,
    pub display: crate::display::Display,
    pub desk: crate::operator::Desk,
    pub transport: crate::transport::Transport,
    pub schedule: crate::schedule::Schedule,
    pub models: crate::models::Models,
    pub tools: crate::tools_panel::Tools,
    pub pixel: crate::pixel::Pixel,
    pub doc: Doc,
    pub layout: Layout,
    pub canvas: Canvas,
    pub link: Link,
    pub rig: Readout,
    pub traces: BTreeMap<String, History>,
    pub trace_count: u64,
    pub trace_source: String,
    pub synced: u64,
    pub serial: u64,
    pub(crate) author: Option<Box<schema_rs::engine::Engine>>,
    pub(crate) undo: Vec<(authoring::Cursor, String)>,
    pub(crate) redo: Vec<(authoring::Cursor, String)>,
    pub folded: BTreeSet<u64>,
    pub group: BTreeSet<String>,
    pub clipboard: Option<Node>,
    pub library: Vec<Stack>,
    pub slots: Vec<Target>,
    pub zoom: f32,
    pub inline: bool,
    pub inline_drivers: bool,
    pub other_view: (P, f32),
    pub fit_scale: f32,
    pub pan: P,
    pub at: P,
    pub size: P,
    pub stage: Box2,
    pub scenery: crate::stage::Scenery,
    pub camera: Camera,
    pub trace_mode: bool,
    pub spp: u32,
    pub paused: bool,
    pub black: bool,
    pub reduced: bool,
    pub drag: Option<Drag>,
    pub popup: Option<Popup>,
    pub(crate) repatch: Option<crate::repatch::Review>,
    pub field: Option<Field>,
    pub(crate) audition: Option<String>,
    pub scroll: BTreeMap<u32, f32>,
    pub layer_pages: BTreeMap<u32, usize>,
    pub browser: crate::browser::Browser,
    pub last_pick: crate::browser::Filter,
    pub focus: String,
    pub info: String,
    pub toast: f32,
    pub time: f32,
    pub active: u32,
    pub follow: Option<crate::fixture_views::FixtureView>,
    pub pulse: f32,
    pub settled: P,
    pub single: bool,
    pub multi: bool,
    pub touch_input: bool,
    pub(crate) history: Vec<(String, authoring::Cursor)>,
    pub(crate) legacy_marks: authoring::Marks,
    pub mode: String,
    pub tick: u64,
    pub metrics: Vec<f64>,
    pub start: f64,
    pub last: f64,
    pub seconds: f64,
    pub grabbed: P,
    pub stack_area: Box2,
    pub revisions: Revisions,
    pub projects: Projects,
    pub layout_slot: usize,
    pub last_click: (f32, String),
    pub quick: crate::quick::QuickEdit,
    pub selector: Option<crate::references::Selector>,
    pub picker: Option<crate::picker::Picker>,
    pub palette: Option<crate::palette::Palette>,
    pub bindings: crate::commands::Bindings,
    pub recent: Vec<String>,
    pub velocity: P,
    pub flash_pos: P,
    pub text_drag: Option<P>,
    #[cfg(target_arch = "wasm32")]
    pub inspect: Option<String>,
    pub motions: BTreeMap<u32, crate::motion::Motion>,
    pub last_stack: u32,
    pub edited: Option<(u64, f32)>,
    pub mirrors: Vec<(Box2, Camera)>,
    pub(crate) selection_ui: selection::Selection,
    pub debug: bool,
    pub phase: i32,
    pub events: u32,
    pub preview: bool,
    pub stream: f32,
    pub map_art: crate::map_art::MapArt,
    pub placement: crate::map_add::Placement,
    pub map_selection: crate::map_selection::Selection,
    pub map_scale: f32,
    pub map_pan: P,
    pub test_level: Option<u8>,
    pub channel_banks: BTreeMap<u32, usize>,
}
impl Studio {
    pub fn new() -> Self {
        let project = seed();
        let mut doc = Doc::new(project);
        doc.route.push((1, "Value".into()));
        doc.selection = 3;
        let mut s = Self {
            #[cfg(not(target_arch="wasm32"))]
            sharing: Default::default(),
            node: Default::default(),
            display: crate::display::Display::load(),
            doc,
            palette: None,
            bindings: crate::commands::Bindings::load(),
            recent: vec![],
            desk: Default::default(),
            transport: Default::default(),
            schedule: Default::default(),
            models: Default::default(),
            tools: Default::default(),
            pixel: Default::default(),
            layout: Layout::default(),
            canvas: Canvas::default(),
            link: Link::new(),
            rig: Readout::default(),
            traces: Default::default(),
            trace_count: 0,
            trace_source: String::new(),
            synced: 0,
            serial: 0,
            undo: vec![],
            redo: vec![],
            folded: Default::default(),
            group: Default::default(),
            clipboard: None,
            library: vec![],
            slots: vec![],
            zoom: 1.,
            inline: true,
            inline_drivers: false,
            other_view: (P::ZERO, 1.),
            fit_scale: 1.,
            pan: P::ZERO,
            at: P::ZERO,
            size: p(1440., 900.),
            stage: Box2::default(),
            camera: Camera::default(),
            scenery: Default::default(),
            trace_mode: false,
            spp: 0,
            paused: false,
            black: false,
            reduced: false,
            drag: None,
            nav: Default::default(),
            dial: Default::default(),
            popup: None,
            repatch: None,
            field: None,
            audition: None,
            scroll: BTreeMap::new(),
            layer_pages: Default::default(),
            browser: Default::default(),
            last_pick: Default::default(),
            focus: String::new(),
            info: String::new(),
            toast: 0.,
            time: 0.,
            active: 0,
            follow: None,
            pulse: 0.,
            settled: P::ZERO,
            single: false,
            multi: false,
            touch_input: false,
            history: vec![],
            author: None,
            legacy_marks: vec![],
            mode: setting("trial").unwrap_or_default(),
            tick: 0,
            metrics: vec![],
            start: now(),
            last: now(),
            seconds: setting("duration")
                .and_then(|t| t.parse().ok())
                .unwrap_or(70.),
            grabbed: P::ZERO,
            stack_area: Box2::default(),
            revisions: Default::default(),
            projects: Default::default(),
            layout_slot: 1,
            last_click: (-1., String::new()),
            quick: Default::default(),
            selector: None,
            picker: None,
            velocity: P::ZERO,
            flash_pos: P::ZERO,
            text_drag: None,
            #[cfg(target_arch = "wasm32")]
            inspect: setting("inspect"),
            motions: Default::default(),
            last_stack: 0,
            edited: None,
            mirrors: Vec::new(),
            selection_ui: Default::default(),
            debug: false,
            phase: -1,
            events: 0,
            preview: false,
            stream: -1.,
            map_art: Default::default(),
            placement: Default::default(),
            map_selection: Default::default(),
            map_scale: 32.,
            map_pan: P::ZERO,
            test_level: None,
            channel_banks: BTreeMap::new(),
        };
        #[cfg(feature = "dev-reload")]
        if crate::dev_reload::client() {
            return s;
        }
        s.scenario();
        s
    }
    pub fn say(&mut self, m: impl Into<String>) {
        self.info = m.into();
        self.toast = 3.
    }
    pub fn publish(&mut self, changed: bool) {
        self.publish_edit(changed, None)
    }
    fn publish_edit(&mut self, changed: bool, intent: Option<Command>) {
        if changed {
            self.serial += 1;
            self.spp = 0
        }
        self.link.send(Job {
            intent,
            ack: self.synced,
            scrub: None,
            extras: self.doc.extras.clone(),
            ops: vec![],
            performance: vec![],
            debug: self.debug,
            project: changed.then(|| self.doc.playback_project()),
            watch: self.doc.watch(),
            views: self.view_sources(),
            paused: self.paused,
            black: self.black,
            serial: self.serial,
        })
    }
    fn repair_group(&mut self) {
        self.group
            .retain(|id| self.doc.project.fixtures.iter().any(|f| f.id == *id));
        if !self.group.is_empty() && !self.group.contains(&self.doc.fixture) && self.desk.open {
            self.group.clear();
        }
    }
    pub fn commit(&mut self, next: Doc, what: &str) -> Result<(), String> {
        self.commit_edit(next, what, None)?;
        if matches!(
            what,
            "Opened node copy"
                | "Opened Afterglow"
                | "Created project"
                | "Blank stage"
                | "Checkpoint restored"
        ) {
            self.reset_local_performance();
        }
        Ok(())
    }
    pub fn command_edit(&mut self, next: Doc, what: &str, intent: Command) -> Result<(), String> {
        self.command_edit_with(next, what, intent, |_| Ok(()))
    }
    pub(crate) fn command_edit_with(
        &mut self,
        mut next: Doc,
        what: &str,
        intent: Command,
        after: impl FnOnce(&mut Doc) -> Result<(), String>,
    ) -> Result<(), String> {
        // Predict the authored document for immediate editing and local undo.
        // This disposable validator never advances time or evaluates a frame.
        let mut draft = EngineSession::new(next.project)?;
        draft.command(intent.clone(), Some(0))?;
        next.project = draft.publication().project;
        after(&mut next)?;
        self.commit_edit(next, what, Some(intent))
    }
    fn commit_edit(
        &mut self,
        mut next: Doc,
        what: &str,
        intent: Option<Command>,
    ) -> Result<(), String> {
        if self.desk.open && self.desk.locked {return Err("Unlock Perform to edit the draft".into())}
        if let Err(e) = next.validate() {
            if !self.preview && what == "Updated DMX footprint" {
                self.review_patch(&next, what, false)?;
            }
            return Err(e);
        }
        if matches!(what, "Blank stage" | "Created project" | "Opened Afterglow") {
            self.node.leave_project();
        }
        if crate::transport::replaces_project(what) {
            #[cfg(not(target_arch="wasm32"))]
            self.sharing.close(&self.link);
            self.stop_output("Project changed");
        }
        let patch = self.guard_patch(&next, what, None)?;
        self.check_capture_layout(&next.project);
        if self.preview {
            self.serial += 1;
            self.node.scrub(self.serial, &next.project);
            self.link.send(Job {
                intent,
                ack: self.synced,
                scrub: None,
                extras: self.doc.extras.clone(),
                ops: vec![],
                performance: vec![],
                debug: self.debug,
                project: Some(next.playback_project()),
                watch: self.doc.watch(),
                views: self.view_sources(),
                paused: self.paused,
                black: self.black,
                serial: self.serial,
            });
            return Ok(());
        }
        let replace_identity=crate::transport::replaces_project(what) && what != "Checkpoint restored";
        if self.doc.project == next.project
            && self.doc.extras == next.extras
            && self.doc.led == next.led
            && self.doc.show == next.show
            && self.doc.source == next.source
        {
            // A new document can be byte-identical to the one being closed.
            if replace_identity { self.switch_project(&next); }
            self.doc = next;
            self.publish_edit(true, intent);
            return Ok(());
        }
        self.record_edit(&next, what)?;
        if replace_identity {
            self.switch_project(&next);
        }
        self.track_blocks(&next, what, false);
        self.queue_patch(patch);
        self.pixel.sync_drafts(&self.doc, &next);
        self.doc = next;
        self.refresh_sources();
        self.repair_group();
        self.edited = Some((self.doc.selection, self.time));
        self.publish_edit(true, intent);
        self.say(what);
        Ok(())
    }
    pub fn edit(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut Doc) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut d = self.doc.clone();
        f(&mut d)?;
        self.commit(d, name)
    }
    pub fn history_step(&mut self, redo: bool) {
        self.desk.confirm = None;
        let patch = if (self.output_state().busy() || self.live_armed())
            && let Some((d, t)) = self.steps(redo, 1).pop()
        {
            match self.guard_patch(&d, &t, Some(redo)) {
                Ok(plan) => plan,
                Err(e) => {
                    self.say(e);
                    return;
                }
            }
        } else {
            None
        };
        let old = self.doc.fixture.clone();
        let change = match self.step_local(redo) {
            Ok(v) => v,
            Err(e) => {
                self.say(e);
                return;
            }
        };
        if let Some((mut d, t)) = change {
            self.queue_patch(patch);
            if crate::transport::replaces_project(&t) {
                #[cfg(not(target_arch="wasm32"))]
                self.sharing.close(&self.link);
                self.stop_output("Project changed");
                if t != "Checkpoint restored" {
                    self.switch_project(&d);
                }
            }
            self.check_capture_layout(&d.project);
            if matches!(
                t.as_str(),
                "Opened node copy"
                    | "Follow node revision"
                    | "Blank stage"
                    | "Created project"
                    | "Opened Afterglow"
            ) {
                self.node.leave_project();
                self.reset_local_performance();
            }
            let layer_change = d.layer_change.take();
            self.pixel.sync_drafts(&self.doc, &d);
            self.track_blocks(&d,&t,!redo);
            self.doc = d;
            self.refresh_sources();
            // A restored document may reuse IDs for a different patch.
            self.scenery.capture_floor = self.serial + 1;
            if self.active != 0 && old != self.doc.fixture {
                if let Some(v) = self.layout.views.get(&self.active) {
                    v.save_live(&mut self.doc);
                }
            }
            if let Some(change) = layer_change {
                change.sync(self, redo);
                self.folded.clear();
            }
            self.repair_group();
            self.publish(true);
            self.edited = Some((self.doc.selection, self.time));
            self.say(format!("{}   /   {t}", if redo { "Redo" } else { "Undo" }))
        }
    }
    pub fn show(&mut self, k: &str) {
        self.show_from(k, None)
    }
    pub(crate) fn show_from(&mut self, k: &str, source: Option<Launch>) {
        if crate::phone::compact(self.size) {
            self.phone_open(k);
            return;
        }
        let sz = self.size.min(if k == "Pixel map" {
            p(474., 686.)
        } else if k == "Block guide" {
            p(450., 766.)
        } else {
            p(450., 600.)
        }) - p(24., 86.);
        if let Some(anchor) = source
            && self.smart_place(k, anchor, sz)
        {
            return;
        }
        self.add_float(k, sz, None)
    }
    pub(crate) fn add_float(&mut self, k: &str, sz: P, source: Option<Launch>) {
        if let Some(source) = source
            && !crate::phone::compact(self.size)
            && let Some(bounds) = self.layout.near_action(
                self.size,
                sz,
                source,
                (k == "Pixel map" && self.stage.w > 0.).then_some(self.stage),
            )
        {
            self.layout.add(k, bounds);
            return;
        }
        let mut pos =
            self.size * 0.5 - sz * 0.5 + P::splat((self.layout.floats.len() % 5) as f32 * 18.);
        if k == "Pixel map" && self.stage.w > 0. {
            // Leave the centre of the active preview clear during LED edits.
            pos.x = if self.stage.center().x <= self.size.x * 0.5 {
                self.size.x - sz.x - 12.
            } else {
                12.
            };
        }
        self.layout.add(k, rect(pos.x, pos.y, sz.x, sz.y))
    }
    pub fn rgb(&self, j: usize) -> V {
        self.doc
            .project
            .fixtures
            .get(j)
            .map_or(V::ZERO, |_| self.pose(j).color(0))
    }
    pub fn position(&self, j: usize) -> V {
        let a = self.doc.project.fixtures[j].position;
        v(a[0] as f32, a[1] as f32, a[2] as f32)
    }
    pub fn visible_count(&self) -> usize {
        self.doc.project.fixtures.len()
    }
    pub fn view(&self) -> P {
        self.stage.size().max(P::ONE)
    }
    pub fn world(&self, j: usize) -> V {
        self.pose(j).point(0)
    }
}
