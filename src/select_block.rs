//! Presentation policy for mode-based Blocks. Evaluation and migrations live in schema-rs.
use crate::*;

pub const SELECT: &str = "Combine.Select";
pub const SWITCH: &str = "Combine.Switch";
pub const PRIORITY: &str = "Combine.Priority";
const BOUNDS: &str = schema_rs::recipes::BOUNDS;
pub fn mode_key(key: &str) -> &'static str {
    if key == BOUNDS { "Motion" } else { "Mode" }
}
pub fn modes(key: &str) -> Option<&'static [Value]> {
    mode_info(key)?
        .get("options")?
        .get(mode_key(key))?
        .as_array()
        .map(Vec::as_slice)
}

// Avoid a full catalog scan per Block per frame. Ordinary enums stay ordinary.
fn mode_info(key: &str) -> Option<&'static serde_json::Map<String, Value>> {
    static TABLE: std::sync::OnceLock<BTreeMap<&str, &serde_json::Map<String, Value>>> =
        std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| {
            scenic::catalog()
                .iter()
                .filter(|b| {
                    matches!(b.key, SELECT | SWITCH | PRIORITY | BOUNDS)
                        || b.info.contains_key("mode_properties")
                })
                .map(|b| (b.key, &b.info))
                .collect()
        })
        .get(key)
        .copied()
}

fn fields(n: &Node) -> Option<&'static [Value]> {
    let rows = mode_info(&n.behavior)?.get("mode_properties")?.as_array()?;
    rows.get(mode(n) as usize)
        .or_else(|| rows.first())?
        .as_array()
        .map(Vec::as_slice)
}
pub fn active(n: &Node, k: &str) -> bool {
    if n.behavior == schema_rs::recipes::BOUNDS {
        let motion = prop(n, "Motion").as_f64().unwrap_or(0.) as u64;
        return match drivers::parent(n, k) {
            "Coordinates" => motion == 0,
            "Axis" => motion == 1,
            "Continuous" | "Seed" => motion == 2,
            "Speed" | "Speed Audio" => motion != 0,
            "Reverse" => motion != 2,
            _ => true,
        };
    }
    k == "Mode"
        || fields(n).is_none_or(|keys| {
            let base = drivers::parent(n, k);
            keys.iter().any(|v| v == base)
        })
}
pub fn drivers(n: &Node) -> impl Iterator<Item = &String> {
    n.drivers.keys().filter(|k| active(n, k))
}
pub fn preset(key: &str, query: &str) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let labels = modes(key)?;
    if key == BOUNDS {
        for suffix in ["Center", "XYZ", "Slide", "Random"] {
            let old = format!("Create.Position.Group.{suffix}");
            if old.eq_ignore_ascii_case(query.trim())
                || format!("group {suffix}").eq_ignore_ascii_case(query.trim())
            {
                return schema_rs::model::family_alias(&old).map(|(_, i)| i);
            }
        }
    }
    if let Some(words) = mode_info(key)?.get("keywords").and_then(Value::as_array) {
        for old in words.iter().filter_map(Value::as_str) {
            if old.eq_ignore_ascii_case(query.trim())
                && let Some((canonical, i)) = schema_rs::model::family_alias(old)
                && canonical == key
            {
                return Some(i);
            }
        }
    }
    let q = query.trim().to_lowercase().replace(['.', '-', ' '], "");
    let q = q.strip_prefix("combine").unwrap_or(&q);
    let q = q.strip_prefix("pick").unwrap_or(q);
    match (key, q) {
        (SELECT, "audiobeat") => Some(5),
        (PRIORITY, "ltp") => Some(0),
        _ => labels.iter().position(|label| {
            label
                .as_str()
                .is_some_and(|s| s.to_lowercase().replace(['.', '-', ' '], "") == q)
        }),
    }
}
pub fn subtitle<'a>(key: &'a str, query: &str) -> &'a str {
    if preset(key, query).is_some() {
        key
    } else {
        key.rsplit_once('.').map_or(key, |v| v.0)
    }
}
pub fn result_title(key: &str, query: &str) -> String {
    if let Some(i) = preset(key, query) {
        let label = modes(key).unwrap()[i].as_str().unwrap_or_default();
        if !matches!(key, SELECT | SWITCH | PRIORITY) {
            return format!("{} · {label}", title(key));
        }
        return label.into();
    }
    title(key)
}
pub fn apply(doc: &mut Doc, index: Option<usize>) -> Result<(), String> {
    if let Some(i) = index {
        let n = doc.selected().ok_or("Select a Block")?;
        modes(&n.behavior)
            .and_then(|v| v.get(i))
            .ok_or("Mode unavailable")?;
        n.properties.insert(mode_key(&n.behavior).into(), json!(i));
    }
    Ok(())
}
pub fn canonical(key: &str) -> &str {
    schema_rs::model::selector_alias(key)
        .or_else(|| schema_rs::model::family_alias(key))
        .map_or(key, |(id, _)| id)
}
pub fn raw(n: &Node, key: &str) -> bool {
    raw_default(n, key) && !n.driver_ranges.contains_key(key)
}
pub fn raw_default(n: &Node, key: &str) -> bool {
    n.behavior == SELECT && key == "Value"
        || schema_rs::recipes::parameter(&n.behavior, key)
        || key.rsplit_once('.').is_some_and(|(base, axis)| {
            base != "Coordinates"
                && matches!(axis, "X" | "Y" | "Z")
                && drivers::parent(n, key) == base
        })
}
fn mode(n: &Node) -> u64 {
    n.properties
        .get("Mode")
        .and_then(Value::as_f64)
        .unwrap_or(0.) as u64
}
fn relevant(n: &Node, k: &str) -> bool {
    if !active(n, k) {
        return false;
    }
    if k == "Mode" || n.drivers.contains_key(k) {
        return true;
    }
    let m = mode(n);
    match n.behavior.as_str() {
        SELECT if k == "Duration" => m != 10 && (m > 1 || prop(n, "Blend") != true),
        SELECT if k == "Shape" && m <= 1 => prop(n, "Blend") == true,
        PRIORITY if k == "AvoidZero" => m == 0,
        PRIORITY if k == "Release" => m != 0,
        PRIORITY if k == "Threshold" => m != 0 || prop(n, "AvoidZero") == true,
        SELECT => match m {
            0 => matches!(k, "Value" | "Wrap" | "Blend" | "Shape"),
            1 => matches!(k, "Value" | "Blend" | "Shape"),
            2 => matches!(k, "Value" | "Thresholds"),
            3 => matches!(k, "Advance" | "Reset" | "Reverse" | "Random"),
            4 => matches!(
                k,
                "Period" | "Pause" | "Skip" | "Random" | "Reverse" | "Randomness"
            ),
            5 => matches!(k, "Frequency" | "Probability" | "Threshold"),
            6 => matches!(k, "Power" | "Thresholds" | "Wait"),
            7 => matches!(k, "BPM" | "Thresholds"),
            8 | 9 => false,
            10 => matches!(k, "Fader" | "Shape"),
            _ => true,
        },
        SWITCH => match k {
            "Group" => m == 0,
            "Hour" | "Minutes" | "Strict" => m == 1,
            _ => true,
        },
        "Create.Value.FixtureIndex" if k == "Group" => m == 1,
        _ => true,
    }
}
pub fn bounds(n: &Node, name: &str, value: f64) -> Option<[f64; 2]> {
    let max = match (n.behavior.as_str(), name) {
        (SELECT, "Value") if mode(n) == 0 => n.children.len().saturating_sub(1).max(1) as f64,
        (SELECT, "BPM") => 240.,
        (SELECT | SWITCH | PRIORITY, "Duration" | "Release" | "Wait") => 10.,
        (SWITCH, "Hour") => 23.,
        (SWITCH, "Minutes") => 59.,
        ("Create.Value.Counter", "Minimum" | "Maximum") => 32.,
        _ => return None,
    };
    Some([0f64.min(value), max.max(value)])
}
pub fn parameters(n: &Node) -> Vec<(String, Value)> {
    let mut fields = scenic::defaults(&n.behavior).unwrap_or_default();
    fields.extend(n.properties.clone());
    if let Some(keys) = self::fields(n) {
        return std::iter::once("Mode")
            .chain(keys.iter().filter_map(Value::as_str))
            .filter_map(|key| fields.remove_entry(key))
            .collect();
    }
    let mut fields: Vec<_> = fields.into_iter().filter(|(k, _)| relevant(n, k)).collect();
    fields.sort_by_key(|(k, _)| match k.as_str() {
        "Mode" | "Motion" => 0,
        "Value" | "Fader" if n.behavior == SELECT => 1,
        "Thresholds" | "Cases" => 3,
        _ => 2,
    });
    if let Some(key) = array_key(n) {
        fields.retain(|(k, _)| k != key);
        fields.extend(n.children.iter().enumerate().map(|(i, child)| {
            (
                format!("Input {} · {}", i + 1, title(&child.behavior)),
                json!(i),
            )
        }));
    }
    fields
}
pub fn array_key(n: &Node) -> Option<&'static str> {
    match (n.behavior.as_str(), mode(n)) {
        (SWITCH, _) => Some("Cases"),
        (SELECT, 2 | 6 | 7) => Some("Thresholds"),
        _ => None,
    }
}
pub fn slot(n: &Node, k: &str, v: &Value) -> Option<usize> {
    if !k.starts_with("Input ") {
        return None;
    }
    array_key(n)?;
    Some(v.as_u64()? as usize)
}
pub fn selector(n: &Node) -> Option<&'static str> {
    match (n.behavior.as_str(), mode(n)) {
        (SWITCH, 0) => Some("Group"),
        (SWITCH, 2) => Some("Fixture"),
        _ => None,
    }
}
pub fn read(n: &Node, i: usize) -> String {
    array_key(n)
        .and_then(|k| n.properties.get(k)?.get(i))
        .filter(|v| !v.is_null())
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        })
        .unwrap_or_default()
}
pub fn label(p: &Project, n: &Node, i: usize) -> String {
    let text = read(n, i);
    if text.is_empty() {
        return match (n.behavior.as_str(), mode(n)) {
            (SELECT, 2) => format!("Index {i}"),
            (SELECT, 6) => "Use Power".into(),
            (SELECT, 7) => "Use BPM".into(),
            (SWITCH, 0) => "Use Group".into(),
            (SWITCH, 1) => "Use time".into(),
            _ => "Choose fixture".into(),
        };
    }
    if selector(n) == Some("Fixture") {
        return p
            .fixtures
            .iter()
            .find(|f| f.id == text)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| format!("Missing · {text}"));
    }
    text
}
impl Studio {
    pub fn switch_mode(&mut self, i: u64, confirm: bool) -> Result<(), String> {
        let n = self.doc.node().ok_or("Select a switch")?;
        if n.behavior != SWITCH || i > 2 {
            return Err("Invalid switch mode".into());
        }
        if i == mode(n) {
            return Ok(());
        }
        if !confirm
            && prop(n, "Cases")
                .as_array()
                .is_some_and(|v| v.iter().any(|x| !x.is_null()))
        {
            self.menu(vec![
                ("cancel".into(), "Keep current cases".into()),
                (
                    format!("switchmode:{i}"),
                    "Change mode and clear cases".into(),
                ),
            ]);
            return Ok(());
        }
        self.edit("Switch mode", |d| {
            let n = d.selected().ok_or("Choose a Block")?;
            n.properties.insert("Mode".into(), json!(i));
            n.properties.insert("Cases".into(), json!([]));
            n.properties.insert("Strict".into(), json!(false));
            Ok(())
        })
    }
    pub fn edit_case(&mut self, i: usize) -> Result<(), String> {
        let n = self.doc.node().ok_or("Select a Block")?;
        let child = n.children.get(i).ok_or("Input unavailable")?;
        let key = format!("caseat:{i}");
        if selector(n).is_some() {
            return self.open_reference(&key);
        }
        let field = match array_key(n) {
            Some("Cases") => "Time (HH:MM)",
            Some(_) => "Threshold",
            None => return Err("Change Mode first".into()),
        };
        self.begin(
            &key,
            &format!(
                "{field} · Input {} · {} · Blank resets",
                i + 1,
                title(&child.behavior)
            ),
            read(n, i),
        );
        Ok(())
    }
    pub fn write_case(&mut self, i: usize, v: Value) -> Result<(), String> {
        let n = self.doc.node().ok_or("Select a Block")?;
        if i >= n.children.len() {
            return Err("Input unavailable".into());
        }
        let key = array_key(n).ok_or("Change Mode first")?;
        let raw = v.as_str().ok_or("Expected an input value")?.trim();
        let entry = if raw.is_empty() {
            Value::Null
        } else if key == "Thresholds" {
            json!(
                raw.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("Enter a finite threshold")?
            )
        } else if mode(n) == 1 {
            let (h, m) = raw.split_once(':').ok_or("Enter time as HH:MM")?;
            if h.len() != 2
                || m.len() != 2
                || !h.bytes().chain(m.bytes()).all(|c| c.is_ascii_digit())
                || h.parse::<u8>().unwrap_or(24) > 23
                || m.parse::<u8>().unwrap_or(60) > 59
            {
                return Err("Enter 00:00 through 23:59".into());
            }
            json!(raw)
        } else {
            json!(raw)
        };
        let mut list = prop(n, key).as_array().cloned().unwrap_or_default();
        if list.len() <= i {
            list.resize(i + 1, Value::Null)
        }
        list[i] = entry;
        while list.last() == Some(&Value::Null) {
            list.pop();
        }
        self.write(&format!("prop:{key}"), Value::Array(list))
    }
}

#[cfg(test)]
mod tests;
