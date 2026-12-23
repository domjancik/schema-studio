use crate::*;
#[derive(Clone)]
pub struct Drag {
    pub pane: u32,
    pub layer_source: Option<crate::layers::LayerSource>,
    pub range_track: bool,
    pub encoder: Option<ui_core::precision::Encoder>,
    range_endpoint: bool,
    pub key: String,
    pub start: P,
    pub r: Box2,
    pub pan: P,
    pub map_pan: P,
    pub cam: Camera,
    pub layout: Layout,
    pub value: f64,
    pub change: f64,
    pub moved: bool,
    pub slot: Option<Target>,
    pub snapped_at: f32,
    pub tilt: f32,
    pub bounds: [f64; 2],
    pub preview: Option<Node>,
    pub blocked: Option<String>,
}
pub struct Field {
    pub color: Option<color_picker::Draft>,
    pub editor: crate::text_edit::Editor,
    pub key: String,
    pub name: String,
    pub text: String,
}
pub struct Popup {
    pub help: Option<help::Topic>,
    pub pos: P,
    pub rows: Vec<(String, String)>,
}
impl Popup {
    pub fn new(pos: P, rows: Vec<(String, String)>) -> Self {
        Self {
            pos,
            rows,
            help: None,
        }
    }
}
// Focus identifies an action by key. A second button for the same action
// must not restart traversal midway through the list.
fn step_focus<'a>(
    keys: impl Iterator<Item = &'a str>,
    current: &str,
    reverse: bool,
) -> Option<&'a str> {
    let mut seen = BTreeSet::new();
    let keys: Vec<_> = keys.filter(|key| seen.insert(*key)).collect();
    let n = keys.len();
    if n == 0 {
        return None;
    }
    let pos = keys.iter().position(|&key| key == current);
    let index = if reverse {
        pos.unwrap_or(0).checked_sub(1).unwrap_or(n - 1)
    } else {
        pos.map_or(0, |i| (i + 1) % n)
    };
    Some(keys[index])
}
#[cfg(test)]
mod focus_tests {
    use super::*;

    #[test]
    fn tab_and_shift_tab_visit_each_action_once_and_wrap_both_ways() {
        let mut s = Studio::new();
        let tab = |s: &mut Studio, reverse| s.key_event("tab", false, reverse, false, false);
        tab(&mut s, true);
        assert!(s.focus.is_empty());
        for key in [
            "body", "a", "bar:1", "b", "pan", "a", "orbit", "c", "map", "",
        ] {
            s.canvas.hit(rect(10., 10., 20., 20.), key, key);
        }
        for (reverse, expected) in [
            (true, "c"),
            (false, "a"),
            (false, "b"),
            (false, "c"),
            (false, "a"),
            (true, "c"),
            (true, "b"),
            (true, "a"),
        ] {
            tab(&mut s, reverse);
            assert_eq!(s.focus, expected);
        }
        s.popup = Some(Popup {
            help: None,
            pos: P::ZERO,
            rows: vec![("one".into(), "One".into()), ("two".into(), "Two".into())],
        });
        for (reverse, expected) in [
            (true, "menu:two"),
            (true, "menu:one"),
            (true, "menu:two"),
            (false, "menu:one"),
        ] {
            tab(&mut s, reverse);
            assert_eq!(s.focus, expected);
        }
    }
}

fn num(t: &str) -> u64 {
    t.parse().unwrap_or(0)
}
pub fn prop(n: &Node, k: &str) -> Value {
    if let Some(i)=crate::drivers::coordinate(n,k) {
        return prop(n,"Coordinates")[i].clone();
    }
    n.properties
        .get(k)
        .cloned()
        .or_else(|| scenic::defaults(&n.behavior).ok()?.remove(k))
        .unwrap_or(Value::Null)
}
impl Studio {
    pub fn binding(&self, k: &str) -> Option<Pin> {
        if let Some(n) = k.strip_prefix("bind:") {
            return self.layout.pins.get(&(num(n) as u32)).cloned();
        }
        let key = k.strip_prefix("prop:")?;
        let node = self.doc.node()?;
        Some(Pin {
            fixture: self.doc.fixture.clone(),
            layer: self.doc.layer,
            id: node.id,
            key: key.into(),
            behavior: node.behavior.clone(),
        })
    }
    pub(crate) fn range_endpoint(&self, key: &str) -> bool {
        let endpoint = |name: &str| matches!(name, "Minimum" | "Maximum" | "Low" | "High");
        match key.split_once(':') {
            Some(("min" | "max", _)) => true,
            Some(("look", k)) => k.starts_with("from:") || k.starts_with("to:"),
            Some(("prop" | "sample", k)) => endpoint(k.rsplit(':').next().unwrap_or(k)),
            Some(("bind", _)) => self.binding(key).is_some_and(|pin| endpoint(&pin.key)),
            _ => false,
        }
    }
    pub fn range(&self, k: &str, x: f64) -> [f64; 2] {
        if let Some((op, key)) = k.split_once(':') {
            match op {
                "rgb" if key.starts_with("Hue:")=>return [0.,359.],
                "rgb"=>return [0.,255.],
                "choice"=>return [0.,self.choice_options(key).len().saturating_sub(1) as f64],
                "component" if key.ends_with(":prop:Position")=>return [x.min(-12.),x.max(12.)],
                "component" if key.ends_with(":prop:Rotation")=>return [x.min(-1.),x.max(1.)],
                "min" | "max" if let Some(n) = self.doc.node() => return Self::range_domain(n, key),
                "nodeparam" => return self.node.param_range(key, x),
                "sample" => return self.nav.guide.host.range(key, x),
                "pad" => return [0.,1.],
                "nodegain" => return [0., 1.],
                "look" => return self.look_range(key),
                "tx" => return self.transport_range(key),
                "day" => return self.schedule_range(key),
                "dmx" => return self.models_range(key),
                "probe" => return self.probe_range(key),
                "event" => return self.event_range(key),
                "pixel" => return self.pixel_range(key),
                _ => {}
            }
        }
        if let Some(key) = k.strip_prefix("op:") {
            return match key {
                "Period" => [0.1, 20.],
                "Spread" => [0., 8.],
                "Spacing" => [0., 30.],
                "Center" | "Shift" => [-50., 50.],
                "Degrees" | "Yaw" => [-180., 180.],
                "Height" | "Depth" | "X" | "Y" | "Z" => [-12., 12.],
                "Count" => [1., 128.],
                "Universe" => [0., 32767.],
                "Address" => [1., 512.],
                "Fade" | "Follow" => [0., 120.],
                _ => [0., 1.],
            };
        }
        if k.ends_with("fixture:position") {
            return [-12., 12.];
        }
        if k.ends_with("fixture:rotation") {
            return [-3.142, 3.142];
        }
        if let Some(b) = self.binding(k) {
            if let Some(bounds)=b.target(&self.doc).and_then(|n|select_block::bounds(n,&b.key,x)){
                return bounds
            }
            return Self::property_range(&b.behavior, &format!("prop:{}", b.key), x);
        }
        Self::property_range("", k, x)
    }
    pub fn property_range(behavior: &str, k: &str, x: f64) -> [f64; 2] {
        if let Some(prop) = k.strip_prefix("prop:") {
            if let Some(spec) = scenic::catalog().iter().find(|s| s.key == behavior) {
                if let Some(v) = spec.info.get("property_ranges").and_then(|v| v.get(prop)) {
                    if let Ok([a, z]) = serde_json::from_value::<[f64; 2]>(v.clone()) {
                        if z > a {
                            return [a, z];
                        }
                    }
                }
            }
        }
        [
            x.min(0.),
            if k.ends_with("Period") {
                10.
            } else {
                x.max(1.)
            },
        ]
    }
    pub fn menu(&mut self, rows: Vec<(String, String)>) {
        self.popup = Some(Popup::new(self.at, rows))
    }
    fn choices(&mut self, rows: &[(&str, &str)]) {
        let rows = rows.iter();
        #[cfg(target_arch = "wasm32")]
        let rows = rows.filter(|(key, _)| *key != "install" || !crate::host::studioInstalled());
        self.menu(rows.map(|(k, t)| (k.to_string(), t.to_string())).collect())
    }
    pub fn begin(&mut self, key: &str, name: &str, t: String) {
        self.release_audition();
        self.field = Some(Field {
            color: color_picker::Draft::new(key, &t, self.at),
            key: key.into(),
            name: name.into(),
            editor: crate::text_edit::Editor::new(&t, true),
            text: t,
        });
    }
    pub fn read(&self, k: &str) -> Value {
        let (op, x) = k.split_once(':').unwrap_or((k, ""));
        let node = self.doc.node();
        match op {
            "choice" => node.map(|n|prop(n,x)).unwrap_or_default(),
            "rgb" => json!(self.wheel_rgb(k,None).map(|(_,_,x)|x)),
            "caseat" => json!(node.map(|n| select_block::read(n,num(x) as usize)).unwrap_or_default()),
            "guidequery" => json!(self.nav.guide.query),
            "shelf" | "paramname" => json!(""),
            "sample" => self.nav.guide.host.read(x),
            "pad" => self.pad_value(x),
            "nodemark" => json!(""),
            "nodeparam" => self.node.parameter_value(x),
            "nodegain" => json!(self.node.gain_value(x)),
            "nodeurl" => json!(self.node.address),
            "look" => self.look_value(x),
            "op" => self.desk_read(x),
            "mapart" => json!(0.0),
            "mapuniverse" => json!(0),
            "folder" => json!(""),
            "tx" => self.transport_read(x),
            "day" => self.schedule_read(x),
            "dmx" => self.models_read(x),
            "probe" => self.probe_read(x),
            "event" => self.event_read(x),
            "pixel" => self.pixel_read(x),
            "bind" => self
                .layout
                .pins
                .get(&(num(x) as u32))
                .and_then(|p| p.target(&self.doc).map(|n| prop(n, &p.key)))
                .unwrap_or_default(),
            "component" => x
                .split_once(':')
                .and_then(|(i, k)| self.read(k).get(num(i) as usize).cloned())
                .unwrap_or_default(),
            "groupnames" => json!(
                self.doc
                    .fixture_index()
                    .map(|j| &self.doc.project.fixtures[j].groups)
                    .cloned()
                    .unwrap_or_default()
            ),
            "input" => json!({"type":"controller","index":0,"value":0.5}),
            "lease" => {
                json!({"type":"channel_test","owner":"atelier","universe":0,"channels":{"1":255}})
            }
            "clock" => json!({"action":"simulate","owner":"atelier","seconds":64800,"speed":60}),
            "workspace" => json!(self.layout),
            "collection" => json!(self.library),
            "bundle" => self.transfer_bundle().unwrap_or_default(),
            "prop" => node.map(|n| prop(n, x)).unwrap_or_default(),
            "min" | "max" => json!(
                node.and_then(|n| n.driver_ranges.get(x))
                    .copied()
                    .unwrap_or([0., 1.])[usize::from(op == "max")]
            ),
            "fixture" if x == "marker_color" => json!(
                self.doc
                    .fixture_index()
                    .and_then(|i| self.doc.project.fixtures[i].marker_color.as_deref())
                    .unwrap_or_default()
            ),
            "fixture" => self
                .doc
                .fixture_index()
                .map(|i| json!(self.doc.project.fixtures[i])[x].clone())
                .unwrap_or_default(),
            "master" => json!(self.doc.project.dimming.master),
            "name" => json!(self.doc.project.name),
            "target" => json!(self.doc.project.output.target),
            "schedule" => json!(self.doc.project.dimming),
            "models" => json!(self.doc.project.dmx_models),
            "output" => json!(self.doc.project.output),
            "query" => json!(self.browser.filter.query),
            "project" => self.doc.authored().map(|p| json!(p)).unwrap_or_default(),
            "script" => json!(
                self.doc
                    .stack()
                    .and_then(|t| scenic::encode(t).ok())
                    .unwrap_or_default()
            ),
            _ => Value::Null,
        }
    }
    pub fn write(&mut self, k: &str, v: Value) -> Result<(), String> {
        let (op, x) = k.split_once(':').unwrap_or((k, ""));
        match op {
            "choice" => {
                let index=v.as_f64().filter(|i| i.fract()==0. && *i>=0. && *i<self.choice_options(x).len() as f64).ok_or("Choose an available option")? as usize;
                if self.read(k).as_f64()==Some(index as f64) {return Ok(())}
                return self.execute(&format!("option:{index}:prop:{x}"),None)
            }
            "rgb" => {
                let max=if x.starts_with("Hue:"){359.}else{255.};
                let x=v.as_f64().filter(|x|(0.0..=max).contains(x)).ok_or("Channel out of range")?;
                let (property,color,_)=self.wheel_rgb(k,Some(x)).ok_or("Choose a color first")?;
                return self.write(&property,json!(color));
            }
            "caseat" => return self.write_case(x.parse().map_err(|_|"Invalid input")?,v),
            "paramname" => return self.change_parameter(v.as_str().ok_or("Enter a parameter name")?,true),
            "shelf" => return self.name_group(x,v.as_str().ok_or("Enter a group name")?),
            "fixture" if matches!(x, "address" | "universe") => {
                let number = serde_json::from_value(v).map_err(|_| "Enter a whole number")?;
                return self.edit_patch("Fixture address", |f| {
                    if x == "address" {
                        f.address = number
                    } else {
                        f.universe = number
                    }
                });
            }
            "guidequery" => return self.guide_search(v.as_str().unwrap_or("")),
            "sample" => return self.nav.guide.host.write(x, v),
            "pad" => return self.pad_write(x,v),
            "nodemark" => return self.node_name(v.as_str().unwrap_or("")),
            "nodeparam" => return self.node.queue_parameter(x, v),
            "nodegain" => return self.node.queue_gain(x, v.as_f64().ok_or("Enter a gain")?),
            "nodeurl" => return self.node.configure(v.as_str().unwrap_or("")),
            "look" => return self.write_look(x, v),
            "mapart" => return self.art_value(x, v),
            "mapuniverse" => return self.write_universe(v),
            #[cfg(not(target_arch="wasm32"))]
            "folder" => return self.folder_path(x,v.as_str().unwrap_or("")),
            "tx" => return self.transport_write(x, v),
            "day" => return self.schedule_write(x, v),
            "dmx" => return self.models_write(x, v),
            "probe" => return self.probe_write(x, v),
            "event" => return self.event_write(x, v),
            "pixel" => return self.pixel_write(x, v),
            _ => {}
        }
        if op == "op" {
            return self.desk_write(x, v);
        }
        if k == "prop:Effect" {
            let d = &self.doc;
            return self.command_edit(
                d.clone(),
                "Effect changed",
                Command::SetWledEffect {
                    fixture: d.fixture.clone(),
                    layer: d.layer,
                    node: d.selection,
                    effect: v.as_str().ok_or("Enter effect name")?.into(),
                },
            );
        }
        if op == "groupnames" {
            return self.write("fixture:groups", v);
        }
        if op == "component" {
            let (i, source) = x.split_once(':').ok_or("No vector")?;
            let mut data = self.read(source);
            let i = num(i) as usize;
            if !v.is_number() || data.get(i).is_none() {
                return Err("Enter component number".into());
            }
            data[i] = v;
            return self.write(source, data);
        }
        if matches!(op, "input" | "lease" | "clock") {
            self.signal(v);
            return Ok(());
        }
        if op == "bundle" {
            let mut b: schema_rs::bundle::Bundle =
                serde_json::from_value(v).map_err(|e| e.to_string())?;
            b.project.output.enabled = false;
            map_art::check_images(&b.project)?;
            let mut d = Doc::new(b.project.clone());
            b.project = seed();
            d.extras = Some(serde_json::to_string(&b).unwrap());
            if self.review_patch(&d, "Import bundle", true)? {
                return Ok(());
            }
            crate::bridge::bundled(d.project.clone(), d.extras.as_deref())?;
            return self.commit(d, "Bundle loaded");
        }
        if op == "project" {
            let p = serde_json::from_value(v).map_err(|e| e.to_string())?;
            map_art::check_images(&p)?;
            let mut d = Doc::new(p);
            d.project.output.enabled = false;
            if self.review_patch(&d, "Import project", true)? {
                return Ok(());
            }
            return self.commit(d, "Import project");
        }
        if op == "workspace" {
            let mut layout: Layout = serde_json::from_value(v).map_err(|e| e.to_string())?;
            layout.upgrade_bindings(&self.doc.project);
            layout.check()?;
            self.layout = layout;
            return Ok(());
        }
        if op == "collection" {
            self.library = serde_json::from_value(v).map_err(|e| e.to_string())?;
            self.library_changed();
            return Ok(());
        }
        if op == "bind" {
            let b = self
                .layout
                .pins
                .get(&(num(x) as u32))
                .ok_or("Pin missing")?
                .clone();
            return self.edit(&format!("{}  ·  {}", title(&b.behavior), b.key), |d| {
                b.write(d, v)
            });
        }
        if op == "query" {
            self.browser.filter.query = v.as_str().unwrap_or("").into();
            self.refresh_library();
            return Ok(());
        }
        if op == "checkpoint" {
            return self.checkpoint_local(v.as_str().unwrap_or("Snapshot"));
        }
        let change = match op {
            "prop" | "min" | "max" => {
                let field = match op {
                    "min" => " from",
                    "max" => " to",
                    _ => "",
                };
                format!(
                    "{}  ·  {x}{field}",
                    self.doc
                        .node()
                        .map_or_else(|| "Block".into(), |n| title(&n.behavior))
                )
            }
            "fixture" => format!(
                "{}  ·  {}",
                self.doc
                    .fixture_index()
                    .map_or("Fixture", |i| self.doc.project.fixtures[i].name.as_str()),
                x.replace('_', " ")
            ),
            "master" => "Master level".into(),
            "name" => "Rename project".into(),
            "script" => "Edit ScenicScript".into(),
            _ => format!("Edit {op}"),
        };
        self.edit(&change, |d| {
            match op {
                "prop" if x.starts_with("param.") => d.write_parameter(x,v)?,
                "prop" => {
                    d.selected()
                        .ok_or("Select a Block")?
                        .properties
                        .insert(x.into(), v);
                }
                "min" | "max" => {
                    d.selected()
                        .ok_or("Select a Block")?
                        .driver_ranges
                        .entry(x.into())
                        .or_insert([0., 1.])[usize::from(op == "max")] =
                        v.as_f64().ok_or("Enter a number")?
                }
                "fixture" => {
                    let i = d.fixture_index().ok_or("Select a fixture")?;
                    let mut f = json!(d.project.fixtures[i]);
                    f[x] = if x == "marker_color" && v == "" {
                        Value::Null
                    } else {
                        v
                    };
                    d.project.fixtures[i] = serde_json::from_value(f).map_err(|e| e.to_string())?
                }
                "name" => d.project.name = v.as_str().unwrap_or("").into(),
                "master" => {
                    d.project.dimming.master = v.as_f64().ok_or("Enter a number")?.clamp(0., 1.)
                }
                "schedule" => {
                    d.project.dimming = serde_json::from_value(v).map_err(|e| e.to_string())?
                }
                "output" => {
                    d.project.output = serde_json::from_value(v).map_err(|e| e.to_string())?
                }
                "models" => {
                    d.project.dmx_models = serde_json::from_value(v).map_err(|e| e.to_string())?
                }
                "target" => d.project.output.target = v.as_str().unwrap_or("").into(),
                "script" => {
                    let stack = scenic::parse(v.as_str().ok_or("Enter ScenicScript")?)?;
                    let l = d.layer;
                    d.layers_mut()[l] = Some(stack);
                    d.route.clear()
                }
                _ => return Err("Unavailable property".into()),
            }
            Ok(())
        })
    }
    pub fn action(&mut self, k: &str) {
        self.action_from(k, None)
    }
    pub(crate) fn action_from(&mut self, k: &str, source: Option<Launch>) {
        let track = !self.desk.open
            && !phone::compact(self.size)
            && matches!(
                k.split(':').next().unwrap_or(""),
                "fixturepick"
                    | "director"
                    | "block"
                    | "stacklayer"
                    | "layer"
                    | "outer"
                    | "destination"
                    | "open"
                    | "led"
                    | "mapping"
                    | "drive"
            );
        let prev = track.then(|| self.location());
        if let Err(e) = self.execute(k, source) {
            self.say(e)
        } else if let Some(loc) = prev {
            self.nav.trail.visit(loc);
        }
    }
    fn execute(&mut self, k: &str, source: Option<Launch>) -> Result<(), String> {
        if self.desk.open && self.desk.locked && matches!(k, "load" | "undo" | "redo") {
            return Err("Unlock Perform to change show structure".into());
        }
        let (op, x) = k.split_once(':').unwrap_or((k, ""));
        let i = num(x) as usize;
        let id = self.doc.selection;
        match op {
            "dial" => return self.dial_action(x),
            "guide" => self.open_guide(x, source)?,
            "example" => self.example_action(x)?,
            "page" => self.page_action(x)?,
            "flash" => self.say("Hold to flash · release to restore"),
            "contextedit" => self.adapt_edit()?,
            "keymove" | "keystack" | "keyinsert" | "keywrap" => self.stack_key_action(op)?,
            "nextpane" | "prevpane" => self.cycle_panel(op == "prevpane"),
            "usepatchoffset" => self.write("fixture:setup_channel", Value::Null)?,
            "arrangeopen" => {
                self.nav.focus = i as u32;
                self.arrange_menu()?
            }
            "arrange" if x.is_empty() => self.arrange_menu()?,
            "arrange" => self.begin_arrange(x)?,
            #[cfg(not(target_arch="wasm32"))]
            "share" => self.share_action(x)?,
            "node" => {
                if let Err(e) = self.node_action(x) {
                    self.node.notice = e.clone();
                    return Err(e);
                }
            }
            "selection" => self.selection_action(x, source)?,
            "keep" => {
                self.nav.windows.keep(i as u32);
                self.say("Kept in workspace");
            }
            "nav" => self.navigate(x == "forward"),
            "refs" => self.open_reference(x)?,
            "ref" => self.reference_action(x)?,
            #[cfg(target_arch = "wasm32")]
            "install" => crate::host::installStudio(),
            "display" => self.display_action(x),
            "cmd" => self.palette_action(x),
            "palette" => self.open_palette(false),
            "bindings" => self.open_palette(true),
            "showtab" if i < 5 => {
                if !self.desk.open {
                    self.desk_action("open")?;
                }
                self.desk_action(&format!("tab:{i}"))?
            }
            "op" => self.desk_action(x)?,
            "expose" => self.expose_look(x)?,
            "look" => self.look_action(x)?,
            "usesource" => self.edit("Linked layer source", |d| d.use_source(i))?,
            "art" => self.image_action(x)?,
            "maptool" => self.map_tool(x)?,
            "artmove" | "mapsweep" => {}
            "place" => self.place_action(x)?,
            "tx" => self.transport_action(x)?,
            "day" => self.schedule_action(x)?,
            "dmx" => self.models_action(x)?,
            "probe" => self.probe_action(x)?,
            "event" => self.event_action(x)?,
            "led" => {
                if self.doc.fixture_index().is_none() {
                    return Err("Select a fixture first".into());
                }
                self.pixel_action("design")?;
                self.show_from("Pixel map", source);
            }
            "pixel" => self.pixel_action(x)?,
            "fixturemodel" => self.select_fixture_model(match x {
                "rgb" => "RGB",
                "rgbw" => "RGBW",
                "dimmer" => "Dimmer",
                _ => x,
            })?,
            "pixelpoints" => {
                self.pixel_action("points")?;
                self.show_from("Pixel map", source);
            }
            "modeldetails" => {
                let f = &self.doc.project.fixtures
                    [self.doc.fixture_index().ok_or("Select a fixture")?];
                if let Some(id) = &f.dmx_model {
                    self.models_action(&format!("select:{id}"))?;
                }
                self.show_from("DMX models", source);
            }
            "repatch" => self.resolve_patch(x)?,
            "phonefull" => self.layout.phone.full = !self.layout.phone.full,
            "phonestack" => self.toggle_panel(Some(self.layout.phone_id("Stack")))?,
            "maximize" => self.toggle_panel(None)?,
            "phoneactions" => self.choices(&[
                ("dial:hand", "Handheld mode"),
                ("dial:wheel", "Precision wheel"),
                ("help", "Help"),
                ("open:Node", "Node connection"),
                ("display", "UI scale & quality"),
                #[cfg(target_arch = "wasm32")]
                ("install", "Install Studio"),
                ("op:open", "Show"),
                ("open:Projects", "Projects"),
                ("open:Layers", "Layers"),
                ("pause", if self.paused { "Resume" } else { "Pause" }),
                (
                    "black",
                    if self.node.previewing() {
                        if self.black {
                            "End local blackout"
                        } else {
                            "Local blackout"
                        }
                    } else if self.black {
                        "End blackout"
                    } else {
                        "Blackout"
                    },
                ),
                ("blockmenu", "Block actions"),
                ("fit", "Fit Stack"),
                ("drivers", "Inline drivers"),
                ("reduce", "Reduce motion"),
                ("palette", "Commands"),
            ]),
            "socket" => self.open_picker(k),
            "exchange" => self.open_exchange(if x.is_empty() {
                id
            } else {
                x.parse().map_err(|_| "Choose a Block")?
            })?,
            "quickexchange" => self.open_exchange(x.parse().map_err(|_| "Choose a Block")?)?,
            "pick" if x == "categories" => self.categories(k),
            "pick" if x == "sources" => self.shelf_action("list")?,
            "pick" if x.starts_with("star:") => self.shelf_action(x)?,
            "shelf" => self.shelf_action(x)?,
            "pick" => self.picker_action(x)?,
            "categories" => self.categories(k),
            "tagpage" => self.filter_page(if self.picker.is_some() { "pick:categories" } else { "categories" }, num(x) as usize),
            "category" | "tag" => {
                let apply = |filter: &mut crate::browser::Filter| {
                    if op == "tag" { filter.tag = x.into() } else { filter.category = x.into() }
                };
                if let Some(m) = &mut self.picker {
                    apply(&mut m.filter);
                    m.filter();
                } else {
                    apply(&mut self.browser.filter);
                    self.refresh_library();
                }
            }
            "clearquery" => {
                self.browser.filter.query.clear();
                self.refresh_library();
                self.browser.editing = true;
                self.browser.editor = Default::default();
                self.focus = "field:query".into();
            }
            "field" if x == "query" => {
                if self
                    .maximized_panel()
                    .is_some_and(|id| self.layout.kind(id) != Some("Block library"))
                {
                    self.toggle_panel(None)?;
                }
                if crate::phone::compact(self.size) {
                    if self.layout.phone.panel != "Block library" {
                        self.phone_open("Block library")
                    }
                } else if !self.layout.items.values().any(|v| v == "Block library") {
                    self.show_from("Block library", source);
                }
                self.browser.editing = true;
                self.browser.editor =
                    crate::text_edit::Editor::new(&self.browser.filter.query, true);
                self.focus = k.into();
            }
            "solo" => self.toggle_panel(Some(i as u32))?,
            "pane" => self.pane_menu(i as u32, 4)?,
            "direction" | "placewidget" => self.pane_action(op, x)?,
            "" | "body" => {}
            "goto" => {
                let mut a = x.split(':').map(|x| num(x) as usize);
                let j = a.next().unwrap();
                let l = a.next().unwrap();
                let n = a.next().unwrap() as u64;
                self.doc.switch(self.doc.project.fixtures[j].id.clone(), l);
                self.doc.navigate(n);
                self.publish(false)
            }
            "debug" => {
                if self.output_state().busy() {return Err("Stop output before using debug focus".into())}
                self.debug = !self.debug;
                self.publish(false)
            }
            "channelbank" => {
                let (panel, bank) = x.split_once(':').ok_or("Missing channel bank")?;
                self.channel_banks
                    .insert(num(panel) as u32, num(bank) as usize);
            }
            "controller" => {
                let level = i.min(100) as u8;
                self.signal(json!({"type":"controller","index":0,"value":level as f64/100.}));
                self.test_level = Some(level);
                self.say(format!("Controller 0  ·  {level}% sent"));
            }
            "clocklive" => self.signal(json!({"action":"live","owner":"atelier"})),
            "release" => self.signal(
                json!({"type":"channel_test","owner":"atelier","universe":0,"channels":{}}),
            ),
            "export" => self.export(x)?,
            "import" => self.import(x)?,
            "pin" => {
                let node = self.doc.node().ok_or("Select a Block")?;
                let b = Pin {
                    fixture: self.doc.fixture.clone(),
                    layer: self.doc.layer,
                    id: node.id,
                    key: x.into(),
                    behavior: node.behavior.clone(),
                };
                let id = self.layout.next;
                self.add_float("Control", p(290., 241.), source);
                if self.layout.next != id {
                    self.layout.pins.insert(id, b);
                    if crate::phone::compact(self.size) {
                        self.layout.phone.pin = Some(id);
                        self.phone_open("Control");
                    }
                }
            }
            "widgets" if crate::phone::compact(self.size) => {
                let mut rows: Vec<_> = KINDS
                    .iter()
                    .map(|k| (format!("open:{k}"), k.to_string()))
                    .collect();
                rows.extend(
                    self.layout
                        .pins
                        .iter()
                        .map(|(id, pin)| (format!("phonepin:{id}"), format!("Dial · {}", pin.key))),
                );
                self.menu(rows);
            }
            "phonepin" if self.layout.pins.contains_key(&(i as u32)) => {
                self.layout.phone.pin = Some(i as u32);
                self.phone_open("Control")
            }
            "widgets" => self.menu(crate::menu::widget_rows()),
            "open" => {
                if x == "Node" && !phone::compact(self.size) && self.reuse_widget(x, 0) {
                    return Ok(());
                }
                if x == "Pixel map" && self.doc.fixture_index().is_some() {
                    self.pixel_action("design")?;
                }
                if x == "Fixture setup" {
                    self.selection_ui.adjust = false;
                }
                if x == "Projects" {
                    self.refresh_names()
                }
                self.show_from(x, source)
            }
            "viewpin" | "compare" => {
                self.nav.windows.keep(i as u32);
                self.pin_view(i as u32, op == "compare")?
            }
            "reset" => {
                self.activate_view(0);
                self.nav = Default::default();
                self.layout = Layout::default();
                self.publish(false)
            }
            "close" => {
                if self.layout.remove(i as u32) {
                    if let Some((parent, key)) = self.nav.windows.transient.remove(&(i as u32)) {
                        self.nav.focus = parent;
                        self.focus = key;
                    }
                    if self.active == i as u32 {
                        self.activate_view(0);
                    }
                    if self.layout.views.remove(&(i as u32)).is_some() {
                        self.publish(false);
                    }
                    self.layout.pins.remove(&(i as u32));
                    self.channel_banks.remove(&(i as u32));
                    self.layout.items.remove(&(i as u32));
                }
            }
            "layoutsave" => {
                store(
                    &format!("layout{}", self.layout_slot),
                    Some(&serde_json::to_string(&self.persistent_layout()).unwrap()),
                );
                self.say("Layout saved")
            }
            "layoutload" => {
                let mut loaded: Layout = serde_json::from_str(
                    &store(&format!("layout{}", self.layout_slot), None)
                        .ok_or("No saved layout")?,
                )
                .map_err(|e| e.to_string())?;
                loaded.upgrade_bindings(&self.doc.project);
                loaded.check()?;
                self.activate_view(0);
                self.nav = Default::default();
                self.layout = loaded;
                self.publish(false)
            }
            "save" => self.save()?,
            "saveexport" => self.save_export()?,
            "revisiondetails" => self.revisions.details = !self.revisions.details,
            "load" => self.load()?,
            "projects" => self.project_action(x)?,
            "layoutslot" => self.layout_slot = i,
            "new" => {
                let mut p = seed();
                p.name = "Untitled".into();
                p.fixtures.truncate(1);
                p.content.clear();
                p.content.insert(p.fixtures[0].id.clone(), vec![None; 3]);
                self.commit(Doc::new(p), "Created project")?
            }
            "seed" => self.commit(Doc::new(seed()), "Opened Afterglow")?,
            "undo" => self.history_step(false),
            "redo" => self.history_step(true),
            "pause" => {
                self.paused = !self.paused;
                self.publish(false)
            }
            "black" => {
                self.black = !self.black;
                if self.node.previewing() {
                    self.say("Local blackout only · use node controls for the installation")
                }
                self.publish(false)
            }
            "reference" => {
                self.trace_mode = !self.trace_mode;
                self.spp = 0
            }
            "scene" | "cube" => self.stage_action(x),
            "home" => self.fit_scene(),
            "blockshape" => {
                self.layout.square_blocks = match x {
                    "square" => true,
                    "wide" => false,
                    _ => !self.layout.square_blocks,
                };
            }
            "drivers" => {
                self.inline_drivers = !self.inline_drivers;
                std::mem::swap(&mut self.pan, &mut self.other_view.0);
                std::mem::swap(&mut self.zoom, &mut self.other_view.1);
            }
            "mapping" => {
                let (owner, prop) = x.split_once(':').ok_or("Missing driver property")?;
                self.select_visible(num(owner));
                self.publish(false);
                if self
                    .doc
                    .node()
                    .is_some_and(|n| drivers::grouped(n, prop))
                {
                    return self.drive_parameter(&format!("prop:{prop}"), None);
                }
                self.show_quick(true);
                if let Some(node) = self.doc.node() {
                    let index = crate::inline::mapping_row(node, prop);
                    self.quick.show_row(node.id, index);
                }
            }
            "fit" => {
                self.zoom = 1.;
                self.pan = P::ZERO
            }
            "zoom" => {
                self.zoom =
                    (self.zoom * if x == "in" { 1.12 } else { 0.89 }).clamp(0.18, self.zoom_limit())
            }
            "reduce" => self.reduced = !self.reduced,
            "mode" => match x {
                "branch" => self.single = false,
                "block" => self.single = true,
                _ => (),
            },
            "quick" => match x {
                "prev" => self.quick.turn(false),
                "next" => self.quick.turn(true),
                "close" => self.show_quick(false),
                _ => {
                    if self.quick.enabled && self.quick.bounds.is_some() {
                        self.show_quick(false)
                    } else if self.canvas.quick_anchor.is_some() {
                        self.show_quick(true)
                    } else {
                        self.say("Select a Block with hidden parameters")
                    }
                }
            },
            "inline" if x.is_empty() => {
                let pitch = self.block_size();
                let size = self.grid_cell(self.fit_scale * self.zoom, self.zoom);
                if !crate::inline::room(rect(
                    0.,
                    0.,
                    size.x - crate::block::gutter(size.y, self.zoom),
                    size.y,
                )) || (size.y<136. && self.doc.node().is_some_and(crate::inline::has_range)) {
                    self.inline = true;
                    let z = ((283. / pitch.x).max(1.55) / self.fit_scale).min(self.zoom_limit());
                    let origin = crate::tree::pivot(self.stack_area);
                    let center = self
                        .motions
                        .get(&self.last_stack)
                        .and_then(|m| m.position(self.doc.selection))
                        .map(|a| a.center())
                        .unwrap_or(origin);
                    self.pan = (origin + self.pan - center) * (z / self.zoom);
                    if let Some(root) = self.visible_root() {
                        let span =
                            crate::drivers::Grid::new(root, &self.folded, self.inline_drivers)
                                .span(root);
                        let (w, h) = (span.w, span.h);
                        let wh = p(w, h) * self.grid_cell(self.fit_scale * z, z);
                        let excess =
                            ((wh - self.stack_area.size() + p(22., 62.)) * 0.5).max(P::ZERO);
                        self.pan = self.pan.clamp(-excess, excess) + self.stack_area.center()
                            - origin
                            - p(0., 20.);
                    }
                    self.zoom = z;
                } else {
                    self.inline = !self.inline
                }
            }
            "inline" => {
                let sub = self.inline_action(k)?;
                self.focus = k.into();
                self.execute(&sub, source)?
            }
            "one" => self.single = !self.single,
            "layerpage" => {
                let (pane, first) = x.split_once(':').ok_or("Unknown layer page")?;
                self.layer_pages
                    .insert(num(pane) as u32, num(first) as usize);
            }
            "destination" => {
                if let Some(action) = self.destination_action() {
                    self.execute(&action, source)?;
                }
            }
            "stacklayer" | "layer" => {
                if i == self.doc.layer && op == "stacklayer" && self.doc.route.is_empty() {
                    return Ok(());
                }
                if i >= self.doc.layers().len() && i != 0 {
                    return Err("Layer unavailable".into());
                }
                self.doc.switch(self.doc.fixture.clone(), i);
                self.layer_pages.clear();
                self.folded.clear();
                self.pan = P::ZERO;
                self.other_view.0 = P::ZERO;
                self.show_quick(false);
                self.publish(false);
            }
            "director" => self.open_director()?,
            "fixturepick" if x == DIR => self.open_director()?,
            "fixturepick" => {
                self.activate_view(0);
                self.layer_pages.clear();
                let f: String = x.into();
                if self.multi || self.desk.open && self.desk.multi {
                    if !self.group.insert(f.clone()) {
                        self.group.remove(&f);
                    }
                } else {
                    self.group.clear();
                }
                let f = if self.desk.open && !self.group.is_empty() && !self.group.contains(&f) {
                    self.group.first().unwrap().clone()
                } else {
                    f
                };
                self.doc.switch(f, 0);
                self.folded.clear();
                self.pan = P::ZERO;
                self.publish(false)
            }
            "newfixture" => self.edit("Fixture added", |d| {
                let mut f = seed().fixtures[0].clone();
                let mut n = d.project.fixtures.len() + 1;
                while d
                    .project
                    .fixtures
                    .iter()
                    .any(|f| f.id == format!("fixture-{n}"))
                {
                    n += 1
                }
                f.id = format!("fixture-{n}");
                f.name = format!("Wash {n:02}");
                f.address = (((n - 1) % 160) * 3 + 1) as u16;
                f.universe = ((n - 1) / 160) as u16;
                f.position = [0., 2.5, 0.];
                let key = f.id.clone();
                d.project.fixtures.push(f);
                d.project.content.insert(key.clone(), vec![None; 3]);
                d.switch(key, 0);
                Ok(())
            })?,
            "deletefixture" => self.edit("Fixture removed", |d| {
                let i = d.fixture_index().ok_or("Select a fixture")?;
                d.project.fixtures.remove(i);
                d.project.content.remove(&d.fixture);
                d.show.original.remove(&d.fixture);
                d.show.keep.remove(&d.fixture);
                d.show.managed.remove(&d.fixture);
                d.show.manual.remove(&d.fixture);
                d.show.gains.remove(&d.fixture);
                operator::controls::Control::without(&mut d.show.controls, &d.fixture);
                for cue in &mut d.show.cues {
                    operator::controls::Control::without(&mut cue.controls, &d.fixture);
                    cue.items.remove(&d.fixture);
                }
                Ok(())
            })?,
            "align" => {
                let selected = self.group.clone();
                self.edit("Fixtures aligned", |d| {
                    let mut n = 0;
                    for f in &mut d.project.fixtures {
                        if selected.is_empty() || selected.contains(&f.id) {
                            if x == "snap" {
                                f.position = f.position.map(|k| (k * 2.).round() / 2.)
                            } else if x == "spread" {
                                f.position[0] = n as f64 * 1.3 - 3.5;
                                n += 1
                            } else {
                                f.position[1] = 2.5
                            }
                        }
                    }
                    Ok(())
                })?
            }
            "removelayer" => {
                self.layer_removal_menu(if x.is_empty() { self.doc.layer } else { i })?
            }
            "droplayer" | "emptylayer" => self.remove_layer(x, op == "droplayer")?,
            "addlayer" => {
                self.edit("Layer added", |d| {
                    let layers = d.layers_mut();
                    if layers.len() >= 32 {
                        return Err("Layer limit reached".into());
                    }
                    layers.push(None);
                    d.layer = layers.len() - 1;
                    d.route.clear();
                    d.selection = 0;
                    Ok(())
                })?;
                self.layer_pages.clear();
                self.pan = P::ZERO;
                self.other_view.0 = P::ZERO;
                self.show_quick(false);
                self.folded.clear();
            }
            "plane" => {
                self.map_art.moving = false;
                self.desk.plane = (i as usize).min(2);
                self.map_pan = P::ZERO;
            }
            "gizmo" => {}
            "maphome" => {
                self.map_scale = 32.;
                self.map_pan = P::ZERO;
            }
            "pinhome" => {
                let b = self
                    .layout
                    .pins
                    .get(&(i as u32))
                    .filter(|p| p.target(&self.doc).is_some())
                    .ok_or("Source unavailable")?
                    .clone();
                self.doc.switch(b.fixture, b.layer);
                self.doc.navigate(b.id);
                self.publish(false);
            }
            "preset" => {
                let (amount, k) = x.split_once(':').ok_or("Missing control")?;
                let val = self.read(k).as_f64().ok_or("Number required")?;
                let [lo, hi] = self.range(k, val);
                self.write(
                    k,
                    json!(match amount {
                        "min" => lo,
                        "mid" => (lo + hi) * 0.5,
                        "max" => hi,
                        _ => return Err("Unknown preset".into()),
                    }),
                )?;
            }
            "enable" => self.edit("Layer state", |d| {
                let l = if x.is_empty() { d.layer } else { i };
                let a = d
                    .layers_mut()
                    .get_mut(l)
                    .and_then(Option::as_mut)
                    .ok_or("Empty layer")?;
                a.enabled = !a.enabled;
                Ok(())
            })?,
            "select" | "block" => {
                self.select_visible(i as u64);
                self.publish(false)
            }
            "fold" => {
                if !self.folded.insert(i as u64) {
                    self.folded.remove(&(i as u64));
                }
            }
            "bypass" => self.edit(
                &self.doc.node().map_or_else(
                    || "Bypass".into(),
                    |n| {
                        format!(
                            "{}  ·  {}",
                            title(&n.behavior),
                            if n.bypassed { "Activate" } else { "Bypass" }
                        )
                    },
                ),
                |d| {
                    let n = d.selected().ok_or("Select a Block")?;
                    n.bypassed = !n.bypassed;
                    Ok(())
                },
            )?,
            "outer" | "driverhome" => {
                if let Some((owner, _)) = self.doc.route.pop() {
                    self.doc.selection = owner;
                    if !self.inline_drivers {
                        self.pan = P::ZERO;
                    }
                    self.publish(false)
                }
            }
            "owner" => {
                let (id, key) = x.split_once(':').ok_or("Missing owner")?;
                self.select_visible(num(id));
                self.execute(&format!("drive:{key}"), source)?
            }
            "driversfor" => self.driver_choices(x)?,
            "recipe" => self.use_recipe(x)?,
            "params" => self.script_parameters()?,
            "paramcancel" => {},
            "newparam" => self.begin("paramname","Parameter name · use it directly in Code",String::new()),
            "removeparam" => self.menu(vec![
                (format!("deleteparam:{x}"),format!("Remove {} and its driver",x.trim_start_matches("param."))),
                ("paramcancel".into(),"Cancel".into()),
            ]),
            "deleteparam" => self.change_parameter(x,false)?,
            "drive" | "adddriver" => self.drive_parameter(&format!("prop:{x}"), None)?,
            "pindrive" => self.drive_parameter(&format!("bind:{x}"), None)?,
            "fielddrive" => {
                self.drive_field()?;
                self.release_audition();
            }
            "mapvalue" => self.edit("Map selector input", |d|{
                let n=d.selected().ok_or("Choose a Block")?;
                let key=if x.is_empty() {"Value"} else {x};
                if !select_block::raw(n,key) || !n.drivers.contains_key(key) {return Err("Choose a raw driver input".into())}
                n.driver_ranges.insert(key.into(),[0.,1.]);
                Ok(())
            })?,
            "undrive" | "clear" => self.edit("Mapping changed", |d| {
                if op == "undrive" {
                    return d.detach_driver(x);
                }
                d.selected().ok_or("Select a Block")?.driver_ranges.remove(x);
                Ok(())
            })?,
            "slider" if operator::vertical_gain(k) => {
                return self.execute(&format!("field:op:percent-{}", &x[3..]), source);
            }
            "caseat" => self.edit_case(i as usize)?,
            "rangebar" => self.execute(&format!("field:min:{x}"),source)?,
            "field" | "slider" => {
                let v = self.read(x);
                if matches!(x, "groupnames" | "op:Group")
                    || x.strip_prefix("prop:").is_some_and(|k| {
                        self.doc
                            .node()
                            .and_then(|n| references::label(&self.doc.project, n, k, &v))
                            .is_some()
                    })
                {
                    return self.open_reference(x);
                }
                let text = v
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| v.to_string());
                let label = match x {
                    _ if x.starts_with("rgb:") => x.split(':').nth(1).unwrap_or("Channel"),
                    "guidequery" => "Find Block help",
                    _ if x.starts_with("sample:") => {
                        x.rsplit(':').next().unwrap_or("Example parameter")
                    }
                    "tx:local-fps" => "Local FPS · blank to inherit",
                    "tx:local-target" => "Local target · blank to inherit",
                    "tx:local-device" => "Local USB serial · blank to inherit",
                    "nodeurl" => "Node address",
                    _ if x.starts_with("nodeparam:") => "Live parameter",
                    _ if x.starts_with("nodegain:") => "Live fixture gain",
                    _ if x.starts_with("look:name:") => "Control name",
                    _ if x.starts_with("look:from:") => "Mapped start",
                    _ if x.starts_with("look:to:") => "Mapped end",
                    _ if x.starts_with("look:play:") => "Look control",
                    _ if x.starts_with("bind:") => self
                        .layout
                        .pins
                        .get(&(num(&x[5..]) as u32))
                        .map_or("Parameter", |b| b.key.as_str()),
                    "op:percent-Gain" => "Group gain (%)",
                    _ if x.starts_with("op:percent-level-") => "Fixture gain (%)",
                    "op:Gain" => "Selection gain (0–1)",
                    _ if x.starts_with("op:level-") => "Fixture gain (0–1)",
                    "pixel:count" => "LED count",
                    "pixel:cols" => "Columns",
                    "pixel:rows" => "Rows",
                    "pixel:spacing" => "LED pitch in metres",
                    "pixel:angle" => "Rotation in degrees",
                    "pixel:radius" => "Radius in metres",
                    "pixel:sweep" => "Arc in degrees",
                    "pixel:rise" => "Total rise in metres",
                    "pixel:turns" => "Turns",
                    "output" => "Transport JSON",
                    "models" => "DMX models JSON",
                    "schedule" => "Schedule JSON",
                    "clock" => "Clock command",
                    "lease" => "Channel test JSON",
                    "input" => "Input event JSON",
                    _ => x.split_once(':').map_or(x, |(_, suffix)| suffix),
                }
                .replace('_', " ");
                self.begin(x, &label, text)
            }
            "switch" => self.write(x, json!(!self.read(x).as_bool().unwrap_or(false)))?,
            "switchmode" => self.switch_mode(num(x),true)?,
            "option" => {
                let (index, key) = x.split_once(':').ok_or("Missing option")?;
                if key=="prop:Mode" && self.doc.node().is_some_and(|n|n.behavior==select_block::SWITCH){
                    return self.switch_mode(num(index),false)
                }
                self.write(key, json!(num(index)))?
            }
            "swatch" => {
                let (color, key) = x.split_once(':').ok_or("Missing color")?;
                let color = color_input::normalize(color, self.read(key).as_str().unwrap_or(""))?;
                self.write(key, json!(color))?
            }
            "enum" => {
                if let Some(n) = self.doc.node() {
                    if let Some(v) = scenic::catalog()
                        .iter()
                        .find(|b| b.key == n.behavior)
                        .and_then(|b| b.info.get("options"))
                        .and_then(|m| m[x].as_array())
                    {
                        let mut rows: Vec<_> = v
                            .iter()
                            .enumerate()
                            .take(18)
                            .map(|(j, t)| {
                                (
                                    format!("option:{j}:prop:{x}"),
                                    if n.behavior == crate::layers::ABOVE && x == "Layer" {
                                        self.doc.layer_choice(j)
                                    } else {
                                        t.as_str().unwrap_or("?").into()
                                    },
                                )
                            })
                            .collect();
                        if crate::drivers::eligible(n, x, &prop(n, x)) {
                            let label = if n.drivers.contains_key(x) {
                                "Open driver"
                            } else {
                                "Add driver"
                            };
                            rows.push((format!("drive:{x}"), label.into()));
                        }
                        self.menu(rows)
                    }
                }
            }
            "presets" => {
                let modes=select_block::modes(x).ok_or("No modes")?;
                self.menu(modes.iter().enumerate().map(|(i,label)|
                    (format!("insertmode:{i}:{x}"),format!("{} · {}",title(x),label.as_str().unwrap_or_default()))).collect());
            }
            "add" | "wrap" | "insertmode" => {
                let (key, preset) = if op == "insertmode" {
                    let (mode,key)=x.split_once(':').ok_or("Choose a Mode")?;
                    (key,Some(mode.parse().map_err(|_|"Unknown Mode")?))
                } else {
                    (x,select_block::preset(x,&self.browser.filter.query))
                };
                self.edit("Block inserted", |d| {
                    let n = scenic::new_node(key, d.fresh())?;
                    let slot = Slot {
                        owner: id,
                        index: usize::MAX,
                        wrap: op == "wrap",
                    };
                    d.insert(n, slot)?;
                    select_block::apply(d,preset)
                })?
            }
            "remove" | "cut" => {
                let mut d = self.doc.clone();
                let n = d.detach(id, x == "one")?;
                if op == "cut" {
                    self.clipboard = Some(n)
                }
                self.commit(d, "Block removed")?
            }
            "copy" => {
                self.clipboard = self.doc.node().cloned();
                if x == "one" {
                    if let Some(n) = &mut self.clipboard {
                        n.children.clear()
                    }
                }
                self.say("Copied")
            }
            "paste" | "duplicate" => {
                let mut clip = if op == "paste" {
                    self.clipboard.clone()
                } else {
                    self.doc.node().cloned()
                }
                .ok_or("No Block to paste")?;
                self.edit("Branch copied", |d| {
                    clip.reidentify(&mut d.fresh());
                    let mut slot = Slot {
                        owner: id,
                        index: usize::MAX,
                        wrap: false,
                    };
                    if op == "duplicate" {
                        fn parent(n: &Node, id: u64) -> Option<(u64, usize)> {
                            n.children
                                .iter()
                                .position(|x| x.id == id)
                                .map(|i| (n.id, i + 1))
                                .or_else(|| n.children.iter().find_map(|c| parent(c, id)))
                        }
                        if let Some((p, i)) = d.root().and_then(|n| parent(n, id)) {
                            slot.owner = p;
                            slot.index = i
                        }
                    }
                    d.insert(clip, slot)
                })?
            }
            "more" => {
                self.execute(&format!("block:{i}"), source)?;
                self.execute("blockmenu", source)?
            }
            "blockmenu" => self.choices(&[
                ("guide", "Block help"),
                ("contextedit", "Edit parameters"),
                ("keymove", "Move with keys"),
                ("exchange", "Exchange Block"),
                ("drivers", "Toggle inline drivers"),
                (
                    "blockshape",
                    if self.layout.square_blocks {
                        "Use Wide Blocks"
                    } else {
                        "Use Square Blocks"
                    },
                ),
                ("duplicate", "Duplicate branch"),
                ("copy", "Copy branch"),
                ("copy:one", "Copy Block"),
                ("cut", "Cut branch"),
                ("paste", "Paste input"),
                ("bypass", "Bypass / enable"),
                ("remove:one", "Remove Block"),
                ("remove", "Remove branch"),
            ]),
            "applygroups" => self.open_group_apply(
                if x.is_empty() {
                    None
                } else {
                    Some(x.parse().map_err(|_| "Missing stack")?)
                },
                false,
            )?,
            "savecontent" => {
                self.library
                    .push(self.doc.stack().ok_or("No layer")?.clone());
                self.library_changed();
                self.say("Stack added to Projects")
            }
            "apply" => {
                if self.group.iter().any(|f| f != &self.doc.fixture) {
                    return self.open_group_apply(Some(i), true);
                }
                let item = self.library.get(i).ok_or("Missing stack")?.clone();
                self.edit("Stack applied", |d| {
                    let l = d.layer;
                    d.layers_mut()[l] = Some(item);
                    d.route.clear();
                    Ok(())
                })?
            }
            "checkpoint" => self.begin(
                "checkpoint",
                "Name checkpoint",
                self.doc.project.name.clone(),
            ),
            "restore" => self.restore_local(i)?,
            "recovermark" => {
                if self.node.previewing() {
                    return Err("Stop preview before recovery".into());
                }
                let d = self
                    .legacy_marks
                    .get(i)
                    .ok_or("Recovery copy missing")?
                    .1
                    .clone();
                self.commit(d, "Recovered local copy")?;
            }
            "jump" => {
                for _ in i..self.undo.len() {
                    self.history_step(false)
                }
            }
            "help" => self.open_help(x),
            _ => {}
        }
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.release_audition();
        if self.nav.arrange.is_some() {
            self.arrange_key("escape", false)
        }
        self.selector = None;
        self.map_art.moving = false;
        self.close_palette();
        self.dismiss_picker();
        self.browser.editing = false;
        self.abort_drag();
        self.popup = None;
        if self.repatch.take().is_some() {
            self.say("Patch unchanged");
        }
        self.field = None;
        self.focus.clear()
    }
    pub(crate) fn abort_drag(&mut self) {
        self.stop_color_drag();
        self.release_flash();
        self.stop_carry();
        self.map_selection.cancel();
        self.text_drag = None;
        if let Some(d) = self.drag.take() {
            if d.moved && d.key.starts_with("slider:") {
                if d.key.starts_with("slider:rgb:") {
                    // The wheel only sent transient color samples. No draft to republish.
                    self.release_audition();
                } else if let Some(key) = d.key.strip_prefix("slider:sample:") {
                    let _ = self.nav.guide.host.write(key, json!(d.value));
                } else if !(d.key.starts_with("slider:pad:") ||
                    self.live_mode() && (d.key.starts_with("slider:op:") || d.key.starts_with("slider:look:play:"))) {
                    self.publish(true)
                }
            }
            self.layout = d.layout;
            self.pan = d.pan;
            self.camera = d.cam;
            self.map_pan = d.map_pan;
        }
    }
    pub fn key(&mut self, k: &str, ctrl: bool) {
        self.key_event(k, ctrl, false, false, false)
    }
    pub fn key_event(&mut self, k: &str, ctrl: bool, shift: bool, alt: bool, repeat: bool) {
        if self.live_open() {
            if k=="escape" {self.action("tx:output:cancel");}
            else if k=="tab" || k.starts_with("arrow") {self.navigate_key(k,ctrl,alt,shift);}
            else if !repeat && matches!(k,"enter"|"space")
                && (self.focus.starts_with("tx:output:") || self.focus=="black")
                && self.canvas.hits.iter().any(|h|h.key==self.focus) {
                let key=self.focus.clone();
                self.action(&key);
            }
            return;
        }
        let was_keyboard = self.nav.keyboard;
        self.nav.keyboard = true;
        if self.nav.carry.is_some() {
            self.carry_key(k, shift);
            return;
        }
        if self.nav.arrange.is_some() {
            self.arrange_key(k, shift);
            return;
        }
        if self.selector.is_some() {
            self.reference_key(k, ctrl, shift);
            return;
        }
        if self.palette.is_some() {
            self.palette_key(k, ctrl, shift, alt, repeat);
            return;
        }
        if repeat && matches!(k, "enter" | "escape") {
            return;
        }
        if self.popup.is_some() {
            if k == "escape" {
                if self.repatch.take().is_some() {
                    self.say("Patch unchanged");
                }
                self.popup = None;
                self.focus.clear();
                return;
            }
            if k == "tab" || k == "arrowdown" || k == "arrowup" {
                let rows = &self.popup.as_ref().unwrap().rows;
                if let Some(next) = step_focus(
                    rows.iter().map(|row| row.0.as_str()),
                    self.focus.strip_prefix("menu:").unwrap_or_default(),
                    k == "arrowup" || (k == "tab" && shift),
                ) {
                    self.focus = format!("menu:{next}");
                }
                return;
            }
            if k == "enter"
                && self.popup.as_ref().is_some_and(|m| {
                    m.rows
                        .iter()
                        .any(|r| Some(r.0.as_str()) == self.focus.strip_prefix("menu:"))
                })
            {
                let action = std::mem::take(&mut self.focus);
                self.invoke(&action);
            }
            return;
        }
        if self.field.is_none()
            && !self.desk.open
            && commands::Trigger::chord(k, ctrl, shift, alt)
                .is_some_and(|t| self.bindings.resolve(&t, self.context()) == Some("guide"))
        {
            if !repeat {
                self.nav.keyboard = was_keyboard;
                self.action("guide");
                self.nav.keyboard = true;
            }
            return;
        }
        if self.browser.editing {
            if ctrl
                && let Some(t) = commands::Trigger::chord(k, ctrl, shift, alt)
                && let Some(id @ ("palette" | "bindings")) =
                    self.bindings.resolve(&t, self.context())
            {
                self.action(id);
                return;
            }
            if self.library_key(k, ctrl, shift) {
                return;
            }
        }
        if self.picker.is_some() {
            self.picker_key(if k == "tab" && shift { "arrowup" } else { k }, ctrl, shift);
            return;
        }
        if k == "escape" {
            if self.popup.is_none() && self.field.is_none() && self.drag.is_none() {
                if self.dial_key(k,ctrl,shift,alt){return}
                if self.maximized_panel().is_some()
                    && !self.image_move_mode()
                    && !self.quick.enabled
                    && self.quick.bounds.is_none()
                {
                    self.action("maximize");
                    return;
                }
                if !self.quick.enabled && self.dismiss_window() {
                    return;
                }
                self.show_quick(false);
            }
            self.cancel();
            return;
        }
        if let Some(f) = &mut self.field {
            if f.key == "nodeauth" {
                if k == "enter" {
                    let secret = self.field.take().unwrap().text;
                    self.sign_in(secret);
                } else if !(ctrl && matches!(k, "x" | "c" | "insert") || shift && k == "delete") {
                    f.editor.key(&mut f.text, k, ctrl, shift, 1024, false);
                }
                return;
            }
            let multi = f.multiline();
            if k == "enter" && !(shift && multi) {
                let f = self.field.take().unwrap();
                let old = self.read(&f.key);
                if self.focus.starts_with("inline:")
                    && old.is_number()
                    && f.text.parse::<f64>().map_or(true, |x| !x.is_finite())
                {
                    self.say("Enter a finite number");
                    self.field = Some(f);
                    return;
                }
                let v = if let Some(draft) = &f.color {
                    match draft.value(&f.text) {
                        Ok(value) => json!(value),
                        Err(e) => {
                            self.say(e);
                            self.field = Some(f);
                            return;
                        }
                    }
                } else if f.key.starts_with("pixel:") && old.is_f64() {
                    let Ok(x) = f.text.trim().parse::<f64>() else {
                        self.say("Enter a number");
                        self.field = Some(f);
                        return;
                    };
                    json!(x)
                } else if self.focus.starts_with("inline:") && old.is_number() {
                    json!(f.text.parse::<f64>().unwrap())
                } else if old.is_string() || f.key == "checkpoint" {
                    json!(f.text.clone())
                } else {
                    match serde_json::from_str(&f.text) {
                        Ok(v) => v,
                        Err(e) => {
                            self.say(e.to_string());
                            self.field = Some(f);
                            return;
                        }
                    }
                };
                let pin = f.color.as_ref().filter(|d| d.pinned).map(|d| d.anchor);
                let applied = pin.and_then(|_| v.as_str().map(str::to_owned));
                if let Err(e) = self.write(&f.key, v) {
                    self.say(e);
                    if !self.live_open() {
                        self.field = Some(f)
                    }
                } else {
                    // Publish the edit before removing the overlay so a worker
                    // tick between jobs cannot flash the previous color.
                    self.release_audition();
                    if let (Some(anchor), Some(text)) = (pin, applied) {
                        self.reopen_color(&f.key, &f.name, &text, anchor);
                    }
                }
                return;
            }
            f.editor.key(&mut f.text, k, ctrl, shift, usize::MAX, multi);
            return;
        }
        if self.drag.is_some() {
            return;
        }
        if self.dial_key(k,ctrl,shift,alt) {return}
        if self.keyboard_extras(k, ctrl, shift, alt) {
            return;
        }
        if self.navigate_key(k, ctrl, alt, shift) {
            return;
        }
        if matches!(k, "arrowup" | "arrowdown")
            && operator::vertical_gain(&self.focus)
            && self.canvas.hits.iter().any(|h| h.key == self.focus)
        {
            self.bump(&self.focus.clone(), if k == "arrowup" { 1. } else { -1. });
            return;
        }
        if k == "arrowright" || k == "arrowleft" {
            let key = self.focus.clone();
            self.bump(&key, if k == "arrowleft" { -1. } else { 1. });
            return;
        }
        if k == "tab" {
            self.tab_control(shift);
            return;
        }
        if k == "enter" {
            self.keyboard_activate();
            return;
        }
        if self.desk.open && !ctrl && !alt && !shift && matches!(k, "pageup" | "pagedown") {
            let step = self.desk.controls_box.h * 0.75;
            self.scroll_by(operator::CONTROLS, if k == "pageup" { -step } else { step });
            return;
        }
        if let Some(t) = commands::Trigger::chord(k, ctrl, shift, alt) {
            // A focused embedded editor must never forward destructive shortcuts
            // to a different Stack behind it. Keep global and transport keys.
            if !self.desk.open
                && self.nav.guide.host.owns(self.nav.focus)
                && let Some(id) = self.bindings.resolve(&t, self.context())
                && (matches!(id, "undo" | "redo")
                    || commands::catalog()
                        .iter()
                        .any(|e| e.id == id && matches!(e.group, "Block" | "Layers")))
            {
                self.say("Local example · reset or select the project to edit it");
                return;
            }
            self.trigger(t, repeat)
        }
    }
    pub fn down(&mut self, q: P, right: bool) {
        self.at = q;
        let Some(h) = self.canvas.find(q).cloned() else {
            self.cancel();
            return;
        };
        self.down_hit(q, right, h)
    }
    pub(crate) fn down_hit(&mut self, q: P, right: bool, h: Hit) {
        if self.live_open() {
            if !right && (h.key.starts_with("tx:output:") || h.key=="black") { self.action(&h.key); }
            return;
        }
        self.nav.keyboard = false;
        if self.nav.carry.is_some() {
            self.stop_carry();
            return;
        }
        if self.nav.arrange.is_some() {
            self.arrange_key("escape", false);
            return;
        }
        self.at = q;
        if h.key != "map" || right {
            self.reset_map_tap();
        }
        if !right && self.text_pointer(q, true) {
            return;
        }
        if self.selector.is_some() {
            if h.key.starts_with("ref:") {
                self.focus = h.key.clone();
                self.action(&h.key)
            } else {
                self.cancel()
            }
            return;
        }
        if self.palette.is_some() {
            if let Some(action) = h.key.strip_prefix("cmd:") {
                self.palette_action(action)
            }
            return;
        }
        self.browser.editing = false;
        if (self.repatch.is_some() && h.key == "repatch-body") || h.key == "help-body" {
            return;
        }
        if self.popup.take().is_some() {
            if let Some(k) = h.key.strip_prefix("menu:") {
                self.action(k)
            } else if self.repatch.take().is_some() {
                self.focus.clear();
                self.say("Patch unchanged");
            }
            return;
        }
        if self.picker.is_some() {
            self.focus = h.key.clone();
            if h.key.starts_with("pick:") || h.key.starts_with("socket:") {
                self.action(&h.key);
            } else {
                self.cancel();
            }
            return;
        }
        if self.field.is_some() {
            if matches!(h.key.as_str(),"tx:output:stop"|"black"|"op:black") {
                self.action(&h.key);
                return;
            }
            if h.key.starts_with("fixturepick:") && self.field.as_ref().and_then(|f| f.color.as_ref()).is_some_and(|d|d.pinned) {
                self.pinned_fixture(&h.key);
                return;
            }
            if !right && h.key.starts_with("color:") {
                self.color_press(&h, q);
                return;
            }
            if h.key == "fielddrive" && h.scope == self.active {
                self.action("fielddrive");
            } else if h.key == "done" {
                self.key("enter", false)
            } else if h.key == "quick:close" {
                self.cancel();
                self.show_quick(false);
            } else if h.key == "cancel" {
                self.cancel()
            }
            return;
        }
        let over_quick = self.quick.bounds.is_some_and(|b| b.has(q));
        if !h.key.starts_with("pane:")
            && !h.key.starts_with("close:")
            && !h.key.starts_with("solo:")
            && !h.key.starts_with("viewpin:")
            && !h.key.starts_with("compare:")
        {
            self.activate_view(h.scope);
        }
        if !over_quick
            && (h.key.starts_with("block:")
                || h.key.starts_with("exchange:")
                || h.key.starts_with("more:")
                || h.key.starts_with("mapping:")
                || h.key.starts_with("quick"))
        {
            self.quick.pane = self
                .layout
                .tiles(self.size)
                .panes
                .into_iter()
                .rev()
                .find(|(id, b)| self.layout.kind(*id) == Some("Stack") && b.has(q))
                .map(|(id, _)| id);
        }
        if !self.desk.open {
            self.camera_for(h.pane);
        }
        self.nav.focus = h.pane;
        self.focus = h.key.clone();
        let key = if h.key.starts_with("inline:") {
            let Ok(sub) = self.inline_action(&h.key) else {
                return;
            };
            sub
        } else {
            h.key
        };
        let range_track = key.starts_with("rangebar:");
        let key = if let Some(k) = key.strip_prefix("rangebar:") {
            let Some(n) = self.doc.node() else { return };
            let tag = self.nearest_caret(n, k, h.r, q);
            format!("slider:{tag}:{k}")
        } else if key.starts_with("field:min:") || key.starts_with("field:max:") {
            key.replacen("field:", "slider:", 1)
        } else {
            key
        };
        if right && let Some(target)=key.strip_prefix("slider:").or_else(||key.strip_prefix("field:").filter(|k|k.starts_with("prop:")))
            && self.open_wheel(target) {
            return
        }
        let turning=key=="dial:turn";
        let key=if turning{
            let Some(target)=self.dial_target() else{return};
            format!("slider:{target}")
        }else{key};
        if right && key.starts_with("pane:") {
            self.action(&key);
            return;
        }
        if right && (key.starts_with("block:") || key.starts_with("exchange:")) {
            self.action(&key.replacen("exchange:", "block:", 1));
            self.action("blockmenu");
            return;
        }
        if right && key.starts_with("add:") {
            self.action(&key.replacen("add:", "wrap:", 1));
            return;
        }
        if let Some(id) = self.layout.floats.iter().rposition(|(root, _)| {
            !crate::phone::compact(self.size)
                && self.layout.maximized.is_none()
                && !key.starts_with("solo:")
                && !over_quick
                && (self.layout.float_root(h.pane) == Some(*root)
                    || key
                        .strip_prefix("bar:")
                        .is_some_and(|s| num(s) >> 32 == *root as u64))
        }) {
            let pair = self.layout.floats.remove(id);
            self.layout.floats.push(pair)
        }
        if key == "mapsweep" && !right {
            self.focus.clear();
            self.start_sweep(h.r, q);
        }
        let key = if right && matches!(key.as_str(), "map" | "mapsweep") {
            "map_pan".into()
        } else if right && key == "orbit" {
            "camera_pan".into()
        } else {
            key
        };
        let value = key
            .strip_prefix("slider:")
            .and_then(|k| self.read(k).as_f64())
            .unwrap_or(0.);
        if let Some(id)=key.strip_prefix("flash:"){
            if let Err(e)=self.press_flash(id){self.say(e);return}
        }
        let bounds = self.range(key.strip_prefix("slider:").unwrap_or(""), value);
        let layer_source = key
            .strip_prefix("layer:")
            .filter(|_| self.layout.kind(h.pane) == Some("Layers"))
            .or_else(|| key.strip_prefix("stacklayer:"))
            .map(|j| crate::layers::LayerSource {
                fixture: self.doc.fixture.clone(),
                index: num(j) as usize,
            });
        let encoder=if turning {
            let Some(dial)=self.start_turn(&key[7..],value,bounds,h.r,q) else{return};
            Some(dial)
        } else {None};
        self.drag = Some(Drag {
            encoder,
            pane: h.pane,
            layer_source,
            range_track,
            range_endpoint: key.strip_prefix("slider:").is_some_and(|k| self.range_endpoint(k)),
            bounds,
            key,
            start: q,
            r: h.r,
            pan: self.pan,
            map_pan: self.map_pan,
            cam: self.camera,
            layout: self.layout.clone(),
            value,
            change: value,
            moved: false,
            slot: None,
            snapped_at: 0.,
            tilt: 0.,
            preview: None,
            blocked: None,
        })
    }
    pub fn motion(&mut self, q: P) {
        if self.color_motion(q) {
            self.at = q;
            return;
        }
        if self.nav.carry.is_some() || self.nav.arrange.is_some() {
            return;
        }
        if q != self.at {
            self.nav.keyboard = false;
        }
        if let Some(start) = self.text_drag {
            self.at = q;
            if q != start {
                self.text_pointer(q, false);
            }
            return;
        }
        let prev = self.at;
        // The type icon is still a handle for moving a Block or its branch.
        if let Some(d) = self.drag.as_mut()
            && !d.moved
            && q.distance(d.start) >= 4.
            && let Some(id) = d.key.strip_prefix("exchange:")
        {
            d.key = format!("block:{id}");
            if let Some(hit) = self
                .canvas
                .hits
                .iter()
                .find(|h| h.key == d.key && h.r.has(d.start))
            {
                d.r = hit.r;
            }
        }
        // A tap switches layers. Only after crossing the drag threshold do we
        // create a catalog drag, keeping the source fixed across pinned views.
        if let Some(d) = self.drag.as_mut()
            && d.layer_source.is_some()
            && !d.moved
            && q.distance(d.start) >= 4.
        {
            d.key = format!("add:{}", crate::layers::ABOVE);
            self.quick.enabled = false;
            self.quick.bounds = None;
        }
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.key.starts_with("add:"))
        {
            if let Some(h) = self.canvas.find(q)
                && self.layout.kind(h.pane) == Some("Stack")
            {
                self.activate_view(h.scope);
            }
        }
        self.at = q;
        let scope = self.active;
        let Some(d) = &mut self.drag else { return };
        let delta = q - d.start;
        if !d.moved {
            // Wheel scrubbing starts with the first horizontal delta. Purely
            // vertical drift and stationary taps must not start an edit.
            let stationary = if d.encoder.is_some() {
                delta.x == 0.
            } else {
                delta.length() < 4.
            };
            if stationary {
                return;
            }
            d.snapped_at = self.time;
            d.moved = true;
        }
        let (op, x) = d.key.split_once(':').unwrap_or((&d.key, ""));
        let i = num(x);
        match op {
            "bar" => {
                if let Some((_, x, r, _)) = self
                    .layout
                    .tiles(self.size)
                    .bars
                    .into_iter()
                    .find(|a| a.0 == i)
                {
                    if i == 0 && crate::phone::compact(self.size) {
                        self.layout.phone.ratio = Some(if x {
                            (q.x - r.x) / r.w
                        } else {
                            (q.y - r.y) / r.h
                        });
                        return;
                    }
                    self.layout.adjust_bar(
                        i,
                        if x {
                            (q.x - r.x) / r.w
                        } else {
                            (q.y - r.y) / r.h
                        },
                    )
                }
            }
            "resize" => {
                let root = self.layout.float_root(i as u32);
                if let Some((_, r)) = self.layout.floats.iter_mut().find(|a| Some(a.0) == root) {
                    r.w = (q.x - r.x + 6.).max(220.);
                    r.h = (q.y - r.y + 6.).max(130.)
                }
            }
            "orbit" | "cube" => {
                self.camera.yaw = d.cam.yaw - delta.x * 0.008;
                self.camera.pitch = (d.cam.pitch + delta.y * 0.007)
                    .clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2)
            }
            "camera_pan" => {
                self.camera.pan = d.cam.pan
                    + p(-delta.x, delta.y)
                        * (d.cam.distance * 2. * (0.79_f32 * 0.5).tan() / self.stage.h.max(1.))
            }
            "pan" => self.pan = d.pan + delta,
            "mapsweep" => self.map_selection.sample(q, &self.group),
            "map" | "map_pan" => self.map_pan += q - prev,
            "slider" => {
                let [lo, hi] = d.bounds;
                let range = hi - lo;
                d.change = if let Some(encoder)=&mut d.encoder {
                    encoder.update(handheld::relative(d.r,q))
                } else if d.range_track {
                    (d.value + delta.x as f64 / (d.r.w - 16.).max(1.) as f64 * range).clamp(lo,hi)
                } else if operator::vertical_gain(&d.key) {
                    // Keep the grab offset on the cap. Elsewhere, dragging the rail seeks directly.
                    let bottom = d.r.end().y - operator::GRIP;
                    let travel = (d.r.h - 2. * operator::GRIP).max(1.);
                    let offset = d.start.y - (bottom - travel * d.value as f32);
                    let grab = if offset.abs() <= operator::GRIP {
                        offset
                    } else {
                        0.
                    };
                    ((bottom - q.y + grab) / travel).clamp(0., 1.) as f64
                } else {
                    (d.value + (delta.x - delta.y) as f64 / d.r.w.max(80.) as f64 * range)
                        .clamp(lo, hi)
                };
                // Match the displayed precision before both live preview and commit.
                // Keep exact stops and leave typed values alone on a zero-delta drag.
                if d.encoder.is_none() && d.change != d.value && d.change > lo && d.change < hi
                    && range >= 0.001 && d.range_endpoint
                {
                    d.change = block::snap_number(d.change).clamp(lo, hi);
                }
                if self.time - self.stream >= 0.032 {
                    let key = x.to_owned();
                    let val = d.change;
                    self.stream = self.time;
                    if key.starts_with("choice:") {
                        // Only a committed enum choice may change the active mode or clear cases.
                        return;
                    } else if key.starts_with("rgb:") {
                        // The color preview lane samples the drag on the next frame.
                        return;
                    } else if let Some(local) = key.strip_prefix("sample:") {
                        let _ = self.nav.guide.host.write(local, json!(val));
                    } else if !self.node.previewing()
                        && let Some(b) = self.binding(&key)
                    {
                        self.serial += 1;
                        self.link.send(Job {
                            ack: self.synced,
                            scrub: Some((b, val)),
                            watch: self.doc.watch(),
                            views: self.view_sources(),
                            paused: self.paused,
                            black: self.black,
                            debug: self.debug,
                            serial: self.serial,
                            ..Default::default()
                        })
                    } else {
                        self.preview = true;
                        let _ = self.write(&key, json!(val));
                        self.preview = false;
                    }
                }
            }
            "add" | "block" => {
                d.tilt = if self.reduced {
                    0.
                } else {
                    ((q.x - prev.x) * 0.003).clamp(-0.083, 0.083)
                };
                let next = crate::drops::pick(&self.slots, d.slot.as_ref(), q)
                    .filter(|t| {
                        if self.layout.views.contains_key(&t.pane) {
                            t.pane == scope
                        } else {
                            scope == 0 || self.layout.kind(scope) != Some("Stack")
                        }
                    })
                    .filter(|t| !(op == "block" && t.replace && t.slot.owner == i))
                    .filter(|t| {
                        d.layer_source.is_none()
                            || self.canvas.find(q).is_some_and(|h| h.pane == t.pane)
                    })
                    .cloned()
                    .or_else(|| {
                        d.layer_source.as_ref()?;
                        let hit = self.canvas.find(q).filter(|h| h.key == "pan")?;
                        let root = self.doc.visible_root(self.inline_drivers)?;
                        let area = hit.r;
                        // Blank board space appends an input at the visible root.
                        Some(Target {
                            pane: hit.pane,
                            area,
                            zone: area,
                            slot: Slot {
                                owner: root.id,
                                index: root.children.len(),
                                wrap: false,
                            },
                            receiver: Some(crate::ports::Ports::for_node(root)),
                            open: false,
                            replace: false,
                            mark: q,
                            connection: q,
                        })
                    });
                if d.slot.as_ref().map(Target::address) != next.as_ref().map(Target::address) {
                    d.snapped_at = self.time;
                    d.slot = next;
                    d.blocked = None;
                    d.preview = d.slot.as_ref().and_then(|t| {
                        let mut doc = self.doc.clone();
                        if let Err(reason) = t.apply_drag(
                            &mut doc,
                            self.inline_drivers,
                            (op == "add").then_some(x),
                            i,
                            self.single,
                            d.layer_source.as_ref(),
                        ) {
                            d.blocked = Some(reason);
                            return None;
                        }
                        doc.visible_root(self.inline_drivers).cloned()
                    })
                }
            }
            _ => {}
        }
    }
    pub fn up(&mut self, q: P) {
        if self.release_flash(){self.drag=None;return}
        self.motion(q);
        self.stop_color_drag();
        self.text_drag = None;
        let Some(d) = self.drag.take() else { return };
        let (op, x) = d.key.split_once(':').unwrap_or((&d.key, ""));
        let id = num(x);
        if op == "mapsweep" {
            self.finish_sweep(q, !d.moved);
            return;
        }
        if d.moved {
            self.reset_map_tap();
        }
        if d.encoder.is_some() {
            // The drum is for swipes. Exact entry has its own target above it.
            if !d.moved { return }
            if d.change==d.value {if !x.starts_with("choice:"){self.publish(true)}return}
        }
        if !d.moved {
            if op == "map"
                && let Some(h) = self
                    .canvas
                    .find(d.start)
                    .filter(|h| h.key == "map")
                    .cloned()
            {
                self.last_click.1.clear();
                self.map_tap(&h, d.start, now(), false);
                return;
            }
            self.action_from(&d.key, Launch::new(d.pane, d.r, d.start));
            if op == "block" {
                if self.last_click.1 == d.key && self.time - self.last_click.0 < 0.36 {
                    self.show_quick(true);
                    self.last_click.1.clear();
                } else {
                    self.last_click = (self.time, d.key.clone());
                }
            } else {
                self.last_click.1.clear();
            }
            if d.key == "pan" {
                self.show_quick(false)
            }
            return;
        }
        match op {
            "gizmo" => {
                let a = id as usize;
                let delta = self.gizmo_delta(a, q - d.start);
                if let Err(e) = self.setup_change(a, self.desk.rotate, delta) {
                    self.say(e)
                }
            }
            "artmove" if self.image_move_mode() => {
                if let Err(e) = self.move_image(q - d.start, d.r.w) {
                    self.say(e)
                }
            }
            "fixturepick" if !self.desk.open && !self.desk.locked => {
                if let Some((_, pane)) = self
                    .layout
                    .tiles(self.size)
                    .panes
                    .into_iter()
                    .rev()
                    .find(|(_, r)| r.has(d.start))
                    .filter(|(id, _)| self.layout.kind(*id) == Some("Map"))
                {
                    let shift = (q - d.start) / (self.map_scale * Self::map_unit(pane.w - 2.));
                    let g = self.group.clone();
                    let (a, b, sign) = self.map_axes();
                    self.edit("Moved fixtures", |doc| {
                        for f in &mut doc.project.fixtures {
                            if f.id == x || g.contains(x) && g.contains(&f.id) {
                                let old = f.position;
                                f.position[a] += shift.x as f64;
                                f.position[b] += (shift.y * sign) as f64;
                                if doc.show.managed.contains(&f.id)
                                    && let Some(layers) = doc.project.content.get_mut(&f.id)
                                {
                                    crate::operator::placement::align_aim(layers, old, f.position);
                                    if let Some(s) = doc.show.manual.get_mut(&f.id) {
                                        crate::operator::placement::align_stack(s, old, f.position)
                                    }
                                }
                            }
                        }
                        Ok(())
                    })
                    .unwrap_or_else(|e| self.say(e))
                }
            }
            "pane" if !crate::phone::compact(self.size) && self.layout.maximized.is_none() => {
                self.nav.windows.keep(id as u32);
                let t = self
                    .layout
                    .target(id as u32, q, self.size)
                    .map(|a| (a.0, a.1));
                let pos = q - (d.start - d.r.at());
                let wh = d
                    .layout
                    .tiles(self.size)
                    .panes
                    .into_iter()
                    .find(|x| x.0 == id as u32)
                    .map(|x| x.1.size())
                    .unwrap_or(P::splat(300.));
                self.layout
                    .place(id as u32, t, rect(pos.x, pos.y, wh.x, wh.y))
            }
            "slider" => {
                if let Err(e) = self.write(x, json!(d.change)) {
                    if !x.starts_with("sample:") {
                        self.publish(true);
                    }
                    self.say(e)
                }
            }
            "add" | "block" => {
                if let Some(t) = d.slot {
                    let one = self.single;
                    let drivers = self.inline_drivers;
                    let label = if t.replace {
                        "Block replaced"
                    } else {
                        "Connected"
                    };
                    let preset = (op=="add").then(||select_block::preset(x,&self.browser.filter.query)).flatten();
                    let result = self.edit(label, |doc| {
                        t.apply_drag(
                            doc,
                            drivers,
                            (op == "add").then_some(x),
                            id,
                            one,
                            d.layer_source.as_ref(),
                        )?;
                        select_block::apply(doc,preset)
                    });
                    if let Err(e) = result {
                        self.say(e)
                    } else {
                        if t.replace && op == "add" {
                            self.traces
                                .remove(&format!("{}/{}", self.doc.layer, t.slot.owner));
                        } else {
                            self.folded.remove(&t.slot.owner);
                        }
                        self.pulse = 0.4;
                        self.flash_pos = t.mark
                    }
                } else {
                    self.say("Outside target   /   No changes")
                }
            }
            _ => {}
        }
    }
}
