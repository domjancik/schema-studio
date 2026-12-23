//! Studio integration with the upstream engine and native output drivers.
#[cfg(not(target_arch = "wasm32"))]
#[path = "../../headless/src/artnet.rs"]
pub mod artnet;
#[path = "../../headless/src/bundle.rs"]
pub mod bundle;
#[path = "../../headless/src/project_folder.rs"]
pub mod project_folder;
#[cfg(any(windows, target_os = "macos"))]
#[allow(dead_code, unused_imports)]
#[path = "../../headless/src"]
mod usb_host {
    pub mod open_dmx;
}
#[cfg(any(windows, target_os = "macos"))]
pub use usb_host::open_dmx::devices as open_dmx_devices;
#[cfg(any(windows, target_os = "macos"))]
pub use usb_host::open_dmx::Sender as OpenDmxSender;
#[path = "../../headless/src/clock.rs"]
mod clock;
#[path = "../../headless/src/dimming_clock.rs"]
pub mod dimming_clock;
#[path = "../../headless/src/dmx_test.rs"]
pub mod dmx_test;
#[path = "../../headless/src/history.rs"]
pub mod history;
#[path = "../../headless/src/inputs.rs"]
pub mod inputs;

// Expose session names to the UI without copying asset data or internal handles.
impl runtime::Published {
    pub fn reference_names(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        let mut names = std::collections::BTreeMap::new();
        macro_rules! collect {
            ($key:literal,$map:expr) => {
                if !$map.is_empty() {
                    names.insert($key.into(), $map.keys().cloned().collect());
                }
            };
        }
        collect!("Sequence", self.host.sequences);
        collect!("Stack", self.host.stacks);
        collect!("Content", self.host.content);
        collect!("Resource", self.resources);
        collect!("OSC", self.host.osc);
        collect!("Remote", self.host.remote);
        collect!("Global", self.host.values);
        collect!("File", self.host.files);
        if let Some(component) = self
            .plugins
            .state
            .packages
            .get("wled")
            .and_then(|p| p.manifest.components.iter().find(|c| c.name == "WLED"))
        {
            collect!("Effect", component.effect_modes);
        }
        names
    }
}
#[path = "../../headless/src/inspection.rs"]
pub mod inspection;
#[path = "../../headless/src/library.rs"]
pub mod library;
#[path = "../../headless/src/lighting.rs"]
pub mod lighting;
#[path = "../../headless/src/logs.rs"]
pub mod logs;
pub mod map_images;
pub mod live;
#[path = "../../headless/src/migrations.rs"]
pub mod migrations;
pub mod model {
    include!(concat!(env!("OUT_DIR"), "/model.rs"));
}
#[path = "../../headless/src/motion.rs"]
mod motion;
#[path = "../../headless/src/native/mod.rs"]
mod native;
#[path = "../../headless/src/output_design.rs"]
pub mod output_design;
#[path = "../../headless/src/performance.rs"]
pub mod performance;
#[path = "../../headless/src/pixel_extension.rs"]
pub mod pixel_extension;
#[path = "../../headless/src/plugins.rs"]
pub mod plugins;
#[path = "../../headless/src/position_takeover.rs"]
pub mod position_takeover;
#[path = "../../headless/src/show.rs"]
pub mod show;
#[path = "../../headless/src/recipes.rs"]
pub mod recipes;
#[path = "../../headless/src/usage.rs"]
pub mod usage;
#[path = "../../headless/src/wire.rs"]
pub mod wire;
#[cfg(feature="remote")]
#[path="../../headless/src/installation_preview.rs"]
mod installation_preview;
#[cfg(feature="remote")]
#[path="../../headless/src/remote.rs"]
pub mod remote;
pub mod runtime {
    include!(concat!(env!("OUT_DIR"), "/runtime.rs"));
    impl EngineSession {
        pub fn studio_revision(&self) -> u64 { self.engine.revision() }
        pub fn driven_property(&self, fixture:&str, layer:usize, node:u64, key:&str) -> Option<&serde_json::Value> {
            self.engine.driven_property(fixture, layer, node, key)
        }
        pub fn trims(&self) -> &crate::live::Trims { &self.engine.trims }
        pub fn adjust_live(&mut self, request: serde_json::Value) -> Result<()> {
            crate::live::adjust(&mut self.engine.trims,request)
        }
        // The playback worker is a projection. Its edits never create a second undo stack.
        pub fn playback_edit(&mut self, command: Command, expected: u64) -> Result<u64> {
            if self.engine.revision() != expected {
                return Err("Playback changed".into());
            }
            let edit = crate::scenic::with_plugins(self.engine.plugins(), || {
                Engine::prepare_internal(self.engine.project().clone(), command)
            })?;
            self.engine.install(edit)?;
            Ok(self.engine.revision())
        }
    }
}
#[path = "../../headless/src/scenic.rs"]
pub mod scenic;
#[path = "../../headless/src/session.rs"]
pub mod session;
#[path = "../../headless/src/spatial/mod.rs"]
pub mod spatial;
pub mod storage_formats {
    include!(concat!(env!("OUT_DIR"), "/storage_formats.rs"));
}

pub mod engine {
    include!(concat!(env!("OUT_DIR"), "/engine.rs"));

    // Studio validates and publishes the complete draft as one edit, including
    // pending fallback values. Use the same property and driver commands here.
    pub fn edit_parameter(project: &mut Project, command: Command) -> Result<()> {
        match command {
            Command::SetDriver { .. } | Command::SetProperty { .. } => edit(project, command, 0),
            _ => Err("Expected a parameter command".into()),
        }
    }
    impl Engine {
        pub fn previous(&self, index: usize, redo: bool) -> Option<&Project> {
            (if redo { &self.redo } else { &self.undo })
                .get(index)
                .map(|e| e.0.as_ref())
        }
        pub fn named(&self, name: &str) -> Option<&Project> {
            self.checkpoints.get(name).map(|p| p.as_ref())
        }
        pub fn undo_depth(&self) -> usize {
            self.undo.len()
        }
        // Reconcile a published runtime change without treating it as a gesture.
        pub fn reconcile_current(&mut self, project: Project) -> Result<()> {
            if self.project != project {
                let prepared = crate::scenic::with_plugins(self.plugins(), || {
                    Self::prepare_internal(
                        self.project.clone(),
                        Command::ReplaceProject { project: Box::new(project) },
                    )
                })?;
                self.install(prepared)?;
            }
            Ok(())
        }
    }
}

#[path = "../../headless/src/output_patch.rs"]
mod upstream_patch;
pub mod output_patch {
    use crate::model::{Fixture, Project, Result};
    pub use crate::upstream_patch::*;

    // ':' is illegal in destination IDs. Older engines reject the project
    // instead of sending an unpatched fixture to the default destination.
    pub const NO_OUTPUT: &str = ":none";

    pub fn spans(project: &Project, fixture: &Fixture) -> Result<Vec<Span>> {
        if fixture.output != NO_OUTPUT {
            return crate::upstream_patch::spans(project, fixture);
        }
        if fixture.universe != 0 || fixture.address != 1 {
            return Err("Unpatched fixture must have neutral address U0/1".into());
        }
        Ok(Vec::new())
    }
}
