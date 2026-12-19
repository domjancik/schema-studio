//! Session-owned snapshots. Only the engine evaluates or transitions their graphs.
use super::*;
use schema_rs::model::{ContentEntry, MAX_LAYERS};

#[cfg(test)]
mod tests;

// Older sessions stored an L1 Stack directly, including when mask == 15.
// Keep that representation distinct from a snapshot of every numbered slot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum CueTarget {
    Layers {
        // Each snapshot is independent of the live project. Undo and redo
        // can share this immutable copy even during continuous adjustments.
        layers: std::sync::Arc<[Option<Stack>]>,
        managed: bool,
    },
    Attributes(Box<Stack>),
}

impl Studio {
    pub(super) fn capture_source(
        &self,
        ids: &[String],
        mask: u8,
    ) -> Result<std::borrow::Cow<'_, Doc>, String> {
        if self.desk.locked
            || self.desk.play_requested
            || self.rig.performance["show"]["active"] == true
        {
            return Err("Unlock and release playback before editing looks".into());
        }
        let mut source = std::borrow::Cow::Borrowed(&self.doc);
        if self.desk.include_program {
            for id in ids {
                for (flag, key) in [(1, "Intensity"), (2, "Color"), (4, "X"), (4, "Y"), (4, "Z")] {
                    if mask & flag == 0 {
                        continue;
                    }
                    if let Some(v) = self.live_value(id, key) {
                        let s = source
                            .to_mut()
                            .project
                            .content
                            .get_mut(id)
                            .and_then(|ls| ls.first_mut())
                            .and_then(Option::as_mut)
                            .ok_or("Missing Program layer")?;
                        correct(&mut s.root, key, v)?;
                    }
                }
            }
        }
        Ok(source)
    }
}
impl CueTarget {
    pub(super) fn capture(d: &Doc, id: &str, attributes: bool) -> Result<Self, String> {
        if attributes {
            if let Some(reason) = d.show_issue(id) {
                return Err(format!("{id} · {reason} · use All layers or prepare L1"));
            }
            let mut source = stack(d, id).ok_or("Missing L1")?.clone();
            source.root = target(&source.root).clone();
            Ok(Self::Attributes(Box::new(source)))
        } else {
            let layers = d.project.content.get(id).ok_or("Missing fixture layers")?;
            Ok(Self::Layers {
                layers: layers.as_slice().into(),
                managed: d.show.managed.contains(id),
            })
        }
    }
}

impl Cue {
    pub(crate) fn all_layers(&self) -> bool {
        matches!(self.items.values().next(), Some(CueTarget::Layers { .. }))
    }

    pub(crate) fn needs_show_l1(&self, id: &str) -> bool {
        matches!(self.items.get(id), Some(CueTarget::Attributes(_)))
    }

    pub(super) fn recall_entries(&self, d: &mut Doc) -> Result<Vec<ContentEntry>, String> {
        let mut entries = Vec::new();
        for (id, item) in &self.items {
            let live = d
                .project
                .content
                .get(id)
                .ok_or_else(|| format!("Missing fixture {id}"))?;
            match item {
                CueTarget::Layers { layers, managed } => {
                    if layers.is_empty() || layers.len() > MAX_LAYERS || !self.all_layers() {
                        return Err("Invalid fixture layer snapshot".into());
                    }
                    // Holes and disabled stacks are meaningful. Clear material
                    // added since capture without renumbering slots or pins.
                    for layer in 0..layers.len().max(live.len()) {
                        let saved = layers.get(layer).cloned().flatten();
                        entries.push(ContentEntry {
                            fixture: id.clone(),
                            layer,
                            stack: saved,
                        });
                    }
                    if *managed {
                        d.show.managed.insert(id.clone());
                    } else {
                        d.show.managed.remove(id);
                    }
                }
                CueTarget::Attributes(source) => {
                    if self.all_layers() {
                        return Err("Mixed look scopes".into());
                    }
                    if let Some(reason) = d.show_issue(id) {
                        return Err(format!("{id} · {reason} · attribute recall stopped"));
                    }
                    let prev = stack(d, id).ok_or("Missing L1")?;
                    let next = recall_stack(prev, self, source)?;
                    entries.push(ContentEntry {
                        fixture: id.clone(),
                        layer: 0,
                        stack: Some(next),
                    });
                }
            }
            d.show.manual.remove(id);
        }
        if self.fade > 0. && self.all_layers() {
            remap_spatial_links(&d.project, &mut entries, self.fade)?;
        }
        Ok(entries)
    }
}

// Spatial links encode fixture/layer/node. FadeContent gives incoming nodes
// fresh IDs. Ask the same engine for those IDs without advancing a frame.
fn remap_spatial_links(
    project: &Project,
    entries: &mut [ContentEntry],
    duration: f64,
) -> Result<(), String> {
    fn linked(n: &Node) -> bool {
        (n.behavior.starts_with("Spatial.")
            && ["System", "Heat system", "Emitters"]
                .iter()
                .any(|k| n.properties.contains_key(*k)))
            || n.children.iter().chain(n.drivers.values()).any(linked)
    }
    if !entries
        .iter()
        .any(|e| e.stack.as_ref().is_some_and(|s| linked(&s.root)))
    {
        return Ok(());
    }
    let mut preview = EngineSession::new(project.clone())?;
    preview.command(
        Command::FadeContent {
            entries: entries.to_vec(),
            duration,
        },
        Some(0),
    )?;
    let projected = preview.publication().project;
    let mut ids = BTreeMap::new();
    fn collect(prefix: &str, saved: &Node, next: &Node, ids: &mut BTreeMap<String, String>) {
        if saved.behavior.starts_with("Spatial.") && saved.id != next.id {
            ids.insert(
                format!("{prefix}/{}", saved.id),
                format!("{prefix}/{}", next.id),
            );
        }
        for (a, b) in saved
            .children
            .iter()
            .chain(saved.drivers.values())
            .zip(next.children.iter().chain(next.drivers.values()))
        {
            collect(prefix, a, b, ids)
        }
    }
    for e in entries.iter() {
        let Some(saved) = &e.stack else { continue };
        let live = project.content[&e.fixture]
            .get(e.layer)
            .and_then(Option::as_ref);
        if saved.enabled && live.is_some_and(|s| s.enabled) {
            let next = projected.content[&e.fixture][e.layer]
                .as_ref()
                .filter(|s| s.root.behavior == FADE)
                .and_then(|s| s.root.children.get(1))
                .ok_or("Missing incoming spatial branch")?;
            collect(
                &format!("{}/{}", e.fixture, e.layer),
                &saved.root,
                next,
                &mut ids,
            );
        }
    }
    fn rewrite(n: &mut Node, ids: &BTreeMap<String, String>) {
        let replace = |v: &mut Value| {
            if let Some(key) = v.as_str().and_then(|k| ids.get(k)) {
                *v = json!(key)
            }
        };
        if n.behavior.starts_with("Spatial.") {
            for k in ["System", "Heat system"] {
                if let Some(v) = n.properties.get_mut(k) {
                    replace(v)
                }
            }
            if let Some(Value::Array(v)) = n.properties.get_mut("Emitters") {
                v.iter_mut().for_each(replace);
            }
        }
        for child in n.children.iter_mut().chain(n.drivers.values_mut()) {
            rewrite(child, ids)
        }
    }
    for s in entries.iter_mut().filter_map(|e| e.stack.as_mut()) {
        rewrite(&mut s.root, &ids)
    }
    Ok(())
}
