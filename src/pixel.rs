//! Fixture-local coordinates. The shape recipe and point selection are view
//! state. Only an explicit edit changes the project or consumes an undo step.
use crate::*;
use schema_rs::model::{Fixture, MAX_PIXELS};

pub(crate) fn suggest_patch(p: &Project, f: &Fixture) -> Result<(u16, u16, String), String> {
    let patch = plan(p, f, f.pixel_positions.len())?;
    let (u, a) = patch.first();
    Ok((u, a, patch.label()))
}
mod builder;
mod shape;
pub(crate) use shape::Recipe;
pub(crate) use shape::plan;
use shape::{Anchor, FORMS, Form};

#[derive(Default)]
pub struct Pixel {
    fixture: String,
    index: usize,
    drafts: BTreeMap<String, Recipe>,
    editing: BTreeSet<String>,
    plane: usize,
}

const AXES: [&str; 3] = ["x", "y", "z"];
const AXIS_COLORS: [u32; 3] = [BLUE, LILAC, GOLD];
const PLANES: [(usize, usize, &str); 3] = [(0, 1, "XY"), (0, 2, "XZ"), (1, 2, "YZ")];

/// Describe the committed coordinates, never a pending builder draft.
pub(crate) fn geometry(f: &Fixture, recipe: Option<&Recipe>) -> (String, String) {
    match f.pixel_positions.len() {
        0 => return ("Empty".into(), "Build an LED shape".into()),
        1 => return ("Single pixel".into(), "Build an LED shape".into()),
        _ => {}
    }
    let Some(r) = recipe.filter(|r| {
        r.valid_settings()
            && r.anchor() != Anchor::Extend
            && r.len() == f.pixel_positions.len()
            && f.pixel_positions.iter().enumerate().all(|(i, p)| {
                r.point(f, i)
                    .iter()
                    .zip(p)
                    .all(|(a, b)| (a - b).abs() < 1e-8)
            })
    }) else {
        return ("Custom layout".into(), "Edit LED shape".into());
    };
    let direction = if r.form == Form::Strip {
        format!(
            "{}{}",
            if (r.spacing < 0.) ^ r.flip {
                "−"
            } else {
                "+"
            },
            AXES[r.axis].to_uppercase()
        )
    } else if r.angle == 0. {
        PLANES[r.plane].2.into()
    } else {
        format!(
            "{} · {}°",
            PLANES[r.plane].2,
            block::compact_number(r.angle)
        )
    };
    let measure = if matches!(r.form, Form::Strip | Form::Matrix | Form::Frame) {
        format!("{} m pitch", block::compact_number(r.spacing.abs()))
    } else {
        format!("{} m radius", block::compact_number(r.radius))
    };
    let name = if matches!(r.form, Form::Matrix | Form::Frame) {
        format!("{:?} · {} × {}", r.form, r.cols, r.rows)
    } else {
        format!("{:?}", r.form)
    };
    (name, format!("{measure} · {direction}"))
}
impl Pixel {
    pub(crate) fn drafting(&self, doc: &Doc) -> bool {
        !self.editing.contains(&doc.fixture)
    }
    pub(crate) fn settings(&self, doc: &Doc) -> Recipe {
        self.drafts
            .get(&doc.fixture)
            .or_else(|| doc.led.get(&doc.fixture))
            .copied()
            .unwrap_or_default()
    }
    fn draft(&mut self, doc: &Doc) -> &mut Recipe {
        self.drafts
            .entry(doc.fixture.clone())
            .or_insert_with(|| doc.led.get(&doc.fixture).copied().unwrap_or_default())
    }
    pub(crate) fn sync_drafts(&mut self, previous: &Doc, next: &Doc) {
        self.drafts.retain(|id, _| {
            previous.led.get(id) == next.led.get(id)
                && next.project.fixtures.iter().any(|f| &f.id == id)
        });
        self.editing
            .retain(|id| next.project.fixtures.iter().any(|f| &f.id == id));
    }
    fn index(&self, f: &Fixture) -> usize {
        if self.fixture == f.id {
            self.index.min(f.pixel_positions.len().saturating_sub(1))
        } else {
            0
        }
    }

    fn select(&mut self, id: &str, index: usize) {
        self.fixture = id.into();
        self.index = index;
    }
}

fn positive(v: &Value, limit: usize) -> Result<usize, String> {
    v.as_u64()
        .filter(|n| (1..=limit as u64).contains(n))
        .map(|n| n as usize)
        .ok_or_else(|| format!("Enter a whole number from 1 to {limit}"))
}

fn coordinate(v: &Value) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite() && n.abs() <= 100_000.)
        .ok_or_else(|| "Coordinates must be between -100000 and 100000".into())
}

impl Studio {
    pub fn pixel_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let w = r.w - 24.;
        let mut y = 10. - offset;
        macro_rules! next {
            ($height:expr) => {{
                let q = r.part(12., y, w, $height);
                y += $height;
                q
            }};
        }
        let cell = |q: Box2, index: usize, columns: usize| {
            let step = (q.w + 6.) / columns as f32;
            q.part(step * index as f32, 0., step - 6., q.h)
        };
        let Some(j) = self.doc.fixture_index() else {
            c.action(
                next!(30.),
                "open:Fixtures",
                "lamp-ceiling",
                "Select fixture",
                MINT,
            );
            return y;
        };
        let f = &self.doc.project.fixtures[j];
        let points = &f.pixel_positions;
        let n = points.len();
        let i = self.pixel.index(f);
        let head = next!(30.);
        let json_w = if w >= 230. { 78. } else { 30. };
        let patch_w = if w - json_w >= 148. { 66. } else { 0. };
        c.dot(head.at() + p(6., 15.), 5., self.marker(j));
        c.caption(
            head.part(18., 0., w - json_w - patch_w - 24., 30.),
            &f.name,
            13.,
            WHITE,
        );
        if patch_w > 0. {
            c.right(
                head.part(w - json_w - patch_w - 10., 0., patch_w, 30.),
                &map_add::address(f),
                12.,
                BLUE,
            );
        }
        c.action(
            head.part(w - json_w, 0., json_w, 30.),
            "field:fixture:pixel_positions",
            "code-xml",
            "JSON",
            WHITE,
        );
        y += 6.;
        let tabs = next!(32.);
        let editing = self.pixel.editing.contains(&f.id);
        c.action(
            cell(tabs, 0, 2),
            "pixel:design",
            "grid-3x3",
            "LED shapes",
            if editing { WHITE } else { MINT },
        );
        c.action(
            cell(tabs, 1, 2),
            "pixel:points",
            "circle-dot",
            &format!("Pixels · {n}"),
            if editing { MINT } else { WHITE },
        );
        y += 8.;
        if !editing {
            return y + self.design_panel(c, r.part(12., y, w, r.h), f);
        }
        let map = next!(134.);
        c.fill(map, 6., BG);
        let plane = PLANES[self.pixel.plane];
        let plane_button = map.part(6., 6., 41., 26.);
        c.action(plane_button, "pixel:plane", "", plane.2, BLUE);
        if plane_button.has(c.at) {
            c.port_hint = Some("Switch between XY, XZ and YZ".into());
        }
        c.right(
            map.part(50., 5., w - 59., 26.),
            &format!(
                "{n} px   ·   {} ch",
                self.doc.project.footprint(f).unwrap_or(0)
            ),
            11.,
            DIM,
        );
        let plot = map.part(14., 43., w - 28., 77.);
        if n > 0 {
            self.pixel_plot(c, plot, points, i);
            y += 6.;
            let pose = self.pose(j);
            let band = next!(34.);
            c.fill(band, 5., BG);
            let span = band.inset(4.);
            let bins = n.min((span.w / 4.).clamp(1., 128.) as usize);
            let dx = span.w / bins as f32;
            for b in 0..bins {
                let ix = b * (n - 1) / (bins - 1).max(1);
                let zone = span.part(b as f32 * dx, 0., dx, span.h);
                let color = pose
                    .light
                    .and_then(|l| l.rgb.get(ix))
                    .map_or(0, |&[r, g, b]| u32::from_be_bytes([0, r, g, b]));
                c.fill(zone.part(0., 0., dx - 1., span.h), 1.5, color);
                let selected = (i * (bins - 1) + (n - 1) / 2) / (n - 1).max(1) == b;
                if selected || zone.has(c.at) {
                    c.fill(
                        zone.part(0., span.h + 1., dx - 1., 2.),
                        1.,
                        if selected { MINT } else { WHITE },
                    );
                }
                c.hit(
                    zone,
                    format!("pixel:sample:{ix}"),
                    format!("Captured LED {}", ix + 1),
                );
            }
            let info = next!(24.);
            let rgb = pose.light.and_then(|v| v.rgb.get(i));
            let text = rgb.map_or_else(
                || {
                    if self.black {
                        "Blackout".to_string()
                    } else {
                        "No capture".to_string()
                    }
                },
                |[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"),
            );
            c.fill(
                info.part(0., 4., 16., 16.),
                4.,
                if rgb.is_some() { col(&text) } else { EDGE },
            );
            c.caption(info.part(22., 0., 85., 24.), &text, 11., DIM);
            if w > 248. {
                let mode = if n > bins {
                    "Sampled capture"
                } else {
                    "Capture"
                };
                c.caption(info.part(110., 0., w - 202., 24.), mode, 11., DIM);
            }
            if let Ok(cap) = schema_rs::output_patch::capacity(&self.doc.project, f) {
                // Compute stride first so large maps also fit a 32-bit web target.
                let stride = self.doc.project.footprint(f).unwrap_or_default() / n;
                let addr = f.address as usize - 1 + i * stride;
                c.right(
                    info.part(106., 0., w - 106., 24.),
                    &format!(
                        "U{} · {:03}",
                        f.universe as usize + addr / cap,
                        addr % cap + 1
                    ),
                    11.,
                    BLUE,
                );
            }
            y += 4.;
            let row = next!(28.);
            let prev = i.checked_sub(1).unwrap_or(n - 1);
            if n > 1 {
                c.action(
                    row.part(0., 0., 30., 28.),
                    format!("pixel:select:{prev}"),
                    "",
                    "‹",
                    WHITE,
                );
                c.action(
                    row.part(w - 30., 0., 30., 28.),
                    format!("pixel:select:{}", (i + 1) % n),
                    "",
                    "›",
                    WHITE,
                );
            }
            let margin = if n > 1 { 36. } else { 0. };
            let index = format!("Pixel {} / {n}", i + 1);
            let label = if crate::panel_kit::width(&index, 12.) <= w - 2. * margin - 10. {
                index
            } else {
                format!("#{}", i + 1)
            };
            c.action(
                row.part(margin, 0., w - margin * 2., 28.),
                "field:pixel:index",
                "",
                &label,
                MINT,
            );
            y += 6.;
            let cols = if w >= 256. { 3 } else { 1 };
            for a in (0..3).step_by(cols) {
                let row = next!(54.);
                for b in 0..cols {
                    let key = AXES[a + b];
                    self.value_row(
                        c,
                        cell(row, b, cols),
                        &format!("pixel:{key}"),
                        &key.to_ascii_uppercase(),
                        json!(points[i][a + b]),
                    );
                }
            }
        } else {
            c.caption(plot, "No pixels", 12., DIM);
            y += 6.;
        }
        let actions = next!(28.);
        c.action(
            if n > 0 { cell(actions, 0, 2) } else { actions },
            "pixel:add",
            "plus",
            "Add",
            MINT,
        );
        if n > 0 {
            c.action(cell(actions, 1, 2), "pixel:remove", "minus", "Remove", ROSE);
        }
        y += 6.;
        self.value_row(
            c,
            next!(31.),
            "pixel:reverse",
            "Reverse effects",
            json!(f.pixel_reverse),
        );
        let row = next!(32.);
        c.action(cell(row, 0, 2), "pixel:extend", "plus", "Extend", MINT);
        let label = ["Stage · Front", "Stage · Top", "Stage · Right"][self.pixel.plane];
        c.action(cell(row, 1, 2), "pixel:stage", "eye", label, WHITE);
        y
    }

    fn pixel_plot(&self, c: &mut Canvas, plot: Box2, points: &[[f64; 3]], selected: usize) {
        let (a, b, _) = PLANES[self.pixel.plane];
        let mut current = points[selected];
        if let Some(d) = &self.drag {
            for (axis, key) in AXES.iter().enumerate() {
                if d.moved && d.key == format!("slider:pixel:{key}") {
                    current[axis] = d.change;
                }
            }
        }
        let project = |v: [f64; 3]| p(v[a] as f32, -v[b] as f32);
        let focus = project(current);
        let mut lo = focus;
        let mut hi = focus;
        let stride = points.len().div_ceil(128);
        // Bound drawing and hit generation for dense strips. Index entry still
        // selects an exact point, even between the sampled positions.
        let sample = (0..points.len())
            .step_by(stride)
            .chain(std::iter::once(points.len() - 1).filter(|i| i % stride != 0));
        for i in sample.clone() {
            let v = project(points[i]);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let scale = (plot.size() / (hi - lo).max(P::splat(0.0001))).min_element();
        let screen = |v: P| plot.center() + (v - (lo + hi) * 0.5) * scale;
        for axis in [P::X, P::Y] {
            let extent = axis * plot.size() * 0.5;
            c.line(plot.center() - extent, plot.center() + extent, 1., EDGE);
        }
        let mut markers = sample
            .map(|index| {
                let q = screen(if index == selected {
                    focus
                } else {
                    project(points[index])
                });
                (index, q)
            })
            .collect::<Vec<_>>();
        if let Err(at) = markers.binary_search_by_key(&selected, |m| m.0) {
            markers.insert(at, (selected, screen(focus)));
        }
        for pair in markers.windows(2) {
            c.line(pair[0].1, pair[1].1, 1.5, MUTED);
        }
        // Adjacent points in a vertical strip are often closer than the normal
        // hit size. Split that space between them while retaining the full
        // target width across the strip.
        for (k, &(index, q)) in markers.iter().enumerate() {
            let active = index == selected;
            let mut half = P::splat(10.);
            for &(_, neighbor) in &markers[k.saturating_sub(1)..(k + 2).min(markers.len())] {
                let delta = (q - neighbor).abs();
                if delta.x > delta.y {
                    half.x = half.x.min(delta.x * 0.5);
                } else if delta.y > 0. {
                    half.y = half.y.min(delta.y * 0.5);
                }
            }
            let hit = rect(q.x - half.x, q.y - half.y, half.x * 2., half.y * 2.);
            let radius = half.min_element().clamp(2., 8.);
            if active {
                c.dot(q, radius, MINT);
                if radius > 4. {
                    c.dot(q, radius - 2., BG);
                    c.dot(q, radius * 0.43, MINT);
                }
            } else {
                c.dot(
                    q,
                    radius.min(if hit.has(c.at) { 5. } else { 3. }),
                    AXIS_COLORS[a],
                );
            }
            if hit.has(c.at) {
                let [x, y, z] = points[index];
                c.port_hint = Some(format!(
                    "Pixel {}   /   X {x:.3}    Y {y:.3}    Z {z:.3}",
                    index + 1
                ));
            }
            c.hit(
                hit,
                format!("pixel:select:{index}"),
                format!("Pixel {}", index + 1),
            );
        }
        c.dot(screen(focus), 2., MINT);
    }

    pub fn pixel_read(&self, k: &str) -> Value {
        let Some(j) = self.doc.fixture_index() else {
            return Value::Null;
        };
        let f = &self.doc.project.fixtures[j];
        let i = self.pixel.index(f);
        let design = self.pixel.settings(&self.doc);
        match k {
            "index" => json!(i + 1),
            "count" => json!(design.count),
            "spacing" => json!(design.spacing),
            "cols" => json!(design.cols),
            "rows" => json!(design.rows),
            "radius" => json!(design.radius),
            "angle" => json!(design.angle),
            "sweep" => json!(design.sweep),
            "turns" => json!(design.turns),
            "rise" => json!(design.rise),
            "reverse" => json!(f.pixel_reverse),
            _ => AXES
                .iter()
                .position(|&axis| axis == k)
                .and_then(|axis| f.pixel_positions.get(i).map(|pos| json!(pos[axis])))
                .unwrap_or_default(),
        }
    }

    pub fn pixel_range(&self, k: &str) -> [f64; 2] {
        if k == "angle" {
            return [-180., 180.];
        }
        let x = self.pixel_read(k).as_f64().unwrap_or_default().abs();
        let span = (x * 1.25).clamp(1., 100_000.);
        if k == "radius" {
            [0.001, span * 2.]
        } else {
            [-span, span]
        }
    }

    pub fn pixel_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        let j = self.doc.fixture_index().ok_or("Select a fixture")?;
        let f = &self.doc.project.fixtures[j];
        let i = self.pixel.index(f);
        let design = self.pixel.draft(&self.doc);
        match k {
            "index" => self
                .pixel
                .select(&f.id, positive(&v, f.pixel_positions.len())? - 1),
            "count" => design.count = positive(&v, MAX_PIXELS)?,
            "cols" | "rows" => {
                let n = positive(&v, 512)?;
                if n < 2 {
                    return Err("Use 2 to 512 LEDs per side".into());
                }
                if k == "cols" {
                    design.cols = n;
                } else {
                    design.rows = n;
                }
            }
            "angle" => design.angle = coordinate(&v)?.clamp(-360., 360.),
            "spacing" => design.spacing = coordinate(&v)?,
            "rise" => design.rise = coordinate(&v)?,
            "radius" | "sweep" | "turns" => {
                let x = coordinate(&v)?;
                let max = match k {
                    "sweep" => 359.99,
                    "turns" => 128.,
                    _ => 100000.,
                };
                if x <= 0. || x > max {
                    return Err(format!("Use a positive value up to {max}"));
                }
                match k {
                    "sweep" => design.sweep = x,
                    "turns" => design.turns = x,
                    _ => design.radius = x,
                }
            }
            "reverse" => {
                let reverse = v.as_bool().ok_or("Expected a switch")?;
                self.edit("Pixel direction updated", |d| {
                    d.project.fixtures[j].pixel_reverse = reverse;
                    Ok(())
                })?;
            }
            _ => {
                let axis = AXES
                    .iter()
                    .position(|&axis| axis == k)
                    .ok_or("Unknown pixel coordinate")?;
                let x = coordinate(&v)?;
                self.edit("Moved pixel", |d| {
                    let pos = d.project.fixtures[j]
                        .pixel_positions
                        .get_mut(i)
                        .ok_or("Select a pixel")?;
                    pos[axis] = x;
                    Ok(())
                })?;
            }
        }
        Ok(())
    }

    pub fn pixel_action(&mut self, k: &str) -> Result<(), String> {
        if k == "stage" {
            self.selection_ui.wire = true;
            self.selection_ui.returning = true;
            // Reuse the primary rendered Stage. Restore brings the user back
            // to the intact workspace and the same point selection.
            if crate::phone::compact(self.size) {
                self.layout.phone.maximized = Some(self.layout.phone_id("Stage"));
            } else {
                let find = |layout: &Layout| {
                    layout
                        .items
                        .iter()
                        .find_map(|(&id, kind)| (kind == "Stage").then_some(id))
                };
                if find(&self.layout).is_none() {
                    self.show("Stage");
                }
                self.layout.maximized =
                    Some(find(&self.layout).ok_or("Close a widget to open Stage")?);
            }
            self.trace_mode = false;
            self.stage_action(["front", "plan", "right"][self.pixel.plane]);
            self.show_quick(false);
            self.focus.clear();
            return Ok(());
        }
        let j = self.doc.fixture_index().ok_or("Select a fixture")?;
        let f = &self.doc.project.fixtures[j];
        let selected = self.pixel.index(f);
        let recipe = self.pixel.settings(&self.doc);
        let design = self.pixel.draft(&self.doc);
        let spacing = recipe.spacing * if recipe.flip { -1. } else { 1. };
        let axis = recipe.axis;
        let len = f.pixel_positions.len();
        let (op, arg) = k.split_once(':').unwrap_or((k, ""));
        let next = match op {
            "design" | "points" | "extend" => {
                if op == "extend" {
                    design.form = Form::Strip;
                    design.anchor = Anchor::Extend;
                }
                if op == "points" {
                    self.pixel.editing.insert(f.id.clone());
                } else {
                    self.pixel.editing.remove(&f.id);
                }
                self.reset_pixel_scroll();
                return Ok(());
            }
            "form" => {
                design.form = FORMS
                    .iter()
                    .find(|(_, name)| *name == arg)
                    .ok_or("Unknown LED shape")?
                    .0;
                if design.form != Form::Strip && recipe.anchor == Anchor::Extend {
                    design.anchor = Anchor::First;
                }
                return Ok(());
            }
            "origin" => {
                design.anchor = match arg {
                    "first" => Anchor::First,
                    "center" => Anchor::Center,
                    "extend" if recipe.form == Form::Strip => Anchor::Extend,
                    _ => return Err("Unknown origin".into()),
                };
                return Ok(());
            }
            "flip" => {
                design.flip = !recipe.flip;
                return Ok(());
            }
            "snake" => {
                design.snake = !recipe.snake;
                return Ok(());
            }
            "orientation" => {
                design.plane = PLANES
                    .iter()
                    .position(|v| v.2 == arg)
                    .ok_or("Unknown plane")?;
                return Ok(());
            }
            "inc" | "dec" => {
                let sign = if op == "inc" { 1. } else { -1. };
                let n = self.pixel_read(arg).as_f64().ok_or("Choose a dimension")?;
                let step = match arg {
                    "spacing" => 0.01,
                    "radius" | "rise" => 0.05,
                    "turns" => 0.25,
                    "sweep" => 15.,
                    _ => 1.,
                };
                let new = if matches!(arg, "count" | "cols" | "rows") {
                    json!((n + sign) as i64)
                } else {
                    json!(((n + step * sign) * 100000.).round() / 100000.)
                };
                return self.pixel_write(arg, new);
            }
            "plane" => {
                self.pixel.plane = (self.pixel.plane + 1) % PLANES.len();
                return Ok(());
            }
            "axis" => {
                design.axis = AXES
                    .iter()
                    .position(|&axis| axis == arg)
                    .ok_or("Unknown strip axis")?;
                self.pixel.plane = usize::from(design.axis == 2);
                return Ok(());
            }
            "select" | "sample" => arg
                .parse::<usize>()
                .ok()
                .filter(|n| *n < len)
                .ok_or("Select an existing pixel")?,
            "add" => {
                if len >= MAX_PIXELS {
                    return Err("Pixel limit reached".into());
                }
                let index = (selected + 1).min(len);
                self.edit("Inserted pixel", |d| {
                    let points = &mut d.project.fixtures[j].pixel_positions;
                    let mut pos = points.get(selected).copied().unwrap_or_default();
                    if let Some(after) = points.get(index) {
                        pos = std::array::from_fn(|a| (pos[a] + after[a]) * 0.5);
                    } else if len > 0 {
                        pos[axis] += spacing;
                    }
                    points.insert(index, pos);
                    Ok(())
                })?;
                index
            }
            "remove" if len > 0 => {
                self.edit("Removed pixel", |d| {
                    d.project.fixtures[j].pixel_positions.remove(selected);
                    Ok(())
                })?;
                selected.min(len.saturating_sub(2))
            }
            "review" => {
                let mut d = self.doc.clone();
                d.project.fixtures[j].pixel_positions = recipe.positions(f)?;
                d.led.insert(f.id.clone(), recipe);
                self.review_patch(&d, "LED shape", false)?;
                return Ok(());
            }
            "strip" | "apply" | "move" => {
                recipe.validate()?;
                let prefix = recipe.prefix(f);
                let patch = plan(&self.doc.project, f, prefix + recipe.len())?;
                if patch.conflict.is_some() != (op == "move") {
                    return Err("Review the new patch before building".into());
                }
                let positions = recipe.positions(f)?;
                let (universe, address) = patch.first();
                let title = format!("{} LEDs  ·  {}", positions.len(), patch.label());
                self.edit(&title, move |d| {
                    let fixture = &mut d.project.fixtures[j];
                    fixture.universe = universe;
                    fixture.address = address;
                    fixture.pixel_positions = positions;
                    d.led.insert(fixture.id.clone(), recipe);
                    Ok(())
                })?;
                self.pixel.drafts.remove(&self.doc.fixture);
                self.pixel.plane = if recipe.form == Form::Strip {
                    usize::from(recipe.axis == 2)
                } else {
                    recipe.plane
                };
                self.pixel.editing.insert(self.doc.fixture.clone());
                self.reset_pixel_scroll();
                prefix
            }
            _ => return Err("Unavailable pixel action".into()),
        };
        self.pixel.select(&self.doc.project.fixtures[j].id, next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_describe_matching_committed_shapes() {
        let mut f = seed().fixtures.remove(0);
        let r = Recipe::default();
        assert_eq!(geometry(&f, Some(&r)).0, "Single pixel");
        f.pixel_positions = r.positions(&f).unwrap();
        assert_eq!(geometry(&f, Some(&r)).0, "Strip");
        f.pixel_positions[3][1] += 0.1;
        assert_eq!(geometry(&f, Some(&r)).0, "Custom layout");
    }
    #[test]
    fn matrix_and_frame_preserve_order_without_duplicate_corners() {
        let mut f = seed().fixtures.remove(0);
        f.pixel_positions[0] = [1., 2., 3.];
        let mut d = Recipe {
            form: Form::Matrix,
            cols: 4,
            rows: 3,
            plane: 1,
            spacing: 0.25,
            ..Default::default()
        };
        let grid = d.positions(&f).unwrap();
        assert_eq!(grid.len(), 12);
        assert_eq!(grid[0], [1., 2., 3.]);
        assert_eq!(grid[4], [1.75, 2., 2.75]);
        d.snake = false;
        assert_eq!(d.positions(&f).unwrap()[4], [1., 2., 2.75]);
        d.form = Form::Frame;
        let outline = d.positions(&f).unwrap();
        assert_eq!(outline.len(), 10);
        for (i, p) in outline.iter().enumerate() {
            assert!(!outline[..i].contains(p));
            let q = outline[(i + 1) % outline.len()];
            assert_eq!((q[0] - p[0]).abs() + (q[2] - p[2]).abs(), 0.25);
        }
    }

    #[test]
    fn circle_arc_helix_and_extension_have_distinct_endpoints() {
        let mut f = seed().fixtures.remove(0);
        let mut d = Recipe {
            form: Form::Ring,
            anchor: Anchor::Center,
            radius: 1.,
            count: 4,
            ..Default::default()
        };
        for plane in 0..3 {
            d.plane = plane;
            let (a, b, _) = PLANES[plane];
            let circle = d.positions(&f).unwrap();
            assert_eq!(circle[0][b], 1.);
            assert!((circle[3][a] + 1.).abs() < 1e-10);
            assert_eq!(circle[1][3 - a - b], 0.);
        }
        d.form = Form::Arc;
        let arc = d.positions(&f).unwrap();
        assert_eq!(arc[0][1], -1.);
        assert_eq!(arc[3][1], 1.);
        d.form = Form::Helix;
        d.rise = -1.25;
        let spiral = d.positions(&f).unwrap();
        assert_eq!(spiral[3][0] - spiral[0][0], -1.25);
        f.pixel_positions = spiral.clone();
        let more = Recipe {
            anchor: Anchor::Extend,
            axis: 2,
            flip: true,
            spacing: 0.125,
            ..Default::default()
        };
        let path = more.positions(&f).unwrap();
        assert_eq!(&path[..4], spiral);
        assert_eq!(path[4][2], spiral[3][2] - 0.125);
    }

    #[test]
    fn repatch_respects_model_packing_destinations_and_project_limits() {
        let mut p = seed();
        let mut f = p.fixtures.remove(0);
        f.model = schema_rs::model::FixtureModel::Rgbw;
        p.output.channels_per_universe = 510;
        f.address = 509;
        let patch = plan(&p, &f, 2).unwrap();
        assert_eq!(patch.channels, 8);
        assert_eq!(patch.label(), "U0 · 509 → U1 · 006");
        f.address = 1;
        p.fixtures[0].output = "other".into();
        let gap = plan(&p, &f, 1).unwrap();
        assert_eq!(gap.first(), (0, 1));
        let patch = plan(&p, &f, 8).unwrap();
        assert_eq!(patch.first(), (0, 25));
        assert_eq!(patch.conflict.as_deref(), Some("Wash 03"));
        assert!(plan(&p, &f, 65536).is_err());
        f.address = 510;
        f.universe = 32767;
        assert_eq!(plan(&p, &f, 16).unwrap().first(), (0, 25));
    }

    #[test]
    fn draft_changes_are_local_and_invalid_shapes_do_not_repatch() {
        let mut s = Studio::new();
        let before = s.doc.project.clone();
        s.pixel_action("form:Ring").unwrap();
        s.pixel_write("count", json!(2)).unwrap();
        assert!(s.pixel_action("move").is_err());
        assert_eq!(s.doc.project, before);
        s.pixel_write("count", json!(32)).unwrap();
        s.doc.switch("fixture-2".into(), 0);
        assert_eq!(s.pixel_read("count"), json!(8));
        s.doc.switch("fixture-1".into(), 0);
        assert_eq!(s.pixel_read("count"), json!(32));
        s.pixel_action("move").unwrap();
        assert_eq!(s.doc.project.fixtures[0].address, 25);
        assert_eq!(s.doc.project.fixtures[1..], before.fixtures[1..]);
        assert_eq!(s.doc.project.content, before.content);
        assert_eq!(s.undo.len(), 1);
        s.history_step(false);
        assert_eq!(s.doc.project, before);
        assert!(s.doc.led.is_empty());
        s.history_step(true);
        assert_eq!(s.pixel_read("count"), json!(32));
    }

    #[test]
    fn pixel_strip_preserves_origin_and_supports_coordinate_edits() {
        let mut s = Studio::new();
        let j = s.doc.project.fixtures.len() - 1;
        s.doc.switch(s.doc.project.fixtures[j].id.clone(), 0);
        s.pixel_write("x", json!(0.75)).unwrap();
        let before = s.doc.project.clone();
        s.pixel_write("count", json!(4)).unwrap();
        s.pixel_write("spacing", json!(-0.25)).unwrap();
        s.pixel_action("axis:z").unwrap();
        assert_eq!(s.doc.project, before);
        s.pixel_action("strip").unwrap();
        let f = &s.doc.project.fixtures[j];
        assert_eq!(f.pixel_positions.len(), 4);
        assert_eq!(f.pixel_positions[3], [0.75, 0., -0.75]);
        assert_eq!(s.doc.project.footprint(f).unwrap(), 12);
        s.pixel_action("select:1").unwrap();
        s.pixel_action("add").unwrap();
        assert_eq!(s.pixel_read("index"), json!(3));
        assert_eq!(s.pixel_read("z"), json!(-0.375));
        s.pixel_write("y", json!(2.5)).unwrap();
        s.pixel_write("reverse", json!(true)).unwrap();
        assert!(s.doc.project.fixtures[j].pixel_reverse);
        s.pixel_action("remove").unwrap();
        assert_eq!(s.doc.project.fixtures[j].pixel_positions.len(), 4);
        s.history_step(false);
        assert_eq!(
            s.doc.project.fixtures[j].pixel_positions[2],
            [0.75, 2.5, -0.375]
        );
        assert!(!s.doc.project.output.enabled);
    }

    #[test]
    fn pixel_validation_rejects_overlap_and_coordinates_atomically() {
        let mut s = Studio::new();
        let f = &s.doc.project.fixtures[0];
        assert!(plan(&s.doc.project, f, 2).unwrap().conflict.is_some());
        let before = s.doc.project.clone();
        assert!(s.pixel_action("add").is_err());
        assert!(s.pixel_action("strip").is_err());
        assert!(s.pixel_write("count", json!(MAX_PIXELS + 1)).is_err());
        assert!(s.pixel_write("index", json!(0)).is_err());
        assert!(s.pixel_write("x", json!(100001)).is_err());
        assert_eq!(s.doc.project, before);
        assert!(s.undo.is_empty());
        let j = s.doc.project.fixtures.len() - 1;
        s.doc.switch(s.doc.project.fixtures[j].id.clone(), 0);
        s.pixel_write("spacing", json!(100_000)).unwrap();
        assert!(s.pixel_action("strip").is_err());
        assert!(s.undo.is_empty());
    }

    #[test]
    fn pixel_vertical_strip_points_have_distinct_hit_centres() {
        let s = Studio::new();
        let mut c = Canvas::default();
        let points: Vec<_> = (0..8).map(|i| [0., i as f64 * 0.1, 0.]).collect();
        s.pixel_plot(&mut c, rect(15., 40., 120., 43.), &points, 1);
        assert_eq!(c.hits.len(), points.len());
        for hit in &c.hits {
            assert_eq!(c.find(hit.r.center()).unwrap().key, hit.key);
        }
    }
}
