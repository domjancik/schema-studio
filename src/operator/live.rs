//! Gesture routing. The capture engine owns all runtime values and evaluation.
use super::*;
use schema_rs::live::{Trim, Trims};
pub(super) fn path(n: &Node, id: u64) -> Option<Vec<Value>> {
    if n.id == id {
        return Some(vec![]);
    }
    for (step, child) in n
        .children
        .iter()
        .enumerate()
        .map(|(i, n)| (json!(i), n))
        .chain(n.drivers.iter().map(|(k, n)| (json!(k), n)))
    {
        if let Some(mut tail) = path(child, id) {
            tail.insert(0, step);
            return Some(tail);
        }
    }
    None
}
impl Studio {
    pub(crate) fn live_mode(&self) -> bool {
        self.performing()
            || self.desk.locked
            || self.desk.play_requested
            || self.rig.performance["show"]["active"] == true
            || self.live_fields().is_some()
    }
    pub(crate) fn live_fields(&self) -> Option<&serde_json::Map<String, Value>> {
        self.rig.performance["live"]
            .as_object()
            .filter(|v| !v.is_empty())
    }
    pub(crate) fn live_value(&self, id: &str, k: &str) -> Option<Value> {
        self.live_fields()?
            .get(id)?
            .get(k)?
            .get(0)?
            .get("display")
            .cloned()
    }
    pub(crate) fn live_control(&self, id: u64) -> Option<Value> {
        self.live_fields()?
            .keys()
            .find_map(|f| self.live_value(f, &format!("macro-{id}")))
    }
    pub(crate) fn live_source(&self) -> String {
        self.rig.performance["show"]["name"]
            .as_str()
            .unwrap_or("Fixture Stacks")
            .into()
    }
    pub(crate) fn release_live(&mut self, ids: Option<Vec<String>>, key: Option<&str>) {
        self.send_performance(vec![json!({"action":"trim","ids":ids,"key":key})]);
    }
    pub(crate) fn trim_selection(
        &mut self,
        ids: Vec<String>,
        k: &str,
        v: Value,
    ) -> Result<(), String> {
        let (behavior, field) = match k {
            "Color" => (RGB, "prop:Color".into()),
            "Intensity" => (INT, "prop:Value".into()),
            "X" | "Y" | "Z" => (AIM, format!("component:{}:prop:Position", axis(k))),
            _ => return Err("Unavailable performance property".into()),
        };
        let mut set = Trims::new();
        for id in ids {
            let item = stack(&self.doc, &id)
                .and_then(|s| find(target(&s.root), behavior))
                .ok_or("Missing L1 source · use the Stack editor")?;
            if item.bypassed {
                return Err("Source bypassed".into());
            }
            set.entry(id).or_default().insert(
                k.into(),
                vec![Trim {
                    layer: 0,
                    behavior: behavior.into(),
                    field: if behavior == AIM && !select_block::active(item, "Position") {
                        format!("prop:{k}")
                    } else {
                        field.clone()
                    },
                    value: v.clone(),
                    display: v.clone(),
                    path: None,
                }],
            );
        }
        self.send_performance(vec![json!({"action":"trim","set":set})]);
        Ok(())
    }
    pub(crate) fn live_macro(&mut self, id: u64, v: Value) -> Result<(), String> {
        let k = format!("macro-{id}");
        let control = self
            .doc
            .show
            .controls
            .iter()
            .find(|c| c.id == id)
            .ok_or("Missing control")?;
        if v.is_null() {
            self.release_live(None, Some(&k));
            return Ok(());
        }
        let mut set = Trims::new();
        for link in &control.links {
            let old = link.value(&self.doc).ok_or("Exposed target changed")?;
            let value = if control.links.len() > 1 {
                let x = v
                    .as_f64()
                    .filter(|x| (0.0..=100.).contains(x))
                    .ok_or("Use 0–100%")?
                    / 100.;
                json!(link.bounds[0] * (1. - x) + link.bounds[1] * x)
            } else {
                v.clone()
            };
            if !(old.is_boolean() && value.is_boolean()
                || old.is_number()
                    && value
                        .as_f64()
                        .is_some_and(|x| x.is_finite() && x.abs() <= 1e9)
                || old.is_string() && scenic::color(value.as_str().unwrap_or("")).is_ok())
            {
                return Err("Invalid live control value".into());
            }
            let root = &self.doc.project.content[&link.fixture][link.layer]
                .as_ref()
                .ok_or("Missing layer")?
                .root;
            let route =
                path(target(root), link.node).ok_or("Expose the active destination Block")?;
            set.entry(link.fixture.clone())
                .or_default()
                .entry(k.clone())
                .or_default()
                .push(Trim {
                    layer: link.layer,
                    behavior: link.behavior.clone(),
                    field: link.field.clone(),
                    value,
                    display: v.clone(),
                    path: Some(route),
                });
        }
        if set.is_empty() {
            return Err("No macro targets".into());
        }
        self.send_performance(vec![json!({"action":"trim","set":set})]);
        Ok(())
    }
    pub(crate) fn live_strip(&self, c: &mut Canvas, r: Box2) -> f32 {
        let fields = self.live_fields();
        let count = fields.map_or(0, |x| x.len());
        let mut y = 0.;
        let mut row = |h| {
            let q = r.part(0., y, r.w, h);
            y += h + 5.;
            q
        };
        c.section(
            row(24.),
            "audio-waveform",
            "Live overrides",
            &format!("{count} fixtures"),
        );
        c.caption(
            row(20.),
            &format!("Release to {} · running", self.live_source()),
            12.,
            MINT,
        );
        if let Some(map) = fields {
            let ids = self.program_ids();
            let mut keys = BTreeSet::new();
            for (id, f) in map {
                let names = f
                    .as_object()
                    .into_iter()
                    .flat_map(|o| o.keys())
                    .cloned()
                    .collect::<Vec<_>>();
                if ids.contains(id) {
                    keys.extend(names.clone());
                }
                let name = self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .find(|i| i.id == *id)
                    .map_or(id.as_str(), |f| &f.name);
                let labels = names.iter().map(|k| self.trim_label(k)).collect::<Vec<_>>();
                c.caption(
                    row(19.),
                    &format!("{}  ·  {}", name, labels.join(", ")),
                    12.,
                    GOLD,
                );
            }
            let mut keys: Vec<_> = keys.into_iter().collect();
            keys.push("all".into());
            for group in keys.chunks(3) {
                let q = row(33.);
                let w = (q.w + 5.) / group.len() as f32;
                for (i, key) in group.iter().enumerate() {
                    c.action(
                        q.part(w * i as f32, 0., w - 5., q.h),
                        format!("op:cleartrim:{key}"),
                        "rotate-ccw",
                        self.trim_label(key),
                        WHITE,
                    );
                }
            }
        }
        y + 4.
    }
    fn trim_label<'a>(&'a self, key: &'a str) -> &'a str {
        if key == "all" {
            return "Release all";
        }
        if key == "~flash" {
            return "White flash";
        }
        key.strip_prefix("macro-")
            .and_then(|k| k.parse::<u64>().ok())
            .and_then(|id| self.doc.show.controls.iter().find(|c| c.id == id))
            .map_or(key, |c| c.name.as_str())
    }
}
