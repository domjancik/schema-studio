//! Project persistence. The engine owns the folder format, validation and identity.
use super::*;
use schema_rs::project_folder::{self, Folder};
use std::path::{Path, PathBuf};

const EDITOR: &str = "editor.json";

// The current graph, Show, images, LED data and resources live only in the bundle.
// Navigation and undo still belong to the Studio document.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Editor {
    fixture: String,
    layer: usize,
    selection: u64,
    route: Vec<(u64, String)>,
    group: BTreeSet<String>,
    layout: Layout,
    stack_order: Vec<String>,
    #[serde(skip_serializing)]
    library: Vec<Stack>,
    undo: Vec<(Doc, String)>,
    redo: Vec<(Doc, String)>,
    history: Vec<(String, Doc)>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// Keep the engine's keys intact. Studio's saved stack list is ordered and
// may contain several versions of a stack with the same display name.
fn include_stacks(bundle: &mut schema_rs::bundle::Bundle, library: &[Stack]) -> Vec<String> {
    let stacks = &mut bundle.assets.stacks;
    let mut used = BTreeSet::new();
    let mut order = Vec::new();
    for stack in library {
        let key = stacks
            .iter()
            .find(|(key, value)| !used.contains(*key) && *value == stack)
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| {
                let mut key = stack.name.trim().to_string();
                if key.is_empty() {
                    key = "Stack".into()
                }
                let mut i = 2;
                let base = key.clone();
                while stacks.contains_key(&key) {
                    key = format!("{base} {i}");
                    i += 1;
                }
                stacks.insert(key.clone(), stack.clone());
                key
            });
        used.insert(key.clone());
        order.push(key);
    }
    order
}

impl Save {
    fn folder(
        mut self,
        id: String,
        mut extras: BTreeMap<String, Vec<u8>>,
    ) -> Result<Folder, String> {
        let mut bundle = self.doc.engine_bundle()?;
        let stack_order = include_stacks(&mut bundle, &self.library);
        // An external editor can change the current images. Pool history separately.
        self.images(false, false)?;
        let editor = Editor {
            fixture: self.doc.fixture,
            layer: self.doc.layer,
            selection: self.doc.selection,
            route: self.doc.route,
            group: self.group,
            layout: self.layout,
            stack_order,
            library: vec![],
            undo: self.undo,
            redo: self.redo,
            history: self.history,
        };
        extras.insert(EDITOR.into(), serde_json::to_vec(&editor).map_err(err)?);
        Ok(Folder { id, bundle, extras })
    }

    fn from_folder(folder: Folder) -> Result<Self, String> {
        let editor: Editor = folder
            .extras
            .get(EDITOR)
            .map(|raw| serde_json::from_slice(raw))
            .transpose()
            .map_err(err)?
            .unwrap_or_default();
        let mut b = folder.bundle;
        let mut library = editor.library;
        let mut seen = BTreeSet::new();
        for key in editor.stack_order.iter().chain(b.assets.stacks.keys()) {
            if seen.insert(key)
                && let Some(stack) = b.assets.stacks.get(key)
            {
                library.push(stack.clone());
            }
        }
        b.project.output.enabled = false;
        map_art::check_images(&b.project)?;
        let mut doc = Doc::new(std::mem::replace(&mut b.project, seed()));
        if b.plugins != Default::default()
            || !b.resources.is_empty()
            || json!(b.assets) != json!(schema_rs::bundle::Assets::default())
        {
            doc.extras = Some(serde_json::to_string(&b).map_err(err)?);
            crate::bridge::bundled(doc.project.clone(), doc.extras.as_deref())?;
        }
        if !editor.fixture.is_empty() {
            doc.fixture = editor.fixture;
            doc.layer = editor.layer;
            doc.selection = editor.selection;
            doc.route = editor.route;
        }
        let mut save = Self {
            revision: String::new(),
            group: editor.group,
            doc,
            layout: editor.layout,
            library,
            undo: editor.undo,
            redo: editor.redo,
            history: editor.history,
        };
        save.images(true, false)?;
        save.validate()?;
        Ok(save)
    }
}

fn new_id() -> Result<String, String> {
    let mut bytes = [0; 16];
    #[cfg(not(target_arch = "wasm32"))]
    getrandom::fill(&mut bytes).map_err(err)?;
    #[cfg(target_arch = "wasm32")]
    web_sys::window()
        .and_then(|w| w.crypto().ok())
        .and_then(|c| c.get_random_values_with_u8_array(&mut bytes).ok())
        .ok_or("Browser random source unavailable")?;
    Ok(project_folder::uuid(bytes))
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct Entry {
    id: String,
    name: String,
    path: PathBuf,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Projects {
    pub(crate) id: String,
    pub(crate) path: PathBuf,
    pub(crate) root: PathBuf,
    entries: Vec<Entry>,
    warning: String,
    confirm: Option<(String, u64)>,
    baseline: Option<u64>,
}
impl Default for Projects {
    fn default() -> Self {
        Self {
            #[cfg(not(test))]
            root: PathBuf::from("saves"),
            #[cfg(test)]
            root: std::env::temp_dir().join(new_id().unwrap()),
            entries: vec![],
            id: String::new(),
            path: PathBuf::new(),
            warning: String::new(),
            confirm: None,
            baseline: None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use super::*;
    use std::fs;
    pub(super) fn read(path: &Path) -> Result<Option<Folder>, String> {
        if !path.try_exists().map_err(err)? {
            return Ok(None);
        }
        Folder::load(path).map(Some)
    }
    pub(super) fn write(path: &Path, folder: &Folder) -> Result<(), String> {
        folder.save(path)
    }
    pub(super) fn list(root: &Path) -> Result<Vec<PathBuf>, String> {
        if !root.try_exists().map_err(err)? {
            return Ok(vec![]);
        }
        let mut paths = vec![];
        for item in fs::read_dir(root).map_err(err)? {
            let entry = item.map_err(err)?;
            if entry.file_type().map_err(err)?.is_dir()
                && entry.path().join("schema.json").is_file()
            {
                paths.push(entry.path());
            }
        }
        Ok(paths)
    }
    pub(super) fn legacy(root: &Path, key: &str) -> Result<Option<String>, String> {
        let path = root.join(format!("{key}.json"));
        if !path.try_exists().map_err(err)? {
            return Ok(None);
        }
        fs::read_to_string(path).map(Some).map_err(err)
    }
    pub(super) fn marker(root: &Path, key: &str, id: &str) -> Result<(), String> {
        fs::write(root.join(format!("{key}.json")), json!(id).to_string()).map_err(err)
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or("Browser storage unavailable".into())
    }
    fn key(path: &Path) -> String {
        format!("schema-folder:{}", path.display())
    }
    pub(super) fn read(path: &Path) -> Result<Option<Folder>, String> {
        let Some(raw) = storage()?
            .get_item(&key(path))
            .map_err(|_| "Cannot read browser project")?
        else {
            return Ok(None);
        };
        let data: BTreeMap<String, String> = serde_json::from_str(&raw).map_err(err)?;
        let files = data
            .into_iter()
            .map(|(k, v)| Ok((k, STANDARD.decode(v).map_err(err)?)))
            .collect::<Result<_, String>>()?;
        Folder::from_files(&files).map(Some)
    }
    pub(super) fn write(path: &Path, folder: &Folder) -> Result<(), String> {
        let files: BTreeMap<_, _> = folder
            .files()?
            .into_iter()
            .map(|(k, v)| (k, STANDARD.encode(v)))
            .collect();
        storage()?
            .set_item(&key(path), &serde_json::to_string(&files).map_err(err)?)
            .map_err(|_| "Browser storage full or unavailable".into())
    }
    pub(super) fn list(root: &Path) -> Result<Vec<PathBuf>, String> {
        let st = storage()?;
        let prefix = format!("{}/", key(root));
        let mut paths = vec![];
        for i in 0..st.length().map_err(|_| "Cannot list browser projects")? {
            if let Some(k) = st.key(i).ok().flatten()
                && let Some(id) = k.strip_prefix(&prefix)
            {
                paths.push(root.join(id))
            }
        }
        Ok(paths)
    }
    pub(super) fn legacy(_: &Path, key: &str) -> Result<Option<String>, String> {
        storage()?
            .get_item(&format!("atelier-{key}"))
            .map_err(|_| "Cannot read legacy project".into())
    }
    pub(super) fn marker(_: &Path, key: &str, id: &str) -> Result<(), String> {
        storage()?
            .set_item(&format!("atelier-{key}"), &json!(id).to_string())
            .map_err(|_| "Cannot record migration".into())
    }
}

// This is a stale-write check for single-writer folders, not a persisted revision.
fn baseline(folder: &Folder) -> Result<u64, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    serde_json::to_vec(&folder.bundle)
        .map_err(err)?
        .hash(&mut hash);
    folder.extras.get(EDITOR).hash(&mut hash);
    Ok(hash.finish())
}

impl Projects {
    fn library(&self) -> PathBuf {
        self.root.join("projects")
    }
    fn backup(&self, id: &str) -> PathBuf {
        self.root.join("recovery").join(id)
    }
    fn migrate(&self, index: usize) -> Result<(), String> {
        let key = format!("session-{index}");
        let marker = format!("{key}-converted");
        if backend::legacy(&self.root, &marker)?.is_some() {
            return Ok(());
        }
        let raw = backend::legacy(&self.root, &key)?;
        let old = backend::legacy(&self.root, &format!("{key}-previous"))?;
        if raw.is_none() && old.is_none() {
            return Ok(());
        }
        let id = new_id()?;
        let previous = old.as_deref().and_then(|text| Save::decode(text).ok());
        let current = match raw
            .as_deref()
            .ok_or_else(|| "Missing current save".to_string())
            .and_then(Save::decode)
        {
            Ok(s) => {
                if let Some(save) = previous {
                    backend::write(
                        &self.backup(&id),
                        &save.folder(id.clone(), Default::default())?,
                    )?;
                }
                s
            }
            Err(e) => previous.ok_or(e)?,
        };
        let path = self.library().join(&id);
        let folder = current.folder(id.clone(), Default::default())?;
        backend::write(&path, &folder)?;
        let check = backend::read(&path)?.ok_or("Conversion failed")?;
        Save::from_folder(check)?;
        backend::marker(&self.root, &marker, &id)
    }
    fn scan(&mut self) {
        self.warning.clear();
        for i in 1..=3 {
            if let Err(e) = self.migrate(i) {
                self.warning = format!("Legacy save {i} · {e}")
            }
        }
        let mut paths = match backend::list(&self.library()) {
            Ok(v) => v,
            Err(e) => {
                self.warning = e;
                return;
            }
        };
        if !self.path.as_os_str().is_empty() && !paths.contains(&self.path) {
            paths.push(self.path.clone())
        }
        self.entries.clear();
        for path in paths {
            match backend::read(&path) {
                Ok(Some(f)) => self.entries.push(Entry {
                    id: f.id,
                    name: f.bundle.project.name,
                    path,
                }),
                Ok(None) => (),
                Err(e) => self.warning = format!("Unreadable project · {e}"),
            }
        }
        self.entries
            .sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    }
}

impl Studio {
    pub fn refresh_names(&mut self) {
        self.projects.scan()
    }
    pub(crate) fn switch_project(&mut self, doc: &Doc) {
        self.detach_project();
        self.library = doc
            .extras
            .as_ref()
            .and_then(|raw| serde_json::from_str::<schema_rs::bundle::Bundle>(raw).ok())
            .map(|bundle| bundle.assets.stacks.into_values().collect())
            .unwrap_or_default();
    }
    fn detach_project(&mut self) {
        self.projects.baseline = None;
        self.projects.id.clear();
        self.projects.path.clear();
        self.projects.confirm = None;
        self.revisions = Default::default();
        self.reset_machine();
    }
    fn bind_folder(&mut self, id: String, path: PathBuf, previous: bool) {
        let changed = self.projects.id != id || self.projects.path != path;
        self.projects.path = path;
        self.projects.id = id;
        self.projects.confirm = None;
        if changed {
            self.reset_machine()
        }
        self.revisions.saved = self.revisions().1;
        self.revisions.recovered = None;
        self.revisions.previous = previous;
        let projects = &mut self.projects;
        projects.entries.retain(|entry| entry.path != projects.path);
        projects.entries.push(Entry {
            id: projects.id.clone(),
            path: projects.path.clone(),
            name: self.doc.project.name.clone(),
        });
        projects
            .entries
            .sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    }
    pub(crate) fn transfer_bundle(&self) -> Result<Value, String> {
        let mut bundle = self.doc.engine_bundle()?;
        include_stacks(&mut bundle, &self.library);
        if self.projects.id.is_empty() {
            return Ok(json!(bundle));
        }
        let folder = Folder {
            id: self.projects.id.clone(),
            bundle,
            extras: Default::default(),
        };
        Ok(json!(folder.into_bundle()?))
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.save_folder(false, None)
    }
    fn save_folder(&mut self, copy: bool, custom: Option<PathBuf>) -> Result<(), String> {
        let new = copy || self.projects.id.is_empty();
        let id = if copy {
            new_id()?
        } else if !new {
            self.projects.id.clone()
        } else if let Some(id) = project_folder::project_id(&self.doc.authored()?) {
            id.to_owned()
        } else {
            new_id()?
        };
        let path = custom.unwrap_or_else(|| {
            if new {
                self.projects.library().join(&id)
            } else {
                self.projects.path.clone()
            }
        });
        let old = if new {
            None
        } else {
            let prior = backend::read(&path)?.ok_or("Folder missing · save a copy instead")?;
            if prior.id != id {
                return Err("Project identity changed · reopen first".into());
            }
            if Some(baseline(&prior)?) != self.projects.baseline {
                return Err("Project changed outside Studio · reopen or save a copy".into());
            }
            Some(prior)
        };
        let mut extra = if let Some(ref f) = old {
            f.extras.clone()
        } else if copy && !self.projects.id.is_empty() {
            backend::read(&self.projects.path)?
                .map(|f| f.extras)
                .unwrap_or_default()
        } else {
            Default::default()
        };
        extra.remove(EDITOR);
        let folder = self.snapshot_save().folder(id.clone(), extra)?;
        let mut previous = !new && self.revisions.previous;
        // Validate a transferred identity before using it in any filesystem lookup.
        let files = folder.files()?;
        if new && backend::read(&path)?.is_some() {
            return Err("Project already exists · open it or save a copy".into());
        }
        if let Some(prior) = old
            && prior.files()? != files
            && self.revisions.recovered.is_none()
        {
            backend::write(&self.projects.backup(&id), &prior)?;
            previous = true;
        }
        backend::write(&path, &folder)?;
        let check = backend::read(&path)?.ok_or("Project missing after save")?;
        if check.files()? != files {
            return Err("Project changed during save · reopen to check".into());
        }
        if copy {
            self.stop_output("Project copy created");
        }
        self.projects.baseline = Some(baseline(&check)?);
        self.bind_folder(id, path, previous);
        self.say(if self.node.edit_badge().is_some() {
            "Saved locally · no node commit"
        } else {
            "Project saved"
        });
        Ok(())
    }
    pub fn load(&mut self) -> Result<(), String> {
        if self.projects.id.is_empty() {
            self.action("open:Projects");
            return Ok(());
        }
        self.restore_save(false)
    }
    pub fn restore_save(&mut self, previous: bool) -> Result<(), String> {
        if self.projects.id.is_empty() {
            return Err("Open a project first".into());
        }
        self.open_folder(self.projects.path.clone(), previous)
    }
    fn open_folder(&mut self, path: PathBuf, previous: bool) -> Result<(), String> {
        if self.desk.open && self.desk.locked {
            return Err("Unlock editing to open projects".into());
        }
        let folder = backend::read(&path)?.ok_or("Project folder missing")?;
        let id = folder.id.clone();
        let version = baseline(&folder)?;
        let name = folder.bundle.project.name.clone();
        let backup = backend::read(&self.projects.backup(&id));
        let has_backup = matches!(backup, Ok(Some(_)));
        let saved = if previous {
            let old = backup?.ok_or("No previous save")?;
            if old.id != id {
                return Err("Recovery belongs to a different project".into());
            }
            old
        } else {
            folder
        };
        let s = Save::from_folder(saved)?;
        self.install_save(s)?;
        self.detach_project();
        self.projects.baseline = Some(version);
        self.bind_folder(id, path, has_backup);
        if let Some(entry) = self
            .projects
            .entries
            .iter_mut()
            .find(|e| e.path == self.projects.path)
        {
            entry.name = name;
        }
        if previous {
            self.revisions.saved.clear();
            self.revisions.recovered = Some(self.serial);
            self.say("Recovered previous save · Save to keep")
        } else {
            self.say("Project opened")
        }
        Ok(())
    }
    pub(crate) fn project_action(&mut self, k: &str) -> Result<(), String> {
        match k {
            "copy" => self.save_folder(true, None),
            "refresh" => {
                self.refresh_names();
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            "open" | "as" => {
                self.begin(
                    &format!("folder:{k}"),
                    if k == "open" {
                        "Open project folder · path"
                    } else {
                        "Save copy · new folder path"
                    },
                    String::new(),
                );
                Ok(())
            }
            _ => {
                let index = k.parse::<usize>().map_err(|_| "Unknown project")?;
                let entry = self
                    .projects
                    .entries
                    .get(index)
                    .ok_or("Refresh projects")?
                    .clone();
                if !self.save_status().1
                    && self.projects.confirm.as_ref() != Some(&(entry.id.clone(), self.serial))
                {
                    self.projects.confirm = Some((entry.id, self.serial));
                    self.say("Unsaved work · select again to replace");
                    return Ok(());
                }
                self.open_folder(entry.path, false)
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn folder_path(&mut self, key: &str, path: &str) -> Result<(), String> {
        let path = PathBuf::from(path.trim().trim_matches('"'));
        if !path.is_absolute() {
            return Err("Enter an absolute folder path".into());
        }
        match key {
            "open" => self.open_folder(path, false),
            "as" if !path.try_exists().map_err(err)? => self.save_folder(true, Some(path)),
            _ => Err("Choose a new folder".into()),
        }
    }
    pub(crate) fn project_rows(&self, c: &mut Canvas, mut take: impl FnMut(f32) -> Box2) {
        let q = take(32.);
        c.section(
            q.part(0., 0., q.w - 34., 30.),
            "folder-open",
            "Projects",
            &self.projects.entries.len().to_string(),
        );
        c.action(
            q.part(q.w - 30., 0., 30., 30.),
            "projects:refresh",
            "rotate-ccw",
            "",
            DIM,
        );
        if !self.projects.warning.is_empty() {
            c.caption(take(26.), &self.projects.warning, 12., ROSE);
        }
        for (i, item) in self.projects.entries.iter().enumerate() {
            let row = take(38.);
            let active = item.path == self.projects.path;
            let confirm = self
                .projects
                .confirm
                .as_ref()
                .is_some_and(|(id, s)| id == &item.id && *s == self.serial);
            let name = if confirm {
                "Open and discard changes?"
            } else {
                &item.name
            };
            let tone = if confirm {
                GOLD
            } else if active {
                MINT
            } else {
                WHITE
            };
            c.row(
                row,
                format!("projects:{i}"),
                active,
                &format!("Open {} · {}", item.name, item.path.display()),
            );
            c.caption(row.part(9., 0., row.w - 85., row.h), name, 13., tone);
            c.right(
                row.part(row.w - 74., 0., 68., row.h),
                item.id.get(..8).unwrap_or(""),
                11.,
                DIM,
            );
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn migrated_family_history_and_reusable_stacks_keep_identity_and_playback() {
        let mut s = Studio::new();
        s.doc.switch("fixture-1".into(), 0);
        s.doc.navigate(3);
        s.action("pin:Minimum");
        s.pin_view(4, false).unwrap();
        let mut data = json!({"doc":s.doc, "layout":s.layout, "library":[s.doc.stack().unwrap()],
            "undo":[[s.doc,"Edit"]], "redo":[[s.doc,"Redo"]], "history":[["First",s.doc]]});
        let raw = data
            .to_string()
            .replace("\"Modify.Value.Map\"", "\"Modify.Value.MapTo\"");
        let save = Save::decode(&raw).unwrap();
        let folder = save
            .folder(project_folder::uuid([22; 16]), Default::default())
            .unwrap();
        let loaded =
            Save::from_folder(Folder::from_files(&folder.files().unwrap()).unwrap()).unwrap();
        let pin = loaded.layout.pins.values().next().unwrap();
        assert_eq!(pin.behavior, "Modify.Value.Map");
        for doc in [
            &loaded.doc,
            &loaded.undo[0].0,
            &loaded.redo[0].0,
            &loaded.history[0].1,
        ] {
            assert_eq!(pin.target(doc).unwrap().id, 3);
            assert_eq!(
                doc.node().unwrap().properties["Source Max"].as_f64(),
                Some(1.)
            );
            assert!(!doc.project.output.enabled);
        }
        assert_eq!(
            loaded.library[0].root.find(3).unwrap().behavior,
            "Modify.Value.Map"
        );
        let mut original = crate::engine::Mixer::new(s.doc.project.clone());
        let mut restored = crate::engine::Mixer::new(loaded.doc.project.clone());
        let mut changes = BTreeSet::new();
        for _ in 0..45 {
            let out = restored.frame(None, 0.04);
            assert_eq!(out.channels, original.frame(None, 0.04).channels);
            changes.insert(out.channels[0]);
        }
        assert!(changes.len() > 3);

        // Rename only the Expression owner property, including nested pinned routes.
        let old = json!({"id":1,"behavior":"Create.Value.Expression","properties":{"Expression":"s"},
            "drivers":{"Expression":{"id":2,"behavior":"Create.Value","properties":{"Value":0.4}}},
            "driver_ranges":{"Expression":[0.2,0.7]}});
        data["doc"]["project"]["content"]["fixture-1"][0]["root"] = old;
        data["doc"]["route"] = json!([[1, "Expression"]]);
        data["doc"]["selection"] = json!(2);
        data["layout"]["views"]["4"]["route"] = json!([[1, "Expression"]]);
        for pin in data["layout"]["pins"].as_object_mut().unwrap().values_mut() {
            pin["behavior"] = json!("Create.Value.Expression");
            pin["id"] = json!(1);
            pin["key"] = json!("Expression");
        }
        // The typed migration preserves even an invalid legacy driver. Project
        // validation still rejects drivers on text properties, so check the
        // reference upgrade separately and never bypass validation on open.
        let mut save: Save = serde_json::from_value(data.clone()).unwrap();
        save.layout.upgrade_bindings(&save.doc.project);
        save.doc.upgrade_route();
        assert_eq!(save.doc.route[0].1, "Code");
        assert_eq!(json!(save.layout.views)["4"]["route"][0][1], "Code");
        let pin = save.layout.pins.values().next().unwrap();
        assert_eq!(pin.key, "Code");
        assert_eq!(
            pin.target(&save.doc).unwrap().driver_ranges["Code"],
            [0.2, 0.7]
        );
        assert!(Save::decode(&data.to_string()).is_err());
        let root = &mut data["doc"]["project"]["content"]["fixture-1"][0]["root"];
        root["drivers"] = json!({});
        root["driver_ranges"] = json!({});
        data["doc"]["selection"] = json!(1);
        data["doc"]["route"] = json!([]);
        data["layout"]["views"]["4"]["route"] = json!([]);
        let valid = Save::decode(&data.to_string()).unwrap();
        let pin = valid.layout.pins.values().next().unwrap();
        assert_eq!(pin.target(&valid.doc).unwrap().properties["Code"], "s");
    }

    #[test]
    fn transfer_keeps_id_and_named_stacks_without_overwriting_an_existing_project() {
        let mut s = Studio::new();
        s.action("savecontent");
        s.action("savecontent");
        assert_eq!(s.library.len(), 2);
        s.save().unwrap();
        assert!(s.save_status().1);
        let id = s.projects.id.clone();
        let path = s.projects.path.clone();
        let f = Folder::load(&path).unwrap();
        assert_eq!(f.bundle.assets.stacks.len(), 2);
        assert!(project_folder::project_id(&f.bundle.project).is_none());
        let raw: Value = serde_json::from_slice(&f.extras[EDITOR]).unwrap();
        assert!(raw.get("library").is_none());
        let bundle = s.transfer_bundle().unwrap();
        s.action("savecontent");
        assert!(!s.save_status().1);
        s.action("new");
        assert!(s.library.is_empty());
        let mut imported = Studio::new();
        imported.write("bundle", bundle.clone()).unwrap();
        imported.save().unwrap();
        assert_eq!(imported.projects.id, id);
        imported.load().unwrap();
        assert_eq!(imported.library.len(), 2);
        imported.write("name", json!("After transfer")).unwrap();
        imported.action("undo");
        imported.action("redo");
        assert_eq!(
            imported.transfer_bundle().unwrap()["project"]["authoring"]["schema_project_id"],
            id
        );
        s.write("bundle", bundle).unwrap();
        assert_eq!(s.library.len(), 2);
        assert!(s.save().is_err());
        s.project_action("copy").unwrap();
        assert_ne!(s.projects.id, id);
        assert_eq!(
            s.transfer_bundle().unwrap()["project"]["authoring"]["schema_project_id"],
            s.projects.id
        );
        assert_eq!(
            Folder::load(&s.projects.path)
                .unwrap()
                .bundle
                .assets
                .stacks
                .len(),
            2
        );
    }

    #[test]
    fn identical_new_projects_get_independent_folders() {
        let mut s = Studio::new();
        s.action("new");
        s.save().unwrap();
        let first = s.projects.id.clone();
        s.action("new");
        assert!(s.projects.id.is_empty());
        s.save().unwrap();
        assert_ne!(first, s.projects.id);
        assert_eq!(s.projects.entries.len(), 2);
    }
    #[test]
    fn external_edit_prevents_overwrite_without_losing_local_draft() {
        let mut s = Studio::new();
        s.save().unwrap();
        let path = s.projects.path.clone();
        let mut f = Folder::load(&path).unwrap();
        f.bundle.project.name = "External edit".into();
        f.save(&path).unwrap();
        s.write("name", json!("Local edit")).unwrap();
        assert!(s.save().is_err());
        s.project_action("copy").unwrap();
        assert_eq!(s.doc.project.name, "Local edit");
        assert_eq!(
            Folder::load(&path).unwrap().bundle.project.name,
            "External edit"
        );
    }
    #[test]
    fn migrate_once_keep_original_recovery_history_and_duplicate_names() {
        let mut s = Studio::new();
        let root = s.projects.root.clone();
        fs::create_dir_all(&root).unwrap();
        let previous = s.snapshot_save().encode().unwrap();
        s.write("name", json!("Matinee")).unwrap();
        s.write("checkpoint", json!("Focus")).unwrap();
        let current = s.snapshot_save().encode().unwrap();
        for n in [1, 3] {
            fs::write(root.join(format!("session-{n}.json")), &current).unwrap();
        }
        fs::write(root.join("session-1-previous.json"), &previous).unwrap();
        s.refresh_names();
        s.refresh_names();
        assert_eq!(s.projects.entries.len(), 2, "{}", s.projects.warning);
        let ids: Vec<_> = s.projects.entries.iter().map(|e| e.id.clone()).collect();
        assert_ne!(ids[0], ids[1]);
        let entry = s
            .projects
            .entries
            .iter()
            .find(|e| s.projects.backup(&e.id).is_dir())
            .unwrap()
            .clone();
        s.open_folder(entry.path, false).unwrap();
        assert_eq!(s.doc.project.name, "Matinee");
        assert_eq!(s.marks()[0].0, "Focus");
        assert!(s.revisions.previous);
        s.action("undo");
        assert_eq!(s.doc.project.name, "Afterglow");
        s.action("redo");
        assert_eq!(s.doc.project.name, "Matinee");
        s.restore_save(true).unwrap();
        assert_eq!(s.doc.project.name, "Afterglow");
        assert!(!s.save_status().1);
        assert_eq!(
            fs::read_to_string(root.join("session-1.json")).unwrap(),
            current
        );
        assert_eq!(
            fs::read_to_string(root.join("session-1-previous.json")).unwrap(),
            previous
        );
        assert!(!s.output_state().busy());
    }

    #[test]
    fn authoring_has_one_current_copy_and_reopens_with_redo() {
        let mut s = Studio::new();
        s.desk_action("capture").unwrap();
        s.write("name", json!("Blue room")).unwrap();
        s.write("name", json!("Amber room")).unwrap();
        s.action("undo");
        let project = s.doc.authored().unwrap();
        s.save().unwrap();
        let path = s.projects.path.clone();
        let id = s.projects.id.clone();
        assert!(path.join("schema.json").is_file());
        let mut folder = Folder::load(&path).unwrap();
        assert_eq!(folder.bundle.project, project);
        let data: Value = serde_json::from_slice(&folder.extras[EDITOR]).unwrap();
        assert!(
            data.get("doc").is_none()
                && data.get("project").is_none()
                && data.get("show").is_none()
        );
        folder
            .extras
            .insert("other.txt".into(), b"preserve".to_vec());
        folder.save(&path).unwrap();
        s.load().unwrap();
        assert_eq!(s.doc.authored().unwrap(), project);
        s.action("redo");
        assert_eq!(s.doc.project.name, "Amber room");
        s.save().unwrap();
        assert_eq!(s.projects.id, id);
        assert_eq!(
            Folder::load(&path).unwrap().extras["other.txt"],
            b"preserve"
        );
        s.restore_save(true).unwrap();
        assert_eq!(s.doc.project.name, "Blue room");
        s.project_action("copy").unwrap();
        assert_ne!(s.projects.id, id);
        assert_eq!(s.projects.entries.len(), 2);
        assert_eq!(
            Folder::load(&path).unwrap().bundle.project.name,
            "Amber room"
        );
        s.action("new");
        assert!(s.projects.id.is_empty());
    }

    #[test]
    fn engine_only_folder_and_invalid_editor_do_not_replace_active_work() {
        let mut s = Studio::new();
        let mut f = Folder {
            id: new_id().unwrap(),
            bundle: s.doc.engine_bundle().unwrap(),
            extras: Default::default(),
        };
        let path = s.projects.root.join("external");
        f.bundle.project.name = "External".into();
        f.save(&path).unwrap();
        s.open_folder(path.clone(), false).unwrap();
        assert_eq!(s.doc.project.name, "External");
        s.write("name", json!("Do not discard")).unwrap();
        f.extras.insert(EDITOR.into(), b"bad".to_vec());
        f.save(&path).unwrap();
        assert!(s.open_folder(path, false).is_err());
        assert_eq!(s.doc.project.name, "Do not discard");
    }
}
