//! Routing is authored. Enabling physical output is local to one running session.
use crate::*;
mod devices;
mod live;
mod machine;
mod output;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod sender;
pub(crate) use devices::Devices;
use schema_rs::{
    model::OutputTransport,
    output_patch::{Destination, spans},
};

#[derive(Default)]
pub struct Transport {
    selected: String,
    choosing: bool,
    review: Option<output::Review>,
    notice: String,
    live: live::Session,
    machine: machine::Local,
}

pub(crate) fn replaces_project(name: &str) -> bool {
    name.starts_with("Import bundle · ")
        || name.starts_with("Import project · ")
        || matches!(
            name,
            "Blank stage"
                | "Created project"
                | "Opened Afterglow"
                | "Opened node copy"
                | "Follow node revision"
                | "Bundle loaded"
                | "Import project"
                | "Recovered local copy"
                | "Checkpoint restored"
        )
}

fn route_name(id: &str) -> &str {
    // The engine allows a named destination called Main alongside its
    // default output. Preserve both identities and distinguish their labels.
    if id.is_empty() {
        "Main"
    } else if id == "Main" {
        "Main (named)"
    } else {
        id
    }
}

impl Studio {
    // A project switch, undo or external JSON edit can invalidate the selection.
    fn tx_id(&self) -> &str {
        let id = &self.transport.selected;
        if self.doc.project.output.destinations.contains_key(id) {
            id
        } else {
            ""
        }
    }

    pub fn transport_read(&self, k: &str) -> Value {
        if let Some(field) = k.strip_prefix("local-") {
            return json!(self.machine_text(field));
        }
        let cfg = &self.doc.project.output;
        let dest = cfg.destinations.get(self.tx_id());
        match k {
            "fps" => json!(cfg.fps),
            "device" | "serial" => json!(cfg.device),
            "universe" => json!(cfg.universe),
            "target" => json!(dest.map_or(&cfg.target, |d| &d.target)),
            "packing" => json!(dest.map_or(cfg.channels_per_universe, |d| d.channels_per_universe)),
            "name" => json!(self.tx_id()),
            _ => Value::Null,
        }
    }

    pub fn transport_range(&self, k: &str) -> [f64; 2] {
        match k {
            "fps" if self.doc.project.output.transport.is_art_net() => [1., 44.],
            "fps" => [1., 40.],
            "universe" => [0., 32767.],
            "packing" => [510., 512.],
            _ => [0., 1.],
        }
    }

    pub fn transport_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        if let Some(field) = k.strip_prefix("local-") {
            return self.write_machine(field, v.as_str().unwrap_or_default().trim());
        }
        self.transport.review = None;
        self.transport.notice.clear();
        let id = self.tx_id().to_string();
        let text = v.as_str().unwrap_or_default().trim();
        let [lo, hi] = self.transport_range(k);
        let number = || {
            v.as_f64()
                .filter(|x| (lo..=hi).contains(x))
                .map(|x| x.round() as u32)
                .ok_or_else(|| format!("Enter a value from {lo} to {hi}"))
        };
        self.edit("Edit transport", |doc| {
            let p = &mut doc.project;
            let cfg = &mut p.output;
            cfg.enabled = false;
            match k {
                "fps" => cfg.fps = number()?,
                "universe" => cfg.universe = number()? as u16,
                "device" | "serial" => {
                    if text.is_empty() {
                        return Err("Enter the Open DMX device serial".into());
                    }
                    cfg.device = text.into();
                    if k == "serial" {
                        cfg.transport = OutputTransport::OpenDmx;
                    }
                }
                "target" => {
                    if let Some(d) = cfg.destinations.get_mut(&id) {
                        d.target = text.into()
                    } else {
                        cfg.target = text.into()
                    }
                }
                "packing" => {
                    let n = number()? as u16;
                    if !matches!(n, 510 | 512) {
                        return Err("Use 510 or 512 channels".into());
                    }
                    if let Some(d) = cfg.destinations.get_mut(&id) {
                        d.channels_per_universe = n
                    } else {
                        cfg.channels_per_universe = n
                    }
                }
                "name" => {
                    if id.is_empty() {
                        return Err("Main has a fixed name".into());
                    }
                    if !schema_rs::plugins::valid_name(text) {
                        return Err("Use 1–64 letters, digits, underscores or hyphens.".into());
                    }
                    if text != id && cfg.destinations.contains_key(text) {
                        return Err("Destination name already in use".into());
                    }
                    let dest = cfg.destinations.remove(&id).ok_or("Destination missing")?;
                    cfg.destinations.insert(text.into(), dest);
                    for f in &mut p.fixtures {
                        if f.output == id {
                            f.output = text.into()
                        }
                    }
                }
                _ => return Err("Unknown transport setting".into()),
            }
            Ok(())
        })?;
        if k == "serial" {
            self.transport.choosing = false;
        }
        if k == "name" {
            self.transport.selected = text.into()
        }
        Ok(())
    }

    pub fn transport_action(&mut self, k: &str) -> Result<(), String> {
        self.transport.notice.clear();
        if k == "machine" {
            self.transport.machine.open = !self.transport.machine.open;
            return Ok(());
        }
        if k == "inherit" {
            return self.write_machine("reset", "");
        }
        if let Some(action) = k.strip_prefix("output:") {
            let result = self.output_action(action);
            if let Err(e) = &result {
                self.transport.notice = e.clone();
            }
            return result;
        }
        self.transport.review = None;
        let cfg = &self.doc.project.output;
        let (op, arg) = k.split_once(':').unwrap_or((k, ""));
        match op {
            "fixture" => self.action(&format!("fixturepick:{arg}")),
            "select" => {
                if !arg.is_empty() && !cfg.destinations.contains_key(arg) {
                    return Err("Destination missing".into());
                }
                self.transport.selected = arg.into();
            }
            "dmx" | "rescan" | "local-usb" => {
                if op == "local-usb"
                    && (self.projects.id.is_empty()
                        || self.node.devices_remote()
                        || cfg.transport.is_art_net())
                {
                    return Err("Choose a saved desktop Open DMX project".into());
                }
                if op != "rescan" {
                    self.transport.machine.picking = op == "local-usb";
                }
                if self.output_state().busy() {
                    return Err("Stop output before scanning USB".into());
                }
                if cfg.fps > 40 {
                    return Err("Set 40 FPS or lower for Open DMX".into());
                }
                self.transport.choosing = true;
                self.node.scan_devices();
            }
            "dismiss" => {
                self.transport.choosing = false;
                self.transport.machine.picking = false;
            }
            "manual" if self.transport.machine.picking => {
                self.transport.choosing = false;
                self.transport.machine.picking = false;
                self.begin(
                    "tx:local-device",
                    "Local USB serial",
                    self.machine_text("device"),
                );
            }
            "manual" => self.begin("tx:serial", "Open DMX device serial", cfg.device.clone()),
            "use" => {
                if !self.node.devices.unique(arg) {
                    return Err("Device list changed · refresh".into());
                }
                if self.transport.machine.picking {
                    self.write_machine("device", arg)?;
                    self.transport.machine.picking = false;
                    self.transport.choosing = false;
                } else if cfg.device == arg && !cfg.transport.is_art_net() {
                    self.transport.choosing = false;
                } else {
                    self.transport_write("serial", json!(arg))?;
                }
            }
            "artnet" => {
                self.transport.choosing = false;
                if cfg.transport.is_art_net() {
                    return Ok(());
                }
                self.edit("Change transport", |d| {
                    d.project.output.enabled = false;
                    d.project.output.transport = OutputTransport::ArtNet;
                    Ok(())
                })?;
            }
            "pack" => self.transport_write(
                "packing",
                json!(arg.parse::<u16>().map_err(|_| "Invalid packing")?),
            )?,
            "add" => {
                if cfg.destinations.len() >= 64 {
                    return Err("All 64 destinations are in use".into());
                }
                let id = (1..=64)
                    .map(|i| format!("Route-{i:02}"))
                    .find(|s| !cfg.destinations.contains_key(s))
                    .ok_or("No free route name")?;
                // An unused loopback endpoint for the capture document only.
                let target = (6454..=6518)
                    .map(|port| format!("127.0.0.1:{port}"))
                    .find(|t| {
                        *t != cfg.target && !cfg.destinations.values().any(|d| *t == d.target)
                    })
                    .ok_or("No free loopback address")?;
                self.edit("Add destination", |doc| {
                    let cfg = &mut doc.project.output;
                    cfg.enabled = false;
                    cfg.destinations.insert(
                        id.clone(),
                        Destination {
                            target,
                            channels_per_universe: cfg.channels_per_universe,
                        },
                    );
                    Ok(())
                })?;
                self.transport.selected = id;
            }
            "remove" => {
                let id = self.tx_id().to_owned();
                if id.is_empty() {
                    return Err("Main is permanent".into());
                }
                if self.doc.project.fixtures.iter().any(|f| f.output == id) {
                    return Err("Move the patched fixtures before removing this route".into());
                }
                self.edit("Remove destination", |doc| {
                    doc.project.output.enabled = false;
                    doc.project.output.destinations.remove(&id);
                    Ok(())
                })?;
                self.transport.selected.clear();
            }
            "route" => {
                let id = self.tx_id().to_owned();
                let index = self
                    .doc
                    .fixture_index()
                    .ok_or("Select a fixture to route")?;
                self.edit("Route fixture", |doc| {
                    doc.project.output.enabled = false;
                    let mut f = doc.project.fixtures[index].clone();
                    if f.output == map_add::NO_OUTPUT {
                        f.output = id;
                        let (u, a, _) = crate::pixel::suggest_patch(&doc.project, &f)?;
                        f.universe = u;
                        f.address = a;
                    } else {
                        f.output = id;
                    }
                    doc.project.fixtures[index] = f;
                    Ok(())
                })?;
            }
            _ => return Err("Unknown transport action".into()),
        }
        Ok(())
    }

    pub fn transport_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let project = &self.doc.project;
        let cfg = &project.output;
        let net = cfg.transport.is_art_net();
        let id = if net { self.tx_id() } else { "" };
        let w = r.w - 24.;
        let mut y = 10. - offset;
        let mut take = |h| {
            let q = r.part(12., y, w, h);
            y += h;
            q
        };
        let header = take(34.);
        let context = if net {
            route_name(id).to_owned()
        } else {
            format!("U{}   /   Main", cfg.universe)
        };
        c.caption(header.part(0., 0., w - 96., 26.), &context, 13., WHITE);
        let state = self.output_state();
        c.pill(
            header.part(w - 90., 1., 90., 24.),
            state.label(),
            state.tone(),
        );
        if !self.transport.choosing && self.output_controls(c, &mut take, w, &state) {
            return y;
        }
        self.machine_panel(c, &mut take);
        let modes = take(36.);
        let half = (w - 6.) / 2.;
        c.action(
            modes.part(0., 0., half, 30.),
            "tx:artnet",
            "cable",
            "Art-Net",
            if net { MINT } else { WHITE },
        );
        c.action(
            modes.part(half + 6., 0., half, 30.),
            "tx:dmx",
            "unplug",
            if half < 75. { "DMX" } else { "Open DMX" },
            if !net { MINT } else { WHITE },
        );
        self.value_row(c, take(56.), "tx:fps", "FPS", json!(cfg.fps));
        if self.transport.choosing {
            self.device_list(c, &mut take, w);
            return y;
        }
        if net {
            let heading = take(36.);
            let add = if w < 220. { 30. } else { 74. };
            c.section(
                heading.part(0., 0., w - add - 6., 30.),
                "workflow",
                "Routes",
                &(cfg.destinations.len() + 1).to_string(),
            );
            c.action(
                heading.part(w - add, 0., add, 30.),
                "tx:add",
                "plus",
                "Add",
                MINT,
            );
            let mut counts = BTreeMap::new();
            for f in &project.fixtures {
                *counts.entry(f.output.as_str()).or_insert(0usize) += 1;
            }
            for (key, target) in std::iter::once(("", cfg.target.as_str())).chain(
                cfg.destinations
                    .iter()
                    .map(|(name, dest)| (name.as_str(), dest.target.as_str())),
            ) {
                let q = take(if w < 270. { 44. } else { 34. });
                if q.y >= r.end().y || q.end().y <= r.y {
                    continue;
                }
                let count = counts.get(key).copied().unwrap_or(0);
                let name = route_name(key);
                let detail = format!("{name}   /   {target}   /   {count} fixtures");
                let active = id == key;
                c.row(q, format!("tx:select:{key}"), active, &detail);
                if q.has(c.at) && r.has(c.at) {
                    c.port_hint = Some(detail);
                }
                let tone = if active { MINT } else { WHITE };
                let line = if w < 270. { 22. } else { q.h };
                let at = q.at() + p(14., line * 0.5);
                c.dot(at, 4., tone);
                c.dot(at, 2., BASE);
                let label = if w < 270. { w - 72. } else { w - 210. };
                c.caption(q.part(25., 0., label, line), name, 13., tone);
                if w < 270. {
                    c.caption(q.part(10., 20., w - 14., 21.), target, 11., DIM);
                } else {
                    c.right(q.part(w - 181., 0., 134., line), target, 12., DIM);
                }
                c.pill(
                    q.part(w - 38., (line - 20.) / 2., 33., 20.),
                    &count.to_string(),
                    if count > 0 { BLUE } else { MUTED },
                );
            }
            take(6.);
            if !id.is_empty() {
                tx_field(c, take(36.), "name", "Name", id);
            }
            let target = cfg.destinations.get(id).map_or(&cfg.target, |d| &d.target);
            tx_field(c, take(36.), "target", "Target", target);
            let size = cfg
                .destinations
                .get(id)
                .map_or(cfg.channels_per_universe, |d| d.channels_per_universe);
            let row = take(36.);
            let side = (w * 0.29).min(72.);
            c.caption(
                row.part(0., 0., w - side * 2. - 10., 30.),
                if w < 200. { "Slots" } else { "Channels / U" },
                12.,
                DIM,
            );
            for (i, n) in [510, 512].into_iter().enumerate() {
                c.action(
                    row.part(w - side - (1 - i) as f32 * (side + 6.), 0., side, 30.),
                    format!("tx:pack:{n}"),
                    "",
                    &n.to_string(),
                    if n == size { MINT } else { WHITE },
                );
            }
        } else {
            self.device_summary(c, take(55.));
            tx_field(
                c,
                take(36.),
                "universe",
                "Universe",
                &cfg.universe.to_string(),
            );
        }
        let map = take(100.);
        if map.end().y > r.y && map.y < r.end().y {
            self.tx_map(c, map.part(0., 0., w, 94.), id);
        }
        if net {
            if let Some(index) = self.doc.fixture_index() {
                let fixture = &project.fixtures[index];
                if fixture.output != id {
                    let q = take(36.);
                    let label = format!("Route {} here", fixture.name);
                    c.action(q.part(0., 0., w, 30.), "tx:route", "", &label, WHITE);
                }
            }
            if !id.is_empty() {
                let q = take(36.);
                c.action(
                    q.part(0., 0., w, 30.),
                    "tx:remove",
                    "minus",
                    "Remove route",
                    ROSE,
                );
            }
        }
        if self.doc.fixture_index().is_some() {
            let q = take(36.);
            c.action(
                q.part(0., 0., w, 30.),
                "place:route",
                "cable",
                "Change fixture output",
                BLUE,
            );
        }
        c.action(take(30.), "field:output", "code-xml", "Advanced JSON", DIM);
        y
    }

    // Use the encoder's footprint, or its intersecting spans for single-universe DMX.
    // Slot counts describe the patch even while the preview is blacked out.
    fn tx_map(&self, c: &mut Canvas, area: Box2, id: &str) {
        let project = &self.doc.project;
        let cfg = &project.output;
        let mut used = BTreeMap::new();
        let mut slots = 0usize;
        for (i, f) in project
            .fixtures
            .iter()
            .enumerate()
            .filter(|(_, f)| f.output == id)
        {
            let count = if cfg.transport.is_art_net() {
                project.footprint(f).unwrap_or_default()
            } else {
                spans(project, f)
                    .unwrap_or_default()
                    .iter()
                    .filter(|span| span.universe == cfg.universe)
                    .map(|span| span.length)
                    .sum()
            };
            if count > 0 {
                used.insert(i, count);
                slots += count;
            }
        }
        c.fill(area, 6., BG);
        let q = area.inset(9.);
        let title = if used.len() == 1 {
            "1 fixture".into()
        } else {
            format!("{} fixtures", used.len())
        };
        c.caption(q.part(0., 0., q.w - 64., 16.), &title, 12., WHITE);
        let volume = if slots == 1 {
            "1 slot".to_owned()
        } else {
            format!("{slots} slots")
        };
        c.right(q.part(q.w - 64., 0., 64., 16.), &volume, 11., BLUE);
        if slots == 0 {
            c.caption(q.part(0., 20., q.w, 42.), "No fixtures routed", 12., DIM);
            return;
        }
        let mut start = 0.;
        let mut focus = None;
        let mut hover = None;
        for (index, count) in used {
            let width = q.w * count as f32 / slots as f32;
            let cell = q.part(start, 20., width, 36.);
            let hot = cell.has(c.at) && c.clips.last().is_none_or(|clip| clip.has(c.at));
            let fixture = &project.fixtures[index];
            let selected = fixture.id == self.doc.fixture;
            if selected {
                focus = Some((index, count))
            }
            if hot {
                hover = Some((index, count))
            }
            let marker = self.marker(index);
            let tone = if hot {
                WHITE
            } else if selected {
                MINT
            } else {
                EDGE
            };
            if width >= 20. {
                let pad = cell.part(0., 0., width - 2., cell.h);
                c.outline(pad, 4., if hot { HOVER } else { BASE }, tone);
                c.fill(pad.part(2., 22., pad.w - 4., 12.), 2., marker);
                let tag = format!("{:02}", index + 1);
                let n = panel_kit::width(&tag, 11.);
                if n + 3. <= pad.w {
                    c.text(
                        pad.at() + p((pad.w - n) * 0.5, 4.),
                        tag,
                        11.,
                        if selected { MINT } else { DIM },
                    );
                }
            } else {
                c.fill(
                    cell.part(0., 5., if width > 4. { width - 1. } else { width }, 26.),
                    1.,
                    marker,
                );
                if hot || selected {
                    c.fill(cell.part(0., 0., width, 3.), 1., tone);
                }
            }
            c.hit(cell, format!("tx:fixture:{}", fixture.id), &fixture.name);
            start += width;
        }
        let detail = q.part(0., 59., q.w, 17.);
        if let Some((index, count)) = hover.or(focus) {
            let f = &project.fixtures[index];
            // A long pixel strip can begin on a previous universe.
            let address = if !cfg.transport.is_art_net() && f.universe != cfg.universe {
                format!("U{} · 001", cfg.universe)
            } else {
                format!("U{} · {:03}", f.universe, f.address)
            };
            let reserved = panel_kit::width(&address, 11.) + 6.;
            c.caption(
                detail.part(0., 0., detail.w - reserved, 17.),
                &f.name,
                11.,
                MINT,
            );
            c.right(detail, &address, 11., DIM);
            if hover.is_some() {
                c.port_hint = Some(format!(
                    "Select {}   /   {}   /   {} slots",
                    f.name, address, count
                ));
            }
        } else {
            c.caption(detail, "Select a fixture", 11., DIM);
        }
    }
}

fn tx_field(c: &mut Canvas, q: Box2, key: &str, label: &str, value: &str) {
    let left = if q.w > 220. { 80. } else { 58. };
    c.caption(q.part(0., 0., left - 3., 30.), label, 12., DIM);
    let field = q.part(left, 0., q.w - left, 30.);
    c.outline(field, 6., BG, if field.has(c.at) { MINT } else { EDGE });
    c.caption(field.part(8., 0., field.w - 14., 30.), value, 12., WHITE);
    c.hit(
        field,
        format!("field:tx:{key}"),
        format!("{label}   {value}"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_main_remains_distinct_from_default_route() {
        let mut s = Studio::new();
        s.transport_action("add").unwrap();
        s.transport_write("name", json!("Main")).unwrap();
        assert_ne!(route_name(s.tx_id()), route_name(""));
        let mut c = Canvas::default();
        s.transport_panel(&mut c, rect(0., 0., 310., 800.), 0.);
        assert!(c.hits.iter().any(|h| h.key == "tx:select:Main"));
        assert!(c.hits.iter().any(|h| h.key == "tx:select:"));
        s.transport_action("select:").unwrap();
        let mut main = Canvas::default();
        s.transport_panel(&mut main, rect(0., 0., 310., 800.), 0.);
        let pick = format!("tx:fixture:{}", s.doc.project.fixtures[1].id);
        assert!(main.hits.iter().any(|h| h.key == pick));
        s.transport_action(pick.strip_prefix("tx:").unwrap())
            .unwrap();
        assert_eq!(s.doc.fixture, s.doc.project.fixtures[1].id);
    }

    #[test]
    fn routing_is_atomic_and_undoable() {
        let mut s = Studio::new();
        let index = s.doc.fixture_index().unwrap();
        s.transport_action("add").unwrap();
        let first = s.tx_id().to_owned();
        assert_ne!(
            s.transport_read("target"),
            json!(s.doc.project.output.target)
        );
        s.transport_action("route").unwrap();
        assert_eq!(s.doc.project.fixtures[index].output, first);
        assert!(s.transport_action("remove").is_err());
        s.transport_write("name", json!("Rear")).unwrap();
        assert_eq!(s.doc.project.fixtures[index].output, "Rear");
        s.history_step(false);
        assert_eq!(s.doc.project.fixtures[index].output, first);
        assert!(s.doc.project.output.destinations.contains_key(&first));
        s.history_step(true);
        s.transport_action("select:").unwrap();
        s.transport_action("route").unwrap();
        s.transport_action("select:Rear").unwrap();
        s.transport_action("remove").unwrap();
        assert!(s.doc.project.output.destinations.is_empty());
        assert!(!s.doc.project.output.enabled);
    }

    #[test]
    fn transport_rejects_invalid_edits_without_changing_history() {
        let mut s = Studio::new();
        let duplicate = s.transport_read("target");
        s.transport_action("add").unwrap();
        s.transport_action("pack:510").unwrap();
        assert_eq!(s.transport_read("packing"), json!(510));
        assert_eq!(s.doc.project.output.channels_per_universe, 512);
        let before = s.doc.project.clone();
        let undo = s.undo.len();
        assert!(s.transport_write("target", duplicate).is_err());
        assert!(s.transport_write("name", json!("invalid name")).is_err());
        assert!(s.transport_action("pack:511").is_err());
        assert!(s.transport_write("fps", json!(45)).is_err());
        assert!(s.transport_write("universe", json!(32768)).is_err());
        assert_eq!(s.undo.len(), undo);
        assert_eq!(s.doc.project, before);
    }

    #[test]
    fn open_dmx_configuration_remains_capture_only() {
        let mut s = Studio::new();
        s.transport_write("fps", json!(44)).unwrap();
        assert!(s.transport_action("dmx").is_err());
        s.transport_write("fps", json!(40)).unwrap();
        s.transport_action("dmx").unwrap();
        assert!(s.transport.choosing);
        assert!(s.field.is_none());
        s.transport_action("manual").unwrap();
        assert_eq!(s.field.take().unwrap().key, "tx:serial");
        assert!(s.doc.project.output.transport.is_art_net());
        s.transport_write("serial", json!("CAPTURE_ONLY")).unwrap();
        assert_eq!(s.doc.project.output.transport, OutputTransport::OpenDmx);
        assert!(s.transport_write("fps", json!(41)).is_err());
        s.transport_write("universe", json!(12)).unwrap();
        assert_eq!(s.transport_read("universe"), json!(12));
        assert!(!s.doc.project.output.enabled);
        s.transport_action("artnet").unwrap();
        let mut raw = s.read("output");
        raw["enabled"] = json!(true);
        s.write("output", raw).unwrap();
        assert!(!s.doc.project.output.enabled);
    }

    #[test]
    fn transport_hit_targets_stay_within_the_dock() {
        let mut s = Studio::new();
        s.transport_action("add").unwrap();
        for w in [168., 220., 310., 450.] {
            let mut c = Canvas::default();
            let r = rect(0., 0., w, 1200.);
            let y = s.transport_panel(&mut c, r, 0.);
            for key in [
                "tx:dmx",
                "tx:add",
                "tx:route",
                "tx:select:",
                "field:tx:name",
                "field:tx:target",
                "field:tx:fps",
                "slider:tx:fps",
                "tx:pack:512",
                "tx:remove",
                "field:output",
            ] {
                assert!(c.hits.iter().any(|h| h.key == key), "missing {key} at {w}");
            }
            for h in &c.hits {
                assert!(
                    h.r.x >= 11.99 && h.r.end().x <= w - 11.99 && h.r.end().y <= y + 0.01,
                    "{}",
                    h.key
                );
            }
            let shifted = s.transport_panel(&mut Canvas::default(), r, 73.);
            assert_eq!(shifted, y - 73.);
        }
    }
}
