use crate::*;
#[derive(Clone)]
pub enum Shape {
    Gradient(Box2, f32, Arc<vello::peniko::Gradient>),
    Graphic(P, f32, vello::peniko::ImageBrush),
    Fill(Box2, f32, u32),
    Line(P, P, f32, u32),
    Text(P, String, f32, u32, u8),
    Readout(P, String, f32, u32, bool),
    Icon(P, &'static str, f32, u32),
    Clip(Box2),
    Cut(Arc<vello::kurbo::BezPath>),
    Curve(Arc<vello::kurbo::BezPath>, u32, f32),
    Fade(Box2, f32, P),
    Pop,
    Rotate(P, f32),
    Reset,
}
#[derive(Clone, Serialize)]
pub struct Hit {
    pub scope: u32,
    pub pane: u32,
    pub r: Box2,
    pub key: String,
    pub label: String,
    #[serde(skip)]
    pub quad: Option<Box<[P; 4]>>,
}
#[derive(Default)]
pub struct Canvas {
    pub text_area: Option<crate::text_edit::TextArea>,
    pub scroll_limits: BTreeMap<u32, f32>,
    pub scope: u32,
    pub pane: u32,
    pub ops: Vec<Shape>,
    pub hits: Vec<Hit>,
    pub clips: Vec<Box2>,
    pub at: P,
    pub focus: String,
    pub port_hint: Option<String>,
    pub output_hover: Option<(u64, Box2)>,
    pub quick_anchor: Option<(Box2, u64)>,
}
pub fn in_quad(v: &[P; 4], q: P) -> bool {
    let mut sign = 0.;
    for i in 0..4 {
        let d = (v[(i + 1) % 4] - v[i]).perp_dot(q - v[i]);
        if sign * d < 0. {
            return false;
        }
        if d != 0. {
            sign = d
        }
    }
    true
}
impl Canvas {
    // Normal input is already bounded by the last frame. If content shrinks
    // or a pane grows, replace only this pane's commands before presenting it.
    pub fn scroll_rows(
        &mut self,
        id: u32,
        requested: f32,
        mut paint: impl FnMut(&mut Canvas, f32) -> f32,
    ) -> (f32, f32) {
        let start = (self.ops.len(), self.hits.len(), self.clips.len());
        let hint = self.port_hint.take();
        let limit = paint(self, requested).max(0.);
        let offset = requested.clamp(0., limit);
        if offset != requested {
            self.ops.truncate(start.0);
            self.hits.truncate(start.1);
            self.clips.truncate(start.2);
            self.port_hint = None;
            paint(self, offset);
        }
        if self.port_hint.is_none() {
            self.port_hint = hint;
        }
        self.scroll_limits.insert(id, limit);
        (offset, limit)
    }
    pub fn clip(&mut self, q: Box2) {
        let q = self.crop(q);
        self.clips.push(q);
        self.ops.push(Shape::Clip(q))
    }
    pub fn pop(&mut self) {
        self.clips.pop();
        self.ops.push(Shape::Pop)
    }
    fn crop(&self, r: Box2) -> Box2 {
        self.clips.last().map(|c| c.crop(r)).unwrap_or(r)
    }
    pub fn hit(&mut self, r: Box2, key: impl Into<String>, label: impl Into<String>) {
        let r = self.crop(r);
        if r.w > 0. && r.h > 0. {
            let key = key.into();
            if key == self.focus && !key.is_empty() {
                self.line(r.at() + p(0., r.h - 2.), r.end() - p(0., 2.), 2., MINT)
            }
            self.hits.push(Hit {
                scope: self.scope,
                pane: self.pane,
                r,
                key,
                label: label.into(),
                quad: None,
            })
        }
    }
    pub fn find(&self, q: P) -> Option<&Hit> {
        self.hits
            .iter()
            .rev()
            .find(|a| a.r.has(q) && a.quad.as_ref().is_none_or(|v| in_quad(v, q)))
    }
    pub fn fill(&mut self, r: Box2, rad: f32, c: u32) {
        if r.w > 0. && r.h > 0. {
            self.ops.push(Shape::Fill(r, rad, c))
        }
    }
    pub fn outline(&mut self, r: Box2, rad: f32, c: u32, b: u32) {
        self.fill(r, rad, b);
        self.fill(r.inset(1.), (rad - 1.).max(0.), c)
    }
    pub fn dot(&mut self, q: P, r: f32, c: u32) {
        self.fill(rect(q.x - r, q.y - r, 2. * r, 2. * r), r, c)
    }
    pub fn line(&mut self, a: P, b: P, w: f32, c: u32) {
        self.ops.push(Shape::Line(a, b, w, c))
    }
    pub fn text(&mut self, a: P, s: impl Into<String>, h: f32, c: u32) {
        self.ops.push(Shape::Text(a, s.into(), h, c, 0))
    }
    pub fn heading(&mut self, q: P, t: impl Into<String>, h: f32, c: u32) {
        self.ops.push(Shape::Text(q, t.into(), h, c, 1))
    }
    pub fn bold(&mut self, q: P, t: impl Into<String>, h: f32, c: u32) {
        self.ops.push(Shape::Text(q, t.into(), h, c, 2))
    }
    pub fn icon(&mut self, q: P, name: &'static str, h: f32, color: u32) {
        self.ops.push(Shape::Icon(q, name, h, color))
    }
    pub fn label(&mut self, q: Box2, t: &str, h: f32, c: u32) {
        self.text(
            q.at() + p(0., (q.h - h * 1.15) * 0.5),
            short(t, (q.w / (h * 0.56)) as usize),
            h,
            c,
        )
    }
    pub fn btn(&mut self, r: Box2, key: impl Into<String>, t: &str, on: bool) {
        let key = key.into();
        let hot = self.crop(r).has(self.at);
        self.outline(
            r,
            5.,
            if on {
                0x20403e
            } else if hot {
                0x24364a
            } else {
                0x182333
            },
            if on {
                0x467e76
            } else if hot {
                0x52637b
            } else {
                EDGE
            },
        );
        let h = if r.h >= 30. { 13. } else { 12. };
        let x = ((r.w - t.chars().count() as f32 * h * 0.52) * 0.5).max(3.);
        self.label(
            r.part(x, 0., r.w - 3. - x, r.h),
            t,
            h,
            if on { MINT } else { WHITE },
        );
        self.hit(r, key, t)
    }
}
pub trait Ink {
    fn rect(&mut self, q: P, s: P, r: f32, c: u32);
    fn line(&mut self, a: P, b: P, w: f32, c: u32);
    fn text(&mut self, q: P, t: &str, h: f32, c: u32, weight: u8);
}
