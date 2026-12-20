//! Map placement is a draft until Add. All addresses come from the same planner as LED shapes.
use crate::*;
#[cfg(test)]
mod tests;
use schema_rs::model::{Fixture, FixtureModel};
pub(crate) use schema_rs::output_patch::NO_OUTPUT;

pub fn output_name(id: &str) -> &str {
    match id {
        "" => "Main",
        "Main" => "Main (named)",
        NO_OUTPUT => "No output",
        other => other,
    }
}
pub fn address(f: &Fixture) -> String {
    if f.output == NO_OUTPUT {
        "No output".into()
    } else {
        format!("U{} · {:03}", f.universe, f.address)
    }
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Choice {
    model: String,
    output: String,
    universe: u16,
}
impl Choice {
    fn from(f: &Fixture) -> Self {
        let model = model_key(f);
        Self {
            model,
            output: f.output.clone(),
            universe: f.universe,
        }
    }
    fn label(&self, project: &Project) -> String {
        format!(
            "{}   ·   {}",
            model_name(project, &self.model),
            route(&self.output, self.universe)
        )
    }
}
pub(crate) fn fixture_model(project: &Project, f: &Fixture) -> String {
    model_name(project, &model_key(f)).to_owned()
}
const BUILTINS: [(&str, FixtureModel); 3] = [
    ("RGB", FixtureModel::Rgb),
    ("RGBW", FixtureModel::Rgbw),
    ("Dimmer", FixtureModel::Dimmer),
];
pub(crate) fn model_key(f: &Fixture) -> String {
    if let Some(id) = &f.dmx_model {
        return format!("dmx:{id}");
    }
    BUILTINS
        .iter()
        .find(|(_, m)| *m == f.model)
        .expect("built-in model")
        .0
        .into()
}
pub(crate) fn model_keys(project: &Project) -> Vec<String> {
    BUILTINS
        .iter()
        .map(|(name, _)| name.to_string())
        .chain(project.dmx_models.keys().map(|id| format!("dmx:{id}")))
        .collect()
}
pub(crate) fn model_channels(project: &Project, key: &str) -> Option<usize> {
    if let Some(id) = key.strip_prefix("dmx:") {
        return project.dmx_models.get(id).map(|m| m.slots.len());
    }
    BUILTINS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, model)| model.channels())
}
fn set_model(f: &mut Fixture, key: &str) {
    if let Some((_, model)) = BUILTINS.iter().find(|(name, _)| *name == key) {
        f.model = *model;
        f.dmx_model = None;
    } else if let Some(id) = key.strip_prefix("dmx:") {
        f.dmx_model = Some(id.to_owned());
    }
}
impl Studio {
    pub(crate) fn select_fixture_model(&mut self, key: &str) -> Result<(), String> {
        let p = &self.doc.project;
        let f = &p.fixtures[self.doc.fixture_index().ok_or("Select a fixture")?];
        if model_key(f) == key {
            return Ok(());
        }
        model_channels(p, key).ok_or("Model unavailable")?;
        self.edit_patch("Fixture model", |f| set_model(f, key))
    }
}
pub(crate) fn model_name<'a>(project: &'a Project, s: &'a str) -> &'a str {
    let Some(id) = s.strip_prefix("dmx:") else {
        return s;
    };
    project
        .dmx_models
        .get(id)
        .map(|m| m.name.as_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(id)
}
fn route(id: &str, u: u16) -> String {
    if id == NO_OUTPUT {
        "No output".into()
    } else {
        format!("{}   /   U{u}", output_name(id))
    }
}
#[derive(Default)]
pub struct Placement {
    last: Option<Choice>,
    draft: Option<Draft>,
    tap: Option<(f64, P, P, u32)>,
}
struct Draft {
    pane: u32,
    anchor: P,
    xyz: [f64; 3],
    edit: Option<String>,
    choice: Choice,
    presets: Vec<Choice>,
    outputs: Vec<(String, u16)>,
    models: Vec<String>,
    page: usize,
    mode: &'static str,
    preview: Result<String, String>,
}
pub fn grid(scale: f32) -> f32 {
    if scale < 12. {
        4.
    } else if scale < 24. {
        2.
    } else {
        1.
    }
}

fn plan(p: &Project, d: &Draft) -> Result<(Fixture, String), String> {
    let c = &d.choice;
    let mut f = if let Some(id) = &d.edit {
        p.fixtures
            .iter()
            .find(|f| f.id == *id)
            .ok_or("Fixture removed")?
            .clone()
    } else {
        if p.fixtures.len() >= 512 {
            return Err("Limit of 512 fixtures".into());
        }
        let mut n = p.fixtures.len() + 1;
        while p
            .fixtures
            .iter()
            .any(|f| f.id == format!("fixture-{n}") || f.name == format!("Fixture {n:02}"))
        {
            n += 1;
        }
        Fixture {
            id: format!("fixture-{n}"),
            name: format!("Fixture {n:02}"),
            position: d.xyz,
            rotation: [0.; 3],
            marker_color: None,
            groups: vec![],
            dimmer: 1.,
            model: FixtureModel::Rgb,
            dmx_model: None,
            setup_channel: Default::default(),
            output: String::new(),
            universe: 0,
            address: 1,
            pixel_positions: vec![[0.; 3]],
            pixel_reverse: false,
        }
    };
    if d.edit.is_none() {
        model_channels(p, &c.model).ok_or("Unknown model")?;
        set_model(&mut f, &c.model);
    }
    if f.output != c.output || f.universe != c.universe {
        f.address = 1;
    }
    f.output = c.output.clone();
    f.universe = c.universe;
    let (u, a, label) = crate::pixel::suggest_patch(p, &f)?;
    if u != f.universe {
        return Err(format!("U{} full · choose another", f.universe));
    }
    f.address = a;
    Ok((f, label))
}
impl Studio {
    fn snapped(&self, r: Box2, at: P) -> (P, [f64; 3]) {
        let scale = self.map_scale * Self::map_unit(r.w);
        let origin = r.center() + self.map_pan;
        let step = grid(scale);
        // Keep the target on a visible intersection, including near the
        // projection toolbar or after a pan by a fraction of a cell.
        let pitch = scale * step;
        let mut cell = ((at - origin) / pitch).round();
        let lo = ((r.at() + p(5., 39.) - origin) / pitch).ceil();
        let hi = ((r.end() - P::splat(5.) - origin) / pitch).floor();
        for i in 0..2 {
            if lo[i] <= hi[i] {
                cell[i] = cell[i].clamp(lo[i], hi[i]);
            }
        }
        let xy = cell * step;
        let (a, b, sign) = self.map_axes();
        let mut xyz = [0., 2.5, 0.];
        xyz[a] = xy.x as f64;
        xyz[b] = (xy.y * sign) as f64;
        (origin + xy * scale, xyz)
    }
    pub fn map_tap(&mut self, h: &Hit, at: P, clock: f64, touch: bool) {
        let (pt, xyz) = self.snapped(h.r, at);
        if self
            .placement
            .tap
            .take()
            .is_some_and(|(t, prev, snap, pane)| {
                pane == h.pane
                    && (0.0..0.4).contains(&(clock - t))
                    && prev.distance(at) < if touch { 20. } else { 7. }
                    && snap.distance(pt) < 0.5
            })
        {
            self.open_placement(h.pane, pt, xyz, None)
        } else {
            self.placement.tap = Some((clock, at, pt, h.pane));
        }
    }
    pub fn reset_map_tap(&mut self) {
        self.placement.tap = None;
    }
    fn open_placement(&mut self, pane: u32, anchor: P, xyz: [f64; 3], edit: Option<String>) {
        if self.desk.locked {
            self.say("Unlock Perform to change the patch");
            return;
        }
        let p = &self.doc.project;
        let net = p.output.transport.is_art_net();
        let base = if net { 0 } else { p.output.universe };
        let models = model_keys(p);
        let mut outputs = vec![(NO_OUTPUT.to_owned(), 0), (String::new(), base)];
        if net {
            outputs.extend(p.output.destinations.keys().cloned().map(|id| (id, 0)));
        }
        let mut seen = BTreeSet::new();
        let mut presets = vec![];
        let selected = self
            .doc
            .fixture_index()
            .map(|j| Choice::from(&p.fixtures[j]));
        let current = selected.clone();
        for item in self
            .placement
            .last
            .iter()
            .cloned()
            .chain(selected)
            .chain(p.fixtures.iter().rev().map(Choice::from))
        {
            if !models.contains(&item.model)
                || !outputs
                    .iter()
                    .any(|(id, u)| id == &item.output && (net || item.universe == *u))
            {
                continue;
            }
            let pair = (item.output.clone(), item.universe);
            if !outputs.contains(&pair) {
                outputs.push(pair)
            }
            if seen.insert(item.clone()) {
                presets.push(item);
            }
        }
        let choice = if edit.is_some() {
            current
        } else {
            presets.first().cloned()
        }
        .unwrap_or(Choice {
            model: "RGB".into(),
            output: String::new(),
            universe: base,
        });
        self.placement.draft = Some(Draft {
            pane,
            anchor,
            xyz,
            edit,
            choice,
            presets,
            outputs,
            models,
            page: 0,
            mode: "main",
            preview: Err(String::new()),
        });
        self.placement_menu()
    }

    fn placement_menu(&mut self) {
        let Some(d) = &mut self.placement.draft else {
            return;
        };
        let project = &self.doc.project;
        d.preview = plan(project, d).map(|(_, text)| text);
        let mut rows = vec![];
        let mut row = |key: &str, title: String| rows.push((format!("place:{key}"), title));
        let n = ((self.size.y - 154.) / 38.).clamp(2., 7.) as usize;
        if d.mode == "main" {
            if d.edit.is_none() {
                row("models", model_name(project, &d.choice.model).into());
            }
            row("outputs", output_name(&d.choice.output).into());
            if d.choice.output != NO_OUTPUT && project.output.transport.is_art_net() {
                row("universe", format!("U{}", d.choice.universe));
            }
            if d.edit.is_none() {
                let count = if self.size.y < 370. {
                    0
                } else if self.size.y < 430. {
                    1
                } else {
                    3
                };
                for (i, item) in d.presets.iter().take(count).enumerate() {
                    row(&format!("preset:{i}"), item.label(project));
                }
                if d.presets.len() > count {
                    row("presets", "All combinations".into());
                }
            }
            if let Ok(label) = &d.preview {
                row("apply", label.clone());
            }
            row("close", "Cancel".into());
        } else {
            let len = match d.mode {
                "models" => d.models.len(),
                "outputs" => d.outputs.len(),
                _ => d.presets.len(),
            };
            d.page = d.page.min(len.saturating_sub(1) / n);
            row("main", "Back".into());
            for i in d.page * n..((d.page + 1) * n).min(len) {
                match d.mode {
                    "models" => {
                        let m = &d.models[i];
                        let size = model_channels(project, m).unwrap_or_default();
                        row(
                            &format!("model:{i}"),
                            format!(
                                "{}   ·   {size} ch{}",
                                model_name(project, m),
                                m.strip_prefix("dmx:")
                                    .map(|id| format!("   /   {id}"))
                                    .unwrap_or_default()
                            ),
                        );
                    }
                    "outputs" => {
                        let (id, u) = &d.outputs[i];
                        row(&format!("output:{i}"), route(id, *u));
                    }
                    _ => row(&format!("preset:{i}"), d.presets[i].label(project)),
                }
            }
            if d.page > 0 {
                row(
                    "prev",
                    format!("Previous   ·   {}/{}", d.page + 1, len.div_ceil(n)),
                );
            }
            if (d.page + 1) * n < len {
                row(
                    "next",
                    format!("Next   ·   {}/{}", d.page + 1, len.div_ceil(n)),
                );
            }
        }
        self.focus = if d.mode == "main" && d.preview.is_ok() {
            "menu:place:apply".into()
        } else {
            format!("menu:{}", rows[0].0)
        };
        self.popup = Some(Popup::new(d.anchor, rows));
    }

    pub fn write_universe(&mut self, v: Value) -> Result<(), String> {
        let u = v
            .as_u64()
            .filter(|n| *n <= 32767)
            .ok_or("Universe must be 0–32767")? as u16;
        let d = self.placement.draft.as_mut().ok_or("Choose a location")?;
        d.choice.universe = u;
        self.placement_menu();
        Ok(())
    }
    pub fn place_action(&mut self, x: &str) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to change the patch".into());
        }
        if x == "route" {
            let i = self.doc.fixture_index().ok_or("Select a fixture")?;
            let f = &self.doc.project.fixtures[i];
            self.open_placement(0, self.at, f.position, Some(f.id.clone()));
            return Ok(());
        }
        if x == "center" {
            let hit = self
                .canvas
                .hits
                .iter()
                .find(|h| {
                    h.key == "map" && h.pane == self.canvas.find(self.at).map_or(0, |h| h.pane)
                })
                .or_else(|| self.canvas.hits.iter().find(|h| h.key == "map"))
                .ok_or("Open Map")?;
            let (pt, xyz) = self.snapped(hit.r, hit.r.center());
            self.open_placement(hit.pane, pt, xyz, None);
            return Ok(());
        }
        let d = self.placement.draft.as_mut().ok_or("Choose a location")?;
        let (op, val) = x.split_once(':').unwrap_or((x, ""));
        let i = val.parse::<usize>().unwrap_or(usize::MAX);
        if !matches!(op, "prev" | "next") {
            d.page = 0;
            d.mode = "main";
        }
        match op {
            "close" => {
                self.placement.draft = None;
                return Ok(());
            }
            "main" => {}
            "models" => d.mode = "models",
            "outputs" => d.mode = "outputs",
            "presets" => d.mode = "presets",
            "prev" => d.page = d.page.saturating_sub(1),
            "next" => d.page += 1,
            "model" => d.choice.model = d.models.get(i).ok_or("Unknown model")?.clone(),
            "output" => {
                let (id, u) = d.outputs.get(i).ok_or("Unknown output")?;
                d.choice.output = id.clone();
                d.choice.universe = *u;
            }
            "preset" => d.choice = d.presets.get(i).ok_or("Unknown combination")?.clone(),
            "universe" => {
                let u = d.choice.universe.to_string();
                self.begin("mapuniverse", "Art-Net universe · 0–32767", u);
                return Ok(());
            }
            "apply" => {
                let (f, _) = plan(&self.doc.project, d)?;
                let choice = d.choice.clone();
                let add = d.edit.is_none();
                let result = self.edit(
                    if add {
                        "Fixture added"
                    } else {
                        "Fixture routed"
                    },
                    |doc| {
                        doc.project.output.enabled = false;
                        if add {
                            let id = f.id.clone();
                            doc.project.content.insert(
                                id.clone(),
                                vec![Some(operator::basic(f.position)?), None, None],
                            );
                            doc.project.fixtures.push(f);
                            doc.show.managed.insert(id.clone());
                            doc.switch(id, 0);
                        } else {
                            let index = doc
                                .project
                                .fixtures
                                .iter()
                                .position(|other| other.id == f.id)
                                .ok_or("Fixture removed")?;
                            doc.project.fixtures[index] = f;
                        }
                        Ok(())
                    },
                );
                return self.after_patch(result, move |s| {
                    if add {
                        s.group.clear();
                        s.folded.clear();
                        s.pan = P::ZERO;
                        s.layer_pages.clear();
                    }
                    s.placement.last = Some(choice);
                    s.placement.draft = None;
                    s.focus.clear();
                });
            }
            _ => return Err("Unknown placement command".into()),
        }
        self.placement_menu();
        Ok(())
    }
    pub fn paint_map_target(&self, c: &mut Canvas, view: Box2, pane: u32) -> bool {
        let open = self
            .popup
            .as_ref()
            .is_some_and(|m| m.rows.first().is_some_and(|r| r.0.starts_with("place:")))
            || self.field.as_ref().is_some_and(|f| f.key == "mapuniverse");
        if self.desk.locked
            || self
                .drag
                .as_ref()
                .is_some_and(|d| d.key != "map" || d.moved)
        {
            return false;
        }
        let (point, xyz) = if open {
            let Some(d) = self
                .placement
                .draft
                .as_ref()
                .filter(|d| d.pane == pane && d.edit.is_none())
            else {
                return false;
            };
            let (a, b, sign) = self.map_axes();
            let xy = p(d.xyz[a] as f32, sign * d.xyz[b] as f32);
            (
                view.center() + self.map_pan + xy * self.map_scale * Self::map_unit(view.w),
                d.xyz,
            )
        } else {
            if self.touch_input
                || self.popup.is_some()
                || self.field.is_some()
                || self.selector.is_some()
                || self.picker.is_some()
                || self.palette.is_some()
                || !view.has(c.at)
                || c.at.y < view.y + 36.
                || !self
                    .canvas
                    .find(c.at)
                    .is_some_and(|h| h.key == "map" && h.pane == pane)
            {
                return false;
            }
            self.snapped(view, c.at)
        };
        let (a, b, _) = self.map_axes();
        let axes = ["X", "Y", "Z"];
        let hint = format!(
            "{} {:.0}   {} {:.0} m",
            axes[a],
            xyz[a] + 0.,
            axes[b],
            xyz[b] + 0.
        );
        let guide = panel_kit::blend(BASE, MINT, 30);
        c.line(p(view.x, point.y), p(view.end().x, point.y), 1., guide);
        c.line(
            p(point.x, view.y + 36.),
            p(point.x, view.end().y),
            1.,
            guide,
        );
        c.dot(point, 12., MINT);
        c.dot(point, 10.5, BASE);
        for axis in [P::X, P::Y] {
            c.line(point - axis * 5., point + axis * 5., 1.6, MINT);
        }
        if !open && view.h > 110. {
            let w = panel_kit::width(&hint, 12.) + 20.;
            let x = (point.x - w / 2.)
                .min(view.end().x - w - 4.)
                .max(view.x + 4.);
            let y = if point.y - 47. > view.y + 35. {
                point.y - 45.
            } else {
                point.y + 17.
            };
            let q = rect(x, y, w, 25.);
            c.outline(q, 6., 0x152d33, guide);
            c.caption(q.inset(5.), &hint, 12., MINT);
            c.port_hint = Some("Double-click to add a fixture   /   Drag to pan".into());
        }
        true
    }

    pub fn paint_placement(&self, c: &mut Canvas, m: &Popup) {
        let Some(d) = &self.placement.draft else {
            return;
        };
        let main = d.mode == "main";
        let add = d.edit.is_none();
        let title = match d.mode {
            "outputs" => "Choose output",
            "models" => "Fixture model",
            "presets" => "In this show",
            _ if add => "Add fixture",
            _ => "Route fixture",
        };
        let groups = main && m.rows.iter().any(|(k, _)| k.starts_with("place:preset"));
        let head = if self.size.y < 310. { 40. } else { 60. };
        let gap = if groups { 25. } else { 0. };
        let count = m.rows.len().saturating_sub(usize::from(main))
            + usize::from(main && d.preview.is_err());
        let step = ((self.size.y - head - gap - 26.) / count.max(1) as f32).clamp(21., 40.);
        let size = p(
            (self.size.x - 20.).min(318.),
            head + gap + count as f32 * step + 10.,
        );
        let mut a = m.pos + p(23., -36.);
        if a.x + size.x > self.size.x - 8. {
            if m.pos.x > size.x + 31. {
                a.x = m.pos.x - size.x - 23.;
            } else if m.pos.y + size.y + 28. <= self.size.y {
                a.y = m.pos.y + 19.;
            } else {
                a.y = m.pos.y - size.y - 19.;
            }
        }
        a = a.min(self.size - size - P::splat(8.)).max(P::splat(8.));
        let r = rect(a.x, a.y, size.x, size.y);
        c.fill(r.shift(p(0., 5.)).inset(-3.), 13., BG);
        c.outline(r, 11., BASE, 0x496579);
        c.hit(r, "body", title);
        c.icon(
            a + p(13., 12.),
            if add { "lamp-ceiling" } else { "cable" },
            17.,
            MINT,
        );
        c.bold(a + p(39., 11.), title, 15., WHITE);
        if head > 42. {
            let [x, y, z] = d.xyz.map(|v| v + 0.);
            let detail = if let Some(id) = &d.edit {
                self.doc
                    .project
                    .fixtures
                    .iter()
                    .find(|f| f.id == *id)
                    .map(|f| f.name.clone())
                    .unwrap_or_default()
            } else {
                format!("X {x}     Y {y}     Z {z} m")
            };
            c.caption(r.part(14., 32., r.w - 26., 20.), &detail, 12., DIM);
        }
        let mut y = head;
        let mut section = false;
        for (key, text) in &m.rows {
            let k = key.trim_start_matches("place:");
            let id = format!("menu:{key}");
            if k == "close" || k == "main" {
                c.action(
                    if k == "close" {
                        r.part(r.w - 43., 6., 34., 30.)
                    } else {
                        r.part(r.w - 65., 6., 56., 30.)
                    },
                    id,
                    if k == "close" { "x" } else { "" },
                    if k == "close" { text } else { "Back" },
                    WHITE,
                );
                continue;
            }
            if k.starts_with("preset") && main && !section {
                section = true;
                c.caption(r.part(14., y, r.w - 28., 24.), "QUICK PICKS", 11., DIM);
                y += gap;
            }
            let q = r.part(10., y, r.w - 20., step - 4.);
            y += step;
            if k == "apply" {
                let verb = if add { "Add fixture" } else { "Apply" };
                c.action(
                    q,
                    id,
                    if add { "plus" } else { "check" },
                    &format!("{verb}    ·    {text}"),
                    MINT,
                );
                continue;
            }
            let tag = match k {
                "outputs" => "Output",
                "models" => "Model",
                "universe" => "Universe",
                "preset:0" if main && self.placement.last.as_ref() == d.presets.first() => {
                    "Last used"
                }
                _ if main && k.starts_with("preset:") => "In show",
                _ => "",
            };
            let picked = match k
                .split_once(':')
                .and_then(|(kind, i)| Some((kind, i.parse::<usize>().ok()?)))
            {
                Some(("preset", i)) => d.presets.get(i) == Some(&d.choice),
                Some(("output", i)) => d
                    .outputs
                    .get(i)
                    .is_some_and(|(name, u)| *name == d.choice.output && *u == d.choice.universe),
                Some(("model", i)) => d.models.get(i) == Some(&d.choice.model),
                _ => false,
            };
            let hot = q.has(c.at);
            let sub = matches!(k, "outputs" | "models" | "universe" | "presets");
            c.outline(
                q,
                6.,
                if hot {
                    HOVER
                } else if picked {
                    0x173439
                } else {
                    BG
                },
                if hot { MINT } else { EDGE },
            );
            let off = if tag.is_empty() { 10. } else { 82. };
            if off > 10. {
                c.caption(q.part(10., 0., 70., q.h), tag, 11.5, DIM);
            }
            c.caption(
                q.part(off, 0., q.w - off - 28., q.h),
                text,
                12.5,
                if picked { MINT } else { WHITE },
            );
            if picked || sub {
                c.icon(
                    q.at() + p(q.w - 22., q.h / 2. - 7.),
                    if picked {
                        "check"
                    } else if k == "universe" {
                        "pencil"
                    } else {
                        "chevron-down"
                    },
                    14.,
                    if picked { MINT } else { DIM },
                );
            }
            c.hit(q, id, format!("{tag} {text}"));
            if hot {
                c.port_hint = Some(text.clone());
            }
        }
        if main && let Err(err) = &d.preview {
            c.caption(r.part(12., y, r.w - 24., step), err, 12., ROSE);
        }
    }
}
