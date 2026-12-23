use crate::*;
pub(crate) mod changes;
#[cfg(not(target_arch="wasm32"))]
mod remote;
#[cfg(test)]
mod session_tests;
use std::collections::VecDeque;

// Plot measured values at engine-time positions. Skipped presentation frames
// must not change the time span or manufacture intermediate readings.
pub type History = VecDeque<(u64, f32)>;
#[derive(Clone, Serialize, Deserialize)]
pub struct Reading {
    source: String,
    bin: u64,
    values: Vec<(String, f32)>,
}
impl Studio {
    pub(crate) fn ingest(&mut self, mut r: Readout) {
        if self.trace_source != r.source || self.rig.seconds > r.seconds {
            self.traces.clear();
            self.trace_source.clone_from(&r.source);
        }
        for point in r.trail.drain(..).filter(|p| p.source == r.source) {
            self.trace_count += 1;
            for (key, value) in point.values {
                let line = self.traces.entry(key).or_default();
                if line.back().is_some_and(|(t, _)| *t >= point.bin) {
                    line.clear();
                }
                while line.front().is_some_and(|(t, _)| point.bin - *t >= 96) {
                    line.pop_front();
                }
                line.push_back((point.bin, value));
            }
        }
        // The worker sends authored changes until acknowledged. It can resolve
        // multiple actions while a client skips rendering or edits a field.
        if r.revision == self.serial
            && r.sync > self.synced
            && self.drag.is_none()
            && self.field.is_none()
            && let Some(mut project) = r.resolved.take()
        {
            // Viewer graphics stay in authored storage and never enter the evaluation worker.
            project.map_images.clone_from(&self.doc.project.map_images);
            project.authoring.clone_from(&self.doc.project.authoring);
            self.synced = r.sync;
            if project != self.doc.project {
                self.check_capture_layout(&project);
                let mut next = self.doc.clone();
                changes::sync_manual(&mut next, &project);
                next.project = project;
                next.repair();
                if r.remote_edit {
                    if let Err(err)=self.record_edit(&next,"Remote controller") {
                        self.say(format!("Remote edit received · local undo unavailable · {err}"));
                    } else {
                        self.say("Remote edit received");
                    }
                }
                self.pixel.sync_drafts(&self.doc, &next);
                self.doc = next;
                self.serial += 1;
                self.spp = 0;
            }
            self.publish(false);
        }
        if self.desk.tab == 4
            && self.rig.performance["show"]["current"] != r.performance["show"]["current"]
        {
            self.desk.reveal = r.performance["show"]["current"]
                .as_u64()
                .map(|i| i as usize);
        }
        // Only bridge the gap between GO and the first worker acknowledgement.
        if r.performance["show"]["active"]==true || r.performance["show"]["error"].is_string(){
            self.desk.play_requested=false;
        }
        self.rig = r;
    }
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Readout {
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub color_error: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub registry: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub performance: Value,
    #[serde(default)]
    pub sync: u64,
    #[serde(default)]
    pub remote_edit: bool,
    #[serde(default)]
    pub remote_preview: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<Project>,
    #[serde(default)]
    pub emitters: Vec<schema_rs::lighting::Emitter>,
    #[serde(skip)]
    pub trail: VecDeque<Reading>,
    pub log: Vec<String>,
    pub clock: String,
    #[serde(default)]
    pub day: schema_rs::dimming_clock::Status,
    #[serde(default)]
    pub test: Option<schema_rs::dmx_test::Status>,
    pub lease: String,
    pub tick: u64,
    pub lights: Vec<crate::capture::Light>,
    pub snapshot_revision: u64,
    #[serde(default)]
    pub evaluated_revision: Option<u64>,
    pub samples: Vec<V>,
    pub aim: Vec<Option<V>>,
    pub fades: BTreeMap<String, f64>,
    pub seconds: f64,
    pub source: String,
    pub extra_outputs: BTreeMap<String, BTreeMap<String, crate::signals::Output>>,
    pub outputs: BTreeMap<String, crate::signals::Output>,
    pub inspect: Value,
    pub message: String,
    pub us: u64,
    pub busy: u64,
    pub late: f64,
    pub peak: f64,
    pub misses: u64,
    pub revision: u64,
    pub channels: Vec<u8>,
    #[serde(default)]
    pub channel_universe: Option<u16>,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Job {
    #[serde(default)]
    pub ack: u64,
    #[serde(default)]
    pub intent: Option<Command>,
    pub scrub: Option<(Pin, f64)>,
    pub extras: Option<String>,
    pub ops: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub performance: Vec<Value>,
    pub debug: bool,
    pub project: Option<Project>,
    pub views: BTreeSet<String>,
    pub watch: Option<DebugFocus>,
    pub paused: bool,
    pub black: bool,
    pub serial: u64,
}
impl Job {
    pub(crate) fn for_evaluation(mut self) -> Self {
        if let Some(p) = &mut self.project {
            p.map_images.clear();
        }
        self
    }
}
pub struct Mixer {
    color_preview: Option<crate::color_picker::preview::Preview>,
    preview_targets: Vec<schema_rs::performance::ParameterTarget>,
    preview_show: bool,
    #[cfg(not(target_arch="wasm32"))]
    output: Option<Arc<crate::transport::sender::Bus>>,
    extras: Option<String>,
    #[cfg(not(target_arch="wasm32"))]
    remote: Option<schema_rs::remote::Server>,
    session: EngineSession,
    live: Project,
    pending_base: Option<Project>,
    revision: u64,
    views: BTreeSet<String>,
    watch: Option<DebugFocus>,
    read: Readout,
    last_bin: Option<u64>,
}
impl Mixer {
    fn update_audition(&mut self, control: Value) {
        self.session.clear_color_preview();
        self.read.color_error.clear();
        self.color_preview = serde_json::from_value(control["draft"].clone()).ok();
        self.preview_targets.clear();
    }
    fn bind_audition(&mut self) {
        let Some(draft) = &self.color_preview else {
            return;
        };
        let stage = self.session.show_project();
        if stage.is_none() && !self.preview_show && !self.preview_targets.is_empty() {
            return;
        }
        let show = stage.is_some();
        let resolved = draft.resolve(&self.live, stage.unwrap_or(&self.live), show);
        if show == self.preview_show && resolved.as_ref().is_ok_and(|v| *v == self.preview_targets)
        {
            return;
        }
        self.session.clear_color_preview();
        self.preview_targets.clear();
        self.preview_show = show;
        let result = resolved.and_then(|targets| {
            self.session
                .preview_colors(self.revision, show, &targets, &draft.color)?;
            self.preview_targets = targets;
            Ok::<_, String>(())
        });
        self.read.color_error = result.err().unwrap_or_default();
    }
}
pub fn seed() -> Project {
    let mut doc: Project =
        serde_json::from_str(include_str!("../assets/matrix-seed.json")).unwrap();
    doc.output.enabled = false;
    doc.name = "Afterglow".into();
    for (i, f) in doc.fixtures.iter_mut().enumerate() {
        f.position = [
            ((i % 4) as f64 - 1.5) * 2.35,
            if i < 4 { 2.1 } else { 3.1 },
            if i < 4 { 1.65 } else { -1.65 },
        ];
        let root = &mut doc.content.get_mut(&f.id).unwrap()[0]
            .as_mut()
            .unwrap()
            .root;
        root.driver_ranges.insert("Value".into(), [0.04, 0.91]);
        let b = root.drivers.get_mut("Value").unwrap();
        let mut mix = scenic::new_node("Combine.Multiply", 8).unwrap();
        mix.children.push(b.children.remove(0));
        b.children.insert(0, mix);
    }
    doc
}
impl Mixer {
    pub fn new(mut doc: Project) -> Self {
        doc.output.enabled = false;
        Self {
            #[cfg(not(target_arch="wasm32"))]
            output: None,
            #[cfg(not(target_arch="wasm32"))]
            remote: None,
            extras: None,
            session: EngineSession::new(doc.clone()).unwrap(),
            color_preview: None,
            preview_targets: vec![],
            preview_show: false,
            live: doc,
            pending_base: None,
            revision: 0,
            views: Default::default(),
            watch: None,
            read: Readout::default(),
            last_bin: None,
        }
    }
    fn command(&mut self, command: Command) -> Result<(), String> {
        self.revision = match command {
            Command::Input { .. }
            | Command::Blackout { .. }
            | Command::Pause { .. }
            | Command::SetDebugFocus { .. } => {
                self.session.command(command, Some(self.revision))?
            }
            _ => self.session.playback_edit(command, self.revision)?,
        };
        Ok(())
    }
    fn submit(&mut self, mut doc: Project, extras: Option<String>) -> Result<(), String> {
        doc.output.enabled = false;
        if self.extras != extras {
            let mut session = EngineSession::new(doc.clone())?;
            let mut revision = 0;
            if let Some(raw) = &extras {
                let mut bundle: schema_rs::bundle::Bundle =
                    serde_json::from_str(raw).map_err(|e| e.to_string())?;
                bundle.project = doc.clone();
                revision = session.import_bundle(bundle, Some(0))?;
            }
            self.revision = revision;
            self.extras = extras;
            #[cfg(not(target_arch="wasm32"))]
            if let Some(host)=&mut self.remote {host.revoke();}
            self.session = session;
            self.pending_base = None;
            self.read.resolved = None;
        } else {
            let original = self.pending_base.as_ref().map(|base| {
                let original = doc.clone();
                changes::reconcile(base, &self.live, &mut doc);
                original
            });
            // A routing transaction updates both the authored and performing
            // graphs between evaluations. Ordinary edits still use commands.
            let layout_changed = self.live.fixtures != doc.fixtures
                || self.live.dmx_models != doc.dmx_models || self.live.output != doc.output;
            if layout_changed && let Ok(plan) = schema_rs::output_patch::plan_repatch(&self.live, &doc) {
                self.revision = self.session.apply_repatch(plan, self.revision)?;
            } else if let Some(cmd) = changes::plan(&self.live, &doc) {
                self.command(cmd)?;
            }
            if let Some(base) = original {
                self.resolve(base, &doc);
            }
        }
        self.live = doc;
        Ok(())
    }
    fn resolve(&mut self, base: Project, current: &Project) {
        self.pending_base = Some(base);
        self.read.sync += 1;
        self.read.resolved = Some(current.clone());
    }
    // Coalesce presentation/scrub updates, but never discard a command
    // or the authored edit immediately preceding it. Shared by both hosts.
    fn drain(&mut self, jobs: impl IntoIterator<Item = Job>) -> Option<Job> {
        let mut pending: Option<Job> = None;
        for mut j in jobs {
            if let Some(mut prev) = pending.take() {
                if prev.intent.is_some()
                    || j.intent.is_some()
                    || !prev.performance.is_empty()
                    || !j.performance.is_empty()
                {
                    if let Err(err) = self.change(prev) {
                        self.read.message = err;
                        return None;
                    }
                } else {
                    if j.project.is_none() {
                        j.project = prev.project;
                        j.extras = prev.extras;
                        if j.scrub.is_none() {
                            j.scrub = prev.scrub;
                        }
                    }
                    prev.ops.append(&mut j.ops);
                    j.ops = prev.ops;
                }
            }
            pending = Some(j)
        }
        pending
    }
    pub fn change(&mut self, job: Job) -> Result<(), String> {
        #[cfg(not(target_arch="wasm32"))]
        if self.remote.is_none() && self.read.remote_edit && job.project.is_some() {
            self.read.remote_edit=false;
            self.read.resolved=None;
            self.pending_base=None;
        }
        if job.ack == self.read.sync {
            self.read.remote_edit=false;
            self.pending_base = None;
            self.read.resolved = None;
        }
        self.watch = job.watch;
        self.views = job.views;
        self.read.revision = job.serial;
        // Authored edits clear previews and a cue change can replace the
        // runtime graph while retaining the same node IDs.
        if job.project.is_some() || job.scrub.is_some() || !job.performance.is_empty() {
            self.preview_targets.clear();
        }
        // A controller committed after the latest UI frame. Never let an
        // older full-project projection silently undo the remote edit.
        if self.read.remote_edit && job.project.is_some() {
            self.read.resolved=Some(self.live.clone());
        } else if let Some(doc) = job.project {
            if let Some(intent) = job.intent.filter(|_| doc.fixtures == self.live.fixtures
                && doc.output == self.live.output && doc.dmx_models == self.live.dmx_models) {
                // Only the live session owns runtime state. Compare its result
                // to the optimistic edit, especially across an adoption race.
                if doc.authoring != self.live.authoring {
                    self.command(Command::SetAuthoring {
                        authoring: doc.authoring.clone(),
                    })?;
                }
                let result = self.command(intent);
                let actual = self.session.publication().project;
                if actual != doc || self.pending_base.is_some() {
                    self.resolve(doc, &actual);
                }
                self.live = actual;
                result?;
            } else {
                self.submit(doc, job.extras)?;
            }
        }
        if !self.read.remote_edit && let Some((b, v)) = job.scrub {
            let (key,value) = if b.behavior=="Create.Position.Group.Bounds" && b.key.starts_with("Coordinates.") {
                let n=self.live.content.get(&b.fixture).or_else(||(b.fixture==DIR).then_some(&self.live.director))
                    .and_then(|layers|layers.get(b.layer)).and_then(Option::as_ref)
                    .and_then(|s|s.root.find(b.id)).ok_or("Coordinate source unavailable")?;
                drivers::property_write(n,&b.key,json!(v))
            } else { (b.key,json!(v)) };
            self.command(Command::SetProperty {
                fixture: b.fixture.clone(),
                layer: b.layer,
                node: b.id,
                key: key.clone(),
                value: value.clone(),
            })?;
            let slots = if b.fixture == DIR {
                Some(&mut self.live.director)
            } else {
                self.live.content.get_mut(&b.fixture)
            };
            if let Some(n) = slots
                .and_then(|s| s.get_mut(b.layer))
                .and_then(Option::as_mut)
                .and_then(|s| s.root.find_mut(b.id))
            {
                n.properties.insert(key, value);
            }
        }
        for mut control in job.performance {
            if control["action"]=="audition" {
                self.update_audition(control);
                continue;
            }
            if control["action"]=="trim"{
                self.session.adjust_live(control)?;
                self.read.performance=self.session.performance(None)?;
                continue;
            }
            // Resolve releases in queue order. An adjacent fader update may
            // have reached this worker before the next UI publication.
            if control["action"] == "release"
                && let Some(ids) = control["fixtures"].as_array_mut()
            {
                let live = self.session.performance(None)?;
                ids.retain(|id| {
                    id.as_str()
                        .is_some_and(|key| live["gains"].get(key).is_some())
                });
                if ids.is_empty() {
                    continue;
                }
            }
            if control.get("expected_revision").is_some() {
                control["expected_revision"] = json!(self.revision);
            }
            let action = serde_json::from_value(control).map_err(|e| e.to_string())?;
            self.read.performance = self.session.performance(Some(action))?;
        }
        for op in job.ops {
            if op.get("action").is_some() {
                self.session
                    .set_dimming_clock(serde_json::from_value(op).map_err(|e| e.to_string())?)?;
            } else {
                self.command(Command::Input {
                    event: serde_json::from_value(op).map_err(|e| e.to_string())?,
                })?;
            }
        }
        self.command(Command::Blackout { enabled: job.black })?;
        self.command(Command::Pause { paused: job.paused })?;
        self.command(Command::SetDebugFocus {
            target: if job.debug { self.watch.clone() } else { None },
        })
    }
    fn reading(&mut self) -> Option<Reading> {
        let r = &self.read;
        let bin = (r.seconds * 30. + 1e-6).floor() as u64;
        if self.last_bin == Some(bin) || r.source.is_empty() {
            return None;
        }
        self.last_bin = Some(bin);
        Some(Reading {
            source: r.source.clone(),
            bin,
            values: r
                .outputs
                .iter()
                .filter_map(|(k, v)| v.value.map(|x| (k.clone(), x as f32)))
                .collect(),
        })
    }
    #[cfg(test)]
    pub fn frame(&mut self, job: Option<Job>, late: f64) -> &Readout {
        self.advance(job, late, 1)
    }
    fn advance(&mut self, job: Option<Job>, late: f64, steps: u32) -> &Readout {
        let begin = web_time::Instant::now();
        let refresh_registry = job.is_some();
        if let Some(j) = job {
            self.read.message = self.change(j).err().unwrap_or_default()
        }
        #[cfg(not(target_arch="wasm32"))]
        self.pump_remote();
        self.bind_audition();
        let e = &mut self.session;
        let r = &mut self.read;
        if let Some(t) = &self.watch {
            if let Ok(a) = e.inspection(vec![t.clone()]) {
                if let Some(b) = a.blocks.first() {
                    r.inspect = json!(b)
                }
            }
        }
        // The timeline consumes UTC seconds since midnight. The engine alone
        // applies the authored offset, interpolation and temporary simulation.
        if let Ok(now) = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH) {
            let seconds = (now.as_secs() % 86_400) as u32;
            if r.day.live_seconds != seconds || r.tick == 0 {
                if let Err(e) = e.command(
                    Command::Input {
                        event: schema_rs::inputs::Event::Clock { seconds },
                    },
                    Some(self.revision),
                ) {
                    r.message = e;
                }
            }
        }
        // The engine accepts elapsed deltas up to 250 ms. Combine overdue
        // deadlines into one evaluation instead of replaying a queue of frames.
        let dt=steps.clamp(1,15) as f64/60.;
        let frame = match e.advance(dt) {
            Ok(p) => p,
            Err(err) => {
                #[cfg(not(target_arch="wasm32"))]
                if let Some(bus)=&self.output {bus.stop("Evaluation failed");}
                r.message = err;
                return r;
            }
        };
        #[cfg(not(target_arch="wasm32"))]
        let preview=self.remote.as_mut().and_then(|server|server.preview_snapshot(e,dt));
        #[cfg(not(target_arch="wasm32"))]
        {
            r.remote_preview=preview.is_some();
            if let Some(bus)=&self.output {
                bus.publish(r.revision,&frame.project,preview.as_ref().unwrap_or(&frame.snapshot),&r.message);
            }
        }
        #[cfg(not(target_arch="wasm32"))]
        let shared=self.remote.is_some();
        #[cfg(target_arch="wasm32")]
        let shared=false;
        if shared || !r.performance.is_null() {
            r.performance = e.performance(None).unwrap_or_default();
            if !e.trims().is_empty(){r.performance["live"]=json!(e.trims())}
        }
        if refresh_registry || r.tick % 60 == 0 {
            r.registry = frame.reference_names();
        }
        let snap = frame.snapshot;
        let status = frame.dimming_clock;
        if self.revision != snap.revision && self.live==frame.project && r.resolved.is_none() {
            r.remote_edit=false;
        }
        if self.revision != snap.revision && self.live != frame.project {
            if self.pending_base.is_none() {
                self.pending_base = Some(self.live.clone());
            }
            r.sync += 1;
            r.resolved = Some(frame.project.clone());
        }
        self.revision = snap.revision;
        self.live = frame.project;
        #[cfg(not(target_arch="wasm32"))]
        let snap = preview.unwrap_or(snap);
        r.clock = format!(
            "{:02}:{:02}    •    {:.0}%   {}",
            (status.seconds as i32 / 60 + status.utc_offset_minutes).rem_euclid(1440) / 60,
            (status.seconds as i32 / 60 + status.utc_offset_minutes).rem_euclid(60),
            status.level * 100.,
            if status.simulating {
                "Simulated"
            } else {
                "Clock"
            }
        );
        r.day = status;
        r.emitters.clone_from(&snap.emitters);
        r.test = snap.channel_test.clone();
        r.lease = snap.channel_test.as_ref().map_or("Inactive".into(), |t| {
            format!("U{}  {:?}", t.universe, t.channels)
        });
        r.log = snap.diagnostics.iter().take(12).cloned().collect();
        r.tick = snap.frame;
        r.us = snap.evaluation_us;
        r.snapshot_revision = snap.revision;
        r.evaluated_revision = snap.evaluated_revision;
        r.lights.clear();
        r.samples.clear();
        r.aim.clear();
        r.fades.clear();
        r.seconds = snap.time;
        r.outputs.clear();
        r.extra_outputs.clear();
        r.source.clear();
        for (j, x) in snap.fixtures.iter().enumerate() {
            r.lights.push(crate::capture::Light::read(
                &self.live,
                &snap,
                x,
                self.live.fixtures.get(j),
            ));
            r.aim.push(
                x.result
                    .position
                    .map(|v| V::from_array(v.map(|a| a as f32))),
            );
            for (key, b) in &x.nodes {
                if let Some(t) = b.progress {
                    r.fades.insert(format!("{}/{key}", x.fixture.id), t);
                }
            }
            r.samples.push(r.lights.last().unwrap().color(0));
            if self
                .watch
                .as_ref()
                .is_some_and(|w| w.fixture == x.fixture.id)
            {
                r.source.clone_from(&x.fixture.id);
                for (k, b) in &x.nodes {
                    r.outputs
                        .insert(k.clone(), crate::signals::Output::capture(b));
                }
            } else if self.views.contains(&x.fixture.id) {
                r.extra_outputs.insert(
                    x.fixture.id.clone(),
                    x.nodes
                        .iter()
                        .map(|(k, b)| (k.clone(), crate::signals::Output::capture(b)))
                        .collect(),
                );
            }
        }
        if self.watch.as_ref().is_some_and(|w| w.fixture==DIR) {
            r.source=DIR.into();
            r.outputs=snap.director_nodes.iter().map(|(k,b)|(k.clone(),crate::signals::Output::capture(b))).collect();
        } else if self.views.contains(DIR) {
            r.extra_outputs.insert(DIR.into(),snap.director_nodes.iter().map(|(k,b)|(k.clone(),crate::signals::Output::capture(b))).collect());
        }
        // Read engine-resolved properties only for the active and pinned traces.
        crate::drivers::capture(e, &self.live, &r.source, &mut r.outputs);
        for (fixture, outputs) in &mut r.extra_outputs {
            crate::drivers::capture(e, &self.live, fixture, outputs);
        }
        let capture = snap
            .universes
            .get_key_value(&snap.channel_test.as_ref().map_or(0, |s| s.universe))
            .or_else(|| snap.universes.iter().next());
        r.channel_universe = capture.map(|(&u, _)| u);
        r.channels = capture
            .map(|(_, x)| x.iter().take(512).copied().collect())
            .unwrap_or_default();
        r.late = late;
        r.peak = r.peak.max(late);
        if late > 16.667 {
            r.misses += 1
        }
        r.busy = begin.elapsed().as_micros() as u64;
        r
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub struct Link {
    pub(crate) host: std::sync::mpsc::Sender<Option<crate::node::sharing::Start>>,
    pub(crate) port: crate::transport::sender::Port,
    tx: std::sync::mpsc::Sender<Job>,
    latest: Arc<std::sync::Mutex<Option<Readout>>>,
}
#[cfg(not(target_arch = "wasm32"))]
impl Link {
    pub fn new() -> Self {
        use std::sync::mpsc::*;
        use std::time::{Duration, Instant};
        let (tx, rx) = channel::<Job>();
        let (host, inbound) = channel::<Option<crate::node::sharing::Start>>();
        let port = crate::transport::sender::Port::default();
        let latest = Arc::new(std::sync::Mutex::new(None::<Readout>));
        #[cfg(feature = "dev-reload")]
        if crate::dev_reload::client() {
            crate::dev_reload::connect(rx, latest.clone());
            return Self { tx, latest, port, host };
        }
        let out = latest.clone();
        let bus = port.bus.clone();
        std::thread::spawn(move || {
            let mut mix = Mixer::new(seed());
            mix.output = Some(bus);
            let period = Duration::from_secs_f64(1. / 60.);
            let mut due = Instant::now() + period;
            loop {
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                let job = match rx.try_recv() {
                    Ok(j) => mix.drain(std::iter::once(j).chain(rx.try_iter())),
                    Err(TryRecvError::Disconnected) => return,
                    Err(TryRecvError::Empty) => None,
                };
                mix.host_requests(&inbound);
                let late = due.elapsed().as_secs_f64();
                let steps = (late * 60.).floor() as u32 + 1;
                due += period * steps;
                let mut data = mix.advance(job, late * 1000., steps).clone();
                let reading = mix.reading();
                let mut slot = out.lock().unwrap();
                if let Some(previous) = slot.take() {
                    data.trail = previous.trail;
                }
                if let Some(point) = reading {
                    if data.trail.len() == 96 {
                        data.trail.pop_front();
                    }
                    data.trail.push_back(point);
                }
                *slot = Some(data)
            }
        });
        Self { tx, latest, port, host }
    }
    pub fn send(&self, j: Job) {
        let _ = self.tx.send(j.for_evaluation());
    }
    pub fn poll(&self) -> Option<Readout> {
        self.latest.lock().unwrap().take()
    }
}
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    fn postEdit(s: &str);
    fn latestFrame() -> String;
}
#[cfg(target_arch = "wasm32")]
pub struct Link;
#[cfg(target_arch = "wasm32")]
impl Link {
    pub fn new() -> Self {
        Self
    }
    pub fn send(&self, j: Job) {
        postEdit(&serde_json::to_string(&j.for_evaluation()).unwrap())
    }
    pub fn poll(&self) -> Option<Readout> {
        let data = latestFrame();
        if data.is_empty() {
            return None;
        }
        let (mut r, trail): (Readout, VecDeque<Reading>) = serde_json::from_str(&data).ok()?;
        r.trail = trail;
        Some(r)
    }
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn sample(message: &str, late: f64, steps: u32) -> String {
    MIX.with_borrow_mut(|m| {
        let job = if message.is_empty() {
            None
        } else {
            match serde_json::from_str::<Vec<Job>>(message) {
                Ok(jobs) => m.drain(jobs),
                Err(err) => {
                    m.read.message = err.to_string();
                    None
                }
            }
        };
        m.advance(job, late, steps);
        m.reading()
            .map(|p| serde_json::to_string(&p).unwrap())
            .unwrap_or_default()
    })
}
#[cfg(target_arch = "wasm32")]
thread_local! {static MIX:std::cell::RefCell<Mixer>=std::cell::RefCell::new(Mixer::new(seed()));}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn snapshot() -> String {
    MIX.with_borrow(|m| serde_json::to_string(&m.read).unwrap())
}

#[cfg(test)]
mod cadence_tests {
    use super::*;
    #[test]
    fn driven_values_are_from_the_engine_for_active_and_pinned_stacks() {
        let mut m = Mixer::new(seed());
        let mut job=Job { watch: Some(DebugFocus{fixture:"fixture-1".into(),layer:0,node:1}), ..Default::default() };
        job.views.insert("fixture-2".into());
        m.frame(Some(job),0.);
        for _ in 0..4 {
            m.frame(None,0.);
            for (fixture,out) in [("fixture-1",&m.read.outputs),("fixture-2",&m.read.extra_outputs["fixture-2"])] {
                let actual=&out["0/1"].driven["Value"];
                assert_eq!(Some(actual),m.session.driven_property(fixture,0,1,"Value"));
                assert!(actual.as_f64().is_some());
            }
        }
    }
    #[test]
    fn missed_deadlines_preserve_lfo_phase_and_bound_resume() {
        let mut a = Mixer::new(seed());
        let mut b = Mixer::new(seed());
        let job = || Job {
            watch: Some(DebugFocus {
                fixture: "fixture-1".into(),
                layer: 0,
                node: 4,
            }),
            ..Default::default()
        };
        a.frame(Some(job()), 0.);
        b.frame(Some(job()), 0.);
        for _ in 0..6 {
            a.frame(None, 0.);
        }
        b.advance(None, 83., 6);
        let value = |m: &Mixer| m.read.outputs["0/4"].value.unwrap();
        assert!((value(&a) - value(&b)).abs() < 1e-5);
        assert!((a.read.seconds - b.read.seconds).abs() < 1e-6);
        let previous = b.read.seconds;
        b.advance(None, 60000., 3600);
        assert!((b.read.seconds - previous - 0.25).abs() < 1e-6);
        let mut pause = job();
        pause.paused = true;
        assert!(b.reading().is_some());
        b.advance(Some(pause), 50., 4);
        assert!(b.reading().is_none());
    }
    #[test]
    fn slow_display_drains_measured_points_in_engine_time_order() {
        let mut s = Studio::new();
        let mut mix = Mixer::new(seed());
        let mut job = Some(Job {
            watch: s.doc.watch(),
            ..Default::default()
        });
        for _ in 0..25 {
            let mut trail = VecDeque::new();
            for _ in 0..10 {
                mix.frame(job.take(), 0.);
                if let Some(point) = mix.reading() {
                    trail.push_back(point)
                }
            }
            let mut r = mix.read.clone();
            r.trail = trail;
            s.ingest(r);
        }
        let line = &s.traces["0/4"];
        assert_eq!(line.len(), 96);
        assert_eq!(line.back().unwrap().0 - line[0].0, 95);
        assert_eq!(
            line.back().unwrap().1,
            mix.read.outputs["0/4"].value.unwrap() as f32
        );
    }
}
