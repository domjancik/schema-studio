//! Fixture selection in projected map coordinates. A stroke has no side effects
//! until release, so Escape and a second touch both cancel it safely.
use crate::*;
use vello::kurbo::BezPath;

const BRUSH: f32 = 18.;
#[derive(Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "dev-reload", derive(Serialize, Deserialize))]
enum Tool {
    #[default]
    Move,
    Rectangle,
    Paint,
    Lasso,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "dev-reload", derive(Serialize, Deserialize))]
enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
}
#[derive(Default)]
#[cfg_attr(feature = "dev-reload", derive(Clone, Serialize, Deserialize))]
pub struct Selection {
    tool: Tool,
    combine: Combine,
    #[cfg_attr(feature = "dev-reload", serde(skip))]
    stroke: Option<Stroke>,
}
#[cfg_attr(feature = "dev-reload", derive(Clone))]
struct Stroke {
    tool: Tool,
    combine: Combine,
    view: Box2,
    path: Vec<P>,
    hits: BTreeSet<String>,
    preview: BTreeSet<String>,
    markers: Vec<Marker>,
    revision: u64,
}

#[cfg_attr(feature = "dev-reload", derive(Clone))]
struct Marker {
    pos: P,
    id: String,
    winding: i32,
    on_path: bool,
}

pub fn viewport(r: Box2) -> Box2 {
    r.part(0., 38., r.w, (r.h - 84.).max(1.))
}
fn distance(q: P, a: P, b: P) -> f32 {
    let v = b - a;
    let t = ((q - a).dot(v) / v.length_squared().max(0.0001)).clamp(0., 1.);
    q.distance(a + t * v)
}
// Match Vello's non-zero winding fill. Cache the open path's crossings per
// marker so each new pointer sample only tests one edge and the closing edge.
fn crossing(q: P, a: P, b: P) -> i32 {
    let side = (b - a).perp_dot(q - a);
    if a.y <= q.y && b.y > q.y && side > 0. {
        1
    } else if b.y <= q.y && a.y > q.y && side < 0. {
        -1
    } else {
        0
    }
}
impl Stroke {
    fn sample(&mut self, q: P, group: &BTreeSet<String>, tap: bool) {
        let q = q.clamp(self.view.at(), self.view.end());
        let start = self.path[0];
        let prev = *self.path.last().unwrap();
        if self.tool == Tool::Rectangle {
            self.path.truncate(1)
        }
        if self.tool == Tool::Lasso && q.distance(prev) < 1. && !tap {
            return;
        }
        if q.distance(prev) >= 1. || self.tool == Tool::Rectangle {
            self.path.push(q)
        }
        if self.tool != Tool::Paint {
            self.hits.clear()
        }
        for marker in &mut self.markers {
            let pos = marker.pos;
            let hit = match self.tool {
                Tool::Paint => distance(pos, prev, q) <= BRUSH,
                _ if tap => pos.distance(start) <= 14.,
                Tool::Lasso => {
                    marker.winding += crossing(pos, prev, q);
                    marker.on_path |= distance(pos, prev, q) < 0.5;
                    marker.on_path
                        || distance(pos, q, start) < 0.5
                        || marker.winding + crossing(pos, q, start) != 0
                }
                Tool::Rectangle => pos.cmpge(start.min(q)).all() && pos.cmple(start.max(q)).all(),
                Tool::Move => false,
            };
            if hit {
                self.hits.insert(marker.id.clone());
            }
        }
        self.preview = match self.combine {
            Combine::Replace => self.hits.clone(),
            Combine::Add => group.union(&self.hits).cloned().collect(),
            Combine::Subtract => group.difference(&self.hits).cloned().collect(),
        }
    }
    fn paint(&self, c: &mut Canvas) {
        let color = if self.combine == Combine::Subtract {
            ROSE
        } else {
            MINT
        };
        let first = self.path[0];
        let last = *self.path.last().unwrap();
        let point = |v: P| (v.x as f64, v.y as f64);
        let mut path = BezPath::new();
        path.move_to(point(first));
        if self.tool == Tool::Rectangle {
            for v in [p(last.x, first.y), last, p(first.x, last.y)] {
                path.line_to(point(v))
            }
        } else {
            for &v in &self.path[1..] {
                path.line_to(point(v))
            }
        }
        let brush = self.tool == Tool::Paint;
        if !brush {
            path.close_path()
        }
        let path = Arc::new(path);
        c.ops.push(Shape::Fade(self.view, 0.16, P::ZERO));
        c.ops.push(Shape::Curve(
            path.clone(),
            color,
            if brush { BRUSH * 2. } else { 0. },
        ));
        c.ops.push(Shape::Pop);
        c.ops.push(Shape::Curve(path, color, 1.6));
        c.dot(first, 3., color);
        c.dot(last, 3., color);
    }
}
impl Selection {
    pub fn active(&self) -> bool {
        self.tool != Tool::Move
    }
    pub fn cancel(&mut self) {
        self.stroke = None
    }
    pub fn preview<'a>(&'a self, group: &'a BTreeSet<String>) -> &'a BTreeSet<String> {
        self.stroke.as_ref().map_or(group, |s| &s.preview)
    }
    pub fn sample(&mut self, q: P, group: &BTreeSet<String>) {
        if let Some(s) = &mut self.stroke {
            s.sample(q, group, false)
        }
    }
    pub fn overlay(&self, c: &mut Canvas, view: Box2) {
        let stroke = self.stroke.as_ref().filter(|s| s.view.at() == view.at());
        if let Some(s) = stroke {
            s.paint(c)
        }
        if self.tool == Tool::Paint && view.has(c.at) && (stroke.is_some() || self.stroke.is_none())
        {
            let mut path = BezPath::new();
            for i in 0..=40 {
                let v = c.at + P::from_angle(std::f32::consts::TAU * i as f32 / 40.) * BRUSH;
                let xy = (v.x as f64, v.y as f64);
                if i == 0 {
                    path.move_to(xy)
                } else {
                    path.line_to(xy)
                }
            }
            let color = if stroke.map_or(self.combine, |s| s.combine) == Combine::Subtract {
                ROSE
            } else {
                MINT
            };
            c.ops.push(Shape::Curve(Arc::new(path), color, 1.5));
        }
    }
    pub fn footer(&self, c: &mut Canvas, r: Box2) {
        let mode = self.stroke.as_ref().map_or(self.combine, |s| s.combine);
        let step = ((r.w - 35.) / 3.).min(105.);
        for (i, (key, name, op)) in [
            ("replace", "Replace", Combine::Replace),
            ("add", "+ Add", Combine::Add),
            ("subtract", "− Remove", Combine::Subtract),
        ]
        .iter()
        .enumerate()
        {
            let label = if step < 73. {
                ["Set", "+", "−"][i]
            } else {
                *name
            };
            c.btn(
                r.part(i as f32 * step, 0., step - 4., r.h),
                format!("maptool:{key}"),
                label,
                *op == mode,
            );
        }
        let clear = (r.w - step * 3.).min(80.);
        c.action(
            r.part(r.w - clear, 0., clear, r.h),
            "maptool:clear",
            "x",
            "Clear",
            WHITE,
        );
        if r.w - clear - step * 3. > 145. {
            c.caption(
                r.part(step * 3. + 8., 0., r.w - clear - step * 3. - 12., r.h),
                "Right-drag to pan",
                12.,
                DIM,
            );
        }
    }
}
impl Studio {
    pub fn map_tool(&mut self, key: &str) -> Result<(), String> {
        let m = &mut self.map_selection;
        match key {
            "move" => m.tool = Tool::Move,
            "rect" => m.tool = Tool::Rectangle,
            "paint" => m.tool = Tool::Paint,
            "lasso" => m.tool = Tool::Lasso,
            "replace" => m.combine = Combine::Replace,
            "add" => m.combine = Combine::Add,
            "subtract" => m.combine = Combine::Subtract,
            "clear" => self.group.clear(),
            "groups" => return self.open_reference("mapgroups"),
            _ => return Err("Unknown Map tool".into()),
        }
        self.map_art.moving = false;
        self.reset_map_tap();
        Ok(())
    }
    pub fn start_sweep(&mut self, view: Box2, q: P) {
        let (a, b, sign) = self.map_axes();
        let center = view.center() + self.map_pan;
        let scale = self.map_scale * Self::map_unit(view.w);
        let markers = self
            .doc
            .project
            .fixtures
            .iter()
            .filter_map(|f| {
                let pos = center + p(f.position[a] as f32, sign * f.position[b] as f32) * scale;
                view.has(pos).then(|| Marker {
                    pos,
                    id: f.id.clone(),
                    winding: 0,
                    on_path: false,
                })
            })
            .collect();
        let m = &mut self.map_selection;
        let combine = if self.multi { Combine::Add } else { m.combine };
        let mut stroke = Stroke {
            tool: m.tool,
            combine,
            view,
            path: vec![q],
            markers,
            hits: BTreeSet::new(),
            preview: BTreeSet::new(),
            revision: self.serial,
        };
        stroke.sample(q, &self.group, true);
        m.stroke = Some(stroke);
    }
    pub fn finish_sweep(&mut self, q: P, tap: bool) {
        let Some(mut stroke) = self.map_selection.stroke.take() else {
            return;
        };
        if stroke.revision != self.serial {
            return;
        }
        stroke.sample(q, &self.group, tap);
        self.group = stroke.preview;
        if !self.group.is_empty() {
            self.toast = 0.;
        }
        if !self.group.is_empty()
            && !self.group.contains(&self.doc.fixture)
            && let Some(f) = self
                .doc
                .project
                .fixtures
                .iter()
                .find(|f| self.group.contains(&f.id))
        {
            self.doc.switch(f.id.clone(), 0);
            self.folded.clear();
            self.layer_pages.clear();
            self.pan = P::ZERO;
            self.publish(false);
        }
    }
    pub fn map_toolbar(&self, c: &mut Canvas, r: Box2) {
        let count = if self.group.is_empty() && !self.map_selection.active() {
            usize::from(self.doc.fixture_index().is_some())
        } else {
            self.map_selection.preview(&self.group).len()
        };
        let bar = r.part(6., 3., r.w - 12., 32.);
        let groups = (bar.w * 0.29).clamp(68., 132.);
        let step = ((bar.w - groups - 6.) / 4.).min(108.);
        for (i, (key, name, tool)) in [
            ("move", "Move", Tool::Move),
            ("rect", "Rectangle", Tool::Rectangle),
            ("paint", "Paint", Tool::Paint),
            ("lasso", "Lasso", Tool::Lasso),
        ]
        .iter()
        .enumerate()
        {
            let b = bar.part(step * i as f32, 0., step - 3., 32.);
            let on = self.map_selection.tool == *tool && !self.image_move_mode();
            let color = if on { MINT } else { WHITE };
            c.outline(
                b,
                6.,
                if on {
                    0x193436
                } else if b.has(c.at) {
                    HOVER
                } else {
                    BASE
                },
                if on { MINT } else { EDGE },
            );
            let compact = step < 73.;
            let label = if i == 1 && step < 100. { "Box" } else { name };
            let offset = if compact { 24. } else { 29. };
            let font = if compact { 11. } else { 12. };
            let labels = step >= 63. && crate::panel_kit::width(label, font) <= b.w - offset - 2.;
            let middle = if labels {
                b.at() + p(if compact { 13. } else { 16. }, 16.)
            } else {
                b.center()
            };
            let xy = |x, y| middle + p(x, y);
            match tool {
                Tool::Move => c.icon(xy(-8., -8.), "pointer", 16., color),
                Tool::Rectangle => {
                    for (a, b) in [
                        ((-7., -5.), (7., -5.)),
                        ((7., -5.), (7., 5.)),
                        ((7., 5.), (-7., 5.)),
                        ((-7., 5.), (-7., -5.)),
                    ] {
                        c.line(xy(a.0, a.1), xy(b.0, b.1), 1.3, color);
                        c.dot(xy(a.0, a.1), 1.8, color);
                    }
                }
                Tool::Paint => {
                    c.line(xy(0., 0.), xy(6., -6.), 3., color);
                    c.dot(xy(-3., 3.), 3.3, color);
                    c.line(xy(-3., 3.), xy(-7., 6.), 2., color);
                }
                Tool::Lasso => {
                    let mut path = BezPath::new();
                    let pt = |x, y| {
                        let v = xy(x, y);
                        (v.x as f64, v.y as f64)
                    };
                    path.move_to(pt(-4., 3.));
                    path.curve_to(pt(-16., -9.), pt(9., -11.), pt(7., -1.));
                    path.curve_to(pt(5., 7.), pt(-9., -3.), pt(-1., 7.));
                    c.ops.push(Shape::Curve(Arc::new(path), color, 1.6));
                    c.dot(xy(-4., 2.), 2., color);
                }
            }
            if labels {
                c.caption(
                    b.part(offset, 0., b.w - offset - 1., b.h),
                    label,
                    font,
                    color,
                )
            }
            if b.has(c.at) {
                c.port_hint = Some(format!(
                    "{name} · {}",
                    if i == 0 {
                        "Pan or move fixtures"
                    } else {
                        "Select fixtures"
                    }
                ));
            }
            c.hit(b, format!("maptool:{key}"), *name);
        }
        let label = if count > 0 {
            format!("Groups · {count}")
        } else {
            "Groups".into()
        };
        c.action(
            bar.part(bar.w - groups, 0., groups, 32.),
            "maptool:groups",
            "combine",
            &label,
            if count > 0 { MINT } else { DIM },
        );
    }
}
#[cfg(test)]
mod tests;
