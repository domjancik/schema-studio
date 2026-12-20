#[cfg(test)]
mod tests;
// The local engine owns the draft timeline. Only navigation and host context
// follow an undo entry in the client. The slot format remains backwards readable.
use crate::*;
use operator::Book;
use schema_rs::engine::Engine;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Cursor {
    fixture: String,
    pub layer: usize,
    selection: u64,
    route: Vec<(u64, String)>,
    pub layer_change: Option<crate::layers::LayerChange>,
    pub subject: String,
    pub project_name: String,
    extras: Option<String>,
}
impl Cursor {
    pub fn of(d: &Doc) -> Self {
        Self {
            fixture: d.fixture.clone(),
            layer: d.layer,
            selection: d.selection,
            route: d.route.clone(),
            layer_change: d.layer_change.clone(),
            extras: d.extras.clone(),
            project_name: d.project.name.clone(),
            subject: d
                .fixture_index()
                .map(|i| d.project.fixtures[i].name.clone())
                .unwrap_or_else(|| "Director".into()),
        }
    }
    fn apply(&self, p: &Project) -> Doc {
        let mut d = Doc::new(p.clone());
        d.fixture = self.fixture.clone();
        d.layer = self.layer;
        d.selection = self.selection;
        d.route = self.route.clone();
        d.layer_change = self.layer_change.clone();
        d.extras = self.extras.clone();
        d.repair();
        d
    }
}

fn read_show(a: &Value) -> Result<Book, String> {
    let mut v = json!(Book::default());
    if let Some(o) = a.get("show").and_then(Value::as_object) {
        v.as_object_mut().unwrap().extend(o.clone())
    }
    serde_json::from_value(v).map_err(|e| format!("Incompatible Show data · {e}"))
}
impl Doc {
    pub(crate) fn read_authoring(&mut self) -> Result<(), String> {
        if self.project.authoring.is_none() {
            self.show = Default::default();
            self.led.clear();
            self.source = None
        }
        if let Some(a) = &self.project.authoring {
            let a = json!(a);
            self.show = read_show(&a)?;
            self.led = serde_json::from_value(a.get("led").cloned().unwrap_or(json!({})))
                .map_err(|e| format!("Incompatible LED data · {e}"))?;
        }
        self.source = self.project.authoring.take().map(Arc::new);
        // Keep original JSON only when the typed projection cannot reproduce it.
        if let Some(raw) = self.source.take() {
            let mut normalized = self.clone();
            normalized.pack_authoring()?;
            if normalized.project.authoring.as_ref() != Some(raw.as_ref()) {
                self.source = Some(raw)
            }
        }
        Ok(())
    }
    // Skip non-playable metadata during ordinary edits. The worker needs the
    // engine's authored cue/control definitions to run a performance.
    pub(crate) fn playback_project(&self) -> Project {
        if self.show.cues.is_empty() && self.show.controls.is_empty() && self.palette().is_none() {
            return self.project.clone();
        }
        self.authored().unwrap_or_else(|_| self.project.clone())
    }
    pub(crate) fn authored(&self) -> Result<Project, String> {
        let mut d = self.clone();
        d.pack_authoring()?;
        Ok(d.project)
    }
    pub(crate) fn pack_authoring(&mut self) -> Result<(), String> {
        self.project.authoring = self.source.as_deref().cloned();
        if self.project.authoring.is_none() && self.show == Book::default() && self.led.is_empty() {
            return Ok(());
        }
        let mut data = self
            .project
            .authoring
            .as_ref()
            .map(|v| json!(v))
            .unwrap_or_else(|| json!({"version":1,"show":{},"led":{},"extensions":{}}));
        let old = read_show(&data)?;
        if old != self.show {
            let mut show = serde_json::to_value(&self.show).map_err(|e| e.to_string())?;
            if let Some(extra) = data["show"].as_object() {
                for (k, v) in extra {
                    if !matches!(
                        k.as_str(),
                        "cues"
                            | "pages"
                            | "controls"
                            | "next_control"
                            | "original"
                            | "keep"
                            | "current"
                            | "gains"
                            | "manual"
                            | "managed"
                    ) {
                        show[k] = v.clone()
                    }
                }
            }
            data["show"] = show;
        }
        let mut led = serde_json::to_value(&self.led).map_err(|e| e.to_string())?;
        if let Some(recipes) = led.as_object_mut() {
            for (id, recipe) in recipes {
                if let Some(fields) = data["led"][id].as_object() {
                    for (k, v) in fields {
                        if recipe.get(k).is_none() {
                            recipe[k] = v.clone()
                        }
                    }
                }
            }
        }
        if !self.led.is_empty() || data.get("led").is_some() {
            data["led"] = led
        }
        self.project.authoring = Some(serde_json::from_value(data).map_err(|e| e.to_string())?);
        Ok(())
    }
}

pub(crate) type Steps = Vec<(Doc, String)>;
pub(crate) type Marks = Vec<(String, Doc)>;
impl Studio {
    pub(crate) fn timeline(&mut self) -> Result<&mut Engine, String> {
        let mut d = self.doc.clone();
        d.pack_authoring()?;
        if let Some(e) = &mut self.author {
            e.reconcile_current(d.project)?;
        } else {
            self.author = Some(Box::new(Engine::new(d.project)?))
        }
        Ok(self.author.as_deref_mut().unwrap())
    }
    pub(crate) fn record_edit(&mut self, next: &Doc, what: &str) -> Result<(), String> {
        let cursor = Cursor::of(&self.doc);
        let palette_only = next.palette() != self.doc.palette() && next.show == self.doc.show && next.led == self.doc.led && next.project == self.doc.project && next.extras == self.doc.extras;
        let e = self.timeline()?;
        // Full replacement also records a change to the host bundle whose project is identical.
        let project = next.authored()?;
        e.apply(if palette_only {
            Command::SetAuthoring { authoring: project.authoring }
        } else {
            Command::ReplaceProject { project: Box::new(project) }
        })?;
        let count = e.undo_depth();
        self.undo.push((cursor, what.into()));
        if self.undo.len() > count {
            self.undo.drain(..self.undo.len() - count);
        }
        self.redo.clear();
        Ok(())
    }
    pub(crate) fn checkpoint_local(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim().to_owned();
        self.timeline()?
            .apply(Command::SaveCheckpoint { name: name.clone() })?;
        self.history.push((name, Cursor::of(&self.doc)));
        self.say("Local draft checkpoint · save to keep");
        Ok(())
    }
    pub(crate) fn restore_local(&mut self, i: usize) -> Result<(), String> {
        if self.node.previewing() {
            return Err("Stop installation preview before restoring a draft".into());
        }
        let (name, context) = self.history.get(i).ok_or("Missing checkpoint")?.clone();
        let d = context.apply(
            self.timeline()?
                .named(&name)
                .ok_or("Checkpoint no longer exists")?,
        );
        self.commit(d, "Checkpoint restored")
    }
    pub(crate) fn step_local(&mut self, redo: bool) -> Result<Option<(Doc, String)>, String> {
        let Some((context, t)) = (if redo { &self.redo } else { &self.undo }).last().cloned()
        else {
            return Ok(None);
        };
        let mut old = Cursor::of(&self.doc);
        old.layer_change = context.layer_change.clone();
        let e = self.timeline()?;
        e.apply(if redo { Command::Redo } else { Command::Undo })?;
        let d = context.apply(e.project());
        if redo {
            self.redo.pop();
            self.undo.push((old, t.clone()))
        } else {
            self.undo.pop();
            self.redo.push((old, t.clone()))
        }
        Ok(Some((d, t)))
    }
    pub(crate) fn steps(&self, redo: bool, limit: usize) -> Steps {
        let entries = if redo { &self.redo } else { &self.undo };
        entries
            .iter()
            .enumerate()
            .skip(entries.len().saturating_sub(limit))
            .filter_map(|(i, (context, t))| {
                Some((
                    context.apply(self.author.as_ref()?.previous(i, redo)?),
                    t.clone(),
                ))
            })
            .collect()
    }
    pub(crate) fn marks(&self) -> Marks {
        self.history
            .iter()
            .filter_map(|(n, context)| {
                Some((n.clone(), context.apply(self.author.as_ref()?.named(n)?)))
            })
            .chain(self.legacy_marks.iter().cloned())
            .collect()
    }
    pub(crate) fn rehydrate(
        &mut self,
        doc: &Doc,
        undo: Steps,
        redo: Steps,
        marks: Marks,
    ) -> Result<(), String> {
        let mut session = Engine::new(doc.authored()?)?.checkpoint();
        let mut history = vec![];
        let mut legacy = vec![];
        for (n, d) in marks {
            if schema_rs::session::validate_checkpoint_name(&n).is_err()
                || session.checkpoints.contains_key(&n)
                || history.len() >= 32
            {
                legacy.push((n, d));
            } else {
                history.push((n.clone(), Cursor::of(&d)));
                session.checkpoints.insert(n, Arc::new(d.authored()?));
            }
        }
        fn load(
            list: Steps,
            projects: &mut Vec<Arc<Project>>,
        ) -> Result<Vec<(Cursor, String)>, String> {
            list.into_iter()
                .map(|(d, t)| {
                    let c = Cursor::of(&d);
                    projects.push(Arc::new(d.authored()?));
                    Ok((c, t))
                })
                .collect()
        }
        let back = load(undo, &mut session.undo)?;
        let forward = load(redo, &mut session.redo)?;
        self.author = Some(Box::new(Engine::from_session(session)?));
        self.undo = back;
        self.redo = forward;
        self.history = history;
        self.legacy_marks = legacy;
        Ok(())
    }
}
