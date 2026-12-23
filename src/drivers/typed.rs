//! Property paths and recipe ordering belong to the engine catalog.
//! Keep the presentation cache separate from the serializable project.
use crate::*;
use std::sync::OnceLock;
#[cfg(test)]
#[path = "typed_tests.rs"]
mod tests;

fn targets(n: &Node) -> Option<&'static serde_json::Map<String, Value>> {
    static TABLE: OnceLock<BTreeMap<&str, &serde_json::Map<String, Value>>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            scenic::catalog()
                .iter()
                .filter_map(|b| Some((b.key, b.info.get("driver_targets")?.as_object()?)))
                .collect()
        })
        .get(n.behavior.as_str())
        .copied()
}
fn descriptor(n: &Node, key: &str) -> Option<&'static Value> {
    if let Some(target) = targets(n).and_then(|t| t.get(key)) {
        return Some(target);
    }
    if !schema_rs::recipes::parameter(&n.behavior, key)
        || !n.properties.get(key).is_some_and(Value::is_number)
    {
        return None;
    }
    let row = scenic::catalog().iter().find(|b| b.key == n.behavior)?;
    row.info.get("parameter_target")
}
pub(crate) fn components(n: &Node, key: &str) -> impl Iterator<Item = &'static str> {
    descriptor(n, key)
        .and_then(|d| d.get("components")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}
pub(crate) fn parent<'a>(n: &Node, key: &'a str) -> &'a str {
    if let Some((base, _)) = key.rsplit_once('.')
        && components(n, base).any(|c| c == key)
    {
        base
    } else {
        key
    }
}
pub(crate) fn grouped(n: &Node, key: &str) -> bool {
    matches!(kind(n, key), Some("position" | "rotation" | "color"))
        || components(n, key).next().is_some()
        || super::color_driver(n, key)
}
pub(crate) fn typed(n: &Node, key: &str) -> bool {
    descriptor(n, key).is_some() || parent(n, key) != key
}
pub(crate) fn kind(n: &Node, key: &str) -> Option<&'static str> {
    descriptor(n, key)?.get("kind")?.as_str()
}
pub(crate) fn script(n: &Node) -> bool {
    matches!(n.behavior.as_str(), "Script.Value" | "Script.Pixel")
}

fn registry() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(schema_rs::recipes::registry)
}
fn suggestions(n: &Node, key: &str) -> impl Iterator<Item = &'static Value> {
    let ids = descriptor(n, key).and_then(|v| v.get("suggestions")?.as_array());
    ids.into_iter().flatten().filter_map(|id| {
        let data = registry();
        if data["version"] != 1 {
            return None;
        }
        data["recipes"].as_array()?.iter().find(|r| r["id"] == *id)
    })
}
pub(crate) fn suggested(n: &Node, key: &str) -> bool {
    suggestions(n, key).next().is_some()
}

impl Doc {
    fn driver_command(&mut self, key: &str, driver: Option<Node>) -> Result<(), String> {
        let command = Command::SetDriver {
            fixture: self.fixture.clone(),
            layer: self.layer,
            node: self.selection,
            key: key.into(),
            driver,
        };
        schema_rs::engine::edit_parameter(&mut self.project, command)
    }
    pub(crate) fn insert_driver(&mut self, key: &str, driver: Node) -> Result<u64, String> {
        let n = self.node().ok_or("Select a Block")?;
        if !select_block::active(n, key)
            || !super::eligible(n, key, &prop(n, key))
            || n.drivers.contains_key(key)
        {
            return Err("Choose an available driver target".into());
        }
        self.driver_command(key, Some(driver))?;
        self.node()
            .and_then(|n| n.drivers.get(key))
            .map(|n| n.id)
            .ok_or("Driver was not attached".into())
    }
    pub(crate) fn detach_driver(&mut self, key: &str) -> Result<(), String> {
        self.driver_command(key, None)
    }
    pub(crate) fn write_parameter(&mut self, key: &str, value: Value) -> Result<(), String> {
        let command = Command::SetProperty {
            fixture: self.fixture.clone(),
            layer: self.layer,
            node: self.selection,
            key: key.into(),
            value,
        };
        schema_rs::engine::edit_parameter(&mut self.project, command)
    }
}
impl Studio {
    pub(crate) fn driver_choices(&mut self, key: &str) -> Result<(), String> {
        let n = self.doc.node().ok_or("Select a Block")?;
        if !select_block::active(n, key) || !super::eligible(n, key, &prop(n, key)) {
            return Err("Driver target unavailable".into());
        }
        let mut rows = vec![];
        let label = if grouped(n, key) {
            format!("Whole {key}")
        } else {
            key.to_owned()
        };
        if let Some(d) = n.drivers.get(key) {
            rows.push((
                format!("drive:{key}"),
                format!("Open {label} · {}", title(&d.behavior)),
            ));
            if n.driver_ranges.contains_key(key) {
                rows.push((format!("clear:{key}"), format!("Reset range · {key}")));
            }
            if select_block::raw(n, key) {
                rows.push((format!("mapvalue:{key}"), format!("Map range · {key}")));
            }
            rows.push((format!("undrive:{key}"), format!("Disconnect {label}")));
        } else {
            rows.push((format!("drive:{key}"), format!("Add driver · {label}")));
        }
        for child in components(n, key) {
            let state = if n.drivers.contains_key(child) {
                "Edit"
            } else {
                "Drive"
            };
            rows.push((format!("driversfor:{child}"), format!("{state} {child}…")));
        }
        if !n.drivers.contains_key(key) {
            let mut ranked: Vec<_> = suggestions(n, key)
                .filter_map(|recipe| {
                    Some((
                        self.node.recipe_order(n, key, recipe["id"].as_str()?)?,
                        recipe,
                    ))
                })
                .collect();
            ranked.sort_by_key(|(rank, _)| *rank);
            for (_, recipe) in ranked {
                if let (Some(id), Some(name)) = (recipe["id"].as_str(), recipe["title"].as_str()) {
                    rows.push((format!("recipe:{}:{key}:{id}", n.id), name.to_owned()));
                }
            }
        }
        self.menu(rows);
        Ok(())
    }
    pub(crate) fn use_recipe(&mut self, request: &str) -> Result<(), String> {
        let mut parts = request.splitn(3, ':');
        let node = parts
            .next()
            .and_then(|i| i.parse::<u64>().ok())
            .ok_or("Invalid owner")?;
        let key = parts.next().ok_or("Choose a driver")?;
        let id = parts.next().ok_or("Choose a recipe")?;
        let n = self
            .doc
            .node()
            .filter(|n| n.id == node)
            .ok_or("Block changed")?;
        let recipe = suggestions(n, key)
            .find(|r| r["id"] == id)
            .ok_or("Recipe unavailable for this parameter")?;
        self.node
            .recipe_order(n, key, id)
            .ok_or("Recipe unavailable on this node")?;
        let root = schema_rs::recipes::instantiate(id)?;
        let name = recipe["title"].as_str().unwrap_or("Driver");
        self.edit(&format!("{name} · {key}"), |d| {
            d.insert_driver(key, root).map(|_| ())
        })?;
        self.sync_dial();
        self.say(format!("{name} attached to {key}"));
        Ok(())
    }
    pub(crate) fn script_parameters(&mut self) -> Result<(), String> {
        let n = self
            .doc
            .node()
            .filter(|n| script(n))
            .ok_or("Choose an expression Block")?;
        let mut rows = vec![("newparam".into(), "Add numeric parameter…".into())];
        for key in n.properties.keys().filter(|k| k.starts_with("param.")) {
            rows.push((
                format!("removeparam:{key}"),
                format!("Remove {}…", &key[6..]),
            ));
        }
        self.menu(rows);
        Ok(())
    }
    pub(crate) fn change_parameter(&mut self, key: &str, add: bool) -> Result<(), String> {
        let key = key.trim();
        let name = key.strip_prefix("param.").unwrap_or(key);
        let key = format!("param.{name}");
        self.edit(
            if add {
                "Added script parameter"
            } else {
                "Removed script parameter"
            },
            |d| {
                let n = d
                    .node()
                    .filter(|n| script(n))
                    .ok_or("Choose an expression Block")?;
                if n.properties.contains_key(&key) == add {
                    return Err(if add {
                        "Parameter already exists"
                    } else {
                        "Parameter missing"
                    }
                    .into());
                }
                d.write_parameter(&key, if add { json!(1.0) } else { Value::Null })
            },
        )?;
        self.sync_dial();
        if add {
            self.say(format!("Use {name} in Code"));
        }
        Ok(())
    }
}
