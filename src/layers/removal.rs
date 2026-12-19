use super::*;
#[cfg(test)]
mod tests;

// Only the undo entry carries this delta. Undo must not rewind unrelated docking changes.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct LayerChange {
    fixture: String,
    index: usize,
    compact: bool,
    pins: Vec<(u32, usize)>,
    views: BTreeMap<u32, usize>,
}
impl LayerChange {
    pub(crate) fn sync(&self, s: &mut Studio, forward: bool) {
        for &(id, old) in &self.pins {
            // 32 is outside the engine's addressable slots. A deleted control
            // must never bind to a different Block reusing the same ID.
            let new = if old == self.index {
                32
            } else {
                old.saturating_sub(1)
            };
            let (from, to) = if forward { (old, new) } else { (new, old) };
            if let Some(pin) = s.layout.pins.get_mut(&id)
                && pin.fixture == self.fixture
                && pin.layer == from
                && to <= 32
            {
                pin.layer = to;
            }
        }
        for (pane, v) in &mut s.layout.views {
            if *pane != s.active {
                v.shift_layer(
                    &self.fixture,
                    self.index,
                    self.compact,
                    forward,
                    self.views.get(pane).copied(),
                );
            }
        }
        if let Some(v) = &mut s.follow {
            v.shift_layer(
                &self.fixture,
                self.index,
                self.compact,
                forward,
                self.views.get(&0).copied(),
            );
        }
        s.sync_view();
        s.layer_pages.clear();
        s.show_quick(false);
    }
    // Spatial identity includes the zero-based layer number, even for drivers.
    fn rewrite_id(&self, id: &str) -> Option<String> {
        let (prefix, node) = id.rsplit_once('/')?;
        let (fixture, layer) = prefix.rsplit_once('/')?;
        if fixture != self.fixture {
            return None;
        }
        let slot = layer.parse::<usize>().ok()?;
        if slot == self.index {
            return Some(String::new());
        }
        (self.compact && slot > self.index && slot < 32)
            .then(|| format!("{fixture}/{}/{node}", slot - 1))
    }
    fn adjust(&self, n: &mut Node, owner: &str, old_layer: usize, aliases: &BTreeSet<String>) {
        if n.behavior.starts_with("Spatial.") {
            for key in ["System", "Heat system"] {
                if let Some(Value::String(id)) = n.properties.get_mut(key)
                    && let Some(next) = self.rewrite_id(id)
                {
                    *id = next;
                }
            }
            if let Some(Value::Array(ids)) = n.properties.get_mut("Emitters") {
                ids.retain_mut(|v| {
                    if let Value::String(id) = v
                        && let Some(next) = self.rewrite_id(id)
                    {
                        if next.is_empty() {
                            return false;
                        }
                        *id = next;
                    }
                    true
                });
            }
        }
        if self.compact && !n.drivers.contains_key("Layer") {
            // An Above link spanning the gap must still reach the same surviving stack.
            let relative = n.behavior == ABOVE && owner == self.fixture && old_layer < self.index;
            let absolute = n.behavior == "Create.Copycat"
                && prop(n, "Fixture")
                    .as_str()
                    .is_some_and(|name| aliases.contains(name));
            if (relative || absolute)
                && let Some(offset) = prop(n, "Layer").as_f64().map(|v| v as usize)
            {
                let source = if relative {
                    old_layer + 1 + offset
                } else {
                    offset
                };
                if source > self.index && offset > 0 {
                    n.properties.insert("Layer".into(), json!(offset - 1));
                }
            }
        }
        for child in n.children.iter_mut().chain(n.drivers.values_mut()) {
            self.adjust(child, owner, old_layer, aliases)
        }
    }
    fn apply(&self, d: &mut Doc) -> Result<(), String> {
        let i = self.index;
        let layers = d.layers();
        if d.fixture != self.fixture || i >= layers.len() || self.compact && layers.len() == 1 {
            return Err("Layer unavailable".into());
        }
        let mut aliases = BTreeSet::from([self.fixture.clone()]);
        if let Some(j) = d.fixture_index() {
            let name = &d.project.fixtures[j].name;
            if !d
                .project
                .fixtures
                .iter()
                .any(|f| f.id != self.fixture && (f.id == *name || f.name == *name))
            {
                aliases.insert(name.clone());
            }
        }
        // Walk before removing the slot so every source and owner uses its original number.
        for (owner, slots) in d
            .project
            .content
            .iter_mut()
            .map(|(id, slots)| (id.as_str(), slots))
            .chain(std::iter::once((DIR, &mut d.project.director)))
        {
            for (j, layer) in slots.iter_mut().enumerate() {
                if let Some(stack) = layer {
                    self.adjust(&mut stack.root, owner, j, &aliases)
                }
            }
        }
        // Manual release can restore an earlier live L1. Update its source
        // references too, without modifying independently captured looks.
        for (owner, stack) in &mut d.show.manual {
            self.adjust(&mut stack.root, owner, 0, &aliases);
        }
        if self.compact {
            d.layers_mut().remove(i);
        } else {
            d.layers_mut()[i] = None;
        }
        for link in d
            .show
            .controls
            .iter_mut()
            .flat_map(|c| &mut c.links)
            .filter(|l| l.fixture == self.fixture)
        {
            if link.layer == i {
                link.layer = 32
            } else if self.compact && link.layer > i && link.layer < 32 {
                link.layer -= 1
            }
        }
        if i == 0 && self.fixture != DIR {
            d.show.manual.remove(&self.fixture);
            d.show.managed.remove(&self.fixture);
        }
        if d.layer == i {
            d.switch(self.fixture.clone(), i.min(d.layers().len() - 1));
        } else if self.compact && d.layer > i {
            d.layer -= 1;
        }
        Ok(())
    }
}
impl Studio {
    pub(crate) fn layer_removal_menu(&mut self, index: usize) -> Result<(), String> {
        let layers = self.doc.layers();
        let stack = layers.get(index).ok_or("Layer unavailable")?;
        let number = index + 1;
        let token = format!("{}:{index}:{}", self.serial, self.doc.fixture);
        let mut rows = vec![];
        if layers.len() > 1 {
            let text = if number < layers.len() {
                format!("Remove L{number} · L{} to L{number}", number + 1)
            } else {
                format!("Remove L{number}")
            };
            rows.push((format!("droplayer:{token}"), text));
        }
        if stack.is_some() {
            rows.push((
                format!("emptylayer:{token}"),
                format!("Clear L{number} · keep slot"),
            ));
        }
        if rows.is_empty() {
            return Err("Keep one layer · L1 is already empty".into());
        }
        rows.push(("cancel".into(), "Cancel".into()));
        self.menu(rows);
        Ok(())
    }
    pub(crate) fn remove_layer(&mut self, token: &str, compact: bool) -> Result<(), String> {
        let mut parts = token.splitn(3, ':');
        let rev = parts.next().and_then(|s| s.parse::<u64>().ok());
        let index = parts
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("Invalid layer")?;
        if rev != Some(self.serial) || parts.next() != Some(&self.doc.fixture) {
            return Err("Project changed · choose the layer again".into());
        }
        let change = LayerChange {
            fixture: self.doc.fixture.clone(),
            index,
            compact,
            views: self
                .layout
                .views
                .iter()
                .map(|(id, v)| (*id, v.layer))
                .chain(self.follow.iter().map(|v| (0, v.layer)))
                .collect(),
            pins: self
                .layout
                .pins
                .iter()
                .filter(|(_, pin)| {
                    pin.fixture == self.doc.fixture
                        && pin.layer < 32
                        && (pin.layer == index || compact && pin.layer > index)
                })
                .map(|(&id, pin)| (id, pin.layer))
                .collect(),
        };
        if !compact && self.doc.layers().get(index).is_none_or(Option::is_none) {
            return Err("This layer is already empty".into());
        }
        let current = self.doc.layer == index;
        if self.preview {
            return Err("Finish the active drag first".into());
        }
        let mut d = self.doc.clone();
        change.apply(&mut d)?;
        let what = if compact { "Removed" } else { "Cleared" };
        self.commit(d, &format!("{what} L{}", index + 1))?;
        if current {
            self.pan = P::ZERO;
            self.other_view.0 = P::ZERO;
            self.folded.clear();
        }
        change.sync(self, true);
        if let Some((before, _)) = self.undo.last_mut() {
            before.layer_change = Some(change);
        }
        Ok(())
    }
}
