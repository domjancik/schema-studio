//! Camera controls share the Stage projection basis. The cube uses parallel
//! projection so the clickable faces keep their shape at every zoom.
use super::*;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use vello::kurbo::BezPath;

const VIEWS: [(&str, &str, V); 6] = [
    ("front", "Front", V::Z),
    ("back", "Back", V::NEG_Z),
    ("right", "Right", V::X),
    ("left", "Left", V::NEG_X),
    ("plan", "Top", V::Y),
    ("bottom", "Bottom", V::NEG_Y),
];
fn corner(i: usize) -> V {
    let sign = |n| if i & n == 0 { -1. } else { 1. };
    v(sign(1), sign(2), sign(4))
}
fn iso(d: V) -> bool {
    (d.abs() - V::splat(1. / 3f32.sqrt())).length() < 0.001
}
fn polygon(c: &mut Canvas, points: &[P], fill: u32, stroke: u32) {
    let mut path = BezPath::new();
    for (i, q) in points.iter().enumerate() {
        let xy = (q.x as f64, q.y as f64);
        if i == 0 {
            path.move_to(xy)
        } else {
            path.line_to(xy)
        }
    }
    path.close_path();
    let path = Arc::new(path);
    c.ops.push(Shape::Curve(path.clone(), fill, 0.));
    c.ops.push(Shape::Curve(path, stroke, 1.2));
}
impl Camera {
    pub fn matches_view(self, key: &str) -> bool {
        match key {
            "ortho" => self.ortho,
            "perspective" => !self.ortho,
            "iso" => self.ortho && iso(self.axes().2),
            _ => {
                self.ortho
                    && VIEWS
                        .iter()
                        .any(|(id, _, n)| key == *id && n.dot(self.axes().2) > 0.99999)
            }
        }
    }
    pub fn view_name(self) -> &'static str {
        if !self.ortho {
            return "Perspective";
        }
        let (_, _, dir) = self.axes();
        if iso(dir) {
            return "Isometric";
        }
        VIEWS
            .iter()
            .find(|(_, _, n)| n.dot(dir) > 0.99999)
            .map_or("Ortho", |v| v.1)
    }
}
impl Studio {
    pub(super) fn change_view(&mut self, key: &str) {
        match key {
            "views" => {
                let mut rows = vec![
                    ("scene:perspective".into(), "Perspective".into()),
                    ("scene:ortho".into(), "Orthographic".into()),
                    ("scene:iso".into(), "Isometric".into()),
                ];
                rows.extend(
                    VIEWS.map(|(id, name, _)| (format!("scene:{id}"), format!("{name} view"))),
                );
                rows.push(("scene:fit".into(), "Fit scene".into()));
                rows.push(("scene:angle".into(), "Reset perspective".into()));
                self.menu(rows);
                if let Some(hit) = self
                    .canvas
                    .hits
                    .iter()
                    .find(|h| h.key == "scene:views" && h.r.has(self.at))
                    && let Some(menu) = &mut self.popup
                {
                    menu.pos = p(hit.r.end().x - 246., hit.r.end().y + 5.);
                }
                return;
            }
            "perspective" | "ortho" => {
                self.camera.ortho = key == "ortho";
                self.spp = 0;
                return;
            }
            "angle" => self.camera = Camera::default(),
            _ => {
                let (yaw, pitch) = match key {
                    "front" => (0., 0.),
                    "back" => (PI, 0.),
                    "left" => (-FRAC_PI_2, 0.),
                    "right" => (FRAC_PI_2, 0.),
                    "plan" => (0., FRAC_PI_2),
                    "bottom" => (0., -FRAC_PI_2),
                    _ => {
                        let vertex = if key == "iso" {
                            7
                        } else if let Some(i) = key
                            .strip_prefix("corner")
                            .and_then(|x| x.parse::<usize>().ok())
                            .filter(|&n| n < 8)
                        {
                            i
                        } else {
                            return;
                        };
                        let d = corner(vertex);
                        (
                            d.x * if d.z > 0. { FRAC_PI_4 } else { 3. * FRAC_PI_4 },
                            d.y * (1. / 3f32.sqrt()).asin(),
                        )
                    }
                };
                self.camera.ortho = true;
                self.camera.yaw = yaw;
                self.camera.pitch = pitch;
            }
        }
        self.fit_scene();
    }
    fn view_bar(r: Box2) -> Box2 {
        let scenery = if r.w > 340. { 89. } else { 32. };
        let w = if r.w >= 400. {
            165.
        } else if r.w >= 250. {
            132.
        } else {
            (r.w - scenery - 25.).clamp(0., 78.)
        };
        r.part(r.w - scenery - w - 15., 8., w, 29.)
    }
    pub(crate) fn status_rect(&self, r: Box2) -> Box2 {
        r.part(12., 8., (Self::view_bar(r).x - r.x - 17.).max(0.), 29.)
    }
    pub(super) fn view_controls(&self, c: &mut Canvas, r: Box2) {
        let bar = Self::view_bar(r);
        let quick = if bar.w >= 120. { 46. } else { 0. };
        let (right, up, dir) = self.camera.axes();
        if quick > 0. {
            c.action(
                bar.part(0., 0., quick - 5., bar.h),
                "scene:iso",
                "",
                "ISO",
                if self.camera.ortho && iso(dir) {
                    MINT
                } else {
                    WHITE
                },
            );
        }
        let list = bar.part(quick, 0., bar.w - quick, bar.h);
        let name = if list.w < 97. && !self.camera.ortho {
            "Persp"
        } else {
            self.camera.view_name()
        };
        c.action(
            list,
            "scene:views",
            "chevron-down",
            name,
            if self.camera.ortho { MINT } else { WHITE },
        );
        if r.w < 205. || r.h < 144. {
            return;
        }
        let half = if r.w >= 400. && r.h >= 220. { 26. } else { 20. };
        let center = p(r.end().x - half * 1.7 - 9., r.y + 44. + half * 1.7);
        let screen = |q: V| center + half * p(right.dot(q), -up.dot(q));
        let mut visible = Vec::new();
        let mut hint = None;
        for (key, name, n) in VIEWS {
            let facing = n.dot(dir);
            if facing < 0.025 {
                continue;
            }
            visible.push(n);
            let a = if n.y.abs() > 0.5 { V::X } else { V::Y };
            let b = n.cross(a);
            let points = [n - a - b, n - a + b, n + a + b, n + a - b].map(screen);
            let at = screen(n);
            let hot = crate::drawing::in_quad(&points, c.at);
            let active = facing > 0.99999 && self.camera.ortho;
            let fill = if hot {
                0x28685f
            } else if active {
                0x19473f
            } else if n.y != 0. {
                0x354961
            } else if n.z != 0. {
                0x20344a
            } else {
                0x182738
            };
            let stroke = if hot || active || c.focus == format!("cube:{key}") {
                MINT
            } else {
                0x7d99b5
            };
            polygon(c, &points, fill, stroke);
            let sign = if n.element_sum() > 0. { "+" } else { "−" };
            let axis = if n.x != 0. {
                "X"
            } else if n.y != 0. {
                "Y"
            } else {
                "Z"
            };
            let tag = if facing > 0.91 && half >= 24. {
                name.to_string()
            } else {
                format!("{sign}{axis}")
            };
            let size = if facing > 0.9 { 11. } else { 10. };
            if facing > 0.40 {
                let w = crate::panel_kit::width(&tag, size);
                c.text(
                    at - p(w * 0.5, size * 0.57),
                    tag,
                    size,
                    if hot || active { MINT } else { WHITE },
                );
            }
            let lo = points.iter().copied().fold(at, P::min);
            let hi = points.iter().copied().fold(at, P::max);
            let len = c.hits.len();
            c.hit(
                rect(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y),
                format!("cube:{key}"),
                format!("{name} view"),
            );
            if c.hits.len() > len {
                c.hits[len].quad = Some(Box::new(points))
            }
            if hot {
                hint = Some(name);
            }
        }
        // At an axis-aligned view the adjacent faces are edge-on. Offer
        // their exact directions around the square instead.
        if visible.len() == 1 {
            for (d, axis) in [(P::X, right), (-P::X, -right), (P::Y, -up), (-P::Y, up)] {
                let (id, name, _) = VIEWS
                    .into_iter()
                    .max_by(|a, b| a.2.dot(axis).total_cmp(&b.2.dot(axis)))
                    .unwrap();
                let at = center + d * (half + 9.);
                let hit = rect(at.x - 10., at.y - 10., 20., 20.);
                let cross = p(-d.y, d.x);
                let ink = if hit.has(c.at) { MINT } else { DIM };
                polygon(
                    c,
                    &[
                        at + d * 3.,
                        at - d * 2. + cross * 4.,
                        at - d * 2. - cross * 4.,
                    ],
                    ink,
                    ink,
                );
                c.hit(hit, format!("cube:{id}"), format!("{name} view"));
                if hit.has(c.at) {
                    hint = Some(name)
                }
            }
        }
        for i in 0..8 {
            let vertex = corner(i);
            if !visible.iter().any(|n| n.dot(vertex) > 0.) {
                continue;
            }
            let at = screen(vertex);
            if visible.iter().any(|&n| at.distance(screen(n)) < 11.) {
                continue;
            }
            let hit = rect(at.x - 6., at.y - 6., 12., 12.);
            let hot = hit.has(c.at);
            c.dot(at, if hot { 5. } else { 3. }, BG);
            c.dot(
                at,
                if hot { 3.8 } else { 1.9 },
                if hot { MINT } else { 0x8aa6c0 },
            );
            c.hit(hit, format!("cube:corner{i}"), "Isometric from corner");
            if hot {
                hint = Some("Isometric");
            }
        }
        if let Some(name) = hint
            && self.drag.is_none()
            && !self.touch_input
            && self.popup.is_none()
        {
            let width = crate::panel_kit::width(name, 12.) + 18.;
            let badge = rect(
                center.x - half * 1.7 - width - 5.,
                center.y - 12.,
                width,
                24.,
            );
            c.outline(badge, 5., BASE, EDGE);
            c.caption(badge.part(8., 0., width - 12., 24.), name, 12., MINT);
            c.port_hint = Some(format!("{name} view · Drag to orbit"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_parallel_pole_safe_and_viewer_only() {
        let mut s = Studio::new();
        s.stage = rect(0., 0., 800., 500.);
        let project = s.doc.project.clone();
        let selection = s.doc.selection;
        let history = s.undo.len();
        for (key, label, n) in VIEWS {
            s.change_view(key);
            assert_eq!(s.camera.view_name(), label);
            let (right, up, dir) = s.camera.axes();
            assert_eq!(dir, n);
            let size = s.view();
            let mat = s.camera.frame(size).1;
            let pixel = |x: V| project_point(mat, x, size);
            let a = s.camera.target;
            assert!(pixel(a).distance(pixel(a + dir * 0.6)) < 0.001);
            assert!(pixel(a + right).x > pixel(a).x);
            assert!(pixel(a + up).y < pixel(a).y);
            assert!(mat.inverse().is_finite());
            for j in 0..s.visible_count() {
                assert!(s.stage.has(pixel(s.position(j))));
            }
        }
        for i in 0..8 {
            s.change_view(&format!("corner{i}"));
            assert_eq!(s.camera.view_name(), "Isometric");
            assert!(s.camera.axes().2.distance(corner(i).normalize()) < 0.00001);
            let mat = s.camera.frame(s.view()).1;
            let unit = |n: V| {
                (mat * n.extend(0.))
                    .truncate()
                    .truncate()
                    .mul_add(s.view(), P::ZERO)
                    .length()
            };
            assert!((unit(V::X) - unit(V::Y)).abs() < 0.001);
            assert!((unit(V::Z) - unit(V::Y)).abs() < 0.001);
        }
        assert_eq!(s.doc.project, project);
        assert_eq!(s.doc.selection, selection);
        assert_eq!(s.undo.len(), history);
    }
    fn project_point(m: Mat4, x: V, size: P) -> P {
        crate::geometry::project(m, x, size).unwrap()
    }

    #[test]
    fn face_hits_follow_the_projected_quads_in_both_sizes() {
        let mut s = Studio::new();
        for size in [p(375., 172.), p(900., 500.)] {
            s.stage = rect(0., 0., size.x, size.y);
            s.change_view("iso");
            let mut canvas = Canvas::default();
            s.view_controls(&mut canvas, s.stage);
            for id in ["cube:front", "cube:plan", "cube:right"] {
                let h = canvas.hits.iter().find(|h| h.key == id).unwrap();
                assert_eq!(canvas.find(h.r.center()).unwrap().key, id);
            }
            s.change_view("plan");
            let mat = s.camera.frame(size).1;
            for j in 0..s.visible_count() {
                assert!(project_point(mat, s.position(j), size).y > 45.);
            }
        }
    }
}
