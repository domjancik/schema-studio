//! Edit per-pixel DMX mappings. Selection lives outside the project so browsing
//! slots never invalidates undo history or changes the active fixture.
use crate::*;
use schema_rs::output_design::{ModelDefinition, Slot as DmxSlot, Source};

#[derive(Default)]
pub struct Models {
    id: Option<String>,
    slot: usize,
}

const SOURCES: [(Source, &str); 12] = [
    (Source::Value, "Value"),
    (Source::Lightness, "Lightness"),
    (Source::Red, "Red"),
    (Source::Green, "Green"),
    (Source::Blue, "Blue"),
    (Source::White, "White"),
    (Source::Pan, "Pan"),
    (Source::Tilt, "Tilt"),
    (Source::Speed, "Speed"),
    (Source::Duration, "Duration"),
    (Source::Channel, "Channel"),
    (Source::Constant, "Constant"),
];

fn source_label(source: Source) -> &'static str {
    SOURCES.iter().find(|(s, _)| *s == source).unwrap().1
}

fn source_color(source: Source) -> u32 {
    match source {
        Source::Red => 0xff8086,
        Source::Green => 0x82db91,
        Source::Blue => BLUE,
        Source::White | Source::Lightness => WHITE,
        Source::Value => MINT,
        Source::Constant => GOLD,
        Source::Channel => ROSE,
        Source::Pan | Source::Tilt => BLUE,
        Source::Speed | Source::Duration => LILAC,
    }
}

fn blank_slot() -> DmxSlot {
    DmxSlot {
        name: "Dimmer".into(),
        source: Source::Value,
        constant: 0,
        channel: String::new(),
        minimum: 0,
        maximum: 255,
        fine: false,
    }
}

fn byte(v: &Value) -> Result<u8, String> {
    v.as_f64()
        .filter(|x| (0.0..=255.).contains(x))
        .map(|x| x.round() as u8)
        .ok_or_else(|| "Enter a byte from 0 to 255".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dmx_edit_assign_and_undo_are_atomic() {
        let mut s = Studio::new();
        let j = s.doc.fixture_index().unwrap();
        s.models_action("new").unwrap();
        s.models_write("name", json!("Moving head")).unwrap();
        s.models_action("assign").unwrap();
        let id = s.doc.project.fixtures[j].dmx_model.clone().unwrap();
        assert_eq!(s.doc.project.dmx_models[&id].name, "Moving head");
        assert!(s.models_action("delete").is_err());
        s.models_action("add").unwrap();
        s.models_action("add").unwrap();
        assert_eq!(
            s.doc.project.footprint(&s.doc.project.fixtures[j]).unwrap(),
            3
        );
        // Channel 4 belongs to Wash 02 in the capture-only fixture bank.
        let before = s.doc.project.clone();
        let history = s.undo.len();
        assert!(s.models_action("add").is_err());
        assert_eq!(s.doc.project, before);
        assert_eq!(s.undo.len(), history);
        s.models_action("detach").unwrap();
        assert!(s.doc.project.fixtures[j].dmx_model.is_none());
        s.history_step(false);
        assert_eq!(s.doc.project, before);
        s.history_step(true);
        assert!(s.doc.project.fixtures[j].dmx_model.is_none());
        assert!(!s.doc.project.output.enabled);
    }

    #[test]
    fn dmx_slot_sources_ranges_and_reordering_round_trip() {
        let mut s = Studio::new();
        s.models_action("new").unwrap();
        s.models_action("add").unwrap();
        s.models_write("slot_name", json!("Offset")).unwrap();
        for (source, name) in SOURCES {
            s.models_action(&format!("source:{}", name.to_ascii_lowercase()))
                .unwrap();
            assert_eq!(s.models_read("source"), json!(source));
        }
        s.models_write("constant", json!(124.8)).unwrap();
        assert_eq!(s.models_read("constant"), json!(125));
        assert!(s.models_write("minimum", json!(256)).is_err());
        s.models_action("source:channel").unwrap();
        s.models_write("channel", json!("offset")).unwrap();
        assert!(s.models_write("channel", json!("")).is_err());
        s.models_write("minimum", json!(240)).unwrap();
        s.models_write("maximum", json!(32)).unwrap();
        s.models_write("fine", json!(true)).unwrap();
        let slot = s.current_model().unwrap().1.slots[1].clone();
        s.models_action("left").unwrap();
        assert_eq!(s.current_model().unwrap().1.slots[0], slot);
        s.models_action("right").unwrap();
        s.models_action("copy").unwrap();
        s.models_write("index", json!(2)).unwrap();
        assert_eq!(s.current_model().unwrap().1.slots[1], slot);
        s.models_action("remove").unwrap();
        assert!(s.models_action("remove").is_err());
        s.models_action("delete").unwrap();
        s.models_action("select:model-1").unwrap();
        assert_eq!(s.current_model().unwrap().1.slots[1], slot);
    }

    #[test]
    fn dmx_controls_have_distinct_targets_at_compact_widths() {
        let mut s = Studio::new();
        s.models_action("new").unwrap();
        s.models_action("add").unwrap();
        s.models_action("slot:0").unwrap();
        let before = s.undo.len();
        for width in [168., 220., 310., 450.] {
            let r = rect(0., 0., width, 950.);
            let mut c = Canvas::default();
            let y = s.models_panel(&mut c, r, 0.);
            assert!(y < r.h);
            for key in [
                "dmx:new",
                "dmx:copy",
                "field:models",
                "dmx:assign",
                "dmx:slot:1",
                "dmx:add",
                "dmx:remove",
                "dmx:source",
                "field:dmx:slot_name",
                "slider:dmx:minimum",
                "switch:dmx:fine",
            ] {
                let h = c.hits.iter().find(|h| h.key == key).unwrap();
                assert!(h.r.x >= r.x && h.r.end().x <= r.end().x);
                assert_eq!(c.find(h.r.center()).unwrap().key, key);
            }
        }
        assert_eq!(before, s.undo.len());
    }
}

impl Studio {
    pub fn models_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let w = r.w - 24.;
        let mut y = 10. - offset;
        macro_rules! next {
            ($height:expr) => {{
                let q = r.part(12., y, w, $height);
                y += $height;
                q
            }};
        }
        let cell = |q: Box2, i: usize, count: usize| {
            let step = (q.w + 6.) / count as f32;
            q.part(i as f32 * step, 0., step - 6., q.h)
        };
        let pjt = &self.doc.project;
        let library = &pjt.dmx_models;
        let toolbar = next!(30.);
        let cols = if library.is_empty() { 2 } else { 3 };
        c.action(cell(toolbar, 0, cols), "dmx:new", "plus", "New", MINT);
        c.action(
            cell(toolbar, cols - 1, cols),
            "field:models",
            "code-xml",
            "JSON",
            WHITE,
        );
        y += 6.;
        let Some((id, model, i)) = self.current_model() else {
            c.section(next!(30.), "cable", "No models", "");
            c.caption(next!(26.), "Add a model to map slots.", 12., DIM);
            return y;
        };
        c.action(cell(toolbar, 1, cols), "dmx:copy", "copy", "Copy", WHITE);

        // Bound the list above the editor even for a fully populated library.
        let current = library.keys().position(|key| key == id).unwrap_or_default();
        let page = current / 3 * 3;
        if library.len() > 3 {
            let bar = next!(30.);
            if page > 0 {
                let prev = library.keys().nth(page - 1).unwrap();
                c.action(
                    bar.part(0., 0., 32., 28.),
                    format!("dmx:select:{prev}"),
                    "",
                    "‹",
                    WHITE,
                );
            }
            if let Some(next_id) = library.keys().nth(page + 3) {
                c.action(
                    bar.part(w - 32., 0., 32., 28.),
                    format!("dmx:select:{next_id}"),
                    "",
                    "›",
                    WHITE,
                );
            }
            c.caption(
                bar.part(39., 0., w - 78., 28.),
                &format!(
                    "{}–{} / {}",
                    page + 1,
                    (page + 3).min(library.len()),
                    library.len()
                ),
                12.,
                DIM,
            );
        }
        for (key, entry) in library.iter().skip(page).take(3) {
            let selected = key == id;
            let row = next!(33.);
            let end = if selected { w - 36. } else { w };
            let tag = if w >= 240. { 60. } else { 0. };
            let q = row.part(0., 0., end, 30.);
            c.row(q, format!("dmx:select:{key}"), selected, &entry.name);
            c.caption(
                q.part(10., 0., end - 15. - tag, 30.),
                &entry.name,
                13.,
                if selected { MINT } else { WHITE },
            );
            if tag > 0. {
                c.right(
                    q.part(end - tag - 5., 0., tag, 30.),
                    &format!("{} ch", entry.slots.len()),
                    12.,
                    DIM,
                );
            }
            if q.has(c.at) {
                c.port_hint = Some(format!(
                    "{}   /   {key}   /   {} slots per pixel",
                    entry.name,
                    entry.slots.len()
                ));
            }
            if selected {
                c.action(
                    row.part(w - 30., 1., 30., 28.),
                    "field:dmx:name",
                    "pencil",
                    "Rename model",
                    WHITE,
                );
            }
        }
        y += 3.;
        let len = model.slots.len();
        if let Some(j) = self.doc.fixture_index() {
            let f = &pjt.fixtures[j];
            let assigned = f.dmx_model.as_deref();
            let patched = assigned == Some(id);
            let total = len * f.pixel_positions.len();
            let area = next!(if w < 246. { 82. } else { 52. });
            c.fill(area, 6., BG);
            let tools = if w < 246. {
                area.part(6., 46., w - 12., 30.)
            } else {
                area.part(w - 103., 11., 97., 30.)
            };
            let text_w = if w < 246. { w - 16. } else { w - 120. };
            c.dot(area.at() + p(13., 15.), 4.5, self.marker(j));
            c.caption(area.part(24., 4., text_w - 15., 22.), &f.name, 13., WHITE);
            c.caption(
                area.part(9., 25., text_w, 18.),
                &format!("{}    {total} ch", map_add::address(f)),
                11.,
                if patched { MINT } else { BLUE },
            );
            if !patched {
                let width = if assigned.is_some() {
                    tools.w - 36.
                } else {
                    tools.w
                };
                c.action(
                    tools.part(0., 0., width, 30.),
                    "dmx:assign",
                    "cable",
                    "Assign",
                    MINT,
                );
            }
            if let Some(existing) = assigned {
                let width = if patched { tools.w } else { 30. };
                c.action(
                    tools.part(tools.w - width, 0., width, 30.),
                    "dmx:detach",
                    "unplug",
                    "Detach",
                    WHITE,
                );
                if area.has(c.at) {
                    c.port_hint = Some(format!(
                        "{}   /   Assigned to {existing}   /   Detach to restore fixture defaults",
                        f.name
                    ));
                }
            }
        } else {
            c.action(
                next!(30.),
                "open:Fixtures",
                "lamp-ceiling",
                "Select fixture",
                WHITE,
            );
        }

        // Each tile is one byte per pixel. Keep the current slot in view when
        // paging or reordering, without generating hundreds of offscreen hits.
        let columns = (((w + 6.) / 45.).floor().clamp(3., 9.) as usize).min(len);
        let capacity = columns * 2;
        let base = i / capacity * capacity;
        let heading = next!(32.);
        c.section(
            heading,
            "grid-3x3",
            if w < 206. { "Slots" } else { "Slots per pixel" },
            &format!("{} / {len}", i + 1),
        );
        c.hit(heading, "field:dmx:index", "Jump to slot");
        for (line, chunk) in model.slots[base..(base + capacity).min(len)]
            .chunks(columns)
            .enumerate()
        {
            let row = next!(38.);
            for (col, s) in chunk.iter().enumerate() {
                let n = base + line * columns + col;
                let b = cell(row, col, columns);
                let q = b.part(0., 0., b.w, 32.);
                let color = source_color(s.source);
                let active = n == i;
                c.outline(
                    q,
                    6.,
                    if active || q.has(c.at) { HOVER } else { BG },
                    if active { MINT } else { EDGE },
                );
                c.fill(q.part(5., 24., q.w - 10., 3.), 1.5, color);
                let text = format!("{:02}", n + 1);
                let ink = if active { MINT } else { WHITE };
                if q.w >= 82. {
                    let label = if s.name.is_empty() {
                        source_label(s.source)
                    } else {
                        &s.name
                    };
                    c.caption(
                        q.part(7., 2., 22., 19.),
                        &text,
                        11.,
                        if active { MINT } else { DIM },
                    );
                    c.caption(q.part(28., 2., q.w - 33., 19.), label, 12., ink);
                } else {
                    c.text(
                        q.at() + p((q.w - crate::panel_kit::width(&text, 12.)) * 0.5, 5.),
                        text,
                        12.,
                        ink,
                    );
                }
                let hint = format!(
                    "Slot {}   /   {}   /   {}",
                    n + 1,
                    s.name,
                    source_label(s.source)
                );
                if q.has(c.at) {
                    c.port_hint = Some(hint.clone());
                }
                c.hit(q, format!("dmx:slot:{n}"), hint);
            }
        }
        if len > capacity {
            let row = next!(28.);
            if base > 0 {
                c.action(
                    cell(row, 0, 2),
                    format!("dmx:slot:{}", base - capacity),
                    "",
                    "Previous",
                    WHITE,
                );
            }
            if base + capacity < len {
                c.action(
                    cell(row, 1, 2),
                    format!("dmx:slot:{}", base + capacity),
                    "",
                    "Next",
                    WHITE,
                );
            }
            y += 6.;
        }
        let controls = next!(28.);
        if len < 512 {
            c.action(
                if len == 1 {
                    controls
                } else {
                    cell(controls, 0, 2)
                },
                "dmx:add",
                "plus",
                "Add slot",
                MINT,
            );
        }
        if len > 1 {
            c.action(
                if len == 512 {
                    controls
                } else {
                    cell(controls, 1, 2)
                },
                "dmx:remove",
                "minus",
                "Remove",
                ROSE,
            );
        }
        y += 8.;
        let slot = &model.slots[i];
        self.value_row(
            c,
            next!(34.),
            "dmx:slot_name",
            if w >= 170. { "Slot name" } else { "Name" },
            json!(slot.name),
        );
        let source = next!(28.);
        let left = (w * 0.46).min(w - 87.).max(0.);
        c.caption(source.part(0., 0., left, 28.), "Source", 12.7, WHITE);
        c.action(
            source.part(left, 0., w - left, 28.),
            "dmx:source",
            "chevron-down",
            source_label(slot.source),
            source_color(slot.source),
        );
        y += 6.;
        if slot.source == Source::Channel {
            self.value_row(c, next!(34.), "dmx:channel", "Channel", json!(slot.channel));
        }
        if slot.source == Source::Constant {
            self.value_row(c, next!(54.), "dmx:constant", "Byte", json!(slot.constant));
        } else {
            let wide = w >= 188.;
            let start = next!(54.);
            let min = if wide { cell(start, 0, 2) } else { start };
            let max = if wide { cell(start, 1, 2) } else { next!(54.) };
            self.value_row(c, min, "dmx:minimum", "Min", json!(slot.minimum));
            self.value_row(c, max, "dmx:maximum", "Max", json!(slot.maximum));
            self.value_row(c, next!(34.), "dmx:fine", "Fine byte", json!(slot.fine));
        }
        if len > 1 {
            let q = next!(28.);
            let edge = i == 0 || i + 1 == len;
            if i > 0 {
                c.action(
                    if edge { q } else { cell(q, 0, 2) },
                    "dmx:left",
                    "",
                    if edge || w >= 268. {
                        "‹ Move slot earlier"
                    } else {
                        "‹ Earlier"
                    },
                    WHITE,
                );
            }
            if i + 1 < len {
                c.action(
                    if edge { q } else { cell(q, 1, 2) },
                    "dmx:right",
                    "",
                    if edge || w >= 268. {
                        "Move slot later ›"
                    } else {
                        "Later ›"
                    },
                    WHITE,
                );
            }
            y += 6.;
        }
        let users = pjt
            .fixtures
            .iter()
            .filter(|f| f.dmx_model.as_deref() == Some(id))
            .count();
        if users == 0 {
            c.action(next!(30.), "dmx:delete", "trash", "Delete model", ROSE);
        } else {
            c.caption(
                next!(26.),
                &format!(
                    "Used by {users} fixture{}",
                    if users == 1 { "" } else { "s" }
                ),
                12.,
                DIM,
            );
        }
        y
    }

    // A model may disappear through undo, project load or advanced JSON edits.
    fn current_model(&self) -> Option<(&str, &ModelDefinition, usize)> {
        let p = &self.doc.project;
        let assigned = self
            .doc
            .fixture_index()
            .and_then(|i| p.fixtures[i].dmx_model.as_ref());
        let (id, model) = self
            .models
            .id
            .as_ref()
            .and_then(|key| p.dmx_models.get_key_value(key))
            .or_else(|| assigned.and_then(|key| p.dmx_models.get_key_value(key)))
            .or_else(|| p.dmx_models.first_key_value())?;
        Some((
            id,
            model,
            self.models.slot.min(model.slots.len().checked_sub(1)?),
        ))
    }

    pub fn models_range(&self, _k: &str) -> [f64; 2] {
        [0., 255.]
    }

    pub fn models_read(&self, k: &str) -> Value {
        let Some((_, model, i)) = self.current_model() else {
            return Value::Null;
        };
        let slot = &model.slots[i];
        match k {
            "name" => json!(model.name),
            "index" => json!(i + 1),
            "slot_name" => json!(slot.name),
            "source" => json!(slot.source),
            "channel" => json!(slot.channel),
            "constant" => json!(slot.constant),
            "minimum" => json!(slot.minimum),
            "maximum" => json!(slot.maximum),
            "fine" => json!(slot.fine),
            _ => Value::Null,
        }
    }

    pub fn models_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        let (id, model, i) = self.current_model().ok_or("Select a DMX model")?;
        if k == "index" {
            let n = v
                .as_u64()
                .filter(|n| (1..=model.slots.len() as u64).contains(n))
                .ok_or("Enter a slot number in this model")?;
            self.models.slot = n as usize - 1;
            return Ok(());
        }
        let id = id.to_owned();
        self.edit("DMX mapping changed", |d| {
            let model = d.project.dmx_models.get_mut(&id).ok_or("Unknown model")?;
            let slot = &mut model.slots[i];
            match k {
                "name" => model.name = v.as_str().ok_or("Enter a name")?.into(),
                "slot_name" => slot.name = v.as_str().ok_or("Enter a slot name")?.into(),
                "channel" => slot.channel = v.as_str().ok_or("Enter a channel key")?.into(),
                "source" => {
                    slot.source = serde_json::from_value(v).map_err(|_| "Unknown DMX source")?;
                    if slot.source == Source::Channel && slot.channel.is_empty() {
                        slot.channel = if slot.name.is_empty() {
                            "Value".into()
                        } else {
                            slot.name.clone()
                        };
                    }
                }
                "constant" => slot.constant = byte(&v)?,
                "minimum" => slot.minimum = byte(&v)?,
                "maximum" => slot.maximum = byte(&v)?,
                "fine" => slot.fine = v.as_bool().ok_or("Expected a switch")?,
                _ => return Err("Unknown DMX field".into()),
            }
            Ok(())
        })
    }

    pub fn models_action(&mut self, k: &str) -> Result<(), String> {
        let (op, arg) = k.split_once(':').unwrap_or((k, ""));
        let library = &self.doc.project.dmx_models;
        match op {
            "new" | "copy" => {
                let n = (1..=128)
                    .find(|i| !library.contains_key(&format!("model-{i}")))
                    .ok_or("Model limit reached")?;
                let id = format!("model-{n}");
                let model = if op == "copy" {
                    let mut m = self.current_model().ok_or("Select a model")?.1.clone();
                    m.name = format!("{} copy", short(&m.name, 23));
                    m
                } else {
                    ModelDefinition {
                        name: format!("Model {n:02}"),
                        slots: vec![blank_slot()],
                    }
                };
                self.edit("Added DMX model", |d| {
                    d.project.dmx_models.insert(id.clone(), model);
                    Ok(())
                })?;
                self.models = Models {
                    id: Some(id),
                    slot: 0,
                };
                return Ok(());
            }
            "select" => {
                if !library.contains_key(arg) {
                    return Err("Unknown DMX model".into());
                }
                self.models = Models {
                    id: Some(arg.into()),
                    slot: 0,
                };
                return Ok(());
            }
            "detach" => {
                return self.edit_patch("Restored fixture mapping", |f| f.dmx_model = None);
            }
            "source" if arg.is_empty() => {
                self.menu(
                    SOURCES
                        .iter()
                        .map(|(_, title)| {
                            (
                                format!("dmx:source:{}", title.to_ascii_lowercase()),
                                title.to_string(),
                            )
                        })
                        .collect(),
                );
                return Ok(());
            }
            "source" => return self.models_write("source", json!(arg)),
            _ => {}
        }
        let (id, model, i) = self.current_model().ok_or("Select a DMX model")?;
        let id = id.to_owned();
        let len = model.slots.len();
        match op {
            "assign" => self.edit_patch("Assigned DMX model", |f| f.dmx_model = Some(id)),
            "delete" => {
                self.edit("Removed DMX model", |d| {
                    if d.project
                        .fixtures
                        .iter()
                        .any(|f| f.dmx_model.as_ref() == Some(&id))
                    {
                        return Err("Detach this model from all fixtures first".into());
                    }
                    d.project.dmx_models.remove(&id);
                    Ok(())
                })?;
                self.models = Models::default();
                Ok(())
            }
            "slot" => {
                let slot = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|j| *j < len)
                    .ok_or("Unknown slot")?;
                self.models = Models { id: Some(id), slot };
                Ok(())
            }
            "add" | "remove" | "left" | "right" => {
                let next = match op {
                    "add" if len < 512 => i + 1,
                    "remove" if len > 1 => i.min(len - 2),
                    "left" if i > 0 => i - 1,
                    "right" if i + 1 < len => i + 1,
                    _ => return Err("Slot outside model limits".into()),
                };
                self.edit("Updated DMX footprint", |d| {
                    let slots = &mut d
                        .project
                        .dmx_models
                        .get_mut(&id)
                        .ok_or("Unknown model")?
                        .slots;
                    match op {
                        "add" => slots.insert(
                            next,
                            DmxSlot {
                                name: format!("Slot {}", next + 1),
                                source: Source::Constant,
                                ..blank_slot()
                            },
                        ),
                        "remove" => {
                            slots.remove(i);
                        }
                        _ => slots.swap(i, next),
                    }
                    Ok(())
                })?;
                self.models = Models {
                    id: Some(id),
                    slot: next,
                };
                Ok(())
            }
            _ => Err("Unknown DMX model action".into()),
        }
    }
}
