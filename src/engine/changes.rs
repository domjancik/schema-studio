//! Translate authored document edits into a single session transaction.
//! Only operations the pinned command vocabulary cannot express require replacement.
use super::*;
use schema_rs::model::ContentEntry;
fn diff_layers(
    id: &str,
    old: &[Option<Stack>],
    next: &[Option<Stack>],
    entries: &mut Vec<ContentEntry>,
) -> bool {
    if next.len() < old.len() {
        return false;
    }
    for (layer, stack) in next.iter().enumerate() {
        if old.get(layer) != Some(stack) {
            entries.push(ContentEntry {
                fixture: id.into(),
                layer,
                stack: stack.clone(),
            })
        }
    }
    true
}
pub(crate) fn plan(old: &Project, next: &Project) -> Option<Command> {
    let replace = || {
        Some(Command::ReplaceProject {
            project: Box::new(next.clone()),
        })
    };
    if old.name != next.name || old.version != next.version {
        return replace();
    }
    let mut edits = vec![];
    let mut entries = vec![];
    let previous: BTreeMap<_, _> = old.fixtures.iter().map(|x| (x.id.as_str(), x)).collect();
    let retained: BTreeSet<_> = next.fixtures.iter().map(|x| x.id.as_str()).collect();
    let survivors = old
        .fixtures
        .iter()
        .filter(|x| retained.contains(x.id.as_str()))
        .map(|x| &x.id);
    let additions = next
        .fixtures
        .iter()
        .filter(|x| !previous.contains_key(x.id.as_str()))
        .map(|x| &x.id);
    if !survivors
        .chain(additions)
        .eq(next.fixtures.iter().map(|x| &x.id))
    {
        return replace();
    }
    if next.authoring != old.authoring {
        edits.push(Command::SetAuthoring {
            authoring: next.authoring.clone(),
        })
    }
    if next.output != old.output {
        edits.push(Command::SetOutput {
            config: next.output.clone(),
        })
    }
    if next.dimming != old.dimming {
        edits.push(Command::SetDimming {
            timeline: next.dimming.clone(),
        })
    }
    for (id, m) in &next.dmx_models {
        if old.dmx_models.get(id) != Some(m) {
            edits.push(Command::UpsertDmxModel {
                id: id.clone(),
                model: m.clone(),
            })
        }
    }
    for f in &old.fixtures {
        if !retained.contains(f.id.as_str()) {
            edits.push(Command::RemoveFixture {
                fixture: f.id.clone(),
            })
        }
    }
    for f in &next.fixtures {
        let old_layers = match previous.get(f.id.as_str()) {
            Some(&before) => {
                if before != f {
                    edits.push(Command::SetFixture { fixture: f.clone() })
                }
                old.content
                    .get(&f.id)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            }
            None => {
                edits.push(Command::AddFixture { fixture: f.clone() });
                &[None, None, None]
            }
        };
        let new = next
            .content
            .get(&f.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !diff_layers(&f.id, old_layers, new, &mut entries) {
            return replace();
        }
    }
    for id in old.dmx_models.keys() {
        if !next.dmx_models.contains_key(id) {
            edits.push(Command::RemoveDmxModel { id: id.clone() })
        }
    }
    if !diff_layers(DIR, &old.director, &next.director, &mut entries) {
        return replace();
    }
    if !entries.is_empty() {
        edits.push(Command::ApplyContent { entries })
    }
    match edits.len() {
        0 => None,
        1 => edits.pop(),
        2..=512 => Some(Command::Batch { commands: edits }),
        _ => Some(Command::Batch {
            commands: edits
                .chunks(512)
                .map(|chunk| Command::Batch {
                    commands: chunk.to_vec(),
                })
                .collect(),
        }),
    }
}

// Project client edits and manual backups onto the surviving subtree by ID.
// Only the published graph can tell us which branch the engine has adopted.
fn project_subtree(before: &Stack, after: &Stack, edited: &mut Stack) {
    if before.root.id != after.root.id
        && edited.root.id == before.root.id
        && before.root.find(after.root.id) == Some(&after.root)
    {
        edited.root = edited
            .root
            .find(after.root.id)
            .unwrap_or(&after.root)
            .clone();
    }
}
pub(super) fn sync_manual(doc: &mut Doc, live: &Project) {
    for (id, backup) in &mut doc.show.manual {
        if let (Some(Some(before)), Some(Some(after))) = (
            doc.project.content.get(id).and_then(|slots| slots.first()),
            live.content.get(id).and_then(|slots| slots.first()),
        ) {
            project_subtree(before, after, backup);
        }
    }
}

// A frame may resolve assignments while a client edit is in flight. Keep
// engine changes to untouched layers and pixel maps when that edit arrives.
pub(super) fn reconcile(base: &Project, live: &Project, next: &mut Project) {
    fn merge(a: &[Option<Stack>], b: &[Option<Stack>], out: &mut Vec<Option<Stack>>) {
        if out == a {
            *out = b.to_vec();
            return;
        }
        for (i, slot) in out.iter_mut().enumerate() {
            if a.get(i) == Some(slot)
                && let Some(value) = b.get(i)
            {
                slot.clone_from(value)
            } else if let (Some(Some(before)), Some(Some(after)), Some(edited)) =
                (a.get(i), b.get(i), slot)
            {
                project_subtree(before, after, edited);
            }
        }
    }
    merge(&base.director, &live.director, &mut next.director);
    for (id, out) in &mut next.content {
        if let (Some(a), Some(b)) = (base.content.get(id), live.content.get(id)) {
            merge(a, b, out)
        }
    }
    let before: BTreeMap<_, _> = base.fixtures.iter().map(|f| (&f.id, f)).collect();
    let after: BTreeMap<_, _> = live.fixtures.iter().map(|f| (&f.id, f)).collect();
    for out in &mut next.fixtures {
        if let (Some(a), Some(b)) = (before.get(&out.id), after.get(&out.id))
            && a.pixel_positions == out.pixel_positions
        {
            out.pixel_positions.clone_from(&b.pixel_positions)
        }
    }
}
