//! Device-local Block preferences. Never part of Doc, a bundle or a node request.
use super::*;

const KEY: &str = "studio-blocks-v1";

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Personal {
    pub favorites: Vec<String>,
    pub history: Vec<Use>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Use {
    key: String,
    context: Context,
    // Short-lived link for detecting a rejected insertion. Never serialize project IDs.
    #[serde(skip)]
    link: Option<(String, usize, u64, u8)>,
}

#[derive(Serialize, Deserialize, Default)]
struct Context {
    driver: Option<(String, String)>,
    neighbor: Option<String>,
}

fn context(doc: &Doc, id: u64, insert: bool) -> Context {
    fn walk(n: &Node, id: u64, ctx: &mut Context) -> bool {
        if n.id == id {
            return true;
        }
        for child in &n.children {
            if walk(child, id, ctx) {
                ctx.neighbor.get_or_insert_with(|| n.behavior.clone());
                return true;
            }
        }
        for (property, branch) in &n.drivers {
            if walk(branch, id, ctx) {
                ctx.driver
                    .get_or_insert_with(|| (n.behavior.clone(), property.clone()));
                return true;
            }
        }
        false
    }
    let mut ctx = Context::default();
    if let Some(root) = doc.stack().map(|s| &s.root) {
        walk(root, id, &mut ctx);
        if let Some(n) = root.find(id) {
            if insert {
                ctx.neighbor = Some(n.behavior.clone())
            } else if ctx.neighbor.is_none() {
                ctx.neighbor = n.children.first().map(|x| x.behavior.clone())
            }
        }
    }
    ctx
}
fn enabled() -> bool {
    !cfg!(test) && (cfg!(target_arch = "wasm32") || std::env::var_os("ATELIER_CAPTURE").is_none())
}
impl Personal {
    pub fn load() -> Self {
        if !enabled() {
            return Self::default();
        }
        let mut data: Self = crate::storage::store(KEY, None)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        data.upgrade();
        data
    }
    fn upgrade(&mut self) {
        let update = |k: &mut String| *k = select_block::canonical(k).to_owned();
        let mut seen = BTreeSet::new();
        for k in &mut self.favorites {
            update(k)
        }
        self.favorites.retain(|k| seen.insert(k.clone()));
        for event in &mut self.history {
            update(&mut event.key);
            if let Some((owner, key)) = &mut event.context.driver {
                update(owner);
                crate::storage::compat::property(owner, key)
            }
            if let Some(neighbor) = &mut event.context.neighbor {
                update(neighbor)
            }
        }
    }
    pub fn save(&self) -> Result<(), String> {
        if !enabled() {
            return Ok(());
        }
        let data = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::storage::store(KEY, Some(&data));
        if crate::storage::store(KEY, None).as_deref() != Some(data.as_str()) {
            return Err("Block preferences available for this session only".into());
        }
        Ok(())
    }
    pub fn forget_links(&mut self) {
        for event in &mut self.history {
            event.link = None
        }
    }
    pub fn track(&mut self, old: &Doc, new: &Doc, label: &str, undo: bool) -> bool {
        if crate::transport::replaces_project(label) {
            self.forget_links();
            return false;
        }
        let count = self.history.len();
        self.history.retain_mut(|event| {
            let Some((fixture, layer, id, age)) = &mut event.link else {
                return true;
            };
            let layers = if fixture == DIR {
                Some(&new.project.director)
            } else {
                new.project.content.get(fixture)
            };
            if !layers
                .and_then(|ls| ls.get(*layer)?.as_ref()?.root.find(*id))
                .is_some_and(|n| n.behavior == event.key)
            {
                return false;
            }
            *age += 1;
            if *age >= 6 {
                event.link = None
            }
            true
        });
        let changed = count != self.history.len();
        if undo
            || !(matches!(
                label,
                "Block inserted" | "Connected" | "Block exchanged" | "Block replaced"
            ) || label.starts_with("Attached driver ·"))
        {
            return changed;
        }
        let id = new.selection;
        let Some(n) = new.stack().and_then(|s| s.root.find(id)) else {
            return changed;
        };
        if old
            .stack()
            .and_then(|s| s.root.find(id))
            .is_some_and(|o| o.behavior == n.behavior)
        {
            return changed;
        }
        self.history.insert(
            0,
            Use {
                key: n.behavior.clone(),
                context: context(new, id, false),
                link: Some((new.fixture.clone(), new.layer, id, 0)),
            },
        );
        self.history.truncate(128);
        true
    }
    pub fn ordered(&self, doc: &Doc, target: Option<&Target>, suggest: bool) -> Vec<String> {
        // Score only actual, retained insertions. Frequency decays by position
        // in the local log, with a stronger boost for an exact driver match.
        let ctx = context(
            doc,
            target.map_or(doc.selection, |t| t.slot.owner),
            target.is_none_or(|t| !t.replace),
        );
        let mut scores = BTreeMap::new();
        for (i, item) in self.history.iter().enumerate() {
            let age = 128usize.saturating_sub(i);
            let score = scores.entry(item.key.as_str()).or_insert((0usize, age));
            score.0 += 1 + age / 32;
            if ctx.driver.is_some() && ctx.driver == item.context.driver {
                score.0 += 32
            }
            if ctx.neighbor.is_some() && ctx.neighbor == item.context.neighbor {
                score.0 += 16
            }
            if ctx.driver.is_some() == item.context.driver.is_some() {
                score.0 += 3
            }
        }
        let mut keys: Vec<_> = scores.keys().copied().collect();
        keys.sort_by_key(|&key| {
            let (score, age) = scores[key];
            std::cmp::Reverse((if suggest { score } else { 0 }, age))
        });
        keys.into_iter().map(str::to_owned).collect()
    }
}

impl Studio {
    pub fn favorite(&self, key: &str) -> bool {
        self.browser.personal.favorites.iter().any(|k| k == key)
    }
    pub fn track_blocks(&mut self, next: &Doc, label: &str, undo: bool) {
        if self.browser.personal.track(&self.doc, next, label, undo)
            && let Err(e) = self.browser.personal.save()
        {
            self.say(e)
        }
    }
}

#[test]
fn migrated_favorites_keep_first_position_and_canonical_ids() {
    let mut data = Personal {
        favorites: [
            "Create.Position.Group.Slide",
            "Create.Color.Flash.Beat",
            "Create.Position.Group.Center",
            "Create.Color.Flash.BPM",
            "Pick.Time",
            "Combine.Crossfade",
            "Pick.Group",
            "Pick.LTP",
            "Pick.Audio.Power",
            "Plugin.Missing",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        ..Default::default()
    };
    data.history.push(Use {
        key: "Modify.Value.Edge.Falling".into(),
        link: None,
        context: Context {
            driver: Some(("Create.Value.Expression".into(), "Expression".into())),
            neighbor: Some("Modify.Value.MapTo".into()),
        },
    });
    data.history.push(Use {
        key: "Create.Position.Group.Random".into(),
        link: None,
        context: Context {
            driver: Some(("Create.Position.Group.XYZ".into(), "Y".into())),
            neighbor: None,
        },
    });
    data.upgrade();
    assert_eq!(data.history[1].key, schema_rs::recipes::BOUNDS);
    assert_eq!(
        data.history[1].context.driver,
        Some((schema_rs::recipes::BOUNDS.into(), "Coordinates.Y".into()))
    );
    assert_eq!(data.history[0].key, "Modify.Value.Edge");
    assert_eq!(
        data.history[0].context.driver,
        Some(("Script.Value".into(), "Code".into()))
    );
    assert_eq!(
        data.history[0].context.neighbor.as_deref(),
        Some("Modify.Value.Map")
    );
    assert_eq!(
        data.favorites,
        [
            schema_rs::recipes::BOUNDS,
            "Create.Color.Flash",
            "Combine.Switch",
            "Combine.Select",
            "Combine.Priority",
            "Plugin.Missing"
        ]
    );
}
