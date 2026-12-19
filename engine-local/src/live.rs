//! Capture-only performance overrides. Resolve again against each active Fade branch.
//! Source nodes and drivers still evaluate on the engine clock.
use crate::model::{Node, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Serialize, Deserialize)]
pub struct Trim {
    pub layer: usize,
    pub behavior: String,
    pub field: String,
    pub value: Value,
    pub display: Value,
    #[serde(default)]
    pub path: Option<Vec<Value>>,
}
pub type Trims = BTreeMap<String, BTreeMap<String, Vec<Trim>>>;
pub(crate) type Bound<'a> = Vec<(u64, &'a Trim)>;
#[derive(Deserialize)]
struct Change {
    #[serde(default)]
    ids: Option<Vec<String>>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    set: Trims,
}
pub(crate) fn adjust(live: &mut Trims, raw: Value) -> Result<()> {
    let change: Change = serde_json::from_value(raw).map_err(|e| e.to_string())?;
    if change.set.is_empty() {
        live.retain(|id, fields| {
            if change.ids.as_ref().is_none_or(|v| v.contains(id)) {
                if let Some(key) = &change.key {
                    fields.remove(key);
                } else {
                    return false;
                }
            }
            !fields.is_empty()
        })
    } else {
        for (id, fields) in change.set {
            live.entry(id).or_default().extend(fields);
        }
    }
    Ok(())
}
fn locate<'a>(n: &'a Node, trim: &Trim) -> Option<&'a Node> {
    if let Some(path) = &trim.path {
        let mut target = n;
        for p in path {
            target = if let Some(i) = p.as_u64() {
                target.children.get(i as usize)?
            } else {
                target.drivers.get(p.as_str()?)?
            }
        }
        return (target.behavior == trim.behavior).then_some(target);
    }
    if n.behavior == trim.behavior {
        return Some(n);
    }
    n.children.iter().find_map(|ch| locate(ch, trim))
}
fn branch<'a>(root: &Node, trim: &'a Trim, out: &mut Bound<'a>) {
    if root.behavior == "Transition.Fade" && root.children.len() == 2 {
        for child in &root.children {
            branch(child, trim, out)
        }
    } else if let Some(node) = locate(root, trim) {
        out.push((node.id, trim));
    }
}
pub(crate) fn bind<'a>(map: &'a Trims, id: &str, layer: usize, root: &Node) -> Bound<'a> {
    let mut out = vec![];
    if let Some(fields) = map.get(id) {
        for t in fields.values().flatten().filter(|t| t.layer == layer) {
            branch(root, t, &mut out)
        }
    }
    out
}
pub(crate) fn apply(bound: &Bound, n: &Node, props: &mut BTreeMap<String, Value>) {
    for (_, t) in bound.iter().filter(|(id, _)| *id == n.id) {
        if let Some(k) = t.field.strip_prefix("prop:") {
            if props.contains_key(k) {
                props.insert(k.into(), t.value.clone());
            }
        } else if let Some((i, k)) = t
            .field
            .strip_prefix("component:")
            .and_then(|x| x.split_once(":prop:"))
        {
            if let Some(v) = i
                .parse::<usize>()
                .ok()
                .and_then(|i| props.get_mut(k)?.get_mut(i))
            {
                *v = t.value.clone();
            }
        }
    }
}
pub(crate) fn range(bound: &Bound, n: &Node, k: &str) -> Option<Node> {
    let mut copy: Option<Node> = None;
    for (_, t) in bound.iter().filter(|(id, _)| *id == n.id) {
        if let Some((part, _)) = t
            .field
            .split_once(':')
            .filter(|(part, key)| *key == k && matches!(*part, "min" | "max"))
        {
            copy.get_or_insert_with(|| n.clone())
                .driver_ranges
                .entry(k.into())
                .or_insert([0., 1.])[usize::from(part == "max")] = t.value.as_f64()?;
        }
    }
    copy
}
