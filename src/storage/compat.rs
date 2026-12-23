//! Upgrade Studio-owned references on load. The engine owns migration of
//! nodes, driver ranges, cue content and exposed Show controls.
use super::*;
use serde::{Deserializer, de::Error};

pub(crate) fn show<'de, D: Deserializer<'de>>(input: D) -> Result<operator::Book, D::Error> {
    let mut data = serde_json::Map::deserialize(input)?;
    schema_rs::model::normalize_show(&mut data);
    serde_json::from_value(Value::Object(data)).map_err(D::Error::custom)
}

// Bundle imports keep an encoded envelope, including a placeholder project.
// Let the engine decode that project too. Never replace text in scripts or labels.
pub(crate) fn extras<'de, D: Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    let raw = Option::<String>::deserialize(input)?;
    if let Some(text) = raw.as_deref() {
        let bundle: schema_rs::bundle::Bundle =
            serde_json::from_str(text).map_err(D::Error::custom)?;
        return serde_json::to_string(&bundle)
            .map(Some)
            .map_err(D::Error::custom);
    }
    Ok(raw)
}

pub(crate) fn property(behavior: &str, key: &mut String) {
    match (behavior, key.as_str()) {
        (operator::INT, "Amount") => *key = "Value".into(),
        ("Script.Value", "Expression") => *key = "Code".into(),
        ("Create.Position.Group.Bounds", "X" | "Y" | "Z") => *key = format!("Coordinates.{key}"),
        _ => {}
    }
}

impl Layout {
    pub(crate) fn upgrade_bindings(&mut self, project: &Project) {
        for pin in self.pins.values_mut() {
            pin.behavior = select_block::canonical(&pin.behavior).to_owned();
            property(&pin.behavior, &mut pin.key);
        }
        for view in self.views.values_mut() {
            view.upgrade_route(project);
        }
    }
}
impl Doc {
    pub(crate) fn upgrade_route(&mut self) {
        upgrade_route(&self.project, &self.fixture, self.layer, &mut self.route);
    }
}

pub(crate) fn upgrade_route(
    project: &Project,
    fixture: &str,
    layer: usize,
    route: &mut [(u64, String)],
) {
    if route.is_empty() {
        return;
    }
    let layers = if fixture == DIR {
        Some(&project.director)
    } else {
        project.content.get(fixture)
    };
    let Some(stack) = layers.and_then(|v| v.get(layer)).and_then(Option::as_ref) else {
        return;
    };
    let mut root = &stack.root;
    for (id, key) in route {
        let Some(owner) = root.find(*id) else { break };
        property(&owner.behavior, key);
        let Some(driver) = owner.drivers.get(key) else {
            break;
        };
        root = driver;
    }
}
