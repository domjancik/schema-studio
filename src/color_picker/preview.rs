use super::*;
use schema_rs::performance::ParameterTarget;

// Color gestures travel on the worker's transient lane. No draft or history entry
// is created until the owning Field handles Apply in the usual way.
#[derive(Serialize, Deserialize)]
pub(crate) struct Preview {
    pub(crate) color: String,
    targets: Vec<Pin>,
    program: bool,
}

impl Preview {
    // A leased node accepts fixture layer edits. Validate every binding before
    // changing the outbound copy so a group can never preview only partly.
    pub(crate) fn overlay(&self, project: &mut Project) -> Result<Command, String> {
        let targets = self.resolve(project, project, false)?;
        for t in &targets {
            let n = project
                .content
                .get(&t.fixture)
                .and_then(|ls| ls.get(t.layer))
                .and_then(Option::as_ref)
                .and_then(|s| s.root.find(t.node))
                .filter(|n| n.behavior == t.behavior)
                .ok_or("Node preview requires a fixture color source")?;
            if !crate::input::prop(n, &t.key)
                .as_str()
                .is_some_and(|value| is_color(&format!("prop:{}", t.key), value))
            {
                return Err("Node preview requires a color property".into());
            }
            if n.drivers.contains_key(&t.key) {
                return Err("Driver controls this color on the node".into());
            }
        }
        let mut commands = Vec::with_capacity(targets.len());
        for t in targets {
            let layer = &mut project.content.get_mut(&t.fixture).unwrap()[t.layer];
            let node = layer.as_mut().unwrap().root.find_mut(t.node).unwrap();
            let value = json!(self.color);
            node.properties.insert(t.key.clone(), value.clone());
            commands.push(Command::SetProperty {
                fixture: t.fixture,
                layer: t.layer,
                node: t.node,
                key: t.key,
                value,
            });
        }
        Ok(if commands.len() == 1 {
            commands.pop().unwrap()
        } else {
            Command::Batch { commands }
        })
    }

    pub(crate) fn resolve(
        &self,
        authored: &Project,
        project: &Project,
        show: bool,
    ) -> Result<Vec<ParameterTarget>, String> {
        let mut targets = Vec::new();
        for binding in &self.targets {
            let layers = if binding.fixture == DIR {
                Some(&project.director)
            } else {
                project.content.get(&binding.fixture)
            };
            let root = &layers
                .and_then(|ls| ls.get(binding.layer))
                .and_then(Option::as_ref)
                .ok_or("Preview target unavailable")?
                .root;
            let ids = if self.program {
                operator::preview_sources(root, None)
            } else if show && binding.fixture != DIR {
                let old = authored
                    .content
                    .get(&binding.fixture)
                    .and_then(|ls| ls.get(binding.layer))
                    .and_then(Option::as_ref)
                    .ok_or("Missing source")?;
                operator::preview_sources(root, Some((&old.root, binding)))
            } else {
                vec![binding.id]
            };
            if ids.is_empty() {
                return Err("No matching color in the running stack".into());
            }
            for node in ids {
                targets.push(ParameterTarget {
                    fixture: binding.fixture.clone(),
                    layer: binding.layer,
                    node,
                    key: binding.key.clone(),
                    behavior: binding.behavior.clone(),
                });
            }
        }
        if targets.is_empty() {
            return Err("Select a fixture with a color source".into());
        }
        Ok(targets)
    }
}

impl Studio {
    pub(crate) fn pin_color_available(&self, f: &Field) -> bool {
        matches!(
            f.key.as_str(),
            "op:Color" | "op:Tint" | "fixture:marker_color"
        ) || f.key.starts_with("prop:") && self.doc.fixture != DIR && self.active == 0
    }
    fn audition_color(&mut self, preview: Preview) {
        self.audition = Some(preview.color.clone());
        self.send_performance(vec![json!({"action":"audition","draft":preview})]);
        self.node.audition_color(Some(preview));
    }
    pub(crate) fn release_audition(&mut self) {
        if self.audition.take().is_some() {
            self.node.audition_color(None);
            self.send_performance(vec![json!({"action":"audition"})]);
        }
    }
    pub(crate) fn sync_audition(&mut self) {
        if self.node.devices_remote() && !self.node.can_stop() {
            self.release_audition();
            return;
        }
        if let Some(d) = self
            .drag
            .as_ref()
            .filter(|d| d.moved && d.encoder.is_some())
            && let Some((key, color, _)) = d
                .key
                .strip_prefix("slider:")
                .and_then(|k| self.wheel_rgb(k, Some(d.change)))
            && let Some(pin) = self.binding(&key)
        {
            if self.audition.as_ref() != Some(&color) {
                self.audition_color(Preview {
                    targets: vec![pin],
                    program: false,
                    color,
                });
            }
            return;
        }
        let Some((f, d)) = self
            .field
            .as_ref()
            .and_then(|f| Some((f, f.color.as_ref()?)))
        else {
            self.release_audition();
            return;
        };
        if d.comparing || d.marker {
            self.release_audition();
            return;
        }
        let Ok(color) = d.value(&f.text) else { return };
        if self.audition.as_ref() == Some(&color) {
            return;
        }
        if self.audition.is_none() && color.eq_ignore_ascii_case(&d.original) {
            return;
        }
        let program = matches!(f.key.as_str(), "op:Color" | "op:Tint");
        let targets = if program {
            self.program_ids()
                .into_iter()
                .map(|fixture| Pin {
                    fixture,
                    layer: 0,
                    id: 0,
                    key: "Color".into(),
                    behavior: "Create.Color".into(),
                })
                .collect()
        } else if let Some(b) = self.binding(&f.key) {
            vec![b]
        } else if let Some(id) = f
            .key
            .strip_prefix("look:play:")
            .and_then(|s| s.split(':').next()?.parse::<u64>().ok())
        {
            let Some(c) = self.doc.show.controls.iter().find(|c| c.id == id) else {
                return;
            };
            c.links
                .iter()
                .filter_map(|l| {
                    Some(Pin {
                        fixture: l.fixture.clone(),
                        layer: l.layer,
                        id: l.node,
                        key: l.field.strip_prefix("prop:")?.to_owned(),
                        behavior: l.behavior.clone(),
                    })
                })
                .collect()
        } else {
            return;
        };
        self.audition_color(Preview {
            targets,
            program,
            color,
        });
    }

    pub(crate) fn pinned_fixture(&mut self, key: &str) {
        let Some(f) = self.field.take() else { return };
        let Some(d) = f.color else { return };
        self.release_audition();
        let binding = self.binding(&f.key);
        self.group.clear();
        self.action(key);
        if let Some(b) = binding {
            let Some(n) = self
                .doc
                .layers()
                .get(b.layer)
                .and_then(Option::as_ref)
                .and_then(|s| s.root.find(b.id))
                .filter(|n| n.behavior == b.behavior)
            else {
                self.say("No corresponding Block on this fixture");
                return;
            };
            let id = n.id;
            self.doc.switch(self.doc.fixture.clone(), b.layer);
            self.doc.selection = id;
            self.publish(false);
        }
        if f.key == "op:Color"
            && self
                .program_ids()
                .iter()
                .any(|id| self.doc.show_issue(id).is_some() && !self.doc.stack_color_editable(id))
        {
            self.say("Open this fixture’s Stack to choose a color source");
            return;
        }
        let value = self.read(&f.key);
        if let Some(text) = value.as_str() {
            self.reopen_color(&f.key, &f.name, text, d.anchor);
        }
    }
    pub(crate) fn reopen_color(&mut self, key: &str, label: &str, text: &str, anchor: P) {
        self.begin(key, label, text.to_owned());
        if let Some(d) = self.field.as_mut().and_then(|f| f.color.as_mut()) {
            d.anchor = anchor;
            d.pinned = true;
        }
    }
}
