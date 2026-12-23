//! Operator commands author ordinary Schéma graphs. No light evaluation runs here.
use crate::*;
pub(crate) mod controls;
mod eligibility;
mod live;
mod looks;
pub(crate) mod pages;
mod playback;
pub(crate) use looks::CueTarget;
pub(crate) mod placement;
pub(crate) mod routing;
mod spatial;
use schema_rs::model::{Fixture, FixtureModel};
pub const FIXTURES: u32 = 0xffff_ff01;
pub const CONTROLS: u32 = 0xffff_ff02;
pub const TABS: [&str; 5] = ["Patch", "Program", "Spatial", "Looks", "Perform"];
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Book {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<pages::Page>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<controls::Control>,
    #[serde(default)]
    pub next_control: u64,
    #[serde(default)]
    pub original: BTreeMap<String, Option<Stack>>,
    #[serde(default)]
    pub keep: BTreeSet<String>,
    pub cues: Vec<Cue>,
    pub current: Option<usize>,
    #[serde(default)]
    pub gains: BTreeMap<String, f64>,
    pub manual: BTreeMap<String, Stack>,
    pub managed: BTreeSet<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cue {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<controls::Control>,
    pub name: String,
    pub items: BTreeMap<String, CueTarget>,
    pub fade: f64,
    pub follow: f64,
    pub mask: u8,
}
pub(crate) fn vertical_gain(key: &str) -> bool {
    key == "slider:op:Gain" || key.starts_with("slider:op:level-")
}
pub(crate) const GRIP: f32 = 13.;
type Sample = Result<BTreeMap<String, u32>, String>;
pub struct Desk {
    pub surface: pages::Surface,
    pub play_requested: bool,
    pub sample: Option<ui_core::Preview<usize, Sample>>,
    pub editing_controls: bool,
    pub expand_control: Option<u64>,
    pub linking: Option<u64>,
    pub mix: bool,
    pub reveal: Option<usize>,
    pub still: Option<eligibility::FrameStill>,
    pub confirm: Option<(u64, bool, Vec<String>)>,
    pub preview_cue: Option<usize>,
    pub review: bool,
    pub spatial: bool,
    pub plane: usize,
    pub transform: bool,
    pub rotate: bool,
    pub open: bool,
    pub tab: usize,
    pub settings: Value,
    pub attributes: bool,
    pub custom_scope: bool,
    pub include_program: bool,
    pub mask: u8,
    pub locked: bool,
    pub multi: bool,
    pub page: usize,
    pub list_box: Box2,
    pub controls_box: Box2,

    pub armed: bool,
    pub compact_list: bool,
}
impl Default for Desk {
    fn default() -> Self {
        Self {
            editing_controls: false,
            expand_control: None,
            linking: None,
            surface: Default::default(),
            play_requested: false,
            mix: false,
            reveal: None,
            still: None,
            confirm: None,
            preview_cue: None,
            sample: None,
            review: false,
            spatial: false,
            plane: 0,
            transform: false,
            rotate: false,
            open: false,
            tab: 0,
            settings: json!({"Name":"Wash","Count":3,"Universe":0,"Address":1,"Group":"Front","Spacing":2.4,"Copies":false,"Pattern":"Line","Split":false,"Center":0.0,"Yaw":0.0,"Shift":0.5,"Degrees":15.0,"Height":2.2,"Depth":0.0,"Model":"rgb","Search":"","Period":2.0,"Spread":1.0,"Axis":0,"Reverse":false,"Tint":"#72dec2","Look":"Look 01","Fade":1.5,"Follow":0.0}),
            mask: 15,
            attributes: false,
            custom_scope: false,
            include_program: false,
            locked: false,
            multi: false,
            page: 0,
            list_box: Box2::default(),
            controls_box: Box2::default(),

            armed: false,
            compact_list: false,
        }
    }
}
pub(crate) const INT: &str = "Modify.Color.Dim";
const RGB: &str = "Create.Color";
const AIM: &str = "Create.Position";
const FADE: &str = "Transition.Fade";
fn node(k: &str, id: u64, props: Value, children: Vec<Node>) -> Result<Node, String> {
    let mut n = scenic::new_node(k, id)?;
    if let Some(map) = props.as_object() {
        n.properties.extend(map.clone());
    }
    n.children = children;
    Ok(n)
}
pub(crate) fn basic(position: [f64; 3]) -> Result<Stack, String> {
    let pos = node(AIM, 3, json!({"Position":position}), vec![])?;
    let color = node(RGB, 2, json!({"Color":"#ffffff"}), vec![pos])?;
    Ok(Stack {
        name: "Program".into(),
        enabled: true,
        root: node(INT, 1, json!({"Value":0.75}), vec![color])?,
    })
}
fn pulse(mut stack: Stack, opt: &Value, lo: f64, hi: f64) -> Result<Stack, String> {
    let spread =
        opt["Spread"].as_f64().unwrap_or(1.) * if opt["Reverse"] == true { 1. } else { -1. };
    let i = stack.root.max_id() + 1;
    let axis = node(
        "Spatial.Axis",
        i,
        json!({"Axis":opt["Axis"],"Minimum":lo,"Maximum":hi}),
        vec![],
    )?;
    let phase = node(
        "Modify.Value.Map",
        i + 1,
        json!({"Maximum":spread}),
        vec![axis],
    )?;
    let clock = node(
        "Create.Value.LFO",
        i + 2,
        json!({"Period":opt["Period"],"Type":0}),
        vec![],
    )?;
    let sum = node("Combine.Add", i + 3, json!({}), vec![clock, phase])?;
    let wave = node("Modify.Value.Wave", i + 4, json!({"Shape":2}), vec![sum])?;
    let target = target_mut(&mut stack.root);
    target.properties.insert("Value".into(), json!(1.));
    target.drivers.insert("Value".into(), wave);
    target.driver_ranges.insert("Value".into(), [0.05, 1.]);
    let col = find_mut(target, RGB).ok_or("Missing color source")?;
    col.properties.insert("Color".into(), opt["Tint"].clone());
    stack.name = "Spatial pulse".into();
    Ok(stack)
}
// Resolve the same branch paths used by live controls. During a composable
// crossfade both sides receive the temporary color, leaving the fade intact.
pub(crate) fn preview_sources(root: &Node, binding: Option<(&Node, &Pin)>) -> Vec<u64> {
    fn collect(n: &Node, pin: Option<(&Pin, &[Value])>, out: &mut Vec<u64>) {
        if n.behavior == FADE && n.children.len() == 2 {
            for child in &n.children {
                collect(child, pin, out);
            }
        } else if let Some((p, path)) = pin {
            let mut node = n;
            for step in path {
                let next = if let Some(i) = step.as_u64() {
                    node.children.get(i as usize)
                } else {
                    step.as_str().and_then(|k| node.drivers.get(k))
                };
                let Some(next) = next else { return };
                node = next;
            }
            if node.behavior == p.behavior {
                out.push(node.id)
            }
        } else if let Some(rgb) = find(n, RGB).filter(|n| !n.bypassed) {
            out.push(rgb.id)
        }
    }
    let mut ids = vec![];
    if let Some((old, pin)) = binding {
        if let Some(path) = live::path(target(old), pin.id) {
            collect(root, Some((pin, &path)), &mut ids);
        }
    } else {
        collect(root, None, &mut ids);
    }
    ids
}
fn target(n: &Node) -> &Node {
    if n.behavior == FADE && n.children.len() == 2 {
        target(&n.children[1])
    } else {
        n
    }
}
fn target_mut(n: &mut Node) -> &mut Node {
    if n.behavior == FADE && n.children.len() == 2 {
        target_mut(&mut n.children[1])
    } else {
        n
    }
}
fn find<'a>(n: &'a Node, k: &str) -> Option<&'a Node> {
    if n.behavior == k {
        Some(n)
    } else {
        n.children.iter().find_map(|x| find(x, k))
    }
}
fn find_mut<'a>(n: &'a mut Node, k: &str) -> Option<&'a mut Node> {
    if n.behavior == k {
        Some(n)
    } else {
        n.children.iter_mut().find_map(|x| find_mut(x, k))
    }
}
fn stack<'a>(doc: &'a Doc, id: &str) -> Option<&'a Stack> {
    doc.project.content.get(id)?.first()?.as_ref()
}
fn put(doc: &mut Doc, id: &str, v: Stack) -> Result<(), String> {
    let slot = doc
        .project
        .content
        .get_mut(id)
        .and_then(|a| a.first_mut())
        .ok_or("Missing fixture layer")?;
    *slot = Some(v);
    Ok(())
}
fn channel(n: &Node, k: &str) -> Value {
    let n = target(n);
    match k {
        "Intensity" => find(n, INT).map(|x| prop(x, "Value")).unwrap_or(json!(1.)),
        "Color" => find(n, RGB)
            .map(|x| prop(x, "Color"))
            .unwrap_or(json!("#ffffff")),
        "X" | "Y" | "Z" => find(n, AIM)
            .map(|x| {
                if select_block::active(x, "Position") {
                    prop(x, "Position")[axis(k)].clone()
                } else {
                    prop(x, k)
                }
            })
            .unwrap_or(json!(0.)),
        _ => Value::Null,
    }
}
fn axis(k: &str) -> usize {
    match k {
        "X" => 0,
        "Y" => 1,
        _ => 2,
    }
}
fn correct(n: &mut Node, k: &str, v: Value) -> Result<(), String> {
    let n = target_mut(n);
    let (kind, prop_key) = match k {
        "Intensity" => (INT, "Value"),
        "Color" => (RGB, "Color"),
        _ => (AIM, "Position"),
    };
    let x = find_mut(n, kind).ok_or("Missing source. Open the Stack to edit this graph.")?;
    if prop_key == "Position" && !select_block::active(x, prop_key) {
        x.properties.insert(k.into(), v);
        x.drivers.remove(k);
        x.driver_ranges.remove(k);
    } else if prop_key == "Position" {
        let mut pos = prop(x, "Position");
        pos[axis(k)] = v;
        x.properties.insert(prop_key.into(), pos);
    } else {
        x.properties.insert(prop_key.into(), v);
        x.drivers.remove(prop_key);
        x.driver_ranges.remove(prop_key);
    }
    Ok(())
}
fn recall_stack(prev: &Stack, cue: &Cue, src: &Stack) -> Result<Stack, String> {
    let mut next = if cue.mask == 15 {
        src.clone()
    } else {
        let mut n = prev.clone();
        n.root = target(&prev.root).clone();
        for (flag, k) in [(1, "Intensity"), (2, "Color"), (4, "X"), (4, "Y"), (4, "Z")] {
            if flag == 1
                && cue.mask & 1 != 0
                && cue.mask & 8 == 0
                && find(&n.root, INT).is_some_and(|x| x.drivers.contains_key("Value"))
            {
                let level = channel(&src.root, k).as_f64().unwrap_or(1.);
                let dest = find_mut(&mut n.root, INT).unwrap();
                dest.properties.insert("Value".into(), json!(level));
                dest.driver_ranges.insert("Value".into(), [0., level]);
            } else if cue.mask & flag != 0 {
                correct(&mut n.root, k, channel(&src.root, k))?;
            }
        }
        if cue.mask & 8 != 0 {
            let dimmer = find(&src.root, INT).ok_or("Missing effect")?;
            let dest = find_mut(&mut n.root, INT).ok_or("No intensity source")?;
            dest.drivers.clone_from(&dimmer.drivers);
            dest.driver_ranges.clone_from(&dimmer.driver_ranges);
        }
        n
    };
    next.name = cue.name.clone();
    Ok(next)
}

impl Studio {
    pub fn targets(&self) -> Vec<String> {
        self.doc
            .project
            .fixtures
            .iter()
            .filter(|f| {
                if self.group.is_empty() {
                    f.id == self.doc.fixture
                } else {
                    self.group.contains(&f.id)
                }
            })
            .map(|f| f.id.clone())
            .collect()
    }
    pub fn mixed(&self, k: &str) -> bool {
        if !matches!(k, "Gain" | "Intensity" | "Color" | "X" | "Y" | "Z") {
            return false;
        }
        let mut values = self
            .doc
            .project
            .fixtures
            .iter()
            .filter(|f| {
                self.group.contains(&f.id)
                    && (self.group.len() < 2 || !self.doc.show.keep.contains(&f.id))
            })
            .filter_map(|f| {
                if k == "Gain" {
                    Some(self.gain_display(&f.id, f.dimmer))
                } else {
                    self.live_value(&f.id, k)
                        .or_else(|| stack(&self.doc, &f.id).map(|s| channel(&s.root, k)))
                }
            });
        values.next().is_some_and(|a| values.any(|b| b != a))
    }
    pub fn desk_read(&self, k: &str) -> Value {
        if let Some(key) = k
            .strip_prefix("percent-")
            .filter(|k| *k == "Gain" || k.starts_with("level-"))
        {
            return json!((self.desk_read(key).as_f64().unwrap_or(0.) * 10000.).round() / 100.);
        }
        let anchor = if self.group.len() > 1 && self.doc.show.keep.contains(&self.doc.fixture) {
            self.group
                .iter()
                .find(|id| !self.doc.show.keep.contains(*id))
                .unwrap_or(&self.doc.fixture)
        } else {
            &self.doc.fixture
        };
        if let Some(index) = k
            .strip_prefix("level-")
            .and_then(|x| x.parse::<usize>().ok())
        {
            return self
                .doc
                .project
                .fixtures
                .get(index)
                .map(|f| self.gain_display(&f.id, f.dimmer))
                .unwrap_or(Value::Null);
        }
        if k == "Gain" {
            return self
                .doc
                .project
                .fixtures
                .iter()
                .find(|f| f.id == *anchor)
                .map(|f| self.gain_display(&f.id, f.dimmer))
                .unwrap_or(json!(1.));
        }
        if matches!(k, "Intensity" | "Color" | "X" | "Y" | "Z") {
            if let Some(v) = self.live_value(anchor, k) {
                return v;
            }
            return stack(&self.doc, anchor)
                .map(|s| channel(&s.root, k))
                .unwrap_or(json!(0.));
        }
        self.desk.settings[k].clone()
    }
    pub fn desk_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        if let Some(key) = k
            .strip_prefix("percent-")
            .filter(|k| *k == "Gain" || k.starts_with("level-"))
        {
            let level = v
                .as_f64()
                .filter(|v| (0.0..=100.).contains(v))
                .ok_or("Enter gain from 0 to 100%")?;
            return self.desk_write(key, json!(level / 100.));
        }
        if (matches!(k, "Intensity" | "Gain" | "X" | "Y" | "Z") || k.starts_with("level-"))
            && !v.as_f64().is_some_and(|v| {
                v.is_finite()
                    && if matches!(k, "X" | "Y" | "Z") {
                        (-12.0..=12.).contains(&v)
                    } else {
                        (0.0..=1.0).contains(&v)
                    }
            })
        {
            return Err("Live position uses −12 to 12, levels use 0 to 1".into());
        }
        if self.desk.settings[k].is_number() && !v.is_number() {
            return Err("Enter a number".into());
        }
        if matches!(k, "Color" | "Tint") && scenic::color(v.as_str().unwrap_or("")).is_err() {
            return Err("Choose a color or enter a name, hex, RGB or HSV".into());
        }
        let single = k
            .strip_prefix("level-")
            .and_then(|x| x.parse::<usize>().ok());
        let k = if single.is_some() { "Gain" } else { k };
        if matches!(k, "Intensity" | "Gain" | "X" | "Y" | "Z" | "Color") {
            let ids = if let Some(index) = single {
                vec![
                    self.doc
                        .project
                        .fixtures
                        .get(index)
                        .ok_or("Fixture unavailable")?
                        .id
                        .clone(),
                ]
            } else {
                self.program_ids()
            };
            if ids.is_empty() {
                return Err("Choose fixtures".into());
            }
            if k != "Gain" && self.live_mode() {
                return self.trim_selection(ids, k, v);
            }
            if k == "Gain" && self.live_mode() {
                self.send_performance(
                    ids.into_iter()
                        .map(|id| json!({"action":"set_gain","fixture":id,"gain":v}))
                        .collect(),
                );
                return Ok(());
            }
            return self.edit("Adjusted selection", |d| {
                for id in ids {
                    if k == "Gain" {
                        let f = d
                            .project
                            .fixtures
                            .iter_mut()
                            .find(|f| f.id == id)
                            .ok_or("Missing light")?;
                        d.show.gains.entry(id.clone()).or_insert(f.dimmer);
                        f.dimmer = v.as_f64().ok_or("Enter level")?.clamp(0., 1.);
                        continue;
                    }
                    if let Some(issue) = d.show_issue(&id)
                        && !(k == "Color" && d.stack_color_editable(&id))
                    {
                        return Err(format!("{issue} · prepare in Looks"));
                    }
                    let mut s = stack(d, &id).ok_or("Empty layer")?.clone();
                    d.show.manual.entry(id.clone()).or_insert_with(|| s.clone());
                    correct(&mut s.root, k, v.clone())?;
                    put(d, &id, s)?;
                }
                Ok(())
            });
        }
        if k == "Search" {
            self.scroll.remove(&FIXTURES);
        }
        if self.desk.settings.get(k).is_none() {
            return Err("Unknown field".into());
        }
        if let Some(x) = v.as_f64() {
            let [lo, hi] = self.range(&format!("op:{k}"), x);
            if !x.is_finite() || x < lo || x > hi {
                return Err(format!("{k} needs {lo} to {hi}"));
            }
        }
        self.desk.settings[k] = if matches!(k, "Count" | "Address" | "Universe") {
            json!(v.as_f64().ok_or("Enter an integer")?.round() as u64)
        } else {
            v
        };
        Ok(())
    }
    /// Disposable capture. Never seek the performer session or publish this document.
    pub(crate) fn sample_cue(&self, i: usize) -> Sample {
        let mut d = self.doc.clone();
        d.project.output.enabled = false;
        let mut cue = d.show.cues.get(i).ok_or("Missing cue")?.clone();
        cue.fade = 0.;
        let entries = cue.recall_entries(&mut d)?;
        let mut engine = EngineSession::new(d.project)?;
        engine.command(
            Command::FadeContent {
                entries,
                duration: 0.,
            },
            Some(0),
        )?;
        let frame = engine.advance(1. / 60.)?;
        let mut result = BTreeMap::new();
        for (j, x) in frame.snapshot.fixtures.iter().enumerate() {
            if cue.items.contains_key(&x.fixture.id) {
                let light = crate::capture::Light::read(
                    &frame.project,
                    &frame.snapshot,
                    x,
                    frame.project.fixtures.get(j),
                );
                if light.captured
                    && let Some(&[r, g, b]) = light.rgb.first()
                {
                    result.insert(x.fixture.id.clone(), u32::from_be_bytes([0, r, g, b]));
                }
            }
        }
        Ok(result)
    }
    pub fn recall(&mut self, i: usize) -> Result<(), String> {
        let cue = self
            .doc
            .show
            .cues
            .get(i)
            .ok_or(if self.doc.show.cues.is_empty() {
                "Capture a look first"
            } else {
                "End of show · choose a cue to restart"
            })?
            .clone();
        if cue.items.is_empty() {
            return Err("Cue has no remaining fixtures".into());
        }
        let mut d = self.doc.clone();
        let entries = cue.recall_entries(&mut d)?;
        d.show.current = Some(i);
        self.command_edit_with(
            d,
            &format!("Go · {}", cue.name),
            Command::FadeContent {
                entries,
                duration: cue.fade,
            },
            |next| cue.restore_controls(next),
        )?;
        self.desk.preview_cue = None;
        self.desk.sample = None;
        self.desk.linking = None;
        self.desk.expand_control = None;
        self.desk.reveal = Some(i);
        Ok(())
    }

    pub fn desk_action(&mut self, key: &str) -> Result<(), String> {
        let (k, x) = key.split_once(':').unwrap_or((key, ""));
        let i = x.parse::<usize>().unwrap_or_default();
        let ids = self.targets();
        if k != "blank" {
            self.desk.armed = false;
        }
        if self.desk.locked
            && matches!(
                k,
                "blank"
                    | "prepare"
                    | "original"
                    | "map"
                    | "applycopy"
                    | "keep"
                    | "patch"
                    | "reviewpatch"
                    | "nextpatch"
                    | "up"
                    | "capture"
                    | "pulse"
                    | "retime"
                    | "recover"
                    | "graph"
                    | "edit"
                    | "outline"
            )
        {
            return Err("Unlock Perform to change show structure".into());
        }
        if self.live_mode() && matches!(k, "go" | "back" | "jump" | "hold" | "stopshow") {
            return self.play_cue(k, i);
        }
        match k {
            "previewcue" => {
                if self.desk.tab == 4 {
                    self.desk.reveal = Some(i);
                }
                self.desk.preview_cue = if self.desk.preview_cue == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.desk.sample = self.desk.preview_cue.map(|target| ui_core::Preview {
                    revision: self.serial,
                    target,
                    value: self.sample_cue(target),
                });
            }
            "prepare" => self.show_bridge(false)?,
            "original" => self.show_bridge(true)?,
            "still" => self.take_still()?,
            "clearstill" => self.desk.still = None,
            "review" => self.desk.review = !self.desk.review,
            "inspect" => self.desk.spatial = !self.desk.spatial,
            "keep" => {
                let id = self
                    .doc
                    .project
                    .fixtures
                    .get(i)
                    .ok_or("Missing fixture")?
                    .id
                    .clone();
                self.edit("Updated group exclusions", |d| {
                    if !d.show.keep.insert(id.clone()) {
                        d.show.keep.remove(&id);
                    }
                    Ok(())
                })?
            }
            "applycopy" => {
                if !self.desk.review {
                    return Err("Open the copy preview".into());
                }
                self.copy_program()?;
                self.desk.review = false;
            }
            "open" => {
                self.activate_view(0);
                self.desk.open = true;
                if self.desk.tab == 0
                    && self.desk.settings["Name"] == "Wash"
                    && self.desk.settings["Address"] == 1
                    && !self.doc.project.fixtures.is_empty()
                {
                    let _ = self.next_patch_address();
                }
                self.browser.editing = false;
                self.focus.clear();
                self.trace_mode = false;
                self.show_quick(false);
            }
            "resume" => self.action("pause"),
            "outline" => {
                self.desk.open = false;
                self.show("Overview");
            }
            "retime" => {
                let fade = self.desk.settings["Fade"].as_f64().unwrap_or_default();
                let follow = self.desk.settings["Follow"].as_f64().unwrap_or_default();
                self.edit("Updated fade and follow", |d| {
                    let cue = d.show.cues.get_mut(i).ok_or("Missing look")?;
                    cue.fade = fade;
                    cue.follow = follow;
                    Ok(())
                })?;
            }
            "graph" => {
                self.desk.open = false;
                self.desk.compact_list = false;
            }
            "tab" => {
                self.toast = 0.;
                self.desk.editing_controls = false;
                self.desk.linking = None;
                self.scroll.remove(&CONTROLS);
                self.desk.confirm = None;
                self.desk.preview_cue = None;
                self.desk.tab = i.min(4);
                self.desk.reveal = if i == 4 {
                    self.playing_index()
                } else {
                    self.doc.show.current
                };
                self.desk.page = 0;
                self.desk.compact_list = false;
            }
            "list" => self.desk.compact_list = !self.desk.compact_list,
            "blank" => {
                if !self.desk.armed {
                    self.desk.armed = true;
                    self.say("Press again for a blank stage");
                    return Ok(());
                }
                let mut project = seed();
                project.name = "New show".into();
                project.fixtures.clear();
                project.content.clear();
                project.director = vec![None; 3];
                self.commit(Doc::new(project), "Blank stage")?;
                self.group.clear();
                self.desk = Desk::default();
                self.desk.open = true;
                self.layout.views.clear();
            }
            "model" => self.desk.settings["Model"] = json!(x),
            "patch" | "reviewpatch" => self.apply_patch_batch(k == "reviewpatch")?,
            "nextpatch" => self.next_patch_address()?,
            "pattern" => self.desk.settings["Pattern"] = json!(x),
            "copies" => self.desk.settings["Copies"] = json!(self.desk.settings["Copies"] != true),
            "split" => self.desk.settings["Split"] = json!(self.desk.settings["Split"] != true),
            "tool" => {
                self.desk.transform = i > 0;
                self.desk.rotate = i == 2;
            }
            "move" => self.setup_change(
                i,
                self.desk.rotate,
                self.desk.settings[if self.desk.rotate { "Degrees" } else { "Shift" }]
                    .as_f64()
                    .unwrap_or_default(),
            )?,
            "map" => {
                self.desk.open = false;
                self.show("Map");
            }
            "all" => {
                self.group = self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .map(|f| f.id.clone())
                    .collect();
            }
            "multi" => {
                self.desk.multi = !self.desk.multi;
                if self.desk.multi && self.group.is_empty() && self.doc.fixture != DIR {
                    self.group.insert(self.doc.fixture.clone());
                }
            }
            "group" => {
                let g = self
                    .doc
                    .project
                    .fixtures
                    .get(i)
                    .and_then(|f| f.groups.first())
                    .ok_or("Choose a grouped fixture")?;
                self.group = self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .filter(|f| f.groups.contains(g))
                    .map(|f| f.id.clone())
                    .collect();
            }
            "color" => self.desk_write(
                if self.desk.tab == 2 { "Tint" } else { "Color" },
                json!(format!("#{x}")),
            )?,
            "axis" => self.desk.settings["Axis"] = json!(i),
            "reverse" => {
                self.desk.settings["Reverse"] = json!(self.desk.settings["Reverse"] != true)
            }
            "pulse" => {
                let ids = self.program_ids();
                let opts = self.desk.settings.clone();
                let axis = opts["Axis"].as_u64().unwrap_or(0) as usize;
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                for f in self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .filter(|f| ids.contains(&f.id))
                {
                    lo = lo.min(f.position[axis]);
                    hi = hi.max(f.position[axis]);
                }
                if ids.is_empty() {
                    return Err("Select at least one fixture".into());
                }
                hi = lo + (hi - lo).max(0.01) * ids.len() as f64 / (ids.len().max(2) - 1) as f64;
                self.edit("Spatial pulse", |d| {
                    for id in &ids {
                        if let Some(issue) = d.show_issue(id) {
                            return Err(format!("{issue} · prepare in Looks"));
                        }
                        let old = stack(d, id).ok_or("Missing stack")?.clone();
                        let mut start = old.clone();
                        start.root = target(&old.root).clone();
                        d.show.manual.entry(id.clone()).or_insert(old);
                        put(d, id, pulse(start, &opts, lo, hi)?)?;
                    }
                    d.switch(ids[0].clone(), 0);
                    Ok(())
                })?;
            }
            "edit" => {
                self.doc.switch(self.doc.fixture.clone(), 0);
                self.inline_drivers = true;
                self.pan = P::ZERO;
                self.zoom = 1.;
                self.desk.open = false;
                self.publish(false);
            }
            "mix" => {
                self.desk.mix = i == 1;
                self.scroll.remove(&CONTROLS);
            }
            "restoregain" => {
                let affected = if x == "group" {
                    self.program_ids()
                } else {
                    vec![
                        self.doc
                            .project
                            .fixtures
                            .get(x.parse::<usize>().map_err(|_| "Invalid fixture")?)
                            .ok_or("Fixture unavailable")?
                            .id
                            .clone(),
                    ]
                };
                if self.live_mode() {
                    return self.release_gains(affected);
                }
                self.edit("Restored gain", |d| {
                    for f in &mut d.project.fixtures {
                        if affected.contains(&f.id)
                            && let Some(value) = d.show.gains.remove(&f.id)
                        {
                            f.dimmer = value;
                        }
                    }
                    Ok(())
                })?
            }
            "cleartrim" => {
                if x == "all" {
                    self.release_live(None, None)
                } else {
                    self.release_live(Some(self.program_ids()), Some(x))
                }
            }
            "release" => {
                let affected = self.program_ids();
                if self.performing() {
                    return self.release_gains(affected);
                }
                if self.live_mode() {
                    self.release_live(Some(affected), None);
                    return Ok(());
                }
                self.edit("Released selection", |d| {
                    for id in affected {
                        if let Some(level) = d.show.gains.remove(&id)
                            && let Some(f) = d.project.fixtures.iter_mut().find(|f| f.id == id)
                        {
                            f.dimmer = level;
                        }
                        if let Some(old) = d.show.manual.remove(&id) {
                            if let Some(e) = d.show_issue(&id)
                                && !d.only_color_changed(&id, &old)
                            {
                                return Err(format!("{e} · undo the custom edit before releasing"));
                            }
                            put(d, &id, old)?;
                        }
                    }
                    Ok(())
                })?
            }
            "scope" => {
                self.desk.attributes = i == 1;
                self.desk.custom_scope = i == 1;
                self.desk.confirm = None;
                self.scroll.remove(&CONTROLS);
            }
            "attributes" => {
                self.desk_action("tab:3")?;
                self.desk_action("scope:1")?;
            }
            "preset" if matches!(i, 0 | 1 | 2 | 4 | 15) => {
                self.desk.attributes = i != 0;
                self.desk.custom_scope = i == 15;
                self.desk.mask = if i == 0 { 15 } else { i as u8 };
                self.desk.confirm = None;
            }
            "include" => self.desk.include_program = !self.desk.include_program,
            "mask" => self.desk.mask ^= i as u8,
            "capture" => {
                if ids.is_empty() || self.desk.attributes && self.desk.mask == 0 {
                    return Err("Choose fixtures and attributes".into());
                }
                let p = &self.desk.settings;
                let mut cue = Cue {
                    controls: vec![],
                    name: p["Look"].as_str().unwrap_or("").trim().to_string(),
                    items: BTreeMap::new(),
                    fade: p["Fade"].as_f64().unwrap_or(0.),
                    follow: p["Follow"].as_f64().unwrap_or(0.),
                    mask: if self.desk.attributes {
                        self.desk.mask
                    } else {
                        15
                    },
                };
                if cue.name.is_empty() {
                    return Err("Give the look a name".into());
                }
                let source = self.capture_source(&ids, cue.mask)?;
                for id in ids {
                    let item = CueTarget::capture(&source, &id, self.desk.attributes)?;
                    cue.items.insert(id, item);
                }
                cue.capture_controls(&source)?;
                self.edit("Captured independent look", |d| {
                    d.show.cues.push(cue);
                    Ok(())
                })?;
                self.desk.settings["Look"] =
                    json!(format!("Look {:02}", self.doc.show.cues.len() + 1));
                self.desk.include_program = false;
            }
            "jump" => self.recall(i)?,
            "go" => self.recall(self.doc.show.current.map_or(0, |n| n + 1))?,
            "back" => self.recall(self.doc.show.current.unwrap_or(0).saturating_sub(1))?,

            "up" if !self.desk.locked && i > 0 && i < self.doc.show.cues.len() => {
                self.edit("Moved cue", |d| {
                    d.show.cues.swap(i, i - 1);
                    pages::swap(&mut d.show, i, i - 1);
                    d.show.current = d.show.current.map(|n| {
                        if n == i {
                            i - 1
                        } else if n == i - 1 {
                            i
                        } else {
                            n
                        }
                    });
                    Ok(())
                })?
            }
            "recover" => self.restore_save(true)?,
            "lock" => {
                self.desk.surface.edit = false;
                self.desk.locked = !self.desk.locked;
                self.say(if self.desk.locked {
                    "Performance lock · manual controls remain active"
                } else {
                    "Show unlocked"
                });
            }
            "page" => self.desk.page = i,
            _ => return Err("Unavailable action".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod show_tests {
    use super::*;
    fn patch() -> Studio {
        let mut s = Studio::new();
        s.desk_action("blank").unwrap();
        s.desk_action("blank").unwrap();
        s.desk_action("patch").unwrap();
        assert_eq!(s.doc.project.fixtures.len(), 3);
        assert!(!s.doc.project.output.enabled);
        s
    }
    fn wait_playback(s: &mut Studio, condition: impl Fn(&Studio) -> bool) {
        for _ in 0..200 {
            if let Some(r) = s.link.poll() {
                s.ingest(r);
                assert_eq!(s.rig.message, "");
                if condition(s) {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("Missing playback response {:?}", s.rig.performance);
    }
    #[test]
    fn custom_color_program_and_pulse_use_the_same_picker() {
        let mut s = patch();
        s.desk_action("all").unwrap();
        s.desk_action("tab:2").unwrap();
        s.action("field:op:Tint");
        let field = s.field.as_mut().unwrap();
        assert!(field.color.is_some());
        field.text = "Deep Sky Blue".into();
        s.key("enter", false);
        assert_eq!(s.desk_read("Tint"), "#00bfff");
        s.desk_action("pulse").unwrap();
        s.desk_action("tab:1").unwrap();
        let original = s.doc.authored().unwrap();
        let depth = s.undo.len();
        s.action("field:op:Color");
        s.field.as_mut().unwrap().text = "rgb(999, 10, 50)".into();
        s.key("enter", false);
        assert!(s.field.is_some());
        s.key("escape", false);
        assert_eq!(s.doc.authored().unwrap(), original);
        assert_eq!(s.undo.len(), depth);
        s.action("field:op:Color");
        s.field.as_mut().unwrap().text = "HSV(30°,100%,100%)".into();
        s.key("enter", false);
        assert_eq!(s.undo.len(), depth + 1);
        for id in s.targets() {
            assert_eq!(channel(&stack(&s.doc, &id).unwrap().root, "Color"), "#ff8000");
        }
        s.action("undo");
        assert_eq!(s.doc.authored().unwrap(), original);
        s.desk_action("lock").unwrap();
        s.action("field:op:Color");
        s.field.as_mut().unwrap().text = "rgb(5, 15, 25)".into();
        s.key("enter", false);
        wait_playback(&mut s, |s| {
            s.targets().iter().all(|id| s.live_value(id, "Color") == Some(json!("#050f19")))
        });
        s.desk_action("cleartrim:Color").unwrap();
        wait_playback(&mut s, |s| s.live_fields().is_none());
        assert_eq!(s.doc.authored().unwrap(), original);
    }
    #[test]
    fn look_scope_bakes_only_selected_overrides() {
        let mut s = patch();
        s.desk_action("all").unwrap();
        s.desk_action("pulse").unwrap();
        s.desk_action("lock").unwrap();
        s.desk_action("color:ff6259").unwrap();
        wait_playback(&mut s, |s| s.live_fields().is_some());
        assert!(s.desk_action("capture").is_err());
        s.desk_action("lock").unwrap();
        s.desk_action("preset:2").unwrap();
        let id = s.targets()[0].clone();
        let old = stack(&s.doc, &id).unwrap().clone();
        s.desk_action("capture").unwrap();
        s.desk_action("include").unwrap();
        s.desk_action("capture").unwrap();
        assert_eq!(stack(&s.doc, &id).unwrap(), &old);
        let cues = &s.doc.show.cues;
        for (i, cue) in cues.iter().enumerate() {
            assert_eq!(cue.mask, 2);
            let CueTarget::Attributes(src) = &cue.items[&id] else {
                panic!()
            };
            let updated = recall_stack(&old, cue, src).unwrap();
            assert_eq!(channel(&updated.root, "Color") == json!("#ff6259"), i == 1);
            assert_eq!(
                find(&updated.root, INT).unwrap().drivers,
                find(&old.root, INT).unwrap().drivers
            );
        }
    }
    #[test]
    fn palette_edits_undo_and_redo_keep_the_running_cue() {
        let mut s = patch();
        s.desk_action("open").unwrap();
        s.desk_action("all").unwrap();
        s.desk_write("Fade", json!(0.)).unwrap();
        s.desk_action("color:ff0000").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("tab:4").unwrap();
        s.desk_action("go").unwrap();
        wait_playback(&mut s, |s| s.playing_index()==Some(0) && s.rig.channels[0]>0);
        let show=s.doc.show.clone();
        s.name_group("new:Create.Color","Live").unwrap();
        for step in [None,Some(false),Some(true)] {
            if let Some(redo)=step { s.history_step(redo) }
            wait_playback(&mut s, |s| s.rig.revision==s.serial);
            assert_eq!(s.playing_index(),Some(0));
            assert!(s.rig.channels[0]>0);
            assert_eq!(s.doc.show,show);
            assert_eq!(s.doc.palette().is_some(),step!=Some(false));
        }
        s.desk_action("stopshow").unwrap();
        wait_playback(&mut s, |s| s.rig.performance["show"]["active"] == false);
        s.desk_action("capture").unwrap();
        assert_eq!(s.doc.bundle().unwrap()["project"]["authoring"]["palette"]["groups"][0]["name"],"Live");
    }
    #[test]
    fn preview_color_on_running_show_is_temporary_and_repatch_keeps_playback() {
        let mut s = patch();
        s.desk_action("open").unwrap();
        s.desk_action("all").unwrap();
        s.desk_write("Fade", json!(0.)).unwrap();
        s.desk_action("color:ff0000").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("color:0000ff").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("tab:4").unwrap();
        s.desk_action("lock").unwrap();
        s.desk_action("go").unwrap();
        wait_playback(&mut s, |s| {
            s.playing_index() == Some(0) && s.rig.channels[0] > 0
        });
        s.desk_action("tab:1").unwrap();
        let before = (s.serial, s.undo.len(), s.rig.snapshot_revision);
        s.action("field:op:Color");
        s.commit_text("lime");
        s.sync_audition();
        wait_playback(&mut s, |s| {
            s.rig.channels[..9]
                .chunks(3)
                .all(|c| c[0] == 0 && c[1] > 0 && c[2] == 0)
        });
        let last = s.rig.tick;
        s.field.as_mut().unwrap().text = "rgb(".into();
        s.sync_audition();
        wait_playback(&mut s, |s| s.rig.tick > last + 1);
        assert!(s.rig.channels[1] > 0);
        s.desk_action("go").unwrap();
        wait_playback(&mut s, |s| s.playing_index() == Some(1));
        s.cancel();
        wait_playback(&mut s, |s| s.rig.channels[2] > 0 && s.rig.channels[1] == 0);
        assert_eq!(before, (s.serial, s.undo.len(), s.rig.snapshot_revision));
        s.desk_action("lock").unwrap();
        s.edit("Repatch", |d| {
            d.project.fixtures[0].address = 20;
            Ok(())
        })
        .unwrap();
        wait_playback(&mut s, |s| {
            s.rig.revision == s.serial && s.rig.channels[21] > 0
        });
        assert_eq!(s.playing_index(), Some(1));
        let before = s.doc.playback_project();
        s.desk_action("tab:0").unwrap();
        s.desk_action("patch").unwrap();
        assert_eq!(s.doc.project.fixtures.len(), 6);
        schema_rs::output_patch::plan_repatch(&before, &s.doc.playback_project()).unwrap();
        wait_playback(&mut s, |s| {
            s.rig.revision == s.serial && s.rig.channels[21] > 0
        });
        assert_eq!(s.playing_index(), Some(1));
    }
    #[test]
    fn locked_wave_program_macro_release_and_blackout() {
        let mut s = patch();
        s.desk_action("open").unwrap();
        s.desk_action("all").unwrap();
        s.desk_write("Fade", json!(0.25)).unwrap();
        s.desk_action("color:ffb347").unwrap();
        s.desk_write("Intensity", json!(0.6)).unwrap();
        s.desk_action("capture").unwrap();
        s.desk_write("Tint", json!("#57a9ff")).unwrap();
        s.desk_action("pulse").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("release").unwrap();
        s.doc.selection = s.doc.root().unwrap().id;
        s.expose_look("prop:Value").unwrap();
        let original = s.doc.authored().unwrap();
        let serial = s.serial;
        s.desk_action("tab:4").unwrap();
        s.desk_action("lock").unwrap();
        for i in 0..2 {
            s.desk_action("go").unwrap();
            wait_playback(&mut s, |s| s.playing_index() == Some(i));
        }
        s.desk_action("tab:1").unwrap();
        s.desk_action("color:ff6259").unwrap();
        wait_playback(&mut s, |s| {
            s.rig.performance["show"]["progress"] == 1. && s.rig.channels[0] > s.rig.channels[2]
        });
        s.write_look("play:1", json!(0.4)).unwrap();
        wait_playback(&mut s, |s| s.live_control(1).is_some());
        s.action("black");
        wait_playback(&mut s, |s| s.rig.channels[..9].iter().all(|&v| v == 0));
        s.action("black");
        s.desk_action("back").unwrap();
        wait_playback(&mut s, |s| {
            s.playing_index() == Some(0) && s.rig.performance["show"]["progress"] == 1.
        });
        s.desk_action("cleartrim:Color").unwrap();
        wait_playback(&mut s, |s| s.rig.channels[..3] == [102, 72, 28]);
        assert!(s.live_control(1).is_some());
        s.desk_action("go").unwrap();
        s.desk_action("release").unwrap();
        wait_playback(&mut s, |s| {
            s.playing_index() == Some(1)
                && s.live_fields().is_none()
                && s.rig.channels[2] > s.rig.channels[0]
        });
        assert_eq!(serial, s.serial);
        assert_eq!(original, s.doc.authored().unwrap());
    }
    #[test]
    fn perform_percentages_reset_keys_and_keep() {
        let mut s = patch();
        s.desk_action("all").unwrap();
        s.desk_action("tab:4").unwrap();
        s.desk_action("color:ff6259").unwrap();
        let manual = s.doc.show.manual.clone();
        let ids = s.targets();
        s.doc.show.keep.insert(ids[2].clone());
        let original = s.doc.authored().unwrap();
        let depth = s.undo.len();
        s.desk_write("percent-Gain", json!(73.5)).unwrap();
        wait_playback(&mut s, |s| s.live_gain(&ids[0]) == Some(0.735));
        assert_eq!(s.desk_read("percent-level-0"), json!(73.5));
        assert_eq!(s.desk_read("percent-level-2"), json!(100.));
        assert!(s.desk_write("percent-Gain", json!(101)).is_err());
        s.desk_action("restoregain:0").unwrap();
        wait_playback(&mut s, |s| s.live_gain(&ids[0]).is_none());
        assert!(s.mixed("Gain"));
        s.bump("slider:op:level-0", 1.);
        assert_eq!(s.desk_read("level-0"), json!(1.));
        s.desk_action("restoregain:group").unwrap();
        wait_playback(&mut s, |s| s.rig.performance["gains"] == json!({}));
        assert_eq!(s.doc.authored().unwrap(), original);
        assert_eq!(s.undo.len(), depth);
        assert!(s.doc.show.gains.is_empty());
        assert_eq!(s.doc.show.manual, manual);
        assert!(!s.doc.project.output.enabled);
    }
    #[test]
    fn live_cues_and_interruptions_leave_draft_and_history_unchanged() {
        let mut s = patch();
        s.desk_action("all").unwrap();
        s.desk_write("Fade", json!(1.)).unwrap();
        s.desk_action("color:ff6259").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("color:57a9ff").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("tab:4").unwrap();
        let original = s.doc.authored().unwrap();
        let depth = s.undo.len();
        for (action, want) in [("go", 0), ("go", 1), ("back", 0), ("jump:1", 1)] {
            s.desk_action(action).unwrap();
            wait_playback(&mut s, |s| s.playing_index() == Some(want));
        }
        s.desk_action("stopshow").unwrap();
        wait_playback(&mut s, |s| s.rig.performance["show"]["active"] == false);
        s.desk_action("go").unwrap();
        s.desk_write("level-0", json!(0.23)).unwrap();
        wait_playback(&mut s, |s| {
            s.playing_index() == Some(0) && s.rig.performance["gains"] != json!({})
        });
        s.commit(s.doc.clone(), "Checkpoint restored").unwrap();
        wait_playback(&mut s, |s| s.rig.performance["show"]["active"] == false);
        assert_eq!(s.doc.authored().unwrap(), original);
        assert_eq!(s.undo.len(), depth);
        assert_eq!(s.rig.performance["gains"], json!({}));
    }
    fn frame(s: &Studio, m: &mut Mixer) -> Readout {
        let r = m
            .frame(
                Some(Job {
                    project: Some(s.doc.project.clone()),
                    serial: s.serial,
                    watch: s.doc.watch(),
                    ..Default::default()
                }),
                0.,
            )
            .clone();
        assert!(r.message.is_empty(), "{}", r.message);
        r
    }
    #[test]
    fn real_emitter_and_receiver_readouts() {
        let mut s = patch();
        let ids = s.targets();
        for (id, k) in ids.iter().zip(["Light.Emitter", "Light.Receiver"]) {
            let root = node(
                k,
                1,
                if k == "Light.Emitter" {
                    json!({"Range":8.0})
                } else {
                    json!({})
                },
                vec![],
            )
            .unwrap();
            put(
                &mut s.doc,
                id,
                Stack {
                    root,
                    enabled: true,
                    name: "Probe".into(),
                },
            )
            .unwrap();
        }
        s.doc.switch(ids[1].clone(), 0);
        let mut m = Mixer::new(s.doc.project.clone());
        frame(&s, &mut m);
        s.rig = m.frame(None, 0.).clone();
        assert_eq!(s.rig.emitters.len(), 1);
        assert_eq!(s.rig.emitters[0].range, 8.);
        assert!(s.rig.outputs["0/1"].value.unwrap() > 0.);
        assert_eq!(s.receiver_values().len(), 1);
        assert!(s.fixture_peak(1) > 0.);
    }
    #[test]
    fn selection_and_cue_ids_after_removal() {
        let mut s = patch();
        s.desk_action("capture").unwrap();
        s.action("deletefixture");
        assert_eq!(s.targets().len(), 2);
        assert_eq!(s.doc.show.cues[0].items.len(), 2);
        s.desk_action("patch").unwrap();
        assert_eq!(s.doc.show.cues[0].items.len(), 2);
        s.action("undo");
        assert!(!s.targets().is_empty());
    }
    #[test]
    fn patch_program_effect_and_cues() {
        let mut s = patch();
        let mut m = Mixer::new(s.doc.project.clone());
        s.desk.settings["Address"] = json!(2);
        assert!(s.patch_plan().is_err());
        s.desk_action("color:ff6259").unwrap();
        s.desk_write("Intensity", json!(0.8)).unwrap();
        assert!(
            frame(&s, &mut m)
                .samples
                .iter()
                .all(|c| c.x > 0.7 && c.x > c.y)
        );
        s.desk_action("capture").unwrap();
        s.desk_action("pulse").unwrap();
        s.desk_action("capture").unwrap();
        for _ in 0..8 {
            frame(&s, &mut m);
        }
        let r = m.frame(None, 0.);
        assert!(
            (r.samples[0].y - r.samples[1].y).abs() > 0.05,
            "{:?}",
            r.samples
        );
        s.desk_action("go").unwrap();
        frame(&s, &mut m);
        for _ in 0..26 {
            m.frame(None, 0.);
        }
        let a = m.frame(None, 0.).samples.clone();
        s.desk_action("go").unwrap();
        let b = frame(&s, &mut m).samples;
        for (a, b) in a.iter().zip(&b) {
            assert!(a.distance(*b) < 0.1, "{a:?} vs {b:?}");
        }
        assert_eq!(s.doc.show.current, Some(1));
    }
    #[test]
    fn manual_release_after_engine_adoption_does_not_restart_a_transition() {
        let mut s = patch();
        s.desk.settings["Fade"] = json!(0.2);
        s.desk_action("color:ff6259").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("color:57a9ff").unwrap();
        s.desk_action("go").unwrap();
        s.desk_action("color:ffffff").unwrap();
        assert_eq!(s.doc.show.manual.len(), 3);
        let mut m = Mixer::new(s.doc.project.clone());
        frame(&s, &mut m);
        for _ in 0..24 {
            m.frame(None, 0.);
        }
        s.ingest(m.frame(None, 0.).clone());
        s.desk_action("release").unwrap();
        for id in s.targets() {
            let root = &stack(&s.doc, &id).unwrap().root;
            assert_eq!(root.behavior, INT);
            assert_eq!(channel(root, "Color"), json!("#ff6259"));
        }
        assert!(frame(&s, &mut m).fades.is_empty());
    }
    #[test]
    fn partial_look_keeps_running_pulse_and_aim() {
        let mut s = patch();
        s.desk.attributes = true;
        s.desk.settings["Fade"] = json!(0.);
        s.desk.mask = 2;
        s.desk_action("color:ff6259").unwrap();
        s.desk_action("capture").unwrap();
        s.desk_action("pulse").unwrap();
        s.desk_write("Y", json!(0.66)).unwrap();
        s.desk_action("go").unwrap();
        for id in s.targets() {
            let root = &stack(&s.doc, &id).unwrap().root;
            assert_eq!(channel(root, "Color"), json!("#ff6259"));
            assert_eq!(channel(root, "Y"), json!(0.66));
            assert!(root.drivers.contains_key("Value"));
        }
    }
    #[test]
    fn location_copy_and_split_overlap() {
        let mut s = patch();
        s.doc.project.fixtures[2].address = 508;
        s.doc.project.fixtures[2].pixel_positions = vec![[0.; 3]; 5];
        s.desk.settings["Universe"] = json!(1);
        s.desk.settings["Address"] = json!(10);
        assert!(s.patch_plan().unwrap_err().contains("Conflict"));
        s.desk.settings["Address"] = json!(11);
        s.desk.settings["Copies"] = json!(true);
        s.desk.settings["Count"] = json!(2);
        let b = s.patch_plan().unwrap();
        assert_eq!(b[3].address, 32);
        assert_ne!(b[3].groups, b[0].groups);
        s.desk.settings["Address"] = json!(511);
        s.desk.settings["Split"] = json!(true);
        assert_eq!(s.patch_plan().unwrap()[1].address, 2);
    }
    #[test]
    fn patch_bounds_respect_model_footprints_and_universes() {
        let mut s = patch();
        s.desk_action("model:rgbw").unwrap();
        s.desk.settings["Address"] = json!(501);
        let batch = s.patch_plan().unwrap();
        assert_eq!(batch.last().unwrap().address, 509);
        s.desk.settings["Address"] = json!(502);
        assert!(s.patch_plan().is_err());
        s.desk.settings["Address"] = json!(9);
        assert!(s.patch_plan().is_err());
        s.desk.settings["Universe"] = json!(1);
        assert!(s.patch_plan().is_ok());
    }
}
