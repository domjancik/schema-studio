//! Group application copies one stack at its current layer number. The review
//! and commit use the same source snapshot and eligibility rules.
use super::*;
use schema_rs::model::{ContentEntry, Fixture};

pub(super) struct Batch {
    stack: Stack,
    live: Option<String>,
    layer: usize,
    aim: Option<[f64; 3]>,
    groups: Option<Vec<String>>,
    pub(super) summary: String,
    skipped: usize,
}
impl Batch {
    fn skip(&self, d: &Doc, f: &Fixture) -> Option<&'static str> {
        if self.live.as_ref() == Some(&f.id) {
            return Some("Source fixture");
        }
        if d.show.keep.contains(&f.id) {
            return Some("Keep is on");
        }
        if self.layer == 0 {
            if d.show.manual.contains_key(&f.id) {
                return Some("Manual override active");
            }
            if self.aim.is_none() && d.show.cues.iter().any(|cue| cue.needs_show_l1(&f.id)) {
                return Some("Protected cue target");
            }
        }
        None
    }
    fn copy(&self, f: &Fixture) -> Stack {
        let mut stack = self.stack.clone();
        if let Some(old) = self.aim {
            operator::placement::align_stack(&mut stack, old, f.position)
        }
        if let Some(from) = &self.live {
            // Internal spatial references follow the copied tree. Explicit
            // cross-fixture references stay attached to their named sources.
            let prefix = format!("{from}/{}/", self.layer);
            let to = format!("{}/{}/", f.id, self.layer);
            remap(&mut stack.root, &prefix, &to);
        }
        stack
    }
    fn label(&self, review: bool) -> String {
        let name = if review {
            "Review fixtures"
        } else {
            "Apply to groups"
        };
        format!("{name}  ·  L{}", self.layer + 1)
    }
}
fn remap(n: &mut Node, from: &str, to: &str) {
    fn shift(v: &mut Value, from: &str, to: &str) {
        if let Some(id) = v
            .as_str()
            .and_then(|s| s.strip_prefix(from))
            .filter(|id| id.parse::<u64>().is_ok())
        {
            *v = json!(format!("{to}{id}"))
        }
    }
    if n.behavior.starts_with("Spatial.") {
        for key in ["System", "Heat system"] {
            if let Some(v) = n.properties.get_mut(key) {
                shift(v, from, to)
            }
        }
        if let Some(Value::Array(ids)) = n.properties.get_mut("Emitters") {
            for v in ids {
                shift(v, from, to)
            }
        }
    }
    for child in n.children.iter_mut().chain(n.drivers.values_mut()) {
        remap(child, from, to)
    }
}

impl Studio {
    pub(crate) fn open_group_apply(
        &mut self,
        saved: Option<usize>,
        selection: bool,
    ) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to apply stacks".into());
        }
        let d = &self.doc;
        let layer = d.layer;
        let (stack, live, aim, source) = if let Some(i) = saved {
            (
                self.library.get(i).ok_or("Missing saved stack")?,
                None,
                None,
                "Saved",
            )
        } else {
            let f = d.fixture_index().map(|i| &d.project.fixtures[i]);
            let aim = f
                .filter(|f| layer == 0 && d.show_issue(&f.id).is_none())
                .map(|f| f.position);
            (
                d.stack().ok_or("Choose a layer with a stack")?,
                Some(d.fixture.clone()),
                aim,
                f.map_or("Director", |f| f.name.as_str()),
            )
        };
        let batch = Batch {
            stack: stack.clone(),
            live,
            layer,
            aim,
            groups: None,
            skipped: 0,
            summary: format!(
                "Copy  ·  {source}  /  {}{}",
                stack.name,
                if stack.enabled { "" } else { " · disabled" }
            ),
        };
        self.group_choices(
            batch,
            if selection {
                vec![String::new()]
            } else {
                vec![]
            },
        )?;
        if selection {
            self.reference_action("apply")?
        }
        Ok(())
    }
    fn group_choices(&mut self, batch: Batch, selected: Vec<String>) -> Result<(), String> {
        self.open_reference("stackgroups")?;
        let m = self.selector.as_mut().unwrap();
        if !self.group.is_empty() {
            let names = self
                .doc
                .project
                .fixtures
                .iter()
                .filter(|f| self.group.contains(&f.id))
                .map(|f| f.name.as_str())
                .take(4)
                .collect::<Vec<_>>()
                .join(", ");
            // Empty names are omitted from authored groups, so this ID is reserved.
            m.choices.insert(
                0,
                Choice::new(
                    "",
                    "Current selection",
                    &format!("{} · {names}", self.group.len()),
                ),
            );
        }
        if !m.choices.is_empty() {
            m.hint = "No matching groups".into()
        }
        m.title = batch.label(false);
        m.batch = Some(batch);
        m.selected = selected;
        m.filter();
        m.layout(self.size);
        m.anchor.y = m.bounds.y + 60.;
        Ok(())
    }
    pub(super) fn group_step(&mut self, back: bool) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to apply stacks".into());
        }
        let mut m = self.selector.take().ok_or("Choose groups")?;
        let mut batch = m.batch.take().ok_or("No stack selected")?;
        self.focus.clear();
        if let Some(groups) = batch.groups.take() {
            if back {
                self.group_choices(batch, groups)?;
                if let Some(prev) = self.selector.as_mut() {
                    prev.anchor = m.anchor;
                    prev.layout(self.size);
                }
                return Ok(());
            }
            let ids: BTreeSet<_> = m.selected.iter().collect();
            let mut next = self.doc.clone();
            let mut entries = Vec::with_capacity(ids.len());
            for f in &self.doc.project.fixtures {
                if !ids.contains(&f.id) {
                    continue;
                }
                if batch.skip(&self.doc, f).is_some() {
                    return Err("Targets changed · review groups again".into());
                }
                entries.push(ContentEntry {
                    fixture: f.id.clone(),
                    layer: batch.layer,
                    stack: Some(batch.copy(f)),
                });
                if batch.layer == 0 {
                    if batch.aim.is_some() {
                        next.show.managed.insert(f.id.clone());
                    } else {
                        next.show.managed.remove(&f.id);
                    }
                }
                if f.id == next.fixture {
                    next.route.clear();
                    next.selection = batch.stack.root.id;
                }
            }
            if entries.is_empty() || entries.len() != ids.len() {
                return Err("Choose valid target fixtures".into());
            }
            let count = entries.len();
            let name = format!(
                "Applied L{} to {count} fixture{}",
                batch.layer + 1,
                if count == 1 { "" } else { "s" }
            );
            self.command_edit(next, &name, Command::ApplyContent { entries })?;
            if ids.contains(&self.doc.fixture) {
                self.folded.clear();
                self.show_quick(false)
            }
            self.say(name);
            return Ok(());
        }
        let groups = std::mem::take(&mut m.selected);
        let selected: BTreeSet<_> = groups.iter().map(String::as_str).collect();
        let mut refs = BTreeSet::new();
        let mut dynamic = false;
        operator::routing::sources(&batch.stack.root, batch.layer, &mut refs, &mut dynamic);
        let mut skipped = vec![];
        m.choices.clear();
        for f in &self.doc.project.fixtures {
            if !(selected.contains("") && self.group.contains(&f.id)
                || f.groups
                    .iter()
                    .any(|g| !g.is_empty() && selected.contains(g.as_str())))
            {
                continue;
            }
            if let Some(reason) = batch.skip(&self.doc, f) {
                let mut row = Choice::new(&f.id, &f.name, &format!("Skip · {reason}"));
                row.missing = true;
                skipped.push(row);
                continue;
            }
            let slots = self
                .doc
                .project
                .content
                .get(&f.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let mut info = match slots.get(batch.layer) {
                Some(Some(old)) => format!("Replace {}", old.name),
                Some(None) => "Fill empty layer".into(),
                None => "Add missing layer".into(),
            };
            if let Some(&i) = refs.iter().find(|&&i| {
                slots
                    .get(i)
                    .and_then(Option::as_ref)
                    .is_none_or(|s| !s.enabled)
            }) {
                info = format!("L{} offline · {info}", i + 1);
            } else if dynamic {
                info = format!("Driven layer · {info}")
            }
            m.choices
                .push(Choice::new(&f.id, &f.name, &format!("{info} · {}", f.id)));
            m.selected.push(f.id.clone());
        }
        batch.skipped = skipped.len();
        batch.groups = Some(groups);
        m.choices.extend(skipped);
        m.title = batch.label(true);
        m.batch = Some(batch);
        m.hint = "No matching fixtures".into();
        m.query.clear();
        m.editor = Editor::new("", false);
        m.filter();
        m.layout(self.size);
        m.anchor.y = m.bounds.y + 60.;
        self.selector = Some(m);
        Ok(())
    }
}
impl Selector {
    pub(super) fn batch_footer(&self, c: &mut Canvas) {
        let Some(batch) = &self.batch else { return };
        let b = self
            .bounds
            .part(10., self.bounds.h - 45., self.bounds.w - 20., 35.);
        let review = batch.groups.is_some();
        let count = self.selected.len();
        let start = if review {
            c.action(
                b.part(0., 0., 35., 35.),
                "ref:back",
                "undo-2",
                "Back to groups",
                WHITE,
            );
            43.
        } else {
            0.
        };
        let w = 102f32.min(b.w * 0.42);
        let note = if review {
            if batch.skipped > 0 {
                format!("{count} picked · {} skipped", batch.skipped)
            } else {
                format!("{count} fixture{}", if count == 1 { "" } else { "s" })
            }
        } else {
            format!("{count} group{}", if count == 1 { "" } else { "s" })
        };
        c.caption(
            b.part(start, 0., b.w - start - w - 4., 35.),
            &note,
            12.,
            DIM,
        );
        let action = b.part(b.w - w, 0., w, 35.);
        let label = if review { "Apply" } else { "Review" };
        if count > 0 {
            c.action(
                action,
                "ref:apply",
                if review { "check" } else { "layers" },
                label,
                MINT,
            )
        } else {
            c.outline(action, 6., BG, EDGE);
            c.caption(action.part(16., 0., w - 18., 35.), label, 12., MUTED)
        }
    }
}
