//! Per-Stack presentation state. Authored positions and drop zones never depend
//! on the interpolated face rectangles. Only the visible controls follow them.
use crate::*;
use std::ops::Range;
const MOVE: f32 = 0.205;
const PREVIEW: f32 = 0.138;
const EXIT: f32 = 0.145;
const DRIVERS: f32 = 0.245;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Block(u64),
    Cable(u64),
    Destination(u64),
}

#[derive(Clone, Copy)]
struct Pose {
    body: Box2,
    opacity: f32,
}
impl Pose {
    fn blend(self, to: Self, t: f32) -> Self {
        if t >= 1. {
            return to;
        }
        let t = t.clamp(0., 1.);
        let u = 1. - (1. - t).powi(3) * (1. + 1.6 * t);
        let a = self.body.at().lerp(to.body.at(), u);
        let size = self.body.size().lerp(to.body.size(), u);
        Self {
            body: rect(a.x, a.y, size.x, size.y),
            // Allow neighboring faces to open a gap before the new type fills it.
            opacity: self.opacity
                + (to.opacity - self.opacity)
                    * if to.opacity > self.opacity {
                        t * t * (3. - 2. * t)
                    } else {
                        u
                    },
        }
    }
}

struct Track {
    current: Pose,
    from: Pose,
    to: Pose,
    start: f32,
    duration: f32,
    seen: bool,
    // A range in last frame's display list. Only copy it if this Block exits.
    ops: Range<usize>,
    ghost: Option<(Box2, Vec<Shape>)>,
}
impl Track {
    fn target(&mut self, to: Pose, now: f32, duration: f32) {
        self.from = self.current;
        self.to = to;
        self.start = now;
        self.duration = duration;
    }
    fn advance(&mut self, now: f32) {
        if self.duration > 0. {
            self.current = self.from.blend(self.to, (now - self.start) / self.duration);
            if now - self.start >= self.duration {
                self.duration = 0.;
            }
        }
    }
}

#[derive(Default)]
pub struct Motion {
    tracks: BTreeMap<Part, Track>,
    fixture: String,
    layer: usize,
    route: Vec<(u64, String)>,
    area: Box2,
    pan: P,
    zoom: f32,
    pub tick: u64,
    snap: bool,
    inline: bool,
    switching: bool,
    pub moving: bool,
}
impl Motion {
    pub fn begin(&mut self, s: &Studio, area: Box2) {
        let route: &[(u64, String)] = if s.inline_drivers { &[] } else { &s.doc.route };
        let reset = self.tick + 1 != s.tick
            || self.fixture != s.doc.fixture
            || self.layer != s.doc.layer
            || self.area.at() != area.at()
            || self.area.size() != area.size();
        // Switching between the driver subtree and its owner restores a saved
        // camera. Node IDs still belong to the same stack across that switch.
        let toggle = self.inline != s.inline_drivers;
        let navigation = self.route != route || self.zoom != s.zoom || self.pan != s.pan;
        self.snap = reset || s.reduced || (navigation && !toggle);
        self.switching = !self.snap && toggle;
        self.moving = false;
        if reset || navigation || toggle {
            self.inline = s.inline_drivers;
            self.fixture.clone_from(&s.doc.fixture);
            self.route = route.to_vec();
            self.layer = s.doc.layer;
            self.zoom = s.zoom;
            self.pan = s.pan;
            self.area = area;
        }
        self.tick = s.tick;
        if self.snap {
            self.tracks.clear()
        }
        for tr in self.tracks.values_mut() {
            tr.seen = false;
        }
    }
    pub fn position(&self, id: u64) -> Option<Box2> {
        self.tracks
            .get(&Part::Block(id))
            .filter(|t| t.seen)
            .map(|t| t.current.body)
    }
    pub fn place(&mut self, id: u64, body: Box2, now: f32, drag: bool) -> (Box2, f32) {
        self.place_part(Part::Block(id), body, now, drag)
    }
    fn place_part(&mut self, key: Part, body: Box2, now: f32, drag: bool) -> (Box2, f32) {
        let to = Pose { body, opacity: 1. };
        let duration = if drag {
            PREVIEW
        } else if self.switching {
            DRIVERS
        } else {
            MOVE
        };
        let block = matches!(key, Part::Block(_));
        let tr = self.tracks.entry(key).or_insert_with(|| {
            let from = if self.snap || (!block && !self.switching) {
                to
            } else {
                Pose {
                    body: if block {
                        body.shift(p(0., (body.h * 0.19).min(20.)))
                    } else {
                        body
                    },
                    opacity: 0.,
                }
            };
            Track {
                from,
                to,
                current: from,
                start: now,
                duration: if from.opacity == 1. { 0. } else { duration },
                seen: true,
                ops: 0..0,
                ghost: None,
            }
        });
        tr.seen = true;
        if tr.ghost.take().is_some()
            || tr.to.body.at() != body.at()
            || tr.to.body.size() != body.size()
        {
            // Retarget from the last presented pose, even during an interrupted undo.
            tr.target(to, now, duration);
        }
        tr.advance(now);
        self.moving |= tr.duration > 0.;
        (tr.current.body, tr.current.opacity)
    }
    pub fn record(&mut self, id: u64, range: Range<usize>) {
        if let Some(tr) = self.tracks.get_mut(&Part::Block(id)) {
            tr.ops = range
        }
    }
    // Links are drawn from the interpolated faces. Fade only their opacity,
    // so their endpoints follow the Blocks without a second easing delay.
    pub fn attachment<T>(
        &mut self,
        c: &mut Canvas,
        id: u64,
        cable: bool,
        now: f32,
        draw: impl FnOnce(&mut Canvas) -> T,
    ) -> T {
        let key = if cable {
            Part::Cable(id)
        } else {
            Part::Destination(id)
        };
        let (_, alpha) = self.place_part(key, self.area, now, false);
        let hits = c.hits.len();
        if alpha < 1. {
            c.ops.push(Shape::Fade(self.area, alpha, P::ZERO));
        }
        let start = c.ops.len();
        let result = draw(c);
        self.tracks.get_mut(&key).unwrap().ops = start..c.ops.len();
        if alpha < 1. {
            c.ops.push(Shape::Pop);
        }
        if alpha < 0.15 {
            c.hits.truncate(hits);
        }
        result
    }
    pub fn finish(&mut self, c: &mut Canvas, previous: &Canvas, base: usize, now: f32) {
        let end = c.ops.len();
        self.tracks.retain(|key, tr| {
            if tr.seen {
                return true;
            }
            if tr.ghost.is_none() {
                let block = matches!(key, Part::Block(_));
                if !block && !self.switching {
                    return false;
                }
                let Some(ops) = previous.ops.get(tr.ops.clone()) else {
                    return false;
                };
                if ops.is_empty() || tr.current.opacity < 0.01 {
                    return false;
                }
                let body = tr.current.body;
                tr.ghost = Some((body, ops.to_vec()));
                tr.target(
                    Pose {
                        body: if block {
                            body.shift(p(0., (body.h * 0.23).min(22.)))
                        } else {
                            body
                        },
                        opacity: 0.,
                    },
                    now,
                    EXIT,
                );
            }
            tr.advance(now);
            if tr.current.opacity < 0.01 {
                return false;
            }
            if let Some((at, ops)) = &tr.ghost {
                self.moving = true;
                c.ops.push(Shape::Fade(
                    at.inset(-26.),
                    tr.current.opacity,
                    tr.current.body.at() - at.at(),
                ));
                c.ops.extend(ops.iter().cloned());
                c.ops.push(Shape::Pop);
                c.ops.push(Shape::Reset);
            }
            true
        });
        // Exits have no hit regions and pass behind the newly connected tree.
        let n = c.ops.len() - end;
        if n > 0 {
            c.ops[base..].rotate_right(n);
            for tr in self.tracks.values_mut().filter(|t| t.seen) {
                tr.ops = tr.ops.start + n..tr.ops.end + n
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Drive presentation time explicitly so tests cover the frame that
    // starts a toggle, the middle of a reversal, and the resting state.
    fn draw(s: &mut Studio, seconds: f32, id: u64) -> (P, bool) {
        s.tick += 1;
        s.time = seconds;
        let mut c = Canvas::default();
        s.tree(&mut c, rect(0., 0., 880., 680.), 4);
        s.canvas = c;
        let m = &s.motions[&4];
        (m.position(id).unwrap().center(), m.moving)
    }
    #[test]
    fn driver_view_retargets_across_routes_and_saved_cameras() {
        let mut s = Studio::new();
        s.paused = true;
        s.other_view = (p(29., -12.), 0.84);
        let project = s.doc.project.clone();
        let (start, moving) = draw(&mut s, 0., 2);
        assert!(!moving);
        s.action("drivers");
        assert_eq!(draw(&mut s, 1., 2), (start, true));
        let (mid, moving) = draw(&mut s, 1.08, 2);
        assert!(moving && mid.distance(start) > 1.);
        let cable = Part::Cable(2);
        let alpha = s.motions[&4].tracks[&cable].current.opacity;
        assert!(alpha > 0. && alpha < 1.);
        s.action("drivers");
        assert_eq!(draw(&mut s, 1.09, 2), (mid, true));
        assert!(!s.canvas.hits.iter().any(|h| h.key.starts_with("mapping:")));
        let (back, _) = draw(&mut s, 1.14, 2);
        assert!(back.distance(start) < mid.distance(start));
        let outgoing = s.motions[&4].tracks[&cable].current.opacity;
        assert!(outgoing < alpha);
        s.action("drivers");
        assert_eq!(draw(&mut s, 1.15, 2), (back, true));
        assert_eq!(s.motions[&4].tracks[&cable].current.opacity, outgoing);
        let (end, moving) = draw(&mut s, 1.6, 2);
        assert!(!moving && end.distance(start) > mid.distance(start));
        s.action("drivers");
        assert_eq!(draw(&mut s, 2., 2), (end, true));
        assert_eq!(draw(&mut s, 2.4, 2), (start, false));
        assert!(!s.motions[&4].tracks.contains_key(&cable));
        assert_eq!(s.doc.project, project);
        assert!(s.undo.is_empty());
    }
    #[test]
    fn owner_view_animates_and_reduced_motion_finishes_immediately() {
        let mut s = Studio::new();
        s.action("outer");
        let (start, _) = draw(&mut s, 0., 1);
        s.action("drivers");
        assert_eq!(draw(&mut s, 0.1, 1), (start, true));
        let (end, moving) = draw(&mut s, 0.5, 1);
        assert!(!moving && end != start);
        s.action("drivers");
        assert_eq!(draw(&mut s, 0.6, 1), (end, true));
        s.reduced = true;
        assert_eq!(draw(&mut s, 0.61, 1), (start, false));
        s.action("drivers");
        assert_eq!(draw(&mut s, 0.62, 1), (end, false));
        s.reduced = false;
        s.pan += p(15., 4.);
        assert_eq!(draw(&mut s, 0.7, 1), (end + p(15., 4.), false));
    }
    #[test]
    fn reflow_reverses_in_place_and_finishes_exactly() {
        let mut m = Motion::default();
        let a = rect(22., 15., 200., 80.);
        let b = rect(330., 200., 475., 70.);
        m.snap = true;
        m.place(5, a, 0., false);
        m.snap = false;
        m.place(5, b, 1., false);
        let (mid, _) = m.place(5, b, 1.065, false);
        assert!(mid.x > a.x && mid.x < b.x && mid.w > a.w && mid.w < b.w);
        let (back, _) = m.place(5, a, 1.07, true);
        assert_eq!(back.at(), mid.at());
        assert_eq!(m.place(5, a, 1.29, true).0.at(), a.at());
    }
    #[test]
    fn exit_reversal_reuses_pose_and_expires_without_hits() {
        let mut m = Motion::default();
        let a = rect(10., 10., 210., 88.);
        let mut old = Canvas::default();
        old.fill(a, 4., MINT);
        m.snap = true;
        m.place(5, a, 0., false);
        m.snap = false;
        m.record(5, 0..1);
        let retire = |m: &mut Motion, time| {
            m.tracks.get_mut(&Part::Block(5)).unwrap().seen = false;
            let mut c = Canvas::default();
            m.finish(&mut c, &old, 0, time);
            assert!(c.hits.is_empty());
            c.ops.len()
        };
        assert!(retire(&mut m, 1.) > 0);
        retire(&mut m, 1.05);
        let (_, alpha) = m.place(5, a, 1.06, false);
        assert!(alpha > 0. && alpha < 1.);
        assert_eq!(m.place(5, a, 1.3, false).1, 1.);
        retire(&mut m, 1.4);
        assert_eq!(retire(&mut m, 1.6), 0);
        assert!(m.tracks.is_empty());
    }
}
