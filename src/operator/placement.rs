//! Authored transforms. Keep evaluated transforms separate from setup handles.
use super::*;
use glam::{DQuat, DVec3 as D, EulerRot};
use std::f64::consts::TAU;
pub(crate) struct PatchPreview {
    pub fixtures: Vec<Fixture>,
    pub conflicts: Vec<String>,
    pub next: Option<(usize, usize)>,
}
fn turn(f: &mut Fixture, center: D, offset: D, axis: usize, degrees: f64) {
    let rot = DQuat::from_axis_angle([D::X, D::Y, D::Z][axis], degrees.to_radians());
    f.position = (center + offset + rot * (D::from_array(f.position) - center)).to_array();
    if degrees != 0. {
        let [x, y, z] = f.rotation.map(|a| a * TAU);
        let (z, y, x) = (rot * DQuat::from_euler(EulerRot::ZYX, z, y, x)).to_euler(EulerRot::ZYX);
        f.rotation = [x / TAU, y / TAU, z / TAU];
    }
}
fn center(fs: &[&Fixture]) -> D {
    fs.iter().map(|f| D::from_array(f.position)).sum::<D>() / fs.len().max(1) as f64
}
impl Studio {
    fn selected_fixtures(&self) -> Vec<&Fixture> {
        self.doc
            .project
            .fixtures
            .iter()
            .filter(|f| {
                if self.group.is_empty() {
                    self.doc.fixture == f.id
                } else {
                    self.group.contains(&f.id)
                }
            })
            .collect()
    }
    pub fn map_axes(&self) -> (usize, usize, f32) {
        match self.desk.plane {
            1 => (0, 1, -1.),
            2 => (2, 1, -1.),
            _ => (0, 2, 1.),
        }
    }
    pub fn patch_plan(&self) -> Result<Vec<Fixture>, String> {
        let plan = self.patch_preview()?;
        if let Some(first) = plan.conflicts.first() {
            return Err(format!("Conflict · {first}"));
        }
        Ok(plan.fixtures)
    }
    pub fn patch_preview(&self) -> Result<PatchPreview, String> {
        let p = &self.desk.settings;
        let project = &self.doc.project;
        let copies = p["Copies"] == true;
        let src = self.selected_fixtures();
        if copies && src.is_empty() {
            return Err("Select fixtures or a location to duplicate".into());
        }
        let n = if copies { src.len() } else { 1 };
        let count = p["Count"]
            .as_u64()
            .filter(|x| (1..=128).contains(x))
            .ok_or("Count must be 1–128")? as usize;
        if count * n + project.fixtures.len() > 512 {
            return Err("Limit of 512 fixtures".into());
        }
        let model: FixtureModel =
            serde_json::from_value(p["Model"].clone()).map_err(|_| "Choose a model")?;
        let name = p["Name"].as_str().unwrap_or("").trim();
        let group = p["Group"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            return Err("Name the fixtures first".into());
        }
        let cap = project.output.channels_per_universe as usize;
        let u = p["Universe"]
            .as_u64()
            .filter(|x| *x <= 32767)
            .ok_or("Universe must be 0–32767")? as usize;
        let start = p["Address"]
            .as_u64()
            .filter(|x| *x >= 1 && *x <= cap as u64)
            .ok_or(format!("Address must be 1–{cap}"))? as usize;
        let mut address = u * cap + start - 1;
        let mut used = 0;
        let mut ranges = vec![];
        for f in &project.fixtures {
            let len = project.footprint(f)?;
            used += len;
            if f.output.is_empty() && len > 0 {
                let a = f.universe as usize * cap + f.address as usize - 1;
                ranges.push((a, a + len, &f.name))
            }
        }
        let spacing = p["Spacing"].as_f64().unwrap_or(2.);
        let yaw = p["Yaw"].as_f64().unwrap_or_default();
        let origin = D::new(
            p["Center"].as_f64().unwrap_or_default(),
            p["Height"].as_f64().unwrap_or_default(),
            p["Depth"].as_f64().unwrap_or_default(),
        );
        let pivot = center(&src);
        let mut batch = vec![];
        let mut i = 1;
        for j in 0..count {
            let mid = |i: usize, n: usize| i as f64 - (n - 1) as f64 / 2.;
            let mut angle = yaw;
            let local = match p["Pattern"].as_str() {
                Some("Grid") => {
                    let cols = (count as f64).sqrt().ceil() as usize;
                    D::new(mid(j % cols, cols), 0., mid(j / cols, count.div_ceil(cols)))
                }
                Some("Ring") if count > 1 => {
                    let a = j as f64 * TAU / count as f64;
                    angle += a.to_degrees();
                    D::new(a.sin(), 0., a.cos()) / (2. * (TAU / (count * 2) as f64).sin())
                }
                _ => D::X * mid(j, count),
            };
            let at = origin + DQuat::from_rotation_y(yaw.to_radians()) * local * spacing;
            for k in 0..n {
                let mut f = if copies {
                    let mut f = src[k].clone();
                    turn(&mut f, pivot, at - pivot, 1, angle);
                    f
                } else {
                    Fixture {
                        id: String::new(),
                        name: String::new(),
                        groups: vec![],
                        model,
                        universe: 0,
                        address: 1,
                        dimmer: 1.,
                        output: String::new(),
                        marker_color: None,
                        dmx_model: None,
                        setup_channel: Default::default(),
                        rotation: [0., angle / 360., 0.],
                        pixel_positions: vec![[0.; 3]],
                        pixel_reverse: false,
                        position: at.to_array(),
                    }
                };
                while project.fixtures.iter().any(|x| x.id == format!("show-{i}")) {
                    i += 1
                }
                f.id = format!("show-{i}");
                i += 1;
                f.name = format!("{} {:02}", name, project.fixtures.len() + batch.len() + 1);
                f.groups = if group.is_empty() {
                    vec![]
                } else if copies {
                    vec![format!("{group} {:02}", project.fixtures.len() + j + 1)]
                } else {
                    vec![group.into()]
                };
                f.output.clear();
                let width = project.footprint(&f)?;
                if width == 0 {
                    return Err("Choose a fixture with a DMX footprint".into());
                }
                used += width;
                if used > 262144 || address + width > 32768 * cap {
                    return Err("DMX capacity exceeded".into());
                }
                if address + width > (u + 1) * cap && p["Split"] != true {
                    return Err(format!("Exceeds {cap} · turn on Split universes"));
                }
                f.universe = (address / cap) as u16;
                f.address = (address % cap + 1) as u16;
                address += width;
                batch.push(f);
            }
        }
        // Search for a contiguous span for the entire batch. Never silently
        // move a fixture or distribute a batch across universes without Split.
        let first = u * cap + start - 1;
        let width = address - first;
        let mut conflicts = Vec::new();
        use crate::ui_core::Span;
        let mut occupied = vec![];
        ranges.sort_unstable_by_key(|r| r.0);
        for (a, b, name) in ranges {
            if first < b && a < address {
                let from = a.max(first);
                let to = b.min(address) - 1;
                conflicts.push(format!(
                    "{name} · U{} / {:03} – U{} / {:03}",
                    from / cap,
                    from % cap + 1,
                    to / cap,
                    to % cap + 1
                ));
            }
            occupied.push(Span {
                start: a,
                len: b - a,
            });
        }
        let next = Span {
            start: first,
            len: width,
        }
        .available(&occupied, 32768 * cap, (p["Split"] != true).then_some(cap))
        .filter(|_| !conflicts.is_empty())
        .map(|s| (s.start / cap, s.start % cap + 1));
        Ok(PatchPreview {
            fixtures: batch,
            conflicts,
            next,
        })
    }
    pub(super) fn next_patch_address(&mut self) -> Result<(), String> {
        let (universe, address) = self
            .patch_preview()?
            .next
            .ok_or("No later free range for this batch")?;
        self.desk.settings["Universe"] = json!(universe);
        self.desk.settings["Address"] = json!(address);
        Ok(())
    }
    pub fn end_patch(&self, f: &Fixture) -> (usize, usize) {
        let cap = self.doc.project.output.channels_per_universe as usize;
        let last = f.address as usize + self.doc.project.footprint(f).unwrap_or(1).max(1) - 2;
        (f.universe as usize + last / cap, last % cap + 1)
    }
    pub(super) fn apply_patch_batch(&mut self, review: bool) -> Result<(), String> {
        let batch = if review {
            self.patch_preview()?.fixtures
        } else {
            self.patch_plan()?
        };
        let ids = self.targets();
        let copies = self.desk.settings["Copies"] == true;
        let mut next = self.doc.clone();
        {
            let d = &mut next;
            for (j, f) in batch.iter().enumerate() {
                let slots = if copies {
                    let src = &ids[j % ids.len()];
                    if d.show.managed.contains(src) {
                        d.show.managed.insert(f.id.clone());
                    }
                    if let Some(rec) = d.led.get(src).copied() {
                        d.led.insert(f.id.clone(), rec);
                    }
                    let mut layers = d
                        .project
                        .content
                        .get(src)
                        .cloned()
                        .unwrap_or_else(|| vec![None; 3]);
                    if d.show.managed.contains(src)
                        && let Some(old) = d.project.fixtures.iter().find(|x| x.id == *src)
                    {
                        align_aim(&mut layers, old.position, f.position)
                    }
                    layers
                } else {
                    d.show.managed.insert(f.id.clone());
                    vec![Some(basic(f.position)?), None, None]
                };
                d.project.content.insert(f.id.clone(), slots);
                d.project.fixtures.push(f.clone());
            }
            d.switch(batch[0].id.clone(), 0);
        }
        if review {
            if self.desk.settings["Split"] != true && batch.len() > 1 {
                return Err("Use Next free for a contiguous batch or enable Split".into());
            }
            if self.review_patch(&next, "Patch batch", false)? {
                return Ok(());
            }
        }
        let result = self.commit(next, "Fixtures patched");
        self.after_patch(result, move |s| s.finish_patch_batch(&batch))
    }
    fn finish_patch_batch(&mut self, batch: &[Fixture]) {
        let Some(last) = batch.last() else { return };
        let (u, end) = self.end_patch(last);
        let cap = self.doc.project.output.channels_per_universe as usize;
        self.group = batch.iter().map(|f| f.id.clone()).collect();
        self.desk.settings["Address"] = json!(end % cap + 1);
        self.desk.settings["Universe"] = json!(u + end / cap);
        self.desk.settings["Search"] = json!("");
        self.desk.settings["Copies"] = json!(false);
        self.scroll.remove(&CONTROLS);
        self.scroll.remove(&FIXTURES);
        self.desk.tab = 1;
    }
    pub fn setup_change(&mut self, axis: usize, rotate: bool, amount: f64) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to change placement".into());
        }
        if !amount.is_finite() || amount.abs() > 10000. || axis > 2 {
            return Err("Invalid transform".into());
        }
        let ids = self.targets();
        let pivot = center(&self.selected_fixtures());
        if ids.is_empty() {
            return Err("Select fixtures".into());
        }
        self.edit("Transformed selection", |d| {
            for f in &mut d.project.fixtures {
                if ids.contains(&f.id) {
                    let old = f.position;
                    let mut offset = D::ZERO;
                    if !rotate {
                        offset[axis] = amount
                    }
                    turn(f, pivot, offset, axis, if rotate { amount } else { 0. });
                    if d.show.managed.contains(&f.id)
                        && let Some(layers) = d.project.content.get_mut(&f.id)
                    {
                        align_aim(layers, old, f.position);
                        if let Some(s) = d.show.manual.get_mut(&f.id) {
                            align_stack(s, old, f.position)
                        }
                    }
                }
            }
            Ok(())
        })
    }
    fn handle(&self, axis: usize) -> Option<(P, P, f32)> {
        let at = center(&self.selected_fixtures()).as_vec3();
        let (_, m) = self.camera.frame(self.view());
        let a = project(m, at, self.view())?;
        let b = project(m, at + [V::X, V::Y, V::Z][axis] * 0.1, self.view())?;
        if (b - a).length_squared() < 1e-6 {
            return None;
        }
        Some((
            a + self.stage.at(),
            (b - a).try_normalize()?,
            ((b - a).length() * 10.).max(8.),
        ))
    }
    pub fn gizmo_delta(&self, axis: usize, delta: P) -> f64 {
        self.handle(axis).map_or(0., |(_, dir, scale)| {
            if self.desk.rotate {
                delta.dot(p(-dir.y, dir.x)) as f64
            } else {
                (delta.dot(dir) / scale) as f64
            }
        })
    }
    pub fn draw_gizmo(&self, c: &mut Canvas, r: Box2) {
        if !self.desk.transform || self.desk.locked || self.targets().is_empty() {
            return;
        }
        for (i, tone) in [ROSE, MINT, BLUE].into_iter().enumerate() {
            let Some((a, dir, _)) = self.handle(i) else {
                continue;
            };
            let key = format!("gizmo:{i}");
            let moving = self.drag.as_ref().filter(|d| d.key == key && d.moved);
            let b = a + dir * 58.;
            if !r.inset(13.).has(b) {
                continue;
            }
            c.line(a, b, 2., tone);
            if self.desk.rotate {
                let tangent = p(-dir.y, dir.x);
                c.line(b - tangent * 20., b + tangent * 20., 2., tone);
            }
            c.dot(b, 12., tone);
            c.dot(b, 10., BASE);
            c.text(b - p(4., 7.), ["X", "Y", "Z"][i], 12., tone);
            c.hit(
                rect(b.x - 15., b.y - 15., 30., 30.),
                key,
                "Drag axis to transform selection",
            );
            if let Some(d) = moving {
                let amount = self.gizmo_delta(i, self.at - d.start);
                let unit = if self.desk.rotate { "°" } else { " m" };
                let hint = r.part(9., r.h - 57., 150., 26.);
                c.fill(hint, 5., BG);
                c.caption(
                    hint.inset(4.),
                    &format!("{}  {amount:+.3}{unit}", ["X", "Y", "Z"][i]),
                    13.,
                    tone,
                );
                let pivot = center(&self.selected_fixtures());
                let (_, m) = self.camera.frame(self.view());
                for f in self.selected_fixtures() {
                    let mut ghost = f.clone();
                    let mut offset = D::ZERO;
                    if !self.desk.rotate {
                        offset[i] = amount
                    }
                    turn(
                        &mut ghost,
                        pivot,
                        offset,
                        i,
                        if self.desk.rotate { amount } else { 0. },
                    );
                    let start = D::from_array(ghost.position).as_vec3();
                    let end = start
                        + crate::capture::rotation(V::from_array(ghost.rotation.map(|a| a as f32)))
                            * v(0.26, 0.35, 0.32);
                    if let Some(q) = project(m, start, self.view()) {
                        let q = q + r.at();
                        c.dot(q, 6., tone);
                        if let Some(e) = project(m, end, self.view()) {
                            c.line(q, e + r.at(), 2., tone)
                        }
                    }
                }
            }
        }
    }
}
// Only follow a generated, stationary position. A programmed offset stays independent.
pub(crate) fn align_aim(layers: &mut [Option<Stack>], before: [f64; 3], after: [f64; 3]) {
    if let Some(Some(s)) = layers.first_mut() {
        align_stack(s, before, after)
    }
}
pub(crate) fn align_stack(s: &mut Stack, before: [f64; 3], after: [f64; 3]) {
    if let Some(n) = find_mut(target_mut(&mut s.root), AIM)
        && select_block::active(n, "Position")
        && !n.drivers.contains_key("Position")
        && prop(n, "Position") == json!(before)
    {
        n.properties.insert("Position".into(), json!(after));
    }
}
