use super::*;
#[derive(Default)]
pub struct FrameStill {
    pub tick: u64,
    pub muted: bool,
    pub pixels: BTreeMap<String, Vec<[u8; 3]>>,
}
impl Doc {
    // A single active solid source can be recolored without changing the
    // graph, even when a custom intensity driver owns the pulse.
    pub(crate) fn stack_color_editable(&self, id: &str) -> bool {
        let Some(s) = stack(self, id).filter(|s| s.enabled) else {
            return false;
        };
        let mut n = &s.root;
        while matches!(n.behavior.as_str(), INT | LOOK_MODIFIER)
            && n.children.len() == 1
            && !n.bypassed
        {
            n = &n.children[0];
        }
        n.behavior == RGB
            && !n.bypassed
            && !n
                .drivers
                .keys()
                .any(|key| drivers::parent(n, key) == "Color")
    }

    pub(super) fn only_color_changed(&self, id: &str, original: &Stack) -> bool {
        if !self.stack_color_editable(id) {
            return false;
        }
        let current = stack(self, id).unwrap();
        let mut expected = original.clone();
        correct(&mut expected.root, "Color", channel(&current.root, "Color")).is_ok()
            && &expected == current
    }

    pub fn show_issue(&self, id: &str) -> Option<&'static str> {
        let Some(s) = stack(self, id) else {
            return Some("Empty L1");
        };
        if !s.enabled {
            return Some("L1 disabled");
        }
        if !self.show.managed.contains(id) {
            return Some("Custom L1");
        }
        let n = target(&s.root);
        if n.behavior != INT || n.bypassed {
            return Some("Needs active Dim root");
        }
        if n.children.len() != 1 || n.children[0].behavior != RGB || n.children[0].bypassed {
            return Some("Needs single Color input");
        }
        let color = &n.children[0];
        if color
            .drivers
            .keys()
            .any(|key| drivers::parent(color, key) == "Color")
        {
            return Some("Driven color");
        }
        if color.children.len() != 1
            || color.children[0].behavior != AIM
            || color.children[0].bypassed
        {
            return Some("Needs Position input");
        }
        let aim = &color.children[0];
        if !aim.children.is_empty() || select_block::drivers(aim).next().is_some() {
            return Some("Custom position");
        }
        None
    }
}
impl Studio {
    pub fn take_still(&mut self) -> Result<(), String> {
        if self.rig.revision < self.scenery.capture_floor {
            return Err("Wait for current capture".into());
        }
        let pixels = self
            .rig
            .lights
            .iter()
            .filter(|l| l.captured)
            .map(|l| {
                (
                    l.id.clone(),
                    if self.black {
                        vec![[0; 3]; l.rgb.len()]
                    } else {
                        l.rgb.clone()
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        if pixels.is_empty() {
            return Err("No captured output".into());
        }
        self.desk.still = Some(FrameStill {
            tick: self.rig.tick,
            muted: self.black,
            pixels,
        });
        Ok(())
    }
    pub fn show_bridge(&mut self, revert: bool) -> Result<(), String> {
        let ids = self
            .targets()
            .into_iter()
            .filter(|id| {
                if revert {
                    self.doc.show.original.contains_key(id)
                } else {
                    self.doc.show_issue(id).is_some()
                }
            })
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err("No matching L1 stacks".into());
        }
        if self.desk.confirm.as_ref() != Some(&(self.serial, revert, ids.clone())) {
            self.desk.confirm = Some((self.serial, revert, ids));
            self.say("Review the affected fixtures and press again");
            return Ok(());
        }
        self.desk.confirm = None;
        self.edit(
            if revert {
                "Restored original L1"
            } else {
                "Prepared Show controls"
            },
            |d| {
                for id in ids {
                    let f = d
                        .project
                        .fixtures
                        .iter()
                        .find(|f| f.id == id)
                        .ok_or("Missing light")?;
                    let slots = d
                        .project
                        .content
                        .entry(id.clone())
                        .or_insert_with(|| vec![None; 3]);
                    if slots.is_empty() {
                        slots.push(None)
                    }
                    if revert {
                        slots[0] = d.show.original.remove(&id).ok_or("Original unavailable")?;
                        d.show.managed.remove(&id);
                    } else {
                        if d.show.original.contains_key(&id) {
                            return Err(
                                "Original already stored · restore or undo the custom edit first"
                                    .into(),
                            );
                        }
                        d.show.original.insert(id.clone(), slots[0].take());
                        slots[0] = Some(basic(f.position)?);
                        d.show.managed.insert(id.clone());
                    }
                    d.show.manual.remove(&id);
                }
                Ok(())
            },
        )
    }
    pub fn cue_preview(&self, i: usize) -> Vec<(String, bool)> {
        let Some(cue) = self.doc.show.cues.get(i) else {
            return vec![];
        };
        cue.items
            .iter()
            .map(|(id, item)| {
                let name = self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .find(|f| &f.id == id)
                    .map_or(id.as_str(), |f| &f.name);
                let issue = if !self.doc.project.content.contains_key(id) {
                    Some("Missing fixture")
                } else if cue.needs_show_l1(id) {
                    self.doc.show_issue(id)
                } else {
                    None
                };
                let status = match (issue, item) {
                    (Some(reason), _) => reason.to_string(),
                    (_, CueTarget::Layers { layers, .. }) => {
                        let slots = layers
                            .iter()
                            .enumerate()
                            .filter_map(|(j, l)| l.is_some().then(|| format!("L{}", j + 1)))
                            .collect::<Vec<_>>();
                        if slots.is_empty() {
                            "Clear all layers".into()
                        } else {
                            format!("{} · clear other layers", slots.join(", "))
                        }
                    }
                    _ => "L1 attributes".into(),
                };
                let manual = if self.doc.show.manual.contains_key(id) {
                    " · replaces manual"
                } else {
                    ""
                };
                (
                    format!(
                        "{name} · {status}{manual}{}",
                        if self.doc.show.gains.contains_key(id) {
                            " · gain held"
                        } else {
                            ""
                        }
                    ),
                    issue.is_none(),
                )
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirm_is_selection_bound_and_recall_protects_custom_l1() {
        let mut s = Studio::new();
        let before = s.doc.project.clone();
        s.desk_action("prepare").unwrap();
        assert_eq!(before, s.doc.project);
        s.desk_action("all").unwrap();
        s.desk_action("prepare").unwrap();
        assert_eq!(before, s.doc.project);
        s.desk_action("prepare").unwrap();
        s.desk_action("scope:1").unwrap();
        s.desk_action("capture").unwrap();
        assert_eq!(s.doc.project.fixtures, before.fixtures);
        s.desk_action("original").unwrap();
        s.desk_action("original").unwrap();
        assert_eq!(s.doc.project, before);
        assert!(s.recall(0).is_err());
        assert_eq!(s.doc.project, before);
    }
}
