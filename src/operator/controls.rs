//! Look controls edit ordinary graph properties. A macro writes the complete
//! set in one document edit, leaving evaluation and fades to EngineSession.
use super::*;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Control {
    pub id: u64,
    pub name: String,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Link {
    pub fixture: String,
    pub layer: usize,
    pub node: u64,
    pub behavior: String,
    pub field: String,
    pub bounds: [f64; 2],
    pub home: Value,
}

fn parts(field: &str) -> (&str, &str) {
    field.split_once(':').unwrap_or((field, ""))
}

fn read(n: &Node, field: &str) -> Option<Value> {
    let (kind, key) = parts(field);
    let value = match kind {
        "min" | "max" if n.drivers.contains_key(key) && !drivers::color_driver(n, key) => {
            json!(n.driver_ranges.get(key).copied().unwrap_or([0., 1.])[usize::from(kind == "max")])
        }
        "prop" if !n.drivers.contains_key(key) => prop(n, key),
        "component" => {
            let (index, field) = parts(key);
            let k = field.strip_prefix("prop:")?;
            if n.drivers.contains_key(k) {
                return None;
            }
            prop(n, k).get(index.parse::<usize>().ok()?)?.clone()
        }
        _ => return None,
    };
    (value.is_number()
        || value.is_boolean()
        || value
            .as_str()
            .is_some_and(|s| s.starts_with('#') && scenic::color(s).is_ok()))
    .then_some(value)
}

impl Link {
    pub fn label(&self) -> String {
        let (kind, key) = parts(&self.field);
        match kind {
            "min" => format!("{key} from"),
            "max" => format!("{key} to"),
            "component" => {
                let (i, k) = parts(key);
                format!(
                    "{} {}",
                    parts(k).1,
                    match i {
                        "0" => "X",
                        "1" => "Y",
                        "2" => "Z",
                        _ => "W",
                    }
                )
            }
            _ => key.into(),
        }
    }
    pub fn value(&self, d: &Doc) -> Option<Value> {
        let n = d
            .project
            .content
            .get(&self.fixture)?
            .get(self.layer)?
            .as_ref()?
            .root
            .find(self.node)?;
        if self.behavior != n.behavior {
            return None;
        }
        let v = read(n, &self.field)?;
        (self.home.is_number() == v.is_number() && self.home.is_boolean() == v.is_boolean())
            .then_some(v)
    }
    fn apply(&self, d: &mut Doc, v: Value) -> Result<(), String> {
        let old = self
            .value(d)
            .ok_or("Unlinked parameter · check its Block or driver")?;
        if old.is_number() && !v.as_f64().is_some_and(f64::is_finite)
            || old.is_boolean() && !v.is_boolean()
            || old.is_string()
                && !v
                    .as_str()
                    .is_some_and(|s| s.starts_with('#') && scenic::color(s).is_ok())
        {
            return Err("Enter a matching value or hex color".into());
        }
        let n = d
            .project
            .content
            .get_mut(&self.fixture)
            .and_then(|ls| ls.get_mut(self.layer))
            .and_then(Option::as_mut)
            .and_then(|s| s.root.find_mut(self.node))
            .ok_or("Missing Block")?;
        let (kind, key) = parts(&self.field);
        match kind {
            "min" | "max" => {
                n.driver_ranges.entry(key.into()).or_insert([0., 1.])[usize::from(kind == "max")] =
                    v.as_f64().ok_or("Expected a number")?
            }
            "component" => {
                let (i, field) = parts(key);
                let k = parts(field).1;
                let mut vec = prop(n, k);
                *vec.get_mut(i.parse::<usize>().map_err(|_| "Invalid component")?)
                    .ok_or("Missing component")? = v;
                n.properties.insert(k.into(), vec);
            }
            "prop" => {
                n.properties.insert(key.into(), v);
            }
            _ => return Err("Unavailable control".into()),
        }
        Ok(())
    }
}
impl Control {
    pub fn numeric(&self) -> bool {
        !self.links.is_empty() && self.links.iter().all(|l| l.home.is_number())
    }
    pub fn value(&self, d: &Doc) -> Option<Value> {
        let first = self.links.first()?;
        let v = first.value(d)?;
        if self.links.len() == 1 {
            return Some(v);
        }
        let [a, b] = first.bounds;
        if a == b || !self.numeric() || self.links.iter().skip(1).any(|l| l.value(d).is_none()) {
            return None;
        }
        Some(json!(((v.as_f64()? - a) / (b - a)).clamp(0., 1.) * 100.))
    }
    pub fn changed(&self, d: &Doc) -> bool {
        self.links
            .iter()
            .any(|l| l.value(d).is_some_and(|v| v != l.home))
    }
    pub fn without(controls: &mut Vec<Self>, fixture: &str) {
        for c in controls.iter_mut() {
            c.links.retain(|l| l.fixture != fixture)
        }
        controls.retain(|c| !c.links.is_empty())
    }
}

// Pair the exact saved node with the incoming tree of the validated engine
// command. Numeric IDs can change in fades, including in nested drivers.
fn mapped_id(src: &Node, dst: &Node, id: u64) -> Option<u64> {
    if src.behavior != dst.behavior {
        return None;
    }
    if src.id == id {
        return Some(dst.id);
    }
    src.children
        .iter()
        .zip(&dst.children)
        .find_map(|(a, b)| mapped_id(a, b, id))
        .or_else(|| {
            src.drivers
                .iter()
                .find_map(|(k, a)| mapped_id(a, dst.drivers.get(k)?, id))
        })
}

impl Cue {
    pub(super) fn capture_controls(&mut self, d: &Doc) -> Result<(), String> {
        self.controls.clear();
        if !self.all_layers() {
            return Ok(());
        }
        for mut c in d.show.controls.clone() {
            c.links.retain(|l| self.items.contains_key(&l.fixture));
            if c.links.is_empty() {
                continue;
            }
            // Never block stack capture or partially apply an unlinked macro.
            if c.value(d).is_none() {
                continue;
            }
            for l in &mut c.links {
                l.home = l.value(d).ok_or("Missing value")?;
            }
            self.controls.push(c);
        }
        Ok(())
    }
    pub(super) fn restore_controls(&self, d: &mut Doc) -> Result<(), String> {
        let mut incoming = self.controls.clone();
        if !self.all_layers() {
            // A selective cue keeps existing Show controls. Rebind the L1
            // controls through the outgoing tree if the engine created a fade.
            for c in &mut d.show.controls {
                for l in &mut c.links {
                    if l.layer != 0 || !self.items.contains_key(&l.fixture) {
                        continue;
                    }
                    if let Some(n) = d.project.content[&l.fixture][0].as_ref().map(|s| &s.root)
                        && n.behavior == FADE
                        && n.children.len() == 2
                    {
                        l.node = mapped_id(target(&n.children[0]), &n.children[1], l.node)
                            .unwrap_or(u64::MAX);
                    }
                }
            }
            return Ok(());
        }
        for c in &mut incoming {
            for l in &mut c.links {
                let Some(CueTarget::Layers { layers, .. }) = self.items.get(&l.fixture) else {
                    return Err("Missing control source".into());
                };
                let src = layers
                    .get(l.layer)
                    .and_then(Option::as_ref)
                    .ok_or("Empty control source")?;
                let dst = d.project.content[&l.fixture][l.layer]
                    .as_ref()
                    .ok_or("Missing control destination")?;
                let root = if dst.root != src.root
                    && dst.root.behavior == FADE
                    && dst.root.children.len() == 2
                {
                    &dst.root.children[1]
                } else {
                    &dst.root
                };
                l.node =
                    mapped_id(&src.root, root, l.node).ok_or("Cannot resolve incoming control")?;
                l.value(d).ok_or("Cannot resolve incoming property")?;
            }
        }
        for id in self.items.keys() {
            Control::without(&mut d.show.controls, id)
        }
        for mut c in incoming {
            if d.show.controls.iter().any(|other| other.id == c.id) {
                d.show.next_control += 1;
                c.id = d.show.next_control;
            }
            d.show.controls.push(c)
        }
        Ok(())
    }
}

fn parse(key: &str) -> (&str, u64, usize) {
    let (op, s) = parts(key);
    let (id, index) = parts(s);
    (op, id.parse().unwrap_or(0), index.parse().unwrap_or(0))
}

fn publish_parameter(d: &mut Doc, key: &str) -> Result<(), String> {
    let n = d.node().ok_or("Select a Block")?;
    let home = read(n, key).ok_or("Expose a driver parameter or range endpoint")?;
    let x = home.as_f64().unwrap_or(0.);
    let [lo, hi] = Studio::property_range(&n.behavior, key, x);
    let link = Link {
        fixture: d.fixture.clone(),
        layer: d.layer,
        node: n.id,
        behavior: n.behavior.clone(),
        field: key.into(),
        bounds: [lo.min(x), hi.max(x)],
        home,
    };
    d.show.next_control += 1;
    d.show.controls.push(Control {
        id: d.show.next_control,
        name: link.label(),
        links: vec![link],
    });
    Ok(())
}

impl Doc {
    pub(crate) fn modifier_target(&self) -> Result<&Node, &'static str> {
        if self.fixture == DIR {
            return Err("Select a fixture layer");
        }
        let root = &self.stack().ok_or("Choose a layer with a Stack")?.root;
        if root.behavior == FADE {
            return Err("Wait for the fade to finish");
        }
        Ok(root)
    }
}

impl Studio {
    pub(crate) fn exposed(&self, node: u64, key: &str) -> bool {
        self.doc
            .show
            .controls
            .iter()
            .flat_map(|k| &k.links)
            .any(|l| {
                l.fixture == self.doc.fixture
                    && l.layer == self.doc.layer
                    && l.node == node
                    && l.field == key
            })
    }
    pub(crate) fn expose_look(&mut self, key: &str) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to expose parameters".into());
        }
        let d = &self.doc;
        if d.fixture == DIR {
            return Err("Choose a fixture stack".into());
        }
        let n = d.node().ok_or("Select a Block")?;
        if let Some(name) = key.strip_prefix("range:") {
            self.menu(vec![
                (format!("expose:min:{name}"), "Expose range start".into()),
                (format!("expose:max:{name}"), "Expose range end".into()),
            ]);
            return Ok(());
        }
        if self.exposed(n.id, key) {
            self.desk_action("open")?;
            self.desk_action("tab:3")?;
            return self.look_action("edit");
        }
        self.edit("Exposed parameter · Show → Looks", |d| {
            publish_parameter(d, key)
        })
    }
    pub(crate) fn look_range(&self, key: &str) -> [f64; 2] {
        let (_, id, _) = parse(key);
        if let Some(c) = self.doc.show.controls.iter().find(|c| c.id == id)
            && c.links.len() == 1
        {
            let [a, b] = c.links[0].bounds;
            if a != b {
                return [a.min(b), a.max(b)];
            }
        }
        [0., 100.]
    }
    pub(crate) fn look_value(&self, key: &str) -> Value {
        let (op, id, j) = parse(key);
        let Some(c) = self.doc.show.controls.iter().find(|c| c.id == id) else {
            return Value::Null;
        };
        match op {
            "name" => json!(c.name),
            "from" | "to" => c
                .links
                .get(j)
                .map_or(Value::Null, |l| json!(l.bounds[usize::from(op == "to")])),
            _ => self
                .live_control(id)
                .or_else(|| c.value(&self.doc))
                .unwrap_or_default(),
        }
    }
    pub(crate) fn write_look(&mut self, key: &str, v: Value) -> Result<(), String> {
        let (op, id, j) = parse(key);
        if self.desk.locked && !matches!(op, "play" | "release") {
            return Err("Unlock Perform to edit controls".into());
        }
        if self.live_mode() && matches!(op, "play" | "release") {
            return self.live_macro(id, if op == "release" { Value::Null } else { v });
        }
        if self.live_mode() {
            return Err("Stop playback and unlock to edit mappings".into());
        }
        if op == "play"
            && self
                .doc
                .show
                .controls
                .iter()
                .any(|c| c.id == id && c.links.len() > 1 && c.numeric())
        {
            let input = v.as_f64().ok_or("Use 0–100%")? / 100.;
            let cmd = schema_rs::show::project_macro(&self.doc.authored()?, id, input)?;
            return self.command_edit(self.doc.clone(), "Applied macro", cmd);
        }
        self.edit("Look control", |d| {
            let c = d
                .show
                .controls
                .iter_mut()
                .find(|c| c.id == id)
                .ok_or("Control unavailable")?;
            match op {
                "name" => {
                    let name = v.as_str().unwrap_or("").trim();
                    if name.is_empty() || name.chars().count() > 60 {
                        return Err("Use 1–60 characters".into());
                    }
                    c.name = name.to_owned();
                }
                "from" | "to" => {
                    let l = c.links.get_mut(j).ok_or("Missing mapping")?;
                    let i = usize::from(op == "to");
                    let x = v
                        .as_f64()
                        .filter(|x| x.is_finite())
                        .ok_or("Enter a number")?;
                    if x == l.bounds[1 - i] {
                        return Err("Use different endpoints, or choose Reverse".into());
                    }
                    l.bounds[i] = x;
                }
                "play" | "release" => {
                    let links = c.links.clone();
                    for l in &links {
                        let value = if op == "release" {
                            l.home.clone()
                        } else if links.len() == 1 {
                            v.clone()
                        } else {
                            let x = v
                                .as_f64()
                                .filter(|x| (0.0..=100.).contains(x))
                                .ok_or("Use 0–100%")?
                                / 100.;
                            json!(l.bounds[0] * (1. - x) + l.bounds[1] * x)
                        };
                        l.apply(d, value)?;
                    }
                }
                _ => return Err("Unknown look field".into()),
            }
            Ok(())
        })
    }
    pub(crate) fn look_action(&mut self, key: &str) -> Result<(), String> {
        let (op, id, j) = parse(key);
        match op {
            "edit" | "back" | "perform" => {
                self.desk.linking = None;
                self.desk.expand_control = None;
                self.scroll.remove(&CONTROLS);
                if op == "perform" {
                    self.desk_action("tab:3")?;
                    self.desk.editing_controls = true;
                    self.say("Live controls · release to the running cue");
                } else {
                    self.desk.editing_controls = op == "edit"
                }
                return Ok(());
            }
            "release" => return self.write_look(key, Value::Null),
            _ => {}
        }
        if self.desk.locked
            || self.desk.play_requested
            || self.rig.performance["show"]["active"] == true
        {
            return Err("Unlock and release playback to change macro assignments".into());
        }
        if op == "modifier" {
            let root = self.doc.modifier_target()?;
            let owner = root.id;
            if root.behavior == LOOK_MODIFIER {
                self.desk_action("graph")?;
                self.doc.navigate(owner);
                self.folded.remove(&owner);
                self.action("fit");
                self.publish(false);
                return Ok(());
            }
            self.edit("Added Look Modifier · four controls exposed", |d| {
                d.route.clear();
                d.insert(
                    scenic::new_node(LOOK_MODIFIER, d.fresh())?,
                    Slot {
                        owner,
                        wrap: true,
                        index: 0,
                    },
                )?;
                for field in ["prop:Gain", "prop:Tint", "prop:Tint Mix", "prop:Saturation"] {
                    publish_parameter(d, field)?;
                }
                Ok(())
            })?;
            self.desk.linking = None;
            self.desk.expand_control = None;
            return Ok(());
        }
        if op == "update" {
            let i = self.doc.show.current.ok_or("Recall a look first")?;
            let mut cue = self.doc.show.cues.get(i).ok_or("Missing Look")?.clone();
            let partial = !cue.all_layers();
            {
                let d =
                    self.capture_source(&cue.items.keys().cloned().collect::<Vec<_>>(), cue.mask)?;
                for (fixture, item) in &mut cue.items {
                    if d.project
                        .content
                        .get(fixture)
                        .is_some_and(|ls| ls.iter().flatten().any(|s| s.root.behavior == FADE))
                    {
                        return Err("Wait for the fade to finish before updating".into());
                    }
                    *item = CueTarget::capture(&d, fixture, partial)?;
                }
                cue.capture_controls(&d)?;
            }
            self.desk.include_program = false;
            return self.edit("Updated current Look", |d| {
                for c in &mut d.show.controls {
                    if let Some(saved) = cue.controls.iter().find(|k| k.id == c.id) {
                        for l in &mut c.links {
                            if let Some(k) = saved.links.iter().find(|k| {
                                k.fixture == l.fixture
                                    && k.layer == l.layer
                                    && k.node == l.node
                                    && k.field == l.field
                            }) {
                                l.home = k.home.clone();
                            }
                        }
                    }
                }
                d.show.cues[i] = cue;
                Ok(())
            });
        }
        let i = self
            .doc
            .show
            .controls
            .iter()
            .position(|c| c.id == id)
            .ok_or("Control unavailable")?;
        if op == "source" {
            let l = self.doc.show.controls[i]
                .links
                .get(j)
                .ok_or("Missing link")?
                .clone();
            l.value(&self.doc).ok_or("Unlinked source")?;
            self.desk_action("graph")?;
            self.doc.switch(l.fixture, l.layer);
            self.doc.navigate(l.node);
            self.inline_drivers = true;
            self.folded.clear();
            self.action("fit");
            self.publish(false);
            return Ok(());
        }
        if op == "settings" {
            self.desk.expand_control = (self.desk.expand_control != Some(id)).then_some(id);
            self.desk.linking = None;
            return Ok(());
        }
        if op == "link" {
            let Some(from) = self.desk.linking.filter(|&x| x != id) else {
                self.desk.linking = (self.desk.linking != Some(id)).then_some(id);
                self.desk.expand_control = None;
                return Ok(());
            };
            self.edit("Linked macro", |d| {
                let cs = &mut d.show.controls;
                let src = cs.remove(i);
                let dst = cs
                    .iter_mut()
                    .find(|c| c.id == from)
                    .ok_or("Missing macro")?;
                if !src.numeric() || !dst.numeric() {
                    return Err("Link numeric parameters".into());
                }
                dst.links.extend(src.links);
                Ok(())
            })?;
            self.desk.linking = None;
            self.desk.expand_control = Some(from);
            return Ok(());
        }
        self.edit("Edited look controls", |d| {
            let cs = &mut d.show.controls;
            match op {
                "remove" => {
                    cs.remove(i);
                }
                "up" if i > 0 => cs.swap(i, i - 1),
                "reverse" => cs[i]
                    .links
                    .get_mut(j)
                    .ok_or("Missing mapping")?
                    .bounds
                    .swap(0, 1),
                "split" if cs[i].links.len() > 1 && j < cs[i].links.len() => {
                    let l = cs[i].links.remove(j);
                    d.show.next_control += 1;
                    cs.insert(
                        i + 1,
                        Control {
                            id: d.show.next_control,
                            name: l.label(),
                            links: vec![l],
                        },
                    );
                }
                _ => return Err("Unavailable action".into()),
            }
            Ok(())
        })
    }
}
