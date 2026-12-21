use crate::*;
pub(crate) mod compat;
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
    fn decode(raw: &str) -> Result<Self, String> {
        let mut save: Self = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        save.images(true)?;
        save.layout.upgrade_bindings(&save.doc.project);
        save.layout.check()?;
        for doc in std::iter::once(&mut save.doc)
            .chain(save.undo.iter_mut().map(|entry| &mut entry.0))
            .chain(save.history.iter_mut().map(|entry| &mut entry.1))
        {
            doc.upgrade_route();
            doc.validate()?;
        }
        Ok(save)
    }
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
        let s = Save::decode(&raw)?;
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
        #[cfg(not(target_arch="wasm32"))]
        self.sharing.close(&self.link);
        self.node.leave_project();
        self.doc = s.doc;
        self.reset_block_context();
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
    fn old_crossfade_pins_follow_the_migrated_block_and_keep_the_fader() {
        let mut s=Studio::new();
        s.doc.switch("fixture-1".into(),0);
        let mut node=scenic::new_node("Combine.Select",1).unwrap();
        node.properties.insert("Fader".into(),json!(0.75));
        node.properties.insert("Mode".into(),json!(10));
        s.doc.set_root(Some(node)).unwrap();
        s.doc.navigate(1);
        s.action("pin:Fader");
        let mut data=json!({"doc":s.doc,"layout":s.layout,"library":[],"undo":[],"history":[]});
        let root=&mut data["doc"]["project"]["content"]["fixture-1"][0]["root"];
        root["behavior"]=json!("Combine.Crossfade");
        root["properties"]=json!({"Fader":0.75,"Shape":0});
        for pin in data["layout"]["pins"].as_object_mut().unwrap().values_mut(){
            pin["behavior"]=json!("Combine.Crossfade");
        }
        let save=Save::decode(&data.to_string()).unwrap();
        let pin=save.layout.pins.values().next().unwrap();
        assert_eq!(pin.behavior,"Combine.Select");
        let target=pin.target(&save.doc).unwrap();
        assert_eq!(target.properties["Mode"],10);
        assert_eq!(target.properties[&pin.key],0.75);
    }
    #[test]
    fn old_dim_sessions_reopen_with_working_driver_routes_pins_and_macros() {
        let mut s = Studio::new();
        let fixture = s.doc.fixture.clone();
        s.frame(p(1440., 900.));
        s.doc.switch(fixture.clone(), 0);
        s.action("pin:Value");
        assert_eq!(s.layout.pins.len(), 1);
        s.expose_look("min:Value").unwrap();
        s.expose_look("max:Value").unwrap();
        s.desk_action("capture").unwrap();
        s.doc.navigate(3);
        s.pin_view(4, false).unwrap();
        let mut old = json!({
            "doc": s.doc, "layout": s.layout, "library": [s.doc.stack().unwrap()],
            "undo": [], "history": []
        });
        // Mirror a pre-migration demo, including its default Value beside Amount.
        fn legacy(data: &mut Value) {
            match data {
                Value::Object(o) => {
                    if o.get("behavior").is_some_and(|v| v == operator::INT) {
                        for name in ["properties", "drivers", "driver_ranges"] {
                            if let Some(m) = o.get_mut(name).and_then(Value::as_object_mut)
                                && let Some(v) = m.remove("Value")
                            {
                                m.insert("Amount".into(), v);
                                if name == "properties" {
                                    m.insert("Value".into(), json!(1));
                                }
                            }
                        }
                        if let Some(Value::String(field)) = o.get_mut("field") {
                            *field = field.replace(":Value", ":Amount");
                        }
                        if let Some(Value::String(key)) = o.get_mut("key") {
                            *key = "Amount".into();
                        }
                    }
                    if let Some(route) = o.get_mut("route") {
                        route[0][1] = json!("Amount");
                    }
                    o.values_mut().for_each(legacy);
                }
                Value::Array(a) => a.iter_mut().for_each(legacy),
                _ => {}
            }
        }
        legacy(&mut old);
        old["doc"]["project"]["name"] = json!("Amount");
        old["doc"]["show"]["controls"][0]["name"] = json!("Amount");
        old["undo"] = json!([[old["doc"], "Before"]]);
        old["history"] = json!([["Saved", old["doc"]]]);
        let save = Save::decode(&old.to_string()).unwrap();
        assert_eq!(save.doc.project.name, "Amount");
        assert_eq!(save.doc.show.controls[0].name, "Amount");
        assert_eq!(save.library[0].root, s.doc.stack().unwrap().root);
        assert_eq!(save.layout.pins.values().next().unwrap().key, "Value");
        let mut pinned = save.doc.clone();
        save.layout.views[&4].save_live(&mut pinned);
        for d in [&save.doc, &save.undo[0].0, &save.history[0].1, &pinned] {
            assert_eq!(d.route, [(1, "Value".into())]);
            assert_eq!(d.node().unwrap().id, 3);
            for controls in [&d.show.controls, &d.show.cues[0].controls] {
                assert_eq!(controls[0].links[0].field, "min:Value");
                assert_eq!(controls[1].links[0].field, "max:Value");
            }
        }
        let restored = Save::decode(&save.encode().unwrap()).unwrap();
        s.doc = restored.doc;
        s.write_look("play:1", json!(0.25)).unwrap();
        assert_eq!(
            s.doc.stack().unwrap().root.driver_ranges["Value"],
            [0.25, 0.91]
        );
    }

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
