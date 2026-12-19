//! Page definitions are authored. Button and fader gestures are runtime-only.
use super::*;
use schema_rs::live::{Trim, Trims};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Page {
    pub name: String,
    pub pads: Vec<Pad>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pad {
    pub label: String,
    pub wide: bool,
    pub kind: Kind,
    pub fixtures: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Kind {
    Look(usize),
    Flash,
    Gain,
    Speed,
    Spread,
    Macro(u64),
}
#[derive(Default)]
pub struct Surface {
    pub showing: bool,
    pub page: usize,
    pub edit: bool,
    pub held: Option<usize>,
}
pub fn swap(book: &mut Book, a: usize, b: usize) {
    for p in book.pages.iter_mut().flat_map(|p| &mut p.pads) {
        if let Kind::Look(i) = &mut p.kind {
            if *i == a {
                *i = b
            } else if *i == b {
                *i = a
            }
        }
    }
}
fn part(x: &str) -> (&str, usize) {
    let (a, i) = x.split_once(':').unwrap_or((x, "0"));
    (a, i.parse().unwrap_or(usize::MAX))
}
fn wave(n: &Node) -> Option<(&Node, &Node)> {
    let driver = find(target(n), INT)?.drivers.get("Amount")?;
    let sum = driver.children.first()?;
    let lfo = sum.children.first()?;
    let map = sum.children.get(1)?;
    (lfo.behavior == "Create.Value.LFO"
        && map.behavior == "Modify.Value.MapTo"
        && map.children.first()?.behavior == "Spatial.Axis")
        .then_some((lfo, map))
}
impl Studio {
    pub(crate) fn page_editable(&self) -> bool {
        !self.desk.locked
            && !self.desk.play_requested
            && self.rig.performance["show"]["active"] != true
            && self.live_fields().is_none()
    }
    pub(crate) fn panel_page(&self) -> Option<&Page> {
        self.doc.show.pages.get(self.desk.surface.page)
    }
    fn pad(&self, i: usize) -> Result<&Pad, String> {
        self.panel_page()
            .and_then(|p| p.pads.get(i))
            .ok_or("Control unavailable".into())
    }
    fn wave_source(&self, id: &str) -> Option<(&Node, &Node)> {
        let current = self
            .playing_index()
            .and_then(|i| self.doc.show.cues.get(i))?
            .items
            .get(id);
        match current {
            Some(CueTarget::Layers { layers, .. }) => wave(&layers.first()?.as_ref()?.root),
            Some(CueTarget::Attributes(s)) => wave(&s.root),
            None => wave(&stack(&self.doc, id)?.root),
        }
    }
    pub(crate) fn pad_value(&self, x: &str) -> Value {
        let (op, i) = part(x);
        if op == "page" {
            return json!(self.panel_page().map(|p| &p.name));
        }
        let Ok(p) = self.pad(i) else {
            return Value::Null;
        };
        if op == "label" {
            return json!(p.label);
        }
        let Some(id) = p.fixtures.first() else {
            return Value::Null;
        };
        match p.kind {
            Kind::Gain => json!(self.live_gain(id).unwrap_or(1.)),
            Kind::Speed | Kind::Spread => {
                let Some((lfo, map)) = self.wave_source(id).or_else(|| {
                    if self.playing_index().is_none() {
                        wave(&stack(&self.doc, id)?.root)
                    } else {
                        None
                    }
                }) else {
                    return Value::Null;
                };
                let (key, v) = if p.kind == Kind::Speed {
                    (
                        "Speed",
                        (2. / prop(lfo, "Period").as_f64().unwrap_or(2.) - 0.25) / 3.75,
                    )
                } else {
                    (
                        "Spread",
                        prop(map, "Maximum").as_f64().unwrap_or(0.).abs() / 4.,
                    )
                };
                self.live_value(id, key).unwrap_or(json!(v.clamp(0., 1.)))
            }
            _ => Value::Null,
        }
    }
    pub(crate) fn pad_write(&mut self, x: &str, v: Value) -> Result<(), String> {
        let (op, i) = part(x);
        let page = self.desk.surface.page;
        if matches!(op, "page" | "label") {
            if !self.page_editable() {
                return Err("Stop playback and unlock page editing".into());
            }
            let name = v.as_str().unwrap_or("").trim();
            if name.is_empty() || name.chars().count() > 40 {
                return Err("Use 1–40 characters".into());
            }
            return self.edit("Renamed control", |d| {
                let p = d.show.pages.get_mut(page).ok_or("Missing page")?;
                if op == "page" {
                    p.name = name.into()
                } else {
                    p.pads.get_mut(i).ok_or("Missing control")?.label = name.into()
                }
                Ok(())
            });
        }
        let level = v
            .as_f64()
            .filter(|x| (0.0..=1.).contains(x))
            .ok_or("Use 0–1")?;
        let p = self.pad(i)?;
        if p.fixtures
            .iter()
            .any(|id| !self.doc.project.content.contains_key(id))
        {
            return Err("Fixture missing · reassign the group".into());
        }
        if p.kind == Kind::Gain {
            self.send_performance(
                p.fixtures
                    .iter()
                    .map(|id| json!({"action":"set_gain","fixture":id,"gain":level}))
                    .collect(),
            );
            return Ok(());
        }
        if !matches!(p.kind, Kind::Speed | Kind::Spread) {
            return Err("No effect control".into());
        }
        let mut set = Trims::new();
        for id in &p.fixtures {
            let (_, map) = self
                .wave_source(id)
                .or_else(|| {
                    if self.playing_index().is_none() {
                        wave(&stack(&self.doc, id)?.root)
                    } else {
                        None
                    }
                })
                .ok_or("Run a spatial pulse on all assigned fixtures")?;
            let (key, behavior, field, slot, value) = if p.kind == Kind::Speed {
                (
                    "Speed",
                    "Create.Value.LFO",
                    "prop:Period",
                    0,
                    2. / (0.25 + level * 3.75),
                )
            } else {
                (
                    "Spread",
                    "Modify.Value.MapTo",
                    "prop:Maximum",
                    1,
                    level
                        * 4.
                        * if prop(map, "Maximum").as_f64().unwrap_or(-1.) > 0. {
                            1.
                        } else {
                            -1.
                        },
                )
            };
            set.entry(id.clone()).or_default().insert(
                key.into(),
                vec![Trim {
                    layer: 0,
                    behavior: behavior.into(),
                    field: field.into(),
                    path: Some(vec![json!("Amount"), json!(0), json!(slot)]),
                    value: json!(value),
                    display: json!(level),
                }],
            );
        }
        self.send_performance(vec![json!({"action":"trim","set":set})]);
        Ok(())
    }
    pub(crate) fn press_flash(&mut self, x: &str) -> Result<(), String> {
        let i = x.parse().map_err(|_| "Invalid flash")?;
        let p = self.pad(i)?;
        if p.kind != Kind::Flash || p.fixtures.is_empty() {
            return Err("Missing flash selection".into());
        }
        let mut set = Trims::new();
        for id in &p.fixtures {
            let mut fields = vec![];
            for (behavior, field, value) in [
                (RGB, "prop:Color", json!("#ffffff")),
                (INT, "prop:Amount", json!(1.)),
            ] {
                fields.push(Trim {
                    layer: 0,
                    behavior: behavior.into(),
                    field: field.into(),
                    value,
                    display: json!(true),
                    path: None,
                });
            }
            set.entry(id.clone())
                .or_default()
                .insert("~flash".into(), fields);
        }
        self.desk.surface.held = Some(i);
        self.send_performance(vec![json!({"action":"trim","set":set})]);
        Ok(())
    }
    pub(crate) fn release_flash(&mut self) -> bool {
        if self.desk.surface.held.take().is_some() {
            self.release_live(None, Some("~flash"));
            true
        } else {
            false
        }
    }
    pub(crate) fn page_action(&mut self, key: &str) -> Result<(), String> {
        let (op, i) = part(key);
        let page = self.desk.surface.page;
        match op {
            "open" | "cues" | "switch" => {
                self.release_flash();
                self.desk.surface.showing = op != "cues";
                self.desk.surface.edit = false;
                if op == "switch" && i < self.doc.show.pages.len() {
                    self.desk.surface.page = i
                }
                self.scroll.remove(&CONTROLS);
                return Ok(());
            }
            "choose" => {
                let mut rows: Vec<_> = self
                    .doc
                    .show
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (format!("page:switch:{i}"), p.name.clone()))
                    .collect();
                if self.page_editable() {
                    rows.push(("page:new".into(), "＋ New page".into()));
                    rows.push(("field:pad:page".into(), "Rename page".into()))
                }
                self.menu(rows);
                return Ok(());
            }
            "reset" => {
                let p = self.pad(i)?;
                match p.kind {
                    Kind::Gain => return self.release_gains(p.fixtures.clone()),
                    Kind::Speed | Kind::Spread => self.release_live(
                        Some(p.fixtures.clone()),
                        Some(if p.kind == Kind::Speed {
                            "Speed"
                        } else {
                            "Spread"
                        }),
                    ),
                    Kind::Macro(id) => return self.live_macro(id, Value::Null),
                    _ => {}
                }
                return Ok(());
            }
            "clear" => {
                self.release_live(None, None);
                return Ok(());
            }
            _ => {}
        }
        if !self.page_editable() {
            return Err("Stop playback, clear overrides and unlock to arrange".into());
        }
        match op {
            "new" => {
                let n = self.doc.show.pages.len();
                if n >= 12 {
                    return Err("Up to 12 pages".into());
                }
                self.edit("Added performance page", |d| {
                    d.show.pages.push(Page {
                        name: format!("Page {}", n + 1),
                        pads: vec![],
                    });
                    Ok(())
                })?;
                self.desk.surface.page = n;
                self.desk.surface.showing = true;
                self.desk.surface.edit = true;
            }
            "edit" => self.desk.surface.edit = !self.desk.surface.edit,
            "add" => {
                let mut rows = vec![
                    ("page:gain".into(), "Selection · Group fader".into()),
                    ("page:flash".into(), "Selection · Hold white".into()),
                    ("page:speed".into(), "Pulse · Speed".into()),
                    ("page:spread".into(), "Pulse · Spread".into()),
                ];
                rows.extend(
                    self.doc
                        .show
                        .cues
                        .iter()
                        .enumerate()
                        .map(|(j, c)| (format!("page:look:{j}"), format!("Look · {}", c.name))),
                );
                rows.extend(self.doc.show.controls.iter().map(|c| {
                    (
                        format!("page:macro:{}", c.id),
                        format!("Control · {}", c.name),
                    )
                }));
                self.menu(rows)
            }
            "options" => {
                let mut rows = vec![
                    (format!("field:pad:label:{i}"), "Rename".into()),
                    (
                        format!("page:size:{i}"),
                        if self.pad(i)?.wide {
                            "Half width"
                        } else {
                            "Full width"
                        }
                        .into(),
                    ),
                ];
                if i > 0 {
                    rows.push((format!("page:earlier:{i}"), "Move earlier".into()))
                }
                if i + 1 < self.panel_page().unwrap().pads.len() {
                    rows.push((format!("page:later:{i}"), "Move later".into()))
                }
                rows.push((format!("page:remove:{i}"), "Remove control".into()));
                self.menu(rows)
            }
            "size" | "earlier" | "later" | "remove" => self.edit("Arranged controls", |d| {
                let pads = &mut d.show.pages.get_mut(page).ok_or("Missing page")?.pads;
                if i >= pads.len() {
                    return Err("Missing control".into());
                }
                match op {
                    "size" => pads[i].wide = !pads[i].wide,
                    "earlier" if i > 0 => pads.swap(i, i - 1),
                    "later" if i + 1 < pads.len() => pads.swap(i, i + 1),
                    "remove" => {
                        pads.remove(i);
                    }
                    _ => {}
                }
                Ok(())
            })?,
            _ => {
                let fixtures = self.program_ids();
                let (kind, label) = match op {
                    "gain" => (Kind::Gain, "Group gain".into()),
                    "flash" => (Kind::Flash, "Hold white".into()),
                    "speed" => (Kind::Speed, "Speed".into()),
                    "spread" => (Kind::Spread, "Spread".into()),
                    "look" => (
                        Kind::Look(i),
                        self.doc.show.cues.get(i).ok_or("Missing cue")?.name.clone(),
                    ),
                    "macro" => (
                        Kind::Macro(i as u64),
                        self.doc
                            .show
                            .controls
                            .iter()
                            .find(|c| c.id == i as u64)
                            .ok_or("Missing control")?
                            .name
                            .clone(),
                    ),
                    _ => return Err("Unknown control".into()),
                };
                if fixtures.is_empty() && !matches!(kind, Kind::Look(_) | Kind::Macro(_)) {
                    return Err("Select fixtures first".into());
                }
                self.edit("Added performance control", move |d| {
                    let p = d.show.pages.get_mut(page).ok_or("Choose a page")?;
                    if p.pads.len() >= 64 {
                        return Err("Up to 64 controls per page".into());
                    }
                    p.pads.push(Pad {
                        kind,
                        label,
                        wide: false,
                        fixtures,
                    });
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}
