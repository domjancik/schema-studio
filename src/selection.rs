use crate::*;
#[derive(Default)]
pub(crate) struct Selection {
    pub camera: u32,
    pub cameras: BTreeMap<u32, (Camera, Option<(P, Camera)>)>,
    pub adjust: bool,
    pub wire: bool,
    pub returning: bool,
}
impl Studio {
    pub(crate) fn camera_for(&mut self, id: u32) {
        if self.desk.open || self.layout.kind(id) != Some("Stage") || self.selection_ui.camera == id
        {
            return;
        }
        let ui = &mut self.selection_ui;
        if ui.camera != 0 {
            ui.cameras
                .insert(ui.camera, (self.camera, self.scenery.fitted));
            if let Some((cam, fit)) = ui.cameras.remove(&id) {
                self.camera = cam;
                self.scenery.fitted = fit;
            }
        }
        ui.camera = id;
    }
    pub(crate) fn selection_action(
        &mut self,
        key: &str,
        source: Option<Launch>,
    ) -> Result<(), String> {
        match key {
            "open" => {
                self.selection_ui.adjust = true;
                self.show_from("Fixture setup", source);
            }
            "adjust" | "setup" => {
                self.selection_ui.adjust = key == "adjust";
                for (&i, k) in &self.layout.items {
                    if k == "Fixture setup" {
                        self.scroll.remove(&i);
                    }
                }
            }
            "wire" => self.selection_ui.wire = !self.selection_ui.wire,
            "groups" => {
                if self.group.is_empty() {
                    self.group.insert(self.doc.fixture.clone());
                }
                self.open_reference("mapgroups")?
            }
            "stack" => {
                self.show_from("Stack", source);
            }
            "back" => {
                self.selection_ui.returning = false;
                self.layout.maximized = None;
                self.layout.phone.maximized = None;
                self.pixel_action("design")?;
            }
            _ => return Err("Unknown selection action".into()),
        }
        Ok(())
    }
    pub(crate) fn stage_actions(&self, c: &mut Canvas, r: Box2) {
        let b = r.part(7., r.h - 36., r.w - 14., 31.);
        let back = self.selection_ui.returning && self.maximized_panel().is_some();
        let w: f32 = if back { 144. } else { 98. };
        c.action(
            b.part(0., 0., w.min(b.w), 31.),
            if back {
                "selection:back"
            } else {
                "selection:open"
            },
            if back {
                "arrow-left"
            } else {
                "sliders-horizontal"
            },
            if back { "LED shapes" } else { "Adjust" },
            MINT,
        );
        if b.w > 200. {
            c.action(
                b.part(w + 6., 0., (b.w - w - 6.).min(96.), 31.),
                "selection:wire",
                "cable",
                "Wiring",
                if self.selection_ui.wire { GOLD } else { WHITE },
            );
        }
        if phone::compact(self.size) && b.w >= w + 262. {
            crate::touch::camera_hint(c, b.part(b.w - 153., 0., 153., b.h));
        } else if b.w > 360. && !phone::compact(self.size) {
            c.action(
                b.part(w + 108., 0., 106., 31.),
                "selection:stack",
                "layers",
                "Stack",
                WHITE,
            );
        }
    }
    pub(crate) fn wiring(&self, c: &mut Canvas, r: Box2, m: Mat4) {
        if self.desk.open {
            return;
        }
        let Some(i) = self.doc.fixture_index() else {
            return;
        };
        let pose = self.pose(i);
        let world = |v| project(m, v, self.view()).map(|pt| pt + r.at());
        if self.selection_ui.wire && pose.local.len() > 1 {
            let first = if self.doc.project.fixtures[i].pixel_reverse {
                pose.local.len() - 1
            } else {
                0
            };
            let second = if first == 0 { 1 } else { first - 1 };
            if let Some(o) = world(pose.origin) {
                for axis in [P::X, P::Y] {
                    c.line(o - axis * 8., o + axis * 8., 1.5, BLUE)
                }
            }
            if let (Some(a), Some(b)) = (world(pose.point(first)), world(pose.point(second))) {
                c.line(a, b, 2., GOLD);
                let dir = (b - a).normalize_or_zero();
                for side in [-1., 1.] {
                    c.line(b, b - dir * 7. + dir.perp() * 4. * side, 2., GOLD)
                }
                c.dot(a, 4., GOLD);
                let tag = rect(a.x + 6., a.y - 20., 62., 21.);
                c.fill(tag, 4., BG);
                c.caption(tag.inset(3.), "#1 to #2", 12., GOLD);
            }
        }
        if self.layout.items.values().any(|k| k == "Pixel map") && self.pixel.drafting(&self.doc) {
            let f = &self.doc.project.fixtures[i];
            let d = self.pixel.settings(&self.doc);
            if d.validate().is_ok() && self.doc.led.get(&f.id) != Some(&d) {
                let n = d.len().min(160);
                for j in 0..n {
                    let idx = j * (d.len() - 1) / (n - 1).max(1);
                    if let Some(a) = world(
                        pose.origin
                            + pose.rotated * V::from_array(d.point(f, idx).map(|x| x as f32)),
                    ) {
                        c.dot(a, 2., GOLD);
                    }
                }
                c.caption(
                    r.part(12., 36., 165., 20.),
                    "Draft · local points",
                    11.,
                    GOLD,
                );
            }
        }
    }
    pub(crate) fn live_corrections(
        &self,
        c: &mut Canvas,
        w: f32,
        row: &mut impl FnMut(f32) -> Box2,
    ) {
        let ids = self.targets();
        if ids.iter().all(|id| self.doc.show_issue(id).is_none()) {
            self.value_row(
                c,
                row(52.),
                "op:Intensity",
                if self.mixed("Intensity") {
                    "Mixed"
                } else {
                    "Intensity"
                },
                self.desk_read("Intensity"),
            );
        }
        if ids.iter().all(|id| self.doc.stack_color_editable(id)) {
            let color = self.desk_read("Color");
            c.section(
                row(21.),
                "palette",
                "Color",
                if self.mixed("Color") {
                    "Mixed"
                } else {
                    color.as_str().unwrap_or("")
                },
            );
            let line = row(28.);
            for (i, col) in SWATCH.into_iter().enumerate() {
                let step = (w + 4.) / 8.;
                let b = line.part(step * i as f32, 0., step - 4., 28.);
                c.fill(b, 5., col);
                if !self.mixed("Color")
                    && color
                        .as_str()
                        .is_some_and(|v| v.eq_ignore_ascii_case(&format!("#{col:06x}")))
                {
                    c.icon(b.center() - P::splat(8.), "check", 16., BG)
                }
                c.hit(
                    b,
                    format!("op:color:{col:06x}"),
                    format!("Color #{col:06x}"),
                );
            }
        } else {
            c.caption(row(23.), "Driven or complex color · edit Stack", 12., GOLD);
        }
    }
    pub(crate) fn selection_panel(&self, c: &mut Canvas, r: Box2, offset: f32, j: usize) -> f32 {
        let f = &self.doc.project.fixtures[j];
        let ids = self.targets();
        let w = r.w - 24.;
        let mut y = 10. - offset;
        let mut row = |h: f32| {
            let a = r.part(12., y, w, h);
            y += h + 6.;
            a
        };
        let a = row(30.);
        c.caption(
            a.part(0., 0., w - 95., 30.),
            &if ids.len() > 1 {
                format!("{} selected", ids.len())
            } else {
                f.name.clone()
            },
            15.,
            WHITE,
        );
        c.action(
            a.part(w - 90., 0., 90., 30.),
            "selection:setup",
            "settings-2",
            "Setup",
            WHITE,
        );
        self.value_row(
            c,
            row(52.),
            "op:Gain",
            if self.mixed("Gain") {
                "Gain · mixed"
            } else {
                "Fixture gain"
            },
            self.desk_read("Gain"),
        );
        self.live_corrections(c, w, &mut row);
        let a = row(32.);
        let w3 = (w - 12.) / 3.;
        for (i, (key, text)) in [
            ("selection:groups", "Groups"),
            ("selection:stack", "Stack"),
            ("op:release", "Release"),
        ]
        .into_iter()
        .enumerate()
        {
            c.action(
                a.part((w3 + 6.) * i as f32, 0., w3, 32.),
                key,
                "",
                text,
                if i == 2 { MINT } else { WHITE },
            );
        }
        if ids.len() == 1 {
            c.section(row(20.), "locate", "Stage position", "metres");
            let q = row(33.);
            for i in 0..3 {
                self.value_row(
                    c,
                    q.part(i as f32 * (w3 + 6.), 0., w3, 32.),
                    &format!("component:{i}:fixture:position"),
                    ["X", "Y", "Z"][i],
                    json!(f.position[i]),
                );
            }
        }
        let live = self.pose(j);
        let manual = ids
            .iter()
            .filter(|id| {
                self.doc.show.manual.contains_key(*id) || self.doc.show.gains.contains_key(*id)
            })
            .count();
        c.section(
            row(24.),
            "activity",
            "Signal",
            &format!("{manual} manual · transport off"),
        );
        if let Some(stack) = self
            .doc
            .project
            .content
            .get(&f.id)
            .and_then(|l| l.first())
            .and_then(Option::as_ref)
        {
            c.caption(
                row(22.),
                &format!(
                    "L1 · {}   /   {}",
                    title(&stack.root.behavior),
                    if stack.root.drivers.is_empty() {
                        "authored".into()
                    } else {
                        format!(
                            "Driven · {}",
                            stack
                                .root
                                .drivers
                                .keys()
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                ),
                12.,
                LILAC,
            );
        }
        let rgb = self.rgb(j) * 255.;
        c.caption(
            row(22.),
            &format!(
                "{}   ·   RGB {:.0} / {:.0} / {:.0}   {}",
                f.name,
                rgb.x,
                rgb.y,
                rgb.z,
                self.rig
                    .fades
                    .iter()
                    .filter(|(key, _)| key
                        .strip_prefix(&f.id)
                        .is_some_and(|rest| rest.starts_with('/')))
                    .map(|(_, t)| *t)
                    .reduce(f64::min)
                    .map(|v| format!("Fade {:.0}%", 100. * v))
                    .unwrap_or_default()
            ),
            12.,
            WHITE,
        );
        c.caption(
            row(20.),
            &format!(
                "{}   /   {}   /   {} px",
                map_add::output_name(&f.output),
                map_add::fixture_model(&self.doc.project, f),
                f.pixel_positions.len()
            ),
            12.,
            BLUE,
        );
        if let Some(l) = live.light.filter(|l| l.captured) {
            let cap = schema_rs::output_patch::capacity(&self.doc.project, f).unwrap_or(512);
            let start = f.universe as usize * cap + f.address as usize - 1;
            let model = f
                .dmx_model
                .as_ref()
                .and_then(|k| self.doc.project.dmx_models.get(k));
            let stride = model
                .map_or_else(|| f.model.channels(), |m| m.slots.len())
                .max(1);
            let n = if l.slots.is_empty() {
                l.rgb.len() * 3
            } else {
                l.slots.len()
            };
            let top = y;
            let h = 25.;
            let first = ((-top / h).floor().max(0.) as usize).min(n);
            for i in first..(first + (r.h / h) as usize + 3).min(n) {
                let byte = if l.slots.is_empty() {
                    l.rgb[i / 3][i % 3]
                } else {
                    l.slots[i]
                };
                let channel = model
                    .and_then(|m| m.slots.get(i % stride))
                    .map(|s| s.name.as_str())
                    .unwrap_or_else(|| {
                        if stride == 1 {
                            "Dimmer"
                        } else {
                            ["R", "G", "B", "W"][i % stride % 4]
                        }
                    });
                let q = r.part(12., top + h * i as f32, w, 22.);
                let addr = start + i;
                c.caption(
                    q.part(0., 0., w - 86., 22.),
                    &format!(
                        "U{} / {:03}   ·   #{}  {channel}",
                        addr / cap,
                        addr % cap + 1,
                        i / stride + 1
                    ),
                    12.,
                    WHITE,
                );
                c.meter(q.part(w - 84., 9., 48., 4.), byte as f32 / 255., MINT);
                c.readout(q, &byte.to_string(), 12., MINT, false);
            }
            return top + n as f32 * h + 8.;
        }
        c.caption(row(22.), "No capture", 12., GOLD);
        y
    }
}
