use crate::*;
mod revisions;
pub use revisions::Revisions;

#[cfg(not(target_arch = "wasm32"))]
pub fn setting(key: &str) -> Option<String> {
    std::env::var(key).ok()
}
#[cfg(target_arch = "wasm32")]
pub fn setting(key: &str) -> Option<String> {
    web_sys::window()?
        .location()
        .search()
        .ok()?
        .trim_start_matches('?')
        .split('&')
        .find_map(|item| {
            let (k, v) = item.split_once('=')?;
            (k == key).then(|| v.into())
        })
}
#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> f64 {
    use std::time::Instant;
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}
#[cfg(target_arch = "wasm32")]
pub fn now() -> f64 {
    web_sys::window().unwrap().performance().unwrap().now() * 0.001
}
#[cfg(not(target_arch = "wasm32"))]
pub fn store(k: &str, value: Option<&str>) -> Option<String> {
    let _ = std::fs::create_dir_all("saves");
    let path = format!("saves/{k}.json");
    if let Some(v) = value {
        std::fs::write(path, v).ok()?;
        None
    } else {
        std::fs::read_to_string(path).ok()
    }
}
#[cfg(target_arch = "wasm32")]
pub fn store(k: &str, value: Option<&str>) -> Option<String> {
    let st = web_sys::window()?.local_storage().ok()??;
    let name = format!("atelier-{k}");
    if let Some(v) = value {
        st.set_item(&name, v).ok()?;
        None
    } else {
        st.get_item(&name).ok()?
    }
}
#[derive(Serialize, Deserialize)]
struct Save {
    #[serde(default)]
    revision: String,
    #[serde(default)]
    group: BTreeSet<String>,
    doc: Doc,
    layout: Layout,
    library: Vec<Stack>,
    undo: Vec<(Doc, String)>,
    history: Vec<(String, Doc)>,
}
impl Save {
    // The current project stays independently readable. Historical snapshots
    // refer back to the first identical payload within this one save file.
    fn images(&mut self, restore: bool) -> Result<(), String> {
        let mut pool: Vec<Arc<str>> = Vec::new();
        for (i, d) in std::iter::once(&mut self.doc)
            .chain(self.undo.iter_mut().map(|e| &mut e.0))
            .chain(self.history.iter_mut().map(|e| &mut e.1))
            .enumerate()
        {
            for g in d.project.map_images.values_mut() {
                if restore
                    && i != 0
                    && let Some(index) = g.data.strip_prefix("@map/")
                {
                    g.data = pool
                        .get(
                            index
                                .parse::<usize>()
                                .map_err(|_| "Invalid image reference")?,
                        )
                        .ok_or("Missing saved Map image")?
                        .clone();
                } else if let Some(index) = pool
                    .iter()
                    .position(|item| Arc::ptr_eq(item, &g.data) || item == &g.data)
                {
                    if restore {
                        g.data = pool[index].clone();
                    } else if i != 0 {
                        g.data = format!("@map/{index}").into();
                    }
                } else {
                    if restore {
                        crate::map_art::validate_data(&g.data)?;
                    }
                    pool.push(g.data.clone());
                }
            }
        }
        Ok(())
    }
    fn encode(mut self) -> Result<String, String> {
        self.images(false)?;
        serde_json::to_string(&self).map_err(|e| e.to_string())
    }
}
impl Studio {
    pub fn refresh_names(&mut self) {
        for i in 0..3 {
            self.revisions.previous[i] =
                store(&format!("session-{}-previous", i + 1), None).is_some();
            let saved = store(&format!("session-{}", i + 1), None)
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            self.revisions.slots[i] = saved.as_ref().map_or(String::new(), |v| {
                v["revision"].as_str().unwrap_or("Legacy").into()
            });
            self.names[i] = saved
                .as_ref()
                .and_then(|v| v["doc"]["project"]["name"].as_str())
                .unwrap_or("Empty")
                .to_string()
        }
    }
    pub fn save(&mut self) -> Result<(), String> {
        let key = format!("session-{}", self.slot_name);
        self.sync_view();
        let mut doc = self.doc.clone();
        if let Some(v) = &self.follow {
            v.save_live(&mut doc)
        }
        let text = Save {
            revision: self.revisions().1,
            group: self
                .follow
                .as_ref()
                .map_or_else(|| self.group.clone(), |v| v.group.clone()),
            doc,
            layout: self.persistent_layout(),
            library: self.library.clone(),
            undo: self.steps(false, 12),
            history: self.marks(),
        }
        .encode()?;
        if let Some(previous) = store(&key, None)
            && previous != text
            && serde_json::from_str::<Save>(&previous).is_ok()
        {
            let backup = format!("{key}-previous");
            store(&backup, Some(&previous));
            if store(&backup, None) != Some(previous) {
                return Err("Cannot back up previous save · free storage".into());
            }
            self.revisions.previous[self.slot_name - 1] = true;
        }
        store(&key, Some(&text));
        if store(&key, None).as_deref() != Some(&text) {
            return Err("Storage full or unavailable".into());
        }
        self.revisions.slots[self.slot_name - 1] = self.revisions().1;
        self.revisions.recovered = None;
        self.names[self.slot_name - 1] = self.doc.project.name.clone();
        if self.node.edit_badge().is_some() {
            self.say(format!(
                "Saved locally · Slot {} · no node commit",
                self.slot_name
            ));
        } else {
            self.say(format!("Saved   /   Slot {}", self.slot_name));
        }
        Ok(())
    }
    pub fn load(&mut self) -> Result<(), String> {
        self.restore_save(false)
    }
    pub fn restore_save(&mut self, previous: bool) -> Result<(), String> {
        let key = format!(
            "session-{}{}",
            self.slot_name,
            if previous { "-previous" } else { "" }
        );
        let raw = store(&key, None).ok_or("Empty save slot")?;
        let mut s: Save = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        s.images(true)?;
        s.layout.check()?;
        s.doc.validate()?;
        for (_, d) in &mut s.history {
            d.validate()?
        }
        for (d, _) in &mut s.undo {
            d.validate()?
        }
        self.rehydrate(&s.doc, s.undo, vec![], s.history)?;
        self.stop_output("Session reopened");
        self.activate_view(0);
        self.desk.still = None;
        self.desk.confirm = None;
        self.desk.preview_cue = None;
        self.desk.sample = None;
        self.desk.expand_control = None;
        self.desk.linking = None;
        self.desk.editing_controls = false;
        self.group = s.group;
        self.group
            .retain(|id| s.doc.project.fixtures.iter().any(|f| &f.id == id));
        self.desk.armed = false;
        self.scenery.capture_floor = self.serial + 1;
        self.map_art = Default::default();
        self.node.leave_project();
        self.doc = s.doc;
        self.pixel = Default::default();
        self.nav = Default::default();
        self.layout = s.layout;
        self.library = s.library;

        self.pan = P::ZERO;
        self.folded.clear();
        self.publish(true);
        self.reset_local_performance();
        self.refresh_names();
        self.revisions.recovered = previous.then_some((self.slot_name, self.serial));
        self.say(if previous {
            "Recovered previous save"
        } else {
            "Session restored"
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_spacing_setting_is_ignored_for_sessions_and_pinned_stacks() {
        let mut s = Studio::new();
        s.pin_view(4, true).unwrap();
        let mut old = json!({
            "doc": s.doc, "layout": s.layout, "variant": true,
            "library": [], "undo": [], "history": []
        });
        old["layout"]["views"]["4"]["variant"] = json!(true);
        let loaded: Save = serde_json::from_value(old).unwrap();
        loaded.layout.check().unwrap();
        assert_eq!(s.doc.project, loaded.doc.project);
        let current = json!(loaded);
        assert!(current.get("variant").is_none());
        let view = &current["layout"]["views"]["4"];
        assert_eq!(view["fixture"], s.doc.fixture);
        assert!(view.get("variant").is_none());
    }
}
