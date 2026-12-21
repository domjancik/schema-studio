//! Local Block workspaces. Only the guide host can copy a result to a document.
use crate::*;
use ui_core::workspace::{Session, Workspace};
mod panel;
#[cfg(test)]
mod tests;

const LFO: &str = "Create.Value.LFO";
const RGB: &str = "Create.Color";
const DIMMER: &str = "Modify.Color.Dim";
const VALUE: &str = "Create.Value";
const FIXTURE: &str = "example";

#[derive(Copy, Clone)]
enum Recipe {
    Source,
    Wave,
    Invert,
    Color,
    Pair,
    Palette,
    Pulse,
    Mixed,
}

// Explicit examples only. No scene actions, file, device, network, or project references.
fn recipe(key: &str) -> Option<Recipe> {
    use Recipe::*;
    Some(match key {
        LFO
        | RGB
        | VALUE
        | "Create.Color.Grayscale"
        | "Create.Value.Random"
        | "Create.Color.Pixel.Rainbow" => Source,
        "Modify.Value.Invert" => Invert,
        "Modify.Value.MapTo"
        | "Modify.Value.MapFromTo"
        | "Modify.Value.Clamp"
        | "Modify.Value.Steps"
        | "Modify.Value.Wave"
        | "Modify.Value.Integrate"
        | "Modify.Value.Smooth"
        | "Modify.Value.Damper"
        | "Modify.Value.AttackDecay"
        | "Modify.Value.Edge.Rising"
        | "Modify.Value.Edge.Falling"
        | "Convert.Value.ToColor"
        | "Convert.Value.ToSpeed"
        | "Convert.Value.ToDuration"
        | "Filter.Manual"
        | "Modify.SampleAndHold" => Wave,
        "Combine.Add" | "Combine.Multiply" | "Combine.Value.Compare" | "Combine.Value.Boolean" => {
            Pair
        }
        "Combine.Color.Mix"
        | select_block::SELECT
        | "Combine.Color.Max"
        | "Combine.Color.Distance" => Palette,
        "Modify.Color.Invert"
        | "Modify.Color.Complement"
        | "Modify.Color.Hue.Rotate"
        | "Modify.Color.Saturation.Set"
        | "Modify.Color.Clamp" => Color,
        DIMMER => Pulse,
        LOOK_MODIFIER | "Combine.Merge" => Mixed,
        _ => return None,
    })
}
pub(crate) fn supported(key: &str) -> bool {
    recipe(key).is_some()
}
fn example(key: &str) -> Result<Stack, String> {
    let make = |kind: &str, id: u64, props: Value| -> Result<Node, String> {
        let mut n = scenic::new_node(kind, id)?;
        if let Value::Object(map) = props {
            n.properties.extend(map)
        }
        Ok(n)
    };
    let color = |id| make(RGB, id, json!({"Color":"#72dec2"}));
    let wave = |id| make(LFO, id, json!({"Type":2,"Period":2.0}));
    let constant = |id, v| make(VALUE, id, json!({"Value":v}));
    let mut root = match key {
        select_block::SELECT => make(key,1,json!({"Mode":10,"Fader":0.5}))?,
        LFO => wave(1)?,
        RGB => color(1)?,
        VALUE => constant(1, 0.5)?,
        "Modify.Value.MapTo" | "Modify.Value.Clamp" => {
            make(key, 1, json!({"Minimum":0.2,"Maximum":0.8}))?
        }
        _ => scenic::new_node(key, 1)?,
    };
    use Recipe::*;
    root.children = match recipe(key).ok_or("No local example for this Block")? {
        Source => vec![],
        Wave => vec![wave(2)?],
        Invert => vec![constant(2, 0.25)?],
        Pair => vec![wave(2)?, constant(3, 0.5)?],
        Color => vec![color(2)?],
        Mixed => {
            if key == LOOK_MODIFIER {
                let mut source = color(2)?;
                source.children.push(constant(3, 0.75)?);
                vec![source]
            } else {
                vec![color(2)?, wave(3)?]
            }
        }
        Palette => vec![color(2)?, make(RGB, 3, json!({"Color":"#ff8067"}))?],
        Pulse => {
            root.drivers.insert("Value".into(), wave(3)?);
            root.driver_ranges.insert("Value".into(), [0.1, 1.]);
            vec![color(2)?]
        }
    };
    Ok(Stack {
        name: format!("{} example", title(key)),
        enabled: true,
        root,
    })
}

enum Edit {
    Select(u64),
    Set(String, Value),
    Bypass,
    Driver(bool),
}
struct Sandbox {
    engine: EngineSession,
    revision: u64,
    stack: Stack,
    selected: u64,
    detached: Option<(Node, [f64; 2])>,
    outputs: BTreeMap<u64, signals::Output>,
}
impl Sandbox {
    fn new(stack: Stack) -> Result<Self, String> {
        let project: Project = serde_json::from_value(json!({
            "version":2,"name":"Local example","fixtures":[{"id":FIXTURE,"name":"Example",
            "position":[0.,0.,0.],"model":"rgb","groups":[],"universe":0,"address":1,"dimmer":1.}],
            "content":{(FIXTURE):[stack,null,null]},
            "output":{"enabled":false,"target":"127.0.0.1:6454","fps":40}
        }))
        .map_err(|e| e.to_string())?;
        Ok(Self {
            engine: EngineSession::new(project)?,
            revision: 0,
            selected: stack.root.id,
            stack,
            detached: None,
            outputs: Default::default(),
        })
    }
    fn node(&self) -> &Node {
        self.stack
            .root
            .find(self.selected)
            .unwrap_or(&self.stack.root)
    }
    fn field<'a>(&self, key: &'a str) -> Option<&'a str> {
        let (id, name) = key.split_once(':')?;
        (id.parse::<u64>().ok()? == self.selected).then_some(name)
    }
    fn read(&self, key: &str) -> Option<Value> {
        let name = self.field(key)?;
        if let Some(i) = endpoint(name) {
            return Some(json!(self.node().driver_ranges.get("Value")?[i]));
        }
        self.node().properties.get(name).cloned()
    }
    fn options(&self, name: &str) -> Option<&'static Vec<Value>> {
        scenic::catalog()
            .iter()
            .find(|b| b.key == self.node().behavior)?
            .info
            .get("options")?
            .get(name)?
            .as_array()
    }
    fn integer(&self, name: &str) -> bool {
        scenic::catalog()
            .iter()
            .find(|b| b.key == self.node().behavior)
            .is_some_and(|b| {
                b.info
                    .get("parameter_types")
                    .is_some_and(|p| p[name] == "Int32")
            })
    }
    fn range(&self, name: &str, x: f64) -> [f64; 2] {
        match name {
            "Period" => [0.1, 10.],
            "Count" => [1., 32.],
            _ => Studio::property_range(&self.node().behavior, &format!("prop:{name}"), x),
        }
    }
    fn set(&self, key: &str, value: Value) -> Result<Command, String> {
        let name = self.field(key).ok_or("Selection changed")?;
        let old = self.read(key).ok_or("Parameter unavailable")?;
        let node = self.selected;
        let fixture = FIXTURE.to_owned();
        if let Some(i) = endpoint(name) {
            let mut range = self.node().driver_ranges["Value"];
            range[i] = value.as_f64().ok_or("Enter a number")?;
            return Ok(Command::SetDriverRange {
                fixture,
                layer: 0,
                node,
                key: "Value".into(),
                range,
            });
        }
        let value = if let Some(opts) = self.options(name) {
            let i = value.as_u64().ok_or("Choose an option")?;
            if i >= opts.len() as u64 {
                return Err("Unknown option".into());
            }
            json!(i)
        } else if old.is_number() {
            let v = value.as_f64().ok_or("Enter a number")?;
            if name == "Period" && v <= 0. {
                return Err("Use a positive period".into());
            }
            if self.integer(name) {
                json!(v.round() as i64)
            } else {
                json!(v)
            }
        } else if old.is_boolean() && value.is_boolean() {
            value
        } else if old.as_str().is_some_and(|s| s.starts_with('#')) {
            let s = value.as_str().unwrap_or_default();
            if !s.starts_with('#')
                || !matches!(s.len(), 7 | 9)
                || !s[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Use #RRGGBB or #RRGGBBAA".into());
            }
            value
        } else {
            return Err("Parameter unavailable".into());
        };
        Ok(Command::SetProperty {
            fixture,
            layer: 0,
            node,
            key: name.into(),
            value,
        })
    }
}
fn endpoint(name: &str) -> Option<usize> {
    match name {
        "Low" => Some(0),
        "High" => Some(1),
        _ => None,
    }
}
impl Session for Sandbox {
    type Event = Edit;
    type Export = Stack;
    fn dispatch(&mut self, edit: Edit) -> Result<(), String> {
        let command = match edit {
            Edit::Select(id) => {
                self.selected = self.stack.root.find(id).ok_or("Block unavailable")?.id;
                return Ok(());
            }
            Edit::Set(key, value) => self.set(&key, value)?,
            Edit::Bypass | Edit::Driver(_) => {
                let mut next = self.stack.clone();
                let n = next
                    .root
                    .find_mut(self.selected)
                    .ok_or("Block unavailable")?;
                if let Edit::Driver(on) = edit {
                    if n.behavior != DIMMER {
                        return Err("No Value driver".into());
                    }
                    if on {
                        let (driver, range) = self.detached.clone().ok_or("No detached driver")?;
                        n.drivers.insert("Value".into(), driver);
                        n.driver_ranges.insert("Value".into(), range);
                    } else {
                        let driver = n.drivers.remove("Value").ok_or("No driver")?;
                        self.detached =
                            Some((driver, n.driver_ranges.remove("Value").unwrap_or([0., 1.])));
                    }
                } else {
                    n.bypassed = !n.bypassed
                }
                Command::ApplyContent {
                    entries: vec![schema_rs::model::ContentEntry {
                        fixture: FIXTURE.into(),
                        layer: 0,
                        stack: Some(next),
                    }],
                }
            }
        };
        self.revision = self.engine.playback_edit(command, self.revision)?;
        self.stack = self.engine.publication().project.content[FIXTURE][0]
            .clone()
            .ok_or("Missing example Stack")?;
        Ok(())
    }
    fn advance(&mut self, dt: f64) -> Result<(), String> {
        let frame = self.engine.advance(dt)?;
        self.outputs.clear();
        for (key, bank) in &frame.snapshot.fixtures[0].nodes {
            if let Some(id) = key.strip_prefix("0/").and_then(|k| k.parse().ok()) {
                self.outputs.insert(id, signals::Output::capture(bank));
            }
        }
        Ok(())
    }
    fn export(&self) -> Stack {
        self.stack.clone()
    }
}

#[derive(Clone, Copy)]
enum Panel {
    Stack,
    Output,
    Inspector,
}
type Mini = Workspace<Sandbox, Panel>;
struct Destination {
    fixture: String,
    layer: usize,
    serial: u64,
    selection: u64,
    route: Vec<(u64, String)>,
}
impl Destination {
    fn matches(&self, s: &Studio) -> bool {
        self.serial == s.serial
            && self.fixture == s.doc.fixture
            && self.layer == s.doc.layer
            && self.selection == s.doc.selection
            && self.route == s.doc.route
    }
}
struct Open {
    pane: u32,
    topic: String,
    workspace: Mini,
    review: Option<Destination>,
    error: String,
}
#[derive(Default)]
pub(crate) struct Host {
    next: u64,
    open: Option<Box<Open>>,
}
impl Host {
    fn mount(&mut self, pane: u32, key: &str) -> Result<(), String> {
        let session = Sandbox::new(example(key)?)?;
        self.next += 1;
        let mut workspace = Workspace::new(
            self.next,
            session,
            vec![Panel::Stack, Panel::Output, Panel::Inspector],
            30,
        )
        .allow_export();
        workspace.set_continuous(
            !matches!(
                recipe(key),
                Some(Recipe::Color | Recipe::Invert | Recipe::Palette)
            ) && !matches!(key, VALUE | RGB | "Create.Color.Grayscale" | LOOK_MODIFIER),
        );
        self.open = Some(Box::new(Open {
            pane,
            topic: key.into(),
            workspace,
            review: None,
            error: String::new(),
        }));
        Ok(())
    }
    pub fn retain(&mut self, layout: &Layout) {
        if self
            .open
            .as_ref()
            .is_some_and(|o| layout.kind(o.pane) != Some("Block guide"))
        {
            self.open = None
        }
    }
    pub(crate) fn owns(&self, pane: u32) -> bool {
        self.open.as_ref().is_some_and(|o| o.pane == pane)
    }
    pub(crate) fn close(&mut self) {
        self.open = None;
    }
    fn target(&self, key: &str) -> Option<&Sandbox> {
        let w = &self.open.as_ref()?.workspace;
        w.route(key)?;
        Some(w.session())
    }
    pub fn read(&self, key: &str) -> Value {
        self.target(key)
            .and_then(|s| s.read(key.split_once(':')?.1))
            .unwrap_or_default()
    }
    pub fn range(&self, key: &str, x: f64) -> [f64; 2] {
        self.target(key)
            .and_then(|s| Some(s.range(s.field(key.split_once(':')?.1)?, x)))
            .unwrap_or([0., 1.])
    }
    pub fn write(&mut self, key: &str, v: Value) -> Result<(), String> {
        let o = self.open.as_mut().ok_or("Example closed")?;
        let field = o.workspace.route(key).ok_or("Example changed")?;
        o.review = None;
        o.workspace.dispatch(Edit::Set(field.into(), v))
    }
}

impl Studio {
    pub(crate) fn example_action(&mut self, key: &str) -> Result<(), String> {
        if let Some(start) = key.strip_prefix("run:") {
            let (pane, topic) = start.split_once(':').ok_or("Missing example")?;
            let pane = pane.parse().map_err(|_| "Missing guide")?;
            if self.layout.kind(pane) != Some("Block guide") {
                return Err("Guide closed".into());
            }
            self.nav.guide.host.mount(pane, topic)?;
            self.nav.focus = pane;
            self.nav.guide.key = topic.into();
            self.focus = format!("example:{}:select:1", self.nav.guide.host.next);
            self.scroll.insert(pane, 0.);
            return Ok(());
        }
        let host = &mut self.nav.guide.host;
        let o = host.open.as_mut().ok_or("Example closed")?;
        let w = &mut o.workspace;
        let action = w.route(key).ok_or("Example changed")?;
        match action {
            "stop" => host.open = None,
            "reset" => {
                let (pane, topic) = (o.pane, o.topic.clone());
                host.mount(pane, &topic)?;
                self.focus = format!("example:{}:select:1", host.next);
            }
            "pause" => w.pause(!w.paused()),
            "cancel" => o.review = None,
            "review" => {
                if self.node.previewing() {
                    return Err("End installation preview before inserting a local example".into());
                }
                self.scroll.insert(o.pane, 0.);
                o.review = Some(Destination {
                    fixture: self.doc.fixture.clone(),
                    serial: self.serial,
                    layer: self.doc.layer,
                    selection: self.doc.selection,
                    route: self.doc.route.clone(),
                });
            }
            "insert" | "layer" => {
                let target = o.review.take().ok_or("Review the destination first")?;
                let mut stack = w.export().ok_or("Read-only workspace")?;
                if !target.matches(self) || self.node.previewing() || self.preview {
                    return Err("Destination changed · review again".into());
                }
                let layer = action == "layer";
                self.edit("Inserted example Stack", move |d| {
                    if layer {
                        let layers = d.layers_mut();
                        if layers.len() >= 32 {
                            return Err("Layer limit reached".into());
                        }
                        layers.push(Some(stack));
                        d.layer = layers.len() - 1;
                        d.route.clear();
                        d.selection = 1;
                    } else {
                        stack.root.reidentify(&mut d.fresh());
                        d.insert(
                            stack.root,
                            Slot {
                                owner: d.selection,
                                index: usize::MAX,
                                wrap: false,
                            },
                        )?;
                    }
                    Ok(())
                })?;
                self.layer_pages.clear();
                self.show_quick(false);
                if layer {
                    self.pan = P::ZERO;
                    self.other_view.0 = P::ZERO;
                    self.folded.clear()
                }
                self.nav.guide.host.open = None;
            }
            _ => {
                let event = match action {
                    "bypass" => Edit::Bypass,
                    "driver" => Edit::Driver(!w.session().node().drivers.contains_key("Value")),
                    _ if action.starts_with("select:") => {
                        Edit::Select(action[7..].parse().map_err(|_| "Missing Block")?)
                    }
                    _ if action.starts_with("next:") => {
                        let field = &action[5..];
                        let s = w.session();
                        let options = s
                            .field(field)
                            .and_then(|name| s.options(name))
                            .filter(|opts| !opts.is_empty())
                            .ok_or("No options")?;
                        let i = s.read(field).and_then(|v| v.as_u64()).unwrap_or_default();
                        Edit::Set(field.into(), json!((i + 1) % options.len() as u64))
                    }
                    _ => return Err("Unknown workspace action".into()),
                };
                o.review = None;
                w.dispatch(event)?
            }
        }
        Ok(())
    }
}
