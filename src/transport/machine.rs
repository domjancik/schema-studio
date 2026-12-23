//! Overrides belong to the local sender. The engine, node, undo and exports see authored routing.
use super::*;
use output::Plan;
use schema_rs::project_folder::Overrides;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use schema_rs::project_folder::machine_root;

#[derive(Default)]
pub(super) struct Local {
    pub open: bool,
    pub picking: bool,
    settings: Option<Overrides>,
    error: String,
}

impl Studio {
    pub(crate) fn reset_machine(&mut self) {
        self.transport.machine = Local::default();
        self.transport.choosing = false;
        self.transport.review = None;
        self.transport.live.approved = None;
        #[cfg(not(target_arch = "wasm32"))]
        if !self.projects.id.is_empty() {
            match self.machine_settings() {
                Ok(settings) => self.transport.machine.settings = Some(settings),
                Err(e) => self.transport.machine.error = e,
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn machine_dir(&self) -> Result<std::path::PathBuf, String> {
        #[cfg(test)]
        return Ok(self.projects.root.join("machine"));
        #[cfg(not(test))]
        machine_root()
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn machine_settings(&self) -> Result<Overrides, String> {
        Overrides::load(&self.machine_dir()?, &self.projects.id)
    }

    pub(super) fn sender_plan(&self, project: &Project, serial: u64) -> Result<Plan, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.projects.id.is_empty() {
            // Re-read at confirmation. Changing the file invalidates the reviewed plan.
            let config = self
                .machine_settings()?
                .resolve(&self.projects.id, &project.output)?;
            let mut effective = project.clone();
            effective.output = config;
            let mut plan = Plan::new(&effective, serial)?;
            plan.authored = project.output.clone();
            return Ok(plan);
        }
        Plan::new(project, serial)
    }
    pub(super) fn machine_text(&self, key: &str) -> String {
        let Some(settings) = self.transport.machine.settings.as_ref() else {
            return String::new();
        };
        match key {
            "fps" => settings.fps.map(|v| v.to_string()),
            "device" => settings.device.clone(),
            "target" if self.tx_id().is_empty() => settings.target.clone(),
            "target" => settings.destinations.get(self.tx_id()).cloned(),
            _ => None,
        }
        .unwrap_or_default()
    }
    #[cfg(target_arch = "wasm32")]
    pub(super) fn write_machine(&mut self, _: &str, _: &str) -> Result<(), String> {
        Err("Desktop only".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn write_machine(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.projects.id.is_empty() {
            return Err("Save the project first".into());
        }
        if self.output_state().busy() || self.node.devices_remote() {
            return Err("Stop output and disconnect remote control first".into());
        }
        let mut settings = if key == "reset" {
            Overrides::new(&self.projects.id)
        } else {
            self.machine_settings()?
        };
        let text = (!value.is_empty()).then(|| value.to_owned());
        match key {
            "fps" => {
                settings.fps = text
                    .map(|v| v.parse().map_err(|_| "Enter whole frames per second"))
                    .transpose()?
            }
            "device" => settings.device = text,
            "target" if self.tx_id().is_empty() => settings.target = text,
            "target" => {
                if let Some(v) = text {
                    settings.destinations.insert(self.tx_id().to_owned(), v);
                } else {
                    settings.destinations.remove(self.tx_id());
                }
            }
            "reset" => (),
            _ => return Err("Unknown machine setting".into()),
        }
        let mut candidate = self.doc.project.clone();
        candidate.output = settings.resolve(&self.projects.id, &candidate.output)?;
        candidate.validate()?;
        settings.save(&self.machine_dir()?)?;
        self.transport.review = None;
        self.transport.live.approved = None;
        self.transport.machine.settings = Some(settings);
        self.transport.machine.error.clear();
        self.say("Output settings saved on this computer");
        Ok(())
    }
    pub(super) fn machine_panel(&self, c: &mut Canvas, take: &mut impl FnMut(f32) -> Box2) {
        if cfg!(target_arch = "wasm32") || self.node.devices_remote() {
            return;
        }
        let local = &self.transport.machine;
        let changed = local
            .settings
            .as_ref()
            .is_some_and(|s| s != &Overrides::new(&self.projects.id));
        let label = if !local.error.is_empty() {
            "Override error"
        } else if changed {
            "Local overrides active"
        } else {
            "This computer"
        };
        c.action(
            take(34.),
            "tx:machine",
            "sliders",
            label,
            if changed || !local.error.is_empty() {
                GOLD
            } else {
                DIM
            },
        );
        if !local.open {
            return;
        }
        if self.projects.id.is_empty() {
            c.caption(take(27.), "Save the project first", 12., DIM);
        } else if self.output_state().busy() {
            c.caption(take(27.), "Stop output to edit", 12., GOLD);
        } else {
            if !local.error.is_empty() {
                c.caption(take(26.), &local.error, 12., ROSE);
            }
            c.caption(take(24.), "Blank uses the project value", 12., DIM);
            let net = self.doc.project.output.transport.is_art_net();
            for (field, label) in [
                ("fps", "FPS"),
                if net {
                    ("target", "Target")
                } else {
                    ("device", "Serial")
                },
            ] {
                let value = self.machine_text(field);
                tx_field(
                    c,
                    take(35.),
                    &format!("local-{field}"),
                    label,
                    if value.is_empty() { "Inherit" } else { &value },
                );
            }
            if !net {
                c.action(
                    take(34.),
                    "tx:local-usb",
                    "unplug",
                    "Choose local device",
                    BLUE,
                );
            }
            if changed {
                c.action(
                    take(32.),
                    "tx:inherit",
                    "rotate-ccw",
                    "Clear all overrides",
                    GOLD,
                );
            }
        }
        c.section(take(29.), "cable", "Project output", "");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn local_settings_only_reach_the_reviewed_sender() {
        let mut s = Studio::new();
        s.save().unwrap();
        let id = s.projects.id.clone();
        let project = s.doc.authored().unwrap();
        let before = (s.serial, s.undo.len());
        s.transport_write("local-target", json!("127.0.0.1:6469"))
            .unwrap();
        s.transport_write("local-fps", json!("17")).unwrap();
        let plan = s.sender_plan(&s.doc.project, s.serial).unwrap();
        assert_eq!(plan.authored, project.output);
        assert_eq!(plan.config.target, "127.0.0.1:6469");
        assert_eq!(plan.config.fps, 17);
        assert!(!plan.config.enabled);
        assert_eq!((s.serial, s.undo.len()), before);
        assert_eq!(s.doc.engine_bundle().unwrap().project, project);
        assert!(s.transport_write("local-fps", json!("500")).is_err());
        s.save().unwrap();
        s.load().unwrap();
        assert_eq!(s.projects.id, id);
        assert_eq!(s.transport_read("local-fps"), "17");
        assert_eq!(s.doc.project.output, project.output);
        assert!(!s.output_state().busy());
        s.project_action("copy").unwrap();
        assert_eq!(s.transport_read("local-fps"), "");
        assert_eq!(
            s.sender_plan(&s.doc.project, s.serial).unwrap().config,
            project.output
        );
    }
    #[test]
    fn changing_override_after_review_requires_fresh_confirmation() {
        let mut s = Studio::new();
        s.save().unwrap();
        s.rig.tick = 1;
        s.rig.revision = s.serial;
        s.transport_action("output:review").unwrap();
        let mut settings = s.machine_settings().unwrap();
        settings.fps = Some(13);
        settings.save(&s.machine_dir().unwrap()).unwrap();
        assert!(s.transport_action("output:confirm").is_err());
        assert!(!s.output_state().busy());
    }
    #[test]
    fn per_destination_overrides_and_disarmed_device() {
        let mut s = Studio::new();
        s.transport_action("add").unwrap();
        let key = s.tx_id().to_owned();
        s.save().unwrap();
        let saved = s.doc.project.output.clone();
        s.transport_write("local-target", json!("127.0.0.1:6475"))
            .unwrap();
        assert_eq!(
            s.sender_plan(&s.doc.project, s.serial)
                .unwrap()
                .config
                .destinations[&key]
                .target,
            "127.0.0.1:6475"
        );
        assert_eq!(s.doc.project.output, saved);
        s.transport_action("inherit").unwrap();
        assert_eq!(
            s.sender_plan(&s.doc.project, s.serial).unwrap().config,
            saved
        );
        s.transport_write("local-device", json!("FIXTURE-TEST"))
            .unwrap();
        assert_eq!(
            s.sender_plan(&s.doc.project, s.serial)
                .unwrap()
                .config
                .device,
            "FIXTURE-TEST"
        );
        assert!(!s.output_state().busy());
    }
}
