//! All parameter surfaces resolve an owner before creating a property tree.
use super::typed;
use crate::*;

pub(crate) fn color_driver(node: &Node, key: &str) -> bool {
    matches!(
        typed::kind(node, key),
        Some("Colors" | "Color" | "color" | "colors")
    ) || scenic::catalog()
        .iter()
        .find(|b| b.key == node.behavior)
        .and_then(|b| b.info.get("driver_types")?.get(key)?.as_str())
        == Some("Colors")
}

pub(crate) fn eligible(node: &Node, key: &str, value: &Value) -> bool {
    // Match scenic's scalar and static-setting rules. Validation at commit
    // also checks the active effect, the containing stack and its depth.
    (typed::typed(node, key)
        || value.is_number()
        || value.is_boolean()
        || value.is_string() && color_driver(node, key))
        && key != "Seed"
        && !(matches!(key, "Columns" | "Audio slot") && prop(node, "Effect").is_string())
}

impl Doc {
    // Attach in place so Handheld can adjust the mapping before entering the tree.
    pub(crate) fn attach_driver(&mut self, key: &str) -> Result<u64, String> {
        let owner = self.node().ok_or("Owner unavailable")?;
        if owner.drivers.contains_key(key) || !eligible(owner, key, &prop(owner, key)) {
            return Err("Choose an undriven parameter".into());
        }
        let color = color_driver(owner, key);
        let (behavior, fallback) = if color {
            ("Create.Color", Some("Color"))
        } else if typed::grouped(owner, key) {
            if key == "Rotation"
                || typed::kind(owner, key).is_some_and(|s| s.eq_ignore_ascii_case("rotation"))
            {
                ("Create.Rotation", Some("Rotation"))
            } else {
                ("Create.Position", Some("Position"))
            }
        } else {
            ("Create.Value.LFO", None)
        };
        let mut driver = scenic::new_node(behavior, 1)?;
        if let Some(field) = fallback {
            driver.properties.insert(field.into(), prop(owner, key));
        }
        self.insert_driver(key, driver)
    }
}

impl Canvas {
    pub(crate) fn driver_button(&mut self, area: Box2, action: String, key: &str, driven: bool) {
        let verb = if driven { "Open" } else { "Add" };
        self.action(
            area,
            action,
            "cable",
            &format!("{verb} driver · {key}"),
            if driven { LILAC } else { WHITE },
        );
    }
}

impl Studio {
    pub(crate) fn field_driver(&self) -> Option<bool> {
        let field = self.field.as_ref()?;
        let pin = self.binding(&field.key)?;
        let n = pin.target(&self.doc)?;
        eligible(n, &pin.key, &prop(n, &pin.key)).then(|| n.drivers.contains_key(&pin.key))
    }

    // An edited base value and the new driver belong to a single undo step.
    // Leave an invalid draft open and never replace an existing driver.
    pub(crate) fn drive_field(&mut self) -> Result<(), String> {
        let f = self.field.as_ref().ok_or("Select a parameter")?;
        let source = f.key.clone();
        let old = self.read(&source);
        let value = if old.is_number() {
            let v = f
                .text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or("Enter a finite number")?;
            (Some(v) != old.as_f64()).then(|| json!(v))
        } else if old.is_boolean() {
            let v = f
                .text
                .trim()
                .parse::<bool>()
                .map_err(|_| "Enter true or false")?;
            (Some(v) != old.as_bool()).then(|| json!(v))
        } else {
            let color = match &f.color {
                Some(draft) => draft.value(&f.text)?,
                None => color_input::normalize(&f.text, old.as_str().unwrap_or(""))?,
            };
            (old.as_str() != Some(color.as_str())).then(|| json!(color))
        };
        self.drive_parameter(&source, value)?;
        self.field = None;
        Ok(())
    }

    pub(crate) fn drive_parameter(
        &mut self,
        source: &str,
        pending: Option<Value>,
    ) -> Result<(), String> {
        let pin = self.binding(source).ok_or("Choose a Block parameter")?;
        let owner = pin.target(&self.doc).ok_or("Source unavailable")?;
        if !eligible(owner, &pin.key, &prop(owner, &pin.key)) {
            return Err("This setting cannot be driven".into());
        }
        let existing = owner.drivers.get(&pin.key).map(|n| n.id);
        if source.starts_with("bind:") {
            // A dial may target a different fixture. Leave pinned Stacks alone.
            self.activate_view(0);
        }
        let locate = |d: &mut Doc| {
            if d.fixture != pin.fixture || d.layer != pin.layer {
                d.switch(pin.fixture.clone(), pin.layer);
            }
            d.navigate(pin.id);
        };
        if let Some(id) = existing
            && pending.is_none()
        {
            locate(&mut self.doc);
            self.doc.route.push((pin.id, pin.key.clone()));
            self.doc.selection = id;
            self.publish(false);
        } else {
            self.edit(
                &format!(
                    "{} driver · {}",
                    if existing.is_some() {
                        "Opened"
                    } else {
                        "Attached"
                    },
                    pin.key
                ),
                |d| {
                    locate(d);
                    if let Some(value) = pending {
                        pin.write(d, value)?;
                    }
                    let id = if let Some(id) = existing {
                        id
                    } else {
                        d.attach_driver(&pin.key)?
                    };
                    d.route.push((pin.id, pin.key.clone()));
                    d.selection = id;
                    Ok(())
                },
            )?;
        }
        for (id, _) in self.layout.tiles(self.size).panes {
            if self.layout.kind(id) == Some("Inspector") && self.view_scope(id) == self.active {
                self.scroll.remove(&id);
            }
        }
        self.focus.clear();
        self.show_quick(false);
        if !self.inline_drivers {
            self.pan = P::ZERO;
        }
        if crate::phone::compact(self.size)
            && !self
                .layout
                .tiles(self.size)
                .panes
                .iter()
                .any(|(id, _)| self.layout.kind(*id) == Some("Stack"))
        {
            self.phone_open("Stack");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_stack_attaches_to_its_own_view_with_one_undo() {
        let mut s = Studio::new();
        s.pin_view(4, true).unwrap();
        s.action("fixturepick:fixture-2");
        let before = s.doc.project.clone();
        s.activate_view(4);
        s.action("inline:5:drive:Minimum");
        assert_eq!(s.doc.fixture, "fixture-1");
        assert_eq!(s.doc.route.last().unwrap(), &(5, "Minimum".to_string()));
        let id = s.doc.selection;
        assert_eq!(s.doc.node().unwrap().behavior, "Create.Value.LFO");
        s.action("outer");
        s.action("drive:Minimum");
        assert_eq!(s.doc.selection, id);
        assert_eq!(s.undo.len(), 1);
        s.activate_view(0);
        assert_eq!(s.doc.fixture, "fixture-2");
        assert_eq!(
            s.doc.project.content["fixture-2"],
            before.content["fixture-2"]
        );
        s.activate_view(4);
        s.history_step(false);
        assert_eq!(s.doc.project, before);
    }

    #[test]
    fn value_and_attachment_validate_together_in_a_pinned_dial() {
        let mut s = Studio::new();
        let pin = s.layout.next;
        s.action("pin:Minimum");
        s.action("fixturepick:fixture-2");
        let before = s.doc.project.clone();
        s.action(&format!("slider:bind:{pin}"));
        s.field.as_mut().unwrap().text = "NaN".into();
        assert!(s.drive_field().is_err());
        assert_eq!(s.doc.project, before);
        assert!(s.undo.is_empty());
        s.field.as_mut().unwrap().text = ".45".into();
        s.drive_field().unwrap();
        assert!(s.field.is_none());
        assert_eq!(s.doc.fixture, "fixture-1");
        s.action("outer");
        let n = s.doc.node().unwrap();
        assert_eq!(n.properties["Minimum"], json!(0.45));
        assert_eq!(n.drivers["Minimum"].behavior, "Create.Value.LFO");
        assert_eq!(s.undo.len(), 1);
        s.history_step(false);
        assert_eq!(s.doc.project, before);
    }

    #[test]
    fn drivers_require_supported_properties_and_bool_or_number_controls() {
        let mut s = Studio::new();
        let mut n = s.doc.node().unwrap().clone();
        n.properties.insert("Effect".into(), json!("test"));
        for k in ["Columns", "Audio slot", "Seed"] {
            assert!(!eligible(&n, k, &json!(0)));
        }
        assert!(!eligible(&n, "Color", &json!("#ffffff")));
        assert!(!eligible(&n, "Position", &json!([0., 0., 0.])));
        let (mut boolean, k) = scenic::catalog()
            .iter()
            .find_map(|b| {
                let (k, _) = scenic::defaults(b.key)
                    .ok()?
                    .into_iter()
                    .find(|(_, v)| v.is_boolean())?;
                Some((scenic::new_node(b.key, 3).ok()?, k))
            })
            .unwrap();
        let mut c = Canvas::default();
        s.parameter_rows(
            &mut c,
            rect(0., 0., 346., 1200.),
            &boolean,
            MINT,
            32,
            0,
            true,
        );
        assert!(
            c.hits
                .iter()
                .any(|h| h.key == format!("inline:3:drive:{k}"))
        );
        boolean.children.clear();
        s.doc = Doc::new(seed());
        s.doc.set_root(Some(boolean)).unwrap();
        s.doc.navigate(3);
        s.drive_parameter(&format!("prop:{k}"), None).unwrap();
        assert_eq!(s.doc.route.last().unwrap(), &(3, k));
    }
}
