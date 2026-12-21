//! Resolve authored references against the active project. Labels never become IDs.
use crate::scroll::Rows;
use crate::text_edit::Editor;
use crate::*;
mod groups;
#[cfg(test)]
mod tests;

const FIRE: &str = "Spatial.System.Fire";
const SPARKS: &str = "Spatial.System.Sparks";
const FUEL: &str = "Spatial.Emit.Fuel";
const BURST: &str = "Spatial.Emit.Sparks";

fn spatial(n: &Node, k: &str) -> Option<&'static str> {
    match (n.behavior.as_str(), k) {
        (FUEL | "Spatial.Sample.Fire", "System") | (SPARKS, "Heat system") => Some(FIRE),
        (BURST | "Spatial.Sample.Sparks", "System") => Some(SPARKS),
        (FIRE, "Emitters") => Some(FUEL),
        (SPARKS, "Emitters") => Some(BURST),
        _ => None,
    }
}
fn parts(id: &str) -> Option<(&str, usize, u64)> {
    let (prefix, node) = id.rsplit_once('/')?;
    let (fixture, layer) = prefix.rsplit_once('/')?;
    Some((fixture, layer.parse().ok()?, node.parse().ok()?))
}
fn resolve<'a>(project: &'a Project, id: &str) -> Option<&'a Node> {
    let (f, l, node) = parts(id)?;
    project.content.get(f)?.get(l)?.as_ref()?.root.find(node)
}
fn resolve_mut<'a>(project: &'a mut Project, id: &str) -> Option<&'a mut Node> {
    let (f, l, node) = parts(id)?;
    project
        .content
        .get_mut(f)?
        .get_mut(l)?
        .as_mut()?
        .root
        .find_mut(node)
}
fn visit(project: &Project, mut callback: impl FnMut(&str, usize, &Node)) {
    fn walk(f: &str, l: usize, n: &Node, cb: &mut impl FnMut(&str, usize, &Node)) {
        cb(f, l, n);
        for next in n.children.iter().chain(n.drivers.values()) {
            walk(f, l, next, cb)
        }
    }
    for (id, layers) in &project.content {
        for (l, stack) in layers.iter().enumerate() {
            if let Some(s) = stack {
                walk(id, l, &s.root, &mut callback)
            }
        }
    }
}
fn strings(v: Value) -> Vec<String> {
    serde_json::from_value(v).unwrap_or_default()
}
fn owner(d: &Doc) -> String {
    format!("{}/{}/{}", d.fixture, d.layer, d.selection)
}
fn fixture<'a>(p: &'a Project, value: &str) -> Option<&'a schema_rs::model::Fixture> {
    p.fixtures
        .iter()
        .find(|f| f.id == value)
        .or_else(|| p.fixtures.iter().find(|f| f.name == value))
}
fn empty(n: &Node, k: &str) -> &'static str {
    match (n.behavior.as_str(), k) {
        ("Light.Receiver", "Fixture") => "All fixtures",
        ("Light.Receiver", "Channel") => "All channels",
        ("Spatial.Distance", "Fixture") => "Use position",
        (select_block::SWITCH, "Group") => "None",
        (_, "Group") => "All groups",
        (_, "Transition") => "Instant",
        _ => "None",
    }
}
// External providers may be bound before the first event arrives.
fn provider(n: &Node, k: &str) -> Option<&'static str> {
    match (n.behavior.as_str(), k) {
        ("Create.Value.OSC" | "Create.Value.OSCReceived" | "Create.Color.OSC", "Name") => {
            Some("OSC")
        }
        ("Create.Value.Global", "Name") => Some("Global"),
        ("Create.Remote", "Address") => Some("Remote"),
        ("Create.Value.System.FileExists", "File") => Some("File"),
        _ => None,
    }
}
pub fn label(p: &Project, n: &Node, k: &str, v: &Value) -> Option<String> {
    let id = v.as_str().unwrap_or_default();
    let missing = || format!("Missing · {id}");
    let text = if let Some(kind) = spatial(n, k) {
        if k == "Emitters" {
            let count = v.as_array().map_or(0, Vec::len);
            if n.drivers.contains_key("All emitters") {
                format!("{count} · driven")
            } else if prop(n, "All emitters") == true {
                "All linked".into()
            } else {
                format!("{count} linked")
            }
        } else if id.is_empty() {
            format!("Select {}", kind.rsplit('.').next()?)
        } else if let Some((f, l, i)) =
            parts(id).filter(|_| resolve(p, id).is_some_and(|x| x.behavior == kind))
        {
            format!("{} · L{} #{i}", fixture(p, f).map_or(f, |x| &x.name), l + 1)
        } else {
            missing()
        }
    } else {
        match k {
            _ if provider(n, k).is_some()
                || k == "Effect" && n.behavior == "Create.Color.Pixel.WLED" =>
            {
                if id.is_empty() {
                    "None".into()
                } else {
                    id.into()
                }
            }
            "Fixture" if !id.is_empty() => fixture(p, id)
                .map(|f| f.name.clone())
                .unwrap_or_else(missing),
            "Group"
                if !id.is_empty()
                    && !p.fixtures.iter().any(|f| f.groups.iter().any(|g| g == id)) =>
            {
                missing()
            }
            "Transition" if id == "Transition.Fade" => "Fade".into(),
            "Layer"
                if matches!(
                    n.behavior.as_str(),
                    "Create.Copycat" | "Assign.Group" | "Assign.Director" | "Assign.Fixture"
                ) =>
            {
                format!("Layer {}", v.as_f64().unwrap_or_default() as usize + 1)
            }
            "Fixture" | "Group" | "Transition" | "Sequence" | "Stack" | "Content" | "Resource"
                if v.is_string() =>
            {
                if id.is_empty() {
                    empty(n, k).into()
                } else {
                    id.into()
                }
            }
            "Channel" if n.behavior == "Light.Receiver" || n.behavior == "Light.Emitter" => {
                if id.is_empty() {
                    empty(n, k).into()
                } else {
                    id.into()
                }
            }
            _ => return None,
        }
    };
    Some(text)
}

struct Choice {
    id: String,
    name: String,
    detail: String,
    missing: bool,
}
impl Choice {
    fn new(id: &str, name: &str, detail: &str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            detail: detail.into(),
            missing: false,
        }
    }
}
#[derive(Default)]
struct Membership {
    targets: BTreeSet<String>,
    partial: BTreeSet<String>,
    removed: BTreeSet<String>,
}

pub struct Selector {
    handheld: bool,
    membership: Option<Membership>,
    batch: Option<groups::Batch>,
    key: String,
    owner: String,
    revision: u64,
    title: String,
    hint: String,
    anchor: P,
    pub bounds: Box2,
    pub query: String,
    pub editor: Editor,
    choices: Vec<Choice>,
    filtered: Vec<usize>,
    rows: Rows,
    cursor: usize,
    selected: Vec<String>,
    initial: Vec<String>,
    multiple: bool,
    create: bool,
    binding: bool,
}
impl Studio {
    pub fn open_reference(&mut self, key: &str) -> Result<(), String> {
        let d = &self.doc;
        let p = &d.project;
        let n = d.node();
        let case = key
            .strip_prefix("caseat:")
            .and_then(|x| x.parse::<usize>().ok());
        let k = if case.is_some() {
            n.and_then(select_block::selector)
                .ok_or("Choose a switch mode")?
        } else {
            key.strip_prefix("prop:").unwrap_or(key)
        };
        let mut choices = Vec::new();
        let mut selected = vec![];
        let mut title = k.to_string();
        let mut hint = "No matching items".to_string();
        let mut membership = None;
        let multiple = matches!(k, "mapgroups" | "groupnames" | "Emitters" | "stackgroups");
        let source = n.and_then(|x| provider(x, k));
        let create =
            source.is_some() || matches!(k, "mapgroups" | "groupnames" | "op:Group" | "Channel");
        if key == "dial-params" {
            title = "Choose parameter".into();
            hint = "No matching parameters".into();
            if let Some(p) = self.hand_field() {
                selected.push(p.key.clone())
            }
            for p in self.hand_fields() {
                choices.push(Choice::new(&p.key, &p.name, &p.display(self)));
            }
        } else if key == "dial-options" {
            let p = self.hand_field().ok_or("Select a parameter")?;
            title = p.name.clone();
            hint = "No matching options".into();
            selected.push((self.read(&p.key).as_f64().unwrap_or_default() as usize).to_string());
            for i in 0..self.choice_options(&p.property).len() {
                choices.push(Choice::new(
                    &i.to_string(),
                    &self.choice_name(&p.property, i),
                    &p.name,
                ))
            }
        } else if key == "dial-fixture" {
            if self.multi {
                return Err("Finish multiple selection before switching fixtures".into());
            }
            title = "Choose fixture".into();
            hint = "No matching fixtures".into();
            selected.push(d.fixture.clone());
            choices.push(Choice::new(DIR, "Director", "Project stack"));
            for f in &p.fixtures {
                choices.push(Choice::new(
                    &f.id,
                    &f.name,
                    &format!(
                        "{} · {} · {}",
                        f.id,
                        map_add::output_name(&f.output),
                        map_add::address(f)
                    ),
                ));
            }
        } else if key == "dial-layer" {
            title = "Choose layer".into();
            hint = "No matching layers".into();
            selected.push(d.layer.to_string());
            let layers = d.layers();
            // Fixtures without authored content still have an editable first layer.
            for i in 0..layers.len().max(1) {
                let label = format!("L{}", i + 1);
                let (name, detail) = match layers.get(i).and_then(Option::as_ref) {
                    Some(stack) => {
                        let name = if stack.name.trim().is_empty() {
                            label
                        } else {
                            format!("{label} · {}", stack.name)
                        };
                        let state = if stack.enabled { "" } else { "Disabled · " };
                        (
                            name,
                            format!("{state}{}", crate::title(&stack.root.behavior)),
                        )
                    }
                    None => (label, "Empty layer".into()),
                };
                choices.push(Choice::new(&i.to_string(), &name, &detail));
            }
        } else if k == "fixturemodel" {
            let f = &p.fixtures[d.fixture_index().ok_or("Select a fixture")?];
            let count = f.pixel_positions.len();
            title = format!("Model · {}", f.name);
            hint = "No matching models".into();
            selected.push(map_add::model_key(f));
            for key in map_add::model_keys(p) {
                let stride = map_add::model_channels(p, &key).ok_or("Model unavailable")?;
                let source = key.strip_prefix("dmx:").unwrap_or("Built-in");
                let detail = if count == 1 {
                    format!("{stride} ch   ·   {source}")
                } else {
                    format!(
                        "{} ch   ·   {stride} × {count} px   ·   {source}",
                        stride * count
                    )
                };
                choices.push(Choice::new(&key, map_add::model_name(p, &key), &detail));
            }
        } else if matches!(
            k,
            "mapgroups" | "groupnames" | "op:Group" | "showgroup" | "stackgroups" | "Group"
        ) {
            let mut groups = BTreeMap::<String, Vec<String>>::new();
            for f in &p.fixtures {
                for g in &f.groups {
                    if !g.is_empty() {
                        groups.entry(g.clone()).or_default().push(f.id.clone())
                    }
                }
            }
            match k {
                "mapgroups" => {
                    if self.desk.locked {
                        return Err("Unlock Perform to edit groups".into());
                    }
                    let mut targets = self.group.clone();
                    if targets.is_empty()
                        && !self.map_selection.active()
                        && d.fixture_index().is_some()
                    {
                        targets.insert(d.fixture.clone());
                    }
                    if targets.is_empty() {
                        return Err("Select fixtures on the Map first".into());
                    }
                    title = format!(
                        "Groups · {} fixture{}",
                        targets.len(),
                        if targets.len() == 1 { "" } else { "s" }
                    );
                    hint = "Type a name to create a group".into();
                    membership = Some(Membership {
                        targets,
                        ..Default::default()
                    });
                }
                "groupnames" => {
                    title = "Fixture groups".into();
                    selected = p.fixtures[d.fixture_index().ok_or("Choose a fixture")?]
                        .groups
                        .clone();
                    hint = "Type a name to create a group".into();
                }
                "showgroup" | "stackgroups" => {
                    title = "Select a group".into();
                    hint = "Add groups in Fixture setup".into();
                }
                "op:Group" => {
                    title = "Patch group".into();
                    choices.push(Choice::new("", "No group", "Leave fixtures ungrouped"));
                    selected.push(
                        self.desk.settings["Group"]
                            .as_str()
                            .unwrap_or_default()
                            .into(),
                    );
                    if !selected[0].is_empty() && !groups.contains_key(&selected[0]) {
                        choices.push(Choice::new(
                            &selected[0],
                            &selected[0],
                            "New group on patch",
                        ));
                    }
                }
                _ => {
                    let n = n.ok_or("Select a Block")?;
                    selected.push(case.map_or_else(
                        || prop(n, k).as_str().unwrap_or_default().into(),
                        |i| select_block::read(n, i),
                    ));
                    choices.push(Choice::new(
                        "",
                        if case.is_some() {
                            "Use Group"
                        } else {
                            empty(n, k)
                        },
                        "Clear group filter",
                    ));
                    hint = "Create groups in Fixture setup".into();
                }
            }
            for (name, ids) in groups {
                if k == "showgroup"
                    && ids.len() == self.group.len()
                    && ids.iter().all(|id| self.group.contains(id))
                {
                    selected.push(name.clone())
                }
                if let Some(edit) = &mut membership {
                    let n = edit.targets.iter().filter(|id| ids.contains(id)).count();
                    if n == edit.targets.len() {
                        selected.push(name.clone());
                    } else if n > 0 {
                        edit.partial.insert(name.clone());
                    }
                    choices.push(Choice::new(
                        &name,
                        &name,
                        &format!(
                            "{n} of {} selected fixtures · {} total",
                            edit.targets.len(),
                            ids.len()
                        ),
                    ));
                    continue;
                }
                let names = ids
                    .iter()
                    .filter_map(|id| fixture(p, id))
                    .map(|f| f.name.as_str())
                    .take(4)
                    .collect::<Vec<_>>()
                    .join(", ");
                choices.push(Choice::new(
                    &name,
                    &name,
                    &format!("{} · {names}", ids.len()),
                ));
            }
        } else {
            let n = n.ok_or("Select a Block")?;
            let value = case.map_or_else(|| prop(n, k), |i| json!(select_block::read(n, i)));
            label(p, n, k, &value).ok_or("This property has no selector")?;
            let current = value.as_str().unwrap_or_default();
            if multiple {
                selected = strings(value.clone())
            } else {
                selected.push(current.into())
            }
            if let Some(kind) = spatial(n, k) {
                title = format!("{k}  /  {}", kind.rsplit('.').next().unwrap());
                let here = owner(d);
                let all = multiple
                    && !n.drivers.contains_key("All emitters")
                    && prop(n, "All emitters") == true;
                if !multiple {
                    choices.push(Choice::new("", "None", "Disconnect"))
                } else if all {
                    selected.clear();
                    title = "All linked · edit subset".into();
                } else if n.drivers.contains_key("All emitters") {
                    title = "Subset when All is off".into()
                }
                hint = format!(
                    "Add a compatible {} Block",
                    kind.rsplit('.').next().unwrap()
                );
                visit(p, |f, l, item| {
                    if item.behavior != kind {
                        return;
                    }
                    let id = format!("{f}/{l}/{}", item.id);
                    let target = if multiple {
                        prop(item, "System")
                    } else {
                        Value::Null
                    };
                    let target = target.as_str().unwrap_or_default();
                    let note = if multiple {
                        if target == here {
                            if all {
                                selected.push(id.clone())
                            }
                            "Linked"
                        } else if target.is_empty() || resolve(p, target).is_none() {
                            "Link on apply"
                        } else {
                            return;
                        }
                    } else {
                        kind.rsplit('.').next().unwrap()
                    };
                    let enabled = p.content[f][l].as_ref().is_some_and(|s| s.enabled)
                        && prop(item, "Enabled") != false;
                    let state = if enabled { "" } else { " · Disabled" };
                    let name = fixture(p, f).map_or(f, |x| &x.name);
                    choices.push(Choice::new(
                        &id,
                        &format!("{name} · L{} #{}", l + 1, item.id),
                        &format!("{note}{state} · {id}"),
                    ));
                });
            } else {
                match k {
                    "Fixture" => {
                        if let Some(f) = fixture(p, current) {
                            selected[0] = f.id.clone()
                        }
                        choices.push(Choice::new("", empty(n, k), "Clear fixture reference"));
                        for f in &p.fixtures {
                            choices.push(Choice::new(
                                &f.id,
                                &f.name,
                                &format!(
                                    "{} · {} · {}",
                                    f.id,
                                    map_add::output_name(&f.output),
                                    map_add::address(f)
                                ),
                            ));
                        }
                    }
                    "Channel" => {
                        choices.push(Choice::new("", empty(n, k), "Clear channel"));
                        let mut names = BTreeSet::new();
                        visit(p, |_, _, x| {
                            if x.behavior == "Light.Emitter"
                                && let Some(ch) = prop(x, k).as_str().filter(|ch| !ch.is_empty())
                            {
                                names.insert(ch.to_string());
                            }
                        });
                        for ch in names {
                            choices.push(Choice::new(&ch, &ch, "Emitter channel"))
                        }
                    }
                    "Transition" => {
                        choices.push(Choice::new("", "Instant", "Apply immediately"));
                        choices.push(Choice::new(
                            "Transition.Fade",
                            "Fade",
                            "Use transition duration",
                        ));
                    }
                    "Layer" => {
                        selected[0] = (value.as_f64().unwrap_or_default() as usize).to_string();
                        let layers = if n.behavior == "Create.Copycat" {
                            let target = prop(n, "Fixture");
                            let id = fixture(p, target.as_str().unwrap_or_default())
                                .map_or("", |f| f.id.as_str());
                            hint = "Choose a source fixture with layers".into();
                            p.content.get(id).map(Vec::as_slice).unwrap_or_default()
                        } else {
                            &[]
                        };
                        for i in 0..if n.behavior == "Create.Copycat" {
                            layers.len()
                        } else {
                            32
                        } {
                            let detail = layers.get(i).map_or("Destination", |s| {
                                s.as_ref().map_or("Empty", |s| s.name.as_str())
                            });
                            choices.push(Choice::new(
                                &i.to_string(),
                                &format!("Layer {}", i + 1),
                                detail,
                            ));
                        }
                    }
                    _ => {
                        let registry = source.unwrap_or(k);
                        if source.is_some() {
                            title = format!("{registry} binding")
                        }
                        if k != "Effect" {
                            choices.push(Choice::new("", "None", "Clear reference"))
                        }
                        hint = format!("No registered {} matches", registry.to_lowercase());
                        for name in self.rig.registry.get(registry).into_iter().flatten() {
                            choices.push(Choice::new(name, name, "Registered in session"))
                        }
                    }
                }
            }
        }
        if choices.len() == 1 && choices[0].id.is_empty() && !create && k != "Fixture" {
            choices[0].detail = if k == "Channel" {
                "Add a Light Emitter to define a channel".into()
            } else {
                hint.clone()
            };
        }
        for id in &selected {
            if !choices.iter().any(|c| c.id == *id) {
                let mut item = Choice::new(
                    id,
                    id,
                    if source.is_some() {
                        "Bound · waiting for input"
                    } else if multiple {
                        "Unavailable · deselect to remove"
                    } else {
                        "Unavailable · choose a replacement"
                    },
                );
                item.missing = true;
                choices.insert(0, item);
            }
        }
        let cursor = choices
            .iter()
            .position(|c| selected.contains(&c.id))
            .unwrap_or_default();
        if let Some(i) = case {
            title = format!("Input {} · {k}", i + 1);
        }
        let mut m = Selector {
            handheld: self.layout.phone.handheld,
            membership,
            batch: None,
            key: key.into(),
            owner: owner(d),
            revision: self.serial,
            title,
            hint,
            anchor: self.at,
            bounds: Box2::default(),
            query: String::new(),
            editor: Editor::new("", false),
            filtered: (0..choices.len()).collect(),
            choices,
            rows: Rows::default(),
            cursor,
            initial: if multiple { selected.clone() } else { vec![] },
            selected,
            multiple,
            binding: source.is_some(),
            create: create && (k != "Channel" || n.is_some_and(|x| x.behavior == "Light.Emitter")),
        };
        m.layout(self.size);
        m.anchor.y = m.bounds.y + 60.;
        m.rows.reveal(m.cursor);
        self.browser.editing = false;
        self.focus.clear();
        self.selector = Some(m);
        Ok(())
    }
    pub fn reference_action(&mut self, action: &str) -> Result<(), String> {
        let Some(m) = self.selector.as_mut() else {
            return Ok(());
        };
        if action == "close" {
            self.selector = None;
            self.focus.clear();
            return Ok(());
        }
        if action == "search" || action == "body" {
            return Ok(());
        }
        if m.revision != self.serial || owner(&self.doc) != m.owner {
            self.selector = None;
            return Err("Selection changed · reopen the picker".into());
        }
        if m.batch.is_some() && matches!(action, "back" | "apply") {
            if action == "apply" && m.selected.is_empty() {
                return Ok(());
            }
            return self.group_step(action == "back");
        }
        if action == "clear" {
            m.query.clear();
            m.editor = Editor::new("", false);
            m.filter();
            self.focus = "ref:search".into();
            return Ok(());
        }
        if action != "apply" {
            let id = if action == "create" && m.can_create() {
                let name = m.query.trim().to_string();
                m.choices.push(Choice::new(&name, &name, "New on apply"));
                m.query.clear();
                m.editor = Editor::new("", false);
                m.filter();
                name
            } else {
                let index = action.parse::<usize>().map_err(|_| "Invalid choice")?;
                if !m.filtered.contains(&index) {
                    return Ok(());
                }
                let Some(c) = m.choices.get(index) else {
                    return Ok(());
                };
                if c.missing && (!m.multiple || !m.selected.contains(&c.id)) {
                    return Ok(());
                }
                c.id.clone()
            };
            if m.multiple {
                m.cursor = m
                    .filtered
                    .iter()
                    .position(|i| m.choices[*i].id == id)
                    .unwrap_or_default();
                m.rows.reveal(m.cursor);
                // A partially assigned group cycles through all, none and unchanged.
                if m.selected.contains(&id) {
                    m.selected.retain(|s| s != &id);
                    if let Some(edit) = &mut m.membership
                        && edit.partial.contains(&id)
                    {
                        edit.removed.insert(id);
                    }
                } else if !m
                    .membership
                    .as_mut()
                    .is_some_and(|edit| edit.removed.remove(&id))
                {
                    m.selected.push(id)
                }
                return Ok(());
            }
            m.selected = vec![id];
        } else if !m.multiple {
            return Ok(());
        }
        let m = self.selector.take().unwrap();
        self.focus.clear();
        if let Some(mut membership) = m.membership {
            if self.desk.locked {
                return Err("Unlock Perform to edit groups".into());
            }
            membership.removed.extend(
                m.initial
                    .iter()
                    .filter(|name| !m.selected.contains(name))
                    .cloned(),
            );
            let add: Vec<_> = m
                .selected
                .into_iter()
                .filter(|name| !m.initial.contains(name))
                .collect();
            if add.is_empty() && membership.removed.is_empty() {
                return Ok(());
            }
            let mut next = self.doc.clone();
            let mut changed = 0;
            for fixture in &mut next.project.fixtures {
                if !membership.targets.contains(&fixture.id) {
                    continue;
                }
                let original = fixture.groups.clone();
                fixture.groups.retain(|g| !membership.removed.contains(g));
                for name in &add {
                    if !fixture.groups.contains(name) {
                        fixture.groups.push(name.clone())
                    }
                }
                changed += usize::from(original != fixture.groups);
            }
            if changed == 0 {
                return Ok(());
            }
            return self.commit(
                next,
                &format!(
                    "Groups updated · {changed} fixture{}",
                    if changed == 1 { "" } else { "s" }
                ),
            );
        }
        if m.multiple
            && m.selected.len() == m.initial.len()
            && m.selected.iter().all(|id| m.initial.contains(id))
        {
            return Ok(());
        }
        let id = m.selected.first().cloned().unwrap_or_default();
        match m.key.as_str() {
            "dial-params" => self.choose_parameter(&id),
            "dial-options" => {
                let field = self.hand_field().ok_or("Select a parameter")?;
                if field.name != m.title || !field.key.starts_with("choice:") {
                    return Err("Parameter changed".into());
                }
                let key = field.key.clone();
                self.write(
                    &key,
                    json!(id.parse::<usize>().map_err(|_| "Invalid option")?),
                )
            }
            "dial-fixture" | "dial-layer" => self.jump_dial(&m.key, &id),
            "fixturemodel" => self.select_fixture_model(&id),
            "groupnames" => self.write("fixture:groups", json!(m.selected)),
            "showgroup" => {
                let ids: Vec<_> = self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .filter(|f| f.groups.contains(&id))
                    .map(|f| f.id.clone())
                    .collect();
                self.doc
                    .switch(ids.first().ok_or("No fixtures in group")?.clone(), 0);
                self.group = ids.into_iter().collect();
                self.publish(false);
                Ok(())
            }
            "prop:Layer" => self.write(
                &m.key,
                json!(id.parse::<usize>().map_err(|_| "Choose a layer")?),
            ),
            "prop:Emitters" => self.edit("Choose emitters", |d| {
                let kind = spatial(d.node().ok_or("Select a system")?, "Emitters")
                    .ok_or("Select a system")?;
                for reference in &m.selected {
                    if m.choices.iter().any(|c| c.id == *reference && c.missing) {
                        continue;
                    }
                    if let Some(item) =
                        resolve_mut(&mut d.project, reference).filter(|item| item.behavior == kind)
                    {
                        item.properties.insert("System".into(), json!(m.owner));
                    }
                }
                let system = d.selected().ok_or("Select a system")?;
                if !system.drivers.contains_key("All emitters") {
                    system
                        .properties
                        .insert("All emitters".into(), json!(false));
                }
                system
                    .properties
                    .insert("Emitters".into(), json!(m.selected));
                Ok(())
            }),
            "prop:System"
                if self
                    .doc
                    .node()
                    .is_some_and(|n| matches!(n.behavior.as_str(), FUEL | BURST)) =>
            {
                self.edit("Connect emitter", |d| {
                    let emitter = d.node().ok_or("Select an emitter")?;
                    let old = prop(emitter, "System");
                    let kind = spatial(emitter, "System").ok_or("Unknown system type")?;
                    if old != id
                        && let Some(s) = old
                            .as_str()
                            .and_then(|v| resolve_mut(&mut d.project, v))
                            .filter(|x| x.behavior == kind)
                    {
                        let mut ids = strings(prop(s, "Emitters"));
                        ids.retain(|i| i != &m.owner);
                        s.properties.insert("Emitters".into(), json!(ids));
                    }
                    if !id.is_empty() {
                        let s = resolve_mut(&mut d.project, &id)
                            .filter(|x| x.behavior == kind)
                            .ok_or("System unavailable")?;
                        let mut ids = strings(prop(s, "Emitters"));
                        if (s.drivers.contains_key("All emitters")
                            || prop(s, "All emitters") != true)
                            && !ids.contains(&m.owner)
                        {
                            ids.push(m.owner.clone());
                            s.properties.insert("Emitters".into(), json!(ids));
                        }
                    }
                    d.selected()
                        .ok_or("Select an emitter")?
                        .properties
                        .insert("System".into(), json!(id));
                    Ok(())
                })
            }
            _ => self.write(&m.key, json!(id)),
        }
    }
    pub fn reference_key(&mut self, k: &str, ctrl: bool, shift: bool) {
        let Some(m) = self.selector.as_mut() else {
            return;
        };
        match k {
            "escape" => self.cancel(),
            "enter" => {
                let action = if ctrl && m.multiple {
                    "apply".into()
                } else if let Some(i) = m.filtered.get(m.cursor) {
                    i.to_string()
                } else if m.can_create() {
                    "create".into()
                } else {
                    return;
                };
                self.action(&format!("ref:{action}"));
            }
            "arrowup" | "arrowdown" | "tab" => {
                let len = m.filtered.len().max(1);
                m.cursor = if k == "arrowup" || k == "tab" && shift {
                    (m.cursor + len - 1) % len
                } else {
                    (m.cursor + 1) % len
                };
                m.rows.reveal(m.cursor);
            }
            _ => {
                let old = m.query.clone();
                m.editor.key(&mut m.query, k, ctrl, shift, 96, false);
                if old != m.query {
                    m.filter()
                }
            }
        }
    }
}
impl Selector {
    pub fn filter(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.filtered = self
            .choices
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let hay = format!("{} {} {}", c.name, c.id, c.detail).to_lowercase();
                q.split_whitespace()
                    .all(|part| hay.contains(part))
                    .then_some(i)
            })
            .collect();
        self.rows.offset = 0.;
        self.cursor = 0;
        self.rows
            .layout(self.filtered.len(), self.rows.capacity, 46.);
    }
    fn mixed(&self, id: &str) -> bool {
        self.membership
            .as_ref()
            .is_some_and(|edit| edit.partial.contains(id) && !edit.removed.contains(id))
            && !self.selected.iter().any(|g| g == id)
    }
    fn can_create(&self) -> bool {
        self.create
            && !self.query.trim().is_empty()
            && !self.choices.iter().any(|c| c.id == self.query.trim())
    }
    pub fn scroll(&mut self, delta: f32) -> bool {
        self.rows.scroll(delta, Some(&mut self.cursor))
    }
    pub fn layout(&mut self, size: P) {
        let footer = if self.batch.is_some() {
            78.
        } else if self.multiple || self.create {
            52.
        } else {
            8.
        };
        // Keep the Handheld search field still as matches narrow down.
        let hand = self.handheld;
        let count = if hand {
            self.choices.len()
        } else {
            self.filtered.len()
        };
        let capacity = (((size.y - 108. - footer) / 46.) as usize)
            .clamp(1, 8)
            .min(count.max(1));
        self.rows.layout(self.filtered.len(), capacity, 46.);
        let w = (size.x - 16.).clamp(160., 366.);
        let h = 88. + 46. * capacity as f32 + footer;
        let x = if size.x < 540. {
            (size.x - w) * 0.5
        } else {
            self.anchor.x - w * 0.72
        };
        let y = if hand && phone::compact(size) {
            size.y - phone::hand_nav(size) - h - 5.
        } else if size.x < 540. {
            12.
        } else {
            self.anchor.y - 60.
        };
        self.bounds = rect(
            x.clamp(8., (size.x - w - 8.).max(8.)),
            y.clamp(8., (size.y - h - 8.).max(8.)),
            w,
            h,
        );
    }
    #[cfg(target_arch = "wasm32")]
    pub fn announcement(&self) -> String {
        if let Some(i) = self.filtered.get(self.cursor) {
            let item = &self.choices[*i];
            format!(
                "{}. {}. {}. {} of {}. {}",
                self.title,
                item.name,
                item.detail,
                self.cursor + 1,
                self.filtered.len(),
                if self.selected.contains(&item.id) {
                    "Selected"
                } else if self.mixed(&item.id) {
                    "Mixed membership"
                } else {
                    ""
                }
            )
        } else {
            self.hint.clone()
        }
    }
    pub fn paint(&self, c: &mut Canvas) {
        let r = self.bounds;
        c.focus.clear();
        c.text_area = None;
        c.port_hint = None;
        c.outline(r, 12., BASE, 0x486275);
        c.hit(r, "ref:body", "Choose an item");
        c.icon(
            r.at() + p(14., 13.),
            if self.key == "dial-fixture" {
                "lamp-ceiling"
            } else if self.key == "fixturemodel" {
                "box"
            } else {
                "layers"
            },
            16.,
            MINT,
        );
        c.caption(r.part(38., 3., r.w - 89., 35.), &self.title, 14., WHITE);
        c.action(
            r.part(r.w - 39., 6., 31., 30.),
            "ref:close",
            "x",
            "Cancel",
            DIM,
        );
        let search = r.part(10., 42., r.w - 20., 36.);
        c.outline(search, 7., BG, MINT);
        c.icon(search.at() + p(9., 10.), "search", 16., DIM);
        self.editor.draw(
            c,
            search.part(31., 1., search.w - 65., 34.),
            &self.query,
            13.,
            if self.create {
                if self.binding {
                    "Find or bind…"
                } else {
                    "Find or create…"
                }
            } else {
                "Find…"
            },
        );
        c.hit(search, "ref:search", "Search choices");
        if !self.query.is_empty() {
            c.action(
                search.part(search.w - 32., 3., 28., 30.),
                "ref:clear",
                "x",
                "Clear",
                DIM,
            )
        }
        let top = if let Some(batch) = &self.batch {
            c.caption(r.part(14., 80., r.w - 28., 28.), &batch.summary, 12., MINT);
            114.
        } else {
            88.
        };
        let list = r.part(6., top, r.w - 12., self.rows.capacity as f32 * 46.);
        c.clip(list);
        if self.filtered.is_empty() {
            c.caption(list.inset(8.), &self.hint, 12., DIM)
        }
        for j in self.rows.range() {
            let index = self.filtered[j];
            let item = &self.choices[index];
            let b = list.part(
                2.,
                (j - self.rows.first()) as f32 * 46. - self.rows.inset(),
                list.w - 10.,
                44.,
            );
            let on = self.selected.contains(&item.id);
            let mixed = self.mixed(&item.id);
            let tone = if item.missing {
                GOLD
            } else if on {
                MINT
            } else {
                WHITE
            };
            let skipped = self.batch.is_some() && item.missing;
            if !skipped && (b.has(c.at) || j == self.cursor || on) {
                c.outline(
                    b,
                    6.,
                    if on { 0x193436 } else { HOVER },
                    if b.has(c.at) {
                        MINT
                    } else if j == self.cursor {
                        0x536884
                    } else {
                        EDGE
                    },
                )
            }
            let mark = b.part(10., 13., 18., 18.);
            if skipped {
                c.icon(mark.at(), "minus", 18., GOLD)
            } else {
                c.outline(
                    mark,
                    if self.multiple { 4. } else { 9. },
                    if on { tone } else { BG },
                    if on { tone } else { 0x5a6f88 },
                );
                if on {
                    c.icon(mark.at() + p(2., 2.), "check", 14., BG)
                } else if mixed {
                    c.icon(mark.at() + p(1., 1.), "minus", 16., GOLD)
                }
            }
            c.caption(b.part(39., 2., b.w - 45., 21.), &item.name, 13., tone);
            let pending = self.membership.as_ref().and_then(|e| {
                if on && !self.initial.contains(&item.id) {
                    Some("Add to all selected fixtures")
                } else if !on && (e.removed.contains(&item.id) || self.initial.contains(&item.id)) {
                    Some("Remove from selected fixtures")
                } else {
                    None
                }
            });
            c.caption(
                b.part(39., 22., b.w - 45., 19.),
                pending.unwrap_or(&item.detail),
                11.,
                if pending.is_some() { MINT } else { DIM },
            );
            if !item.missing || self.multiple && on {
                c.hit(
                    b,
                    format!("ref:{index}"),
                    format!(
                        "{} · {}{}",
                        item.name,
                        item.detail,
                        if on {
                            " · Selected"
                        } else if mixed {
                            " · Mixed"
                        } else {
                            ""
                        }
                    ),
                )
            }
        }
        c.pop();
        self.rows.thumb(c, list);
        if self.batch.is_some() {
            self.batch_footer(c);
            return;
        }
        if self.create || self.multiple {
            let b = r.part(10., r.h - 44., r.w - 20., 34.);
            let w = if self.multiple { b.w - 102. } else { b.w };
            if self.can_create() {
                c.action(
                    b.part(0., 0., w, 34.),
                    "ref:create",
                    "plus",
                    &format!(
                        "{} {}",
                        if self.binding { "Bind" } else { "Create" },
                        self.query.trim()
                    ),
                    MINT,
                )
            } else if self.multiple {
                c.caption(
                    b.part(4., 0., w - 5., 34.),
                    &if let Some(e) = &self.membership {
                        let changed = self
                            .initial
                            .iter()
                            .filter(|n| !self.selected.contains(n))
                            .count()
                            + self
                                .selected
                                .iter()
                                .filter(|n| !self.initial.contains(n))
                                .count()
                            + e.removed.len();
                        if changed == 0 {
                            "Mixed groups stay as is".into()
                        } else {
                            format!("{changed} group edits")
                        }
                    } else {
                        format!("{} selected", self.selected.len())
                    },
                    12.,
                    DIM,
                )
            } else {
                c.caption(
                    b,
                    if self.binding {
                        "Type a name to bind before input"
                    } else {
                        "Type a new name to create"
                    },
                    12.,
                    DIM,
                )
            }
            if self.multiple {
                c.action(
                    b.part(b.w - 94., 0., 94., 34.),
                    "ref:apply",
                    "check",
                    "Apply",
                    MINT,
                )
            }
        }
    }
}
