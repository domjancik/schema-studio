use super::*;
use crate::layers::{ABOVE, LayerSource};
use crate::ports::Ports;

pub(crate) fn sources(n: &Node, layer: usize, out: &mut BTreeSet<usize>, dynamic: &mut bool) {
    if !n.bypassed {
        if n.behavior == ABOVE {
            if let Some(k) = crate::layers::source_number(n, layer) {
                out.insert(k - 1);
            } else {
                *dynamic = true
            }
            return;
        }
        for d in n.drivers.values() {
            sources(d, layer, out, dynamic)
        }
    }
    for x in &n.children {
        sources(x, layer, out, dynamic)
    }
}
pub(crate) fn paths(slots: &[Option<Stack>]) -> Vec<String> {
    let mut names = vec![String::new(); slots.len()];
    if let Some(first) = names.first_mut() {
        *first = "Fixture output".into()
    }
    let mut dynamic = false;
    for (i, s) in slots.iter().enumerate() {
        let Some(s) = s else {
            names[i] = "Empty".into();
            continue;
        };
        if !s.enabled {
            names[i] = "Disabled · bypassed".into();
            continue;
        }
        if names[i].is_empty() {
            names[i] = if dynamic {
                "Dynamic source possible"
            } else {
                "Unrouted to L1"
            }
            .into();
            continue;
        }
        let mut refs = BTreeSet::new();
        sources(&s.root, i, &mut refs, &mut dynamic);
        for k in refs {
            if k >= slots.len() || slots[k].as_ref().is_none_or(|s| !s.enabled) {
                names[i].push_str(&format!(" · L{} offline", k + 1));
                continue;
            }
            if !names[k].is_empty() {
                names[k].push_str(" · ")
            }
            names[k].push_str(&format!("to L{}", i + 1));
        }
        if s.root.bypassed {
            names[i].push_str(" · root bypass")
        }
    }
    names
}
impl Doc {
    pub fn source_label(&self, index: usize) -> Result<String, String> {
        let src = LayerSource {
            fixture: self.fixture.clone(),
            index,
        };
        src.offset(self)?;
        let kind = Ports::for_node(&self.layers()[index].as_ref().unwrap().root);
        let to = if let Some(n) = self.node() {
            if n.behavior == ABOVE {
                if n.drivers.contains_key("Layer") {
                    return Err("Layer has a driver".into());
                }
                return Ok(format!(
                    "Retarget to L{} · {}",
                    index + 1,
                    kind.output.name()
                ));
            } else {
                let dst = Ports::for_node(n);
                if dst.input.is_none() {
                    return Err("Select an input Block".into());
                }
                if let Some(e) = dst.warning(kind) {
                    return Err(e);
                }
                title(&n.behavior)
            }
        } else {
            format!("L{}", self.layer + 1)
        };
        Ok(format!("Use {} in {to}", kind.output.name()))
    }
    pub fn use_source(&mut self, index: usize) -> Result<(), String> {
        self.source_label(index)?;
        let offset = index - self.layer - 1;
        if self.node().is_some_and(|n| n.behavior == ABOVE) {
            self.selected()
                .unwrap()
                .properties
                .insert("Layer".into(), json!(offset));
        } else {
            let id = self.fresh();
            let src = node(ABOVE, id, json!({"Layer":offset}), vec![])?;
            if let Some(owner) = self.selected() {
                owner.children.push(src)
            } else {
                self.set_root(Some(src))?
            }
            self.selection = id;
        }
        Ok(())
    }
}
impl Studio {
    pub fn program_ids(&self) -> Vec<String> {
        // Keep applies only to group edits.
        self.targets()
            .into_iter()
            .filter(|id| self.group.len() < 2 || !self.doc.show.keep.contains(id))
            .collect()
    }
    pub fn copy_ids(&self) -> Vec<String> {
        self.program_ids()
            .into_iter()
            .filter(|id| *id != self.doc.fixture)
            .collect()
    }
    pub fn copy_program(&mut self) -> Result<(), String> {
        let ids = self.copy_ids();
        let from = self.doc.fixture.clone();
        if ids.is_empty() {
            return Err("Select another fixture to receive the stack".into());
        }
        let template = self
            .doc
            .project
            .content
            .get(&from)
            .cloned()
            .ok_or("Select a source fixture")?;
        let old =
            self.doc.project.fixtures[self.doc.fixture_index().ok_or("Choose a fixture")?].position;
        if template.first().is_none_or(Option::is_none) {
            return Err("Source has no L1".into());
        }
        let managed = self.doc.show.managed.contains(&from);
        self.edit("Copied stacks and layer routes", |d| {
            for id in &ids {
                let f = d
                    .project
                    .fixtures
                    .iter()
                    .find(|f| f.id == *id)
                    .ok_or("Missing destination")?;
                let mut layers = template.clone();
                if managed {
                    placement::align_aim(&mut layers, old, f.position);
                    d.show.managed.insert(id.clone());
                } else {
                    if d.show.cues.iter().any(|cue| cue.needs_show_l1(id)) {
                        return Err("Protect cue targets before copying custom stacks".into());
                    }
                    d.show.managed.remove(id);
                }
                d.show.manual.remove(id);
                d.project.content.insert(id.clone(), layers);
            }
            Ok(())
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_and_disabled_sources() {
        let mut d = Doc::new(seed());
        let slots = d.layers_mut();
        slots[2] = Some(basic([0.; 3]).unwrap());
        slots[1] = None;
        d.switch(d.fixture.clone(), 1);
        d.use_source(2).unwrap();
        d.switch(d.fixture.clone(), 0);
        d.use_source(1).unwrap();
        let p = paths(d.layers());
        assert_eq!(p[2], "to L2");
        assert_eq!(p[1], "to L1");
        d.layers_mut()[1].as_mut().unwrap().enabled = false;
        let p = paths(d.layers());
        assert!(p[0].contains("offline"));
        assert!(p[2].contains("Unrouted"));
        assert!(d.use_source(1).is_err());
    }
}
