//! Direct contact gestures in logical pixels. Lock the surface on first
//! contact so a scroll or pinch cannot escape into a neighboring widget.
use crate::*;
use winit::event::TouchPhase;

// Kept inside the existing action bar. Draw the axes so this works with
// fonts that do not include double-headed arrow glyphs.
pub(crate) fn camera_hint(c: &mut Canvas, r: Box2) {
    if r.w < 150. {
        c.caption(r, "Tap, drag up/down to zoom", 11., DIM);
        return;
    }
    c.caption(r.part(0., 0., 60., r.h), "Tap + drag", 11., DIM);
    for (x, axis, label) in [(66., P::Y, "Zoom"), (119., P::X, "Pan")] {
        let tip = r.at() + p(x, r.h * 0.5);
        c.line(tip - axis * 5., tip + axis * 5., 1.2, MINT);
        for dir in [axis, -axis] {
            let end = tip + dir * 5.;
            for side in [-1., 1.] {
                c.line(end, end - dir * 2.8 + dir.perp() * side * 2.8, 1.2, MINT);
            }
        }
        c.caption(r.part(x + 9., 0., 34., r.h), label, 11., DIM);
    }
}

#[derive(Default, Clone, Copy, Debug)]
enum Surface {
    #[default]
    None,
    Stack(P),
    Stage(Box2, u32),
    Map(P),
    List(TargetList),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetList {
    Panel(u32),
    References,
    Picker,
    Palette,
    Quick,
}
impl TargetList {
    fn scroll(self, s: &mut Studio, delta: f32) -> bool {
        match self {
            Self::Panel(id) => s.scroll_by(id, delta),
            Self::References => s.selector.as_mut().is_some_and(|m| m.scroll(delta)),
            Self::Picker => s.picker.as_mut().is_some_and(|m| m.scroll(delta)),
            Self::Palette => s.palette.as_mut().is_some_and(|m| {
                !m.editing && !m.reset_all && m.window.scroll(delta, Some(&mut m.index))
            }),
            Self::Quick => s.quick.window.scroll(delta, None),
        }
    }
}
impl Surface {
    fn at(s: &Studio, q: P) -> Self {
        if let Some(m) = &s.selector {
            return if m.bounds.has(q) {
                Self::List(TargetList::References)
            } else {
                Self::None
            };
        }
        if s.palette.is_some() {
            return Self::List(TargetList::Palette);
        }
        if s.popup.is_some() || s.field.is_some() {
            return Self::None;
        }
        if let Some(m) = &s.picker {
            return if m.bounds.has(q) {
                Self::List(TargetList::Picker)
            } else {
                Self::None
            };
        }
        if s.canvas.find(q).is_some_and(|h|h.key.starts_with("dial:")) {return Self::None}
        if s.quick.bounds.is_some_and(|r| r.has(q)) {
            return Self::List(TargetList::Quick);
        }
        if s.desk.open {
            return if s.stage.has(q) {
                Self::Stage(s.stage, 0)
            } else if s.desk.list_box.has(q) {
                Self::List(TargetList::Panel(operator::FIXTURES))
            } else if s.desk.controls_box.has(q) {
                Self::List(TargetList::Panel(operator::CONTROLS))
            } else {
                Self::None
            };
        }
        for (id, pane) in s.layout.tiles(s.size).panes.into_iter().rev() {
            if !pane.has(q) {
                continue;
            }
            let body = crate::phone::body(s.size, pane, s.layout.kind(id).unwrap_or(""), s.layout.phone.handheld);
            if !body.has(q) {
                return Self::None;
            }
            return match s.layout.kind(id).unwrap_or("") {
                "Stack" => {
                    let y = if s.layout.phone.handheld && phone::compact(s.size) {
                        0.
                    } else {
                        37. + crate::layers::strip_height(body)
                    };
                    Self::Stack(crate::tree::pivot(body.part(0., y, body.w, body.h - y)))
                }
                "Map" => Self::Map(map_selection::viewport(body).center()),
                "Stage" => Self::Stage(body, id),
                _ => Self::List(TargetList::Panel(id)),
            };
        }
        Self::None
    }
    fn transform(self, s: &mut Studio, from: P, to: P, scale: f32, rotation: f32) {
        if !scale.is_finite() || scale <= 0. || !rotation.is_finite() {
            return;
        }
        match self {
            Self::Stack(center) => {
                let zoom = (s.zoom * scale).clamp(0.18, s.zoom_limit());
                s.pan = to - center - (from - center - s.pan) * (zoom / s.zoom);
                s.zoom = zoom;
            }
            Self::Map(center) => {
                let zoom = (s.map_scale * scale).clamp(6., 110.);
                s.map_pan = to - center - (from - center - s.map_pan) * (zoom / s.map_scale);
                s.map_scale = zoom;
            }
            Self::Stage(r, pane) => {
                // Keep using the initial camera even when the drag crosses another Stage.
                s.camera_for(pane);
                let cam = &mut s.camera;
                let distance = (cam.distance / scale).clamp(0.08, 1.0e6);
                let units = 2. * (0.79_f32 / 2.).tan() / r.h.max(1.);
                let shift = (to - r.center()) * distance - (from - r.center()) * cam.distance;
                cam.pan += shift * units * p(-1., 1.);
                cam.distance = distance;
                cam.yaw -= rotation;
            }
            Self::List(id) => {
                id.scroll(s, from.y - to.y);
            }
            _ => {}
        }
    }
}

impl Studio {
    pub fn scroll_by(&mut self, id: u32, dy: f32) -> bool {
        let limit = self
            .canvas
            .scroll_limits
            .get(&id)
            .copied()
            .unwrap_or(f32::MAX);
        crate::scroll::advance(self.scroll.entry(id).or_default(), dy, limit)
    }
    pub fn wheel(&mut self, q: P, delta: P, ctrl: bool) {
        if self.drag.is_some() || delta == P::ZERO || self.scroll_text(q, delta.y) {
            return;
        }
        self.view_gesture(q);
        let area = Surface::at(self, q);
        match area {
            Surface::Stage(..) | Surface::Map(_) | Surface::Stack(_)
                if ctrl || !matches!(area, Surface::Stack(_)) =>
            {
                area.transform(self, q, q, (delta.y * 0.0018).exp(), 0.);
            }
            _ => area.transform(self, q, q + delta, 1., 0.),
        }
    }
    pub fn pad_gesture(&mut self, q: P, delta: P, scale: f32, angle: f32) {
        if self.drag.is_none() {
            self.view_gesture(q);
            Surface::at(self, q).transform(self, q, q + delta, scale, angle);
        }
    }
}

#[derive(Default)]
enum Mode {
    #[default]
    Idle,
    Pending(Hit),
    Drag,
    AnchorZoom,
    FreePan,
    Scroll,
    Pair,
    // Remain inert until all contacts lift. A trailing finger must never
    // turn into a click or commit the drag which preceded the pinch.
    Suppressed,
}
struct Tap {
    at: P,
    released: f64,
    pane: u32,
    key: String,
}
impl Tap {
    fn follows(&self, hit: &Hit, at: P, pressed: f64) -> bool {
        self.pane == hit.pane
            && self.key == hit.key
            && self.at.distance(at) < 26.
            && (0.0..0.4).contains(&(pressed - self.released))
    }
}
#[derive(Default)]
pub struct Contacts {
    fingers: BTreeMap<u64, P>,
    mode: Mode,
    surface: Surface,
    origin: P,
    began: f64,
    last: f64,
    speed: f32,
    coast: Option<(TargetList, f32, f64)>,
    last_tap: Option<Tap>,
    braking: bool,
}
impl Contacts {
    pub fn active(&self) -> bool {
        !self.fingers.is_empty()
    }
    pub fn scrolling(&self) -> bool {
        self.coast.is_some()
    }
    pub fn stop(&mut self) {
        self.coast = None;
    }
    pub fn reset(&mut self, s: &mut Studio) {
        s.reset_map_tap();
        if matches!(self.mode, Mode::Drag) {
            s.abort_drag()
        }
        if self.active() {
            s.at = p(-100., -100.)
        }
        *self = Self::default();
    }
    fn tab_hold(s:&Studio,h:&Hit)->Option<&'static str>{
        if !phone::compact(s.size) || h.pane!=0 || s.desk.open || s.field.is_some() ||
            s.popup.is_some() || s.selector.is_some() || s.picker.is_some() || s.palette.is_some() ||
            h.r.y < s.size.y-phone::nav(s.size)-1. {return None}
        match h.key.as_str() {
            "open:Stack"=>Some("dial:hand"),
            "open:Inspector"=>Some("dial:wheel"),
            _=>None
        }
    }
    pub fn waiting_for_tab(&self,s:&Studio)->bool {
        !self.braking && matches!(&self.mode, Mode::Pending(hit) if Self::tab_hold(s,hit).is_some())
    }
    pub fn animate(&mut self, s: &mut Studio, time: f64) {
        // Consume the original contact before the layout changes under it.
        if !self.braking && time-self.began >= 0.5
            && let Mode::Pending(hit)=&self.mode
            && let Some(action)=Self::tab_hold(s,hit)
            && s.canvas.find(self.origin).is_some_and(|h|h.key==hit.key)
        {
            self.mode=Mode::Suppressed;
            self.last_tap=None;
            s.action(action);
        }
        let Some((id, v, last)) = self.coast.take() else {
            return;
        };
        if s.reduced
            || !matches!(Surface::at(s,self.origin),Surface::List(current) if current==id)
            || s.drag.is_some()
        {
            return;
        }
        let dt = (time - last).clamp(0., 0.05) as f32;
        let next = v * (-9. * dt).exp();
        if id.scroll(s, (next - v) / 9.) && next.abs() > 22. {
            self.coast = Some((id, next, time))
        }
    }
    fn pair(&self) -> (P, P) {
        let mut iter = self.fingers.values();
        let a = *iter.next().unwrap();
        let b = *iter.next().unwrap();
        ((a + b) * 0.5, b - a)
    }
    fn begin_move(&mut self, s: &mut Studio, hit: Hit, delta: P, time: f64) -> Mode {
        if s.text_pointer(self.origin, true) {
            return Mode::Drag;
        }
        if s.field.is_some()
            || s.popup.is_some()
            || (s.selector.is_some()
                && !matches!(self.surface, Surface::List(TargetList::References)))
            || (s.picker.is_some() && !matches!(self.surface, Surface::List(TargetList::Picker)))
        {
            return Mode::Suppressed;
        }
        let key = hit.key.as_str();
        let vertical = delta.y.abs() > delta.x.abs() * 1.15;
        // Only a second press on empty camera space qualifies. Resolve the
        // direction once, after the normal tap slop, and retain it until lift.
        if matches!(
            (key, self.surface),
            ("orbit", Surface::Stage(..)) | ("map", Surface::Map(_))
        ) && self
            .last_tap
            .as_ref()
            .is_some_and(|tap| tap.follows(&hit, self.origin, self.began))
        {
            s.reset_map_tap();
            s.at = p(-100., -100.);
            return if vertical {
                Mode::AnchorZoom
            } else {
                Mode::FreePan
            };
        }
        let held = time - self.began > 0.32;
        let slider = key.starts_with("slider:") || key.contains(":slider:") || key.contains("rangebar:")
            || key.starts_with("field:min:") || key.starts_with("field:max:");
        let fixed =
            key.starts_with("pane:") || key.starts_with("bar:") || key.starts_with("resize:");
        let direct = fixed || key=="dial:turn"
            || key.starts_with("cube:")
            || key.starts_with("gizmo:")
            || key.starts_with("stacklayer:")
            || (key.starts_with("layer:") && (!vertical || held))
            || key.starts_with("block:")
            || key.starts_with("exchange:")
            || matches!(key, "pan" | "map" | "mapsweep" | "orbit" | "artmove")
            || (key.starts_with("add:") && (!vertical || held))
            || (slider
                && (!vertical
                    || held
                    || operator::vertical_gain(key)
                    || key.starts_with("slider:bind:")
                    || matches!(self.surface, Surface::Stack(_))))
            || (key.starts_with("fixturepick:") && matches!(self.surface, Surface::Map(_)));
        if self.braking {
            return Mode::Scroll;
        }
        if direct {
            s.down_hit(self.origin, false, hit);
            if s.drag.is_some() {
                return Mode::Drag;
            }
        } else if matches!(self.surface, Surface::List(_)) {
            return Mode::Scroll;
        }
        Mode::Suppressed
    }
    fn moved(&mut self, s: &mut Studio, id: u64, pos: P, time: f64) {
        let Some(&prev) = self.fingers.get(&id) else {
            return;
        };
        if pos == prev {
            return;
        }
        let pair = matches!(self.mode, Mode::Pair).then(|| self.pair());
        self.fingers.insert(id, pos);
        let mut from = prev;
        if let Mode::Pending(hit) = &self.mode {
            // The wheel has its own swipe surface, separate from exact entry.
            if hit.key != "dial:turn" && pos.distance(self.origin) < 7. {
                return;
            }
            let Mode::Pending(hit) = std::mem::take(&mut self.mode) else {
                unreachable!()
            };
            self.mode = self.begin_move(s, hit, pos - self.origin, time);
            from = self.origin;
            self.last_tap = None;
        }
        match self.mode {
            Mode::Drag => s.motion(pos),
            Mode::AnchorZoom => {
                // Drag down to zoom in. Use the second press as the stationary
                // pivot, including if the finger drifts sideways.
                let scale = ((pos.y - from.y) / 120.).exp2();
                self.surface
                    .transform(s, self.origin, self.origin, scale, 0.);
            }
            Mode::FreePan => self.surface.transform(s, from, pos, 1., 0.),
            Mode::Scroll => {
                let dt = (time - self.last).clamp(0.008, 0.12) as f32;
                let instant = ((pos.y - from.y) / dt).clamp(-2300., 2300.);
                self.speed = self.speed * 0.55 + instant * 0.45;
                self.surface.transform(s, from, pos, 1., 0.);
            }
            Mode::Pair => {
                let (a, old) = pair.unwrap();
                let (b, new) = self.pair();
                if matches!(self.surface, Surface::List(_)) {
                    self.surface.transform(s, a, b, 1., 0.);
                } else {
                    let ratio = new.length().max(16.) / old.length().max(16.);
                    let angle = if old.length().min(new.length()) > 30. {
                        old.perp_dot(new).atan2(old.dot(new))
                    } else {
                        0.
                    };
                    self.surface.transform(s, a, b, ratio, angle);
                }
            }
            _ => {}
        }
        self.last = time;
    }
    fn tap(&mut self, s: &mut Studio, mut hit: Hit, time: f64) {
        let p = self.origin;
        let previous = self.last_tap.take();
        let remember = |h: &Hit| Tap {
            at: p,
            released: time,
            pane: h.pane,
            key: h.key.clone(),
        };
        if hit.key == "map"
            && s.popup.is_none()
            && s.field.is_none()
            && s.selector.is_none()
            && s.picker.is_none()
            && s.palette.is_none()
        {
            s.activate_view(hit.scope);
            s.map_tap(&hit, p, time, true);
            if s.popup.is_none() && time - self.began < 0.5 {
                self.last_tap = Some(remember(&hit));
            }
            return;
        }
        if matches!(hit.key.as_str(), "pan" | "orbit") {
            if previous.is_some_and(|tap| tap.follows(&hit, p, time) && time - tap.released < 0.36)
            {
                if hit.key == "orbit" {
                    s.camera_for(hit.pane);
                    s.action("home");
                } else {
                    s.action("fit");
                }
                return;
            }
            if time - self.began < 0.5 {
                self.last_tap = Some(remember(&hit));
            }
        }
        // Only a stationary release reaches tap. Moving after a hold still picks up the Block.
        let held = time - self.began >= 0.5;
        // A release between frames still counts if it reached the threshold.
        if held && let Some(action)=Self::tab_hold(s,&hit){
            s.action(action);
            return;
        }
        if held && let Some(key) = hit.key.strip_prefix("add:") {
            hit.key = format!("guide:{key}");
        }
        let context = held && (hit.key.starts_with("block:") || hit.key.starts_with("slider:")
            || hit.key.contains(":slider:") || hit.key.starts_with("field:min:")
            || hit.key.starts_with("field:max:") || hit.key.starts_with("field:prop:"));
        s.down_hit(p, context, hit);
        if s.drag.is_some() || s.text_drag.is_some() {
            s.up(p)
        }
    }
    pub fn contact(&mut self, s: &mut Studio, id: u64, phase: TouchPhase, pos: P, time: f64) {
        if !pos.is_finite() {
            self.reset(s);
            return;
        }
        match phase {
            TouchPhase::Started => {
                if self.fingers.insert(id, pos).is_some() {
                    return;
                }
                s.touch_input = true;
                if self.fingers.len() == 1 {
                    s.abort_drag();
                    s.at = pos;
                    s.view_gesture(pos);
                    self.surface = Surface::at(s, pos);
                    self.braking = matches!((self.surface,self.coast),(Surface::List(id),Some((moving,..))) if id==moving);
                    self.stop();
                    self.origin = pos;
                    self.last = time;
                    self.began = time;
                    self.speed = 0.;
                    let mut hit = s.canvas.find(pos);
                    // Enlarge narrow divider grips for touch only. Never steal
                    // a control or reach through a floating widget.
                    if hit
                        .is_some_and(|h| matches!(h.key.as_str(), "body" | "orbit" | "map" | "pan"))
                        && s.popup.is_none()
                        && s.selector.is_none()
                        && s.picker.is_none()
                        && s.field.is_none()
                        && (crate::phone::compact(s.size)
                            || !s.layout.floats.iter().any(|(_, r)| r.has(pos)))
                    {
                        hit = s
                            .canvas
                            .hits
                            .iter()
                            .find(|h| h.key.starts_with("bar:") && h.r.inset(-7.).has(pos))
                            .or(hit);
                    }
                    if !hit.is_some_and(|h| matches!(h.key.as_str(), "map" | "orbit" | "pan")) {
                        self.last_tap = None;
                    }
                    if let Some(target) = hit
                        .filter(|h| h.key.starts_with("flash:") || color_picker::is_drag(&h.key))
                        .cloned()
                    {
                        s.down_hit(pos, false, target);
                        self.mode = Mode::Drag;
                    } else {
                        self.mode = hit.cloned().map_or(Mode::Suppressed, Mode::Pending);
                    }
                } else {
                    if matches!(self.mode, Mode::Drag) {
                        if matches!(
                            s.drag.as_ref().map(|d| d.key.as_str()),
                            Some("pan" | "orbit" | "map")
                        ) {
                            s.drag = None
                        } else {
                            s.abort_drag()
                        }
                    }
                    self.last_tap = None;
                    s.reset_map_tap();
                    self.mode = if self.fingers.len() == 2
                        && !matches!(self.mode, Mode::Suppressed)
                        && !matches!(self.surface, Surface::None)
                    {
                        Mode::Pair
                    } else {
                        Mode::Suppressed
                    };
                }
            }
            TouchPhase::Moved => self.moved(s, id, pos, time),
            TouchPhase::Ended => {
                if !self.fingers.contains_key(&id) {
                    return;
                }
                self.moved(s, id, pos, time);
                self.fingers.remove(&id);
                match std::mem::take(&mut self.mode) {
                    Mode::Pending(hit) if !self.braking => self.tap(s, hit, time),
                    Mode::Drag => s.up(pos),
                    Mode::Scroll
                        if !s.reduced && self.speed.abs() > 140. && time - self.last < 0.075 =>
                    {
                        if let Surface::List(id) = self.surface {
                            self.coast = Some((id, self.speed, time))
                        }
                    }
                    _ => {}
                }
                if self.active() {
                    self.mode = Mode::Suppressed
                } else {
                    s.at = p(-100., -100.)
                }
            }
            TouchPhase::Cancelled => self.reset(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;

    fn fixture() -> (Studio, Contacts) {
        let mut s = Studio::new();
        s.frame(p(1440., 900.));
        (s, Contacts::default())
    }
    fn point(s: &Studio, k: &str) -> P {
        s.canvas
            .hits
            .iter()
            .find(|h| h.key == k)
            .unwrap()
            .r
            .center()
    }
    #[test]
    fn driven_carets_cross_and_cancel_without_changing_fallback() {
        let (mut s, mut c)=fixture();
        s.action("driverhome");
        s.frame(s.size);
        let track=s.canvas.hits.iter().find(|h|h.key=="rangebar:Value").unwrap().r;
        let point=|x:f32,dy:f32|p(track.x+8.+x*(track.w-16.),track.center().y+dy);
        let original=s.doc.node().unwrap().properties.clone();
        c.contact(&mut s,1,Started,point(0.91,6.),0.);
        c.contact(&mut s,1,Moved,point(0.3,6.),0.1);
        c.reset(&mut s);
        assert_eq!(s.doc.node().unwrap().driver_ranges["Value"],[0.04,0.91]);
        assert!(s.undo.is_empty());
        c.contact(&mut s,2,Started,point(0.04,-6.),1.);
        c.contact(&mut s,2,Moved,point(0.98,-6.),1.1);
        c.contact(&mut s,2,Ended,point(0.98,-6.),1.2);
        let n=s.doc.node().unwrap();
        assert_eq!(n.driver_ranges["Value"][0],0.98);
        assert_eq!(n.driver_ranges["Value"][1],0.91);
        assert_eq!(n.properties,original);
        assert_eq!(s.undo.len(),1);
        s.history_step(false);
        s.write("max:Value",json!(0.04)).unwrap();
        let n=s.doc.node().unwrap();
        assert_eq!(s.nearest_caret(n,"Value",track,point(0.04,-6.)),"min");
        assert_eq!(s.nearest_caret(n,"Value",track,point(0.04,6.)),"max");
    }
    #[test]
    fn one_finger_camera_uses_press_anchor_and_locks_direction() {
        for key in ["map", "orbit"] {
            let mut s = Studio::new();
            s.phone_open(if key == "map" { "Map" } else { "Stage" });
            s.frame(p(390., 844.));
            let r = s.canvas.hits.iter().find(|h| h.key == key).unwrap().r;
            let at = r.at() + r.size() * p(0.21, 0.37);
            assert_eq!(s.canvas.find(at).unwrap().key, key);
            let mut c = Contacts::default();
            let zoom = s.map_scale;
            let cam = s.camera;
            let old = s.doc.project.clone();
            for (phase, offset, t) in [
                (Started, P::ZERO, 0.),
                (Ended, P::ZERO, 0.05),
                (Started, P::ZERO, 0.18),
                (Moved, p(2., 3.), 0.2),
                // Holding before dragging is valid. Horizontal drift must not pan.
                (Moved, p(1., 15.), 0.8),
                (Moved, p(80., 120.), 0.9),
                (Ended, p(80., 120.), 1.),
            ] {
                c.contact(&mut s, 1, phase, at + offset, t);
            }
            let anchor = at - r.center();
            if key == "map" {
                assert!((s.map_scale - zoom * 2.).abs() < 0.001);
                assert!(s.map_pan.distance(-anchor) < 0.001);
            } else {
                assert!((s.camera.distance - cam.distance * 0.5).abs() < 0.001);
                let expected = anchor * p(1., -1.) * cam.distance * (0.79f32 * 0.5).tan() / r.h;
                assert!(s.camera.pan.distance(expected) < 0.001);
            }
            let pan = s.map_pan;
            let camera = s.camera;
            for (phase, offset, t) in [
                (Started, P::ZERO, 1.2),
                (Ended, P::ZERO, 1.25),
                (Started, P::ZERO, 1.35),
                (Moved, p(18., 1.), 1.4),
                (Moved, p(18., 90.), 1.5),
                (Ended, p(35., 130.), 1.6),
            ] {
                c.contact(&mut s, 2, phase, at + offset, t);
            }
            if key == "map" {
                assert!(s.map_pan.distance(pan + p(35., 130.)) < 0.001);
                assert!((s.map_scale - zoom * 2.).abs() < 0.001);
            } else {
                let delta = p(-35., 130.) * camera.distance * 2. * (0.79f32 * 0.5).tan() / r.h;
                assert!(s.camera.pan.distance(camera.pan + delta) < 0.001);
                assert_eq!(s.camera.distance, camera.distance);
                assert_eq!((s.camera.yaw, s.camera.pitch), (cam.yaw, cam.pitch));
            }
            assert!(s.popup.is_none() && s.drag.is_none() && s.undo.is_empty());
            assert_eq!(s.doc.project, old);
        }
    }

    #[test]
    fn map_second_press_cancel_and_pinch_do_not_place_fixtures() {
        let mut s = Studio::new();
        s.phone_open("Map");
        s.frame(p(390., 844.));
        let at = point(&s, "map") + p(-98., -80.);
        assert_eq!(s.canvas.find(at).unwrap().key, "map");
        let mut c = Contacts::default();
        for (id, phase, delta, t) in [
            (1, Started, P::ZERO, 0.),
            (1, Ended, P::ZERO, 0.05),
            (2, Started, P::ZERO, 0.12),
            (2, Cancelled, P::ZERO, 0.15),
            (3, Started, P::ZERO, 0.18),
            (3, Ended, P::ZERO, 0.21),
            (4, Started, P::ZERO, 0.3),
            (4, Moved, p(0., 20.), 0.34),
            (5, Started, p(50., 20.), 0.35),
            (5, Moved, p(70., 20.), 0.4),
            (5, Ended, p(70., 20.), 0.45),
            (4, Ended, p(0., 20.), 0.48),
            (6, Started, P::ZERO, 0.55),
            (6, Ended, P::ZERO, 0.6),
        ] {
            c.contact(&mut s, id, phase, at + delta, t);
            assert!(s.popup.is_none());
        }
        assert!(s.map_scale > 44.);
        c.contact(&mut s, 7, Started, at, 0.68);
        c.contact(&mut s, 7, Ended, at, 0.73);
        assert!(s.popup.is_some() && s.undo.is_empty());
    }

    #[test]
    fn page_flash_lifts_on_touch_cancel_pointer_abort_and_second_contact() {
        let (mut s, mut contacts) = fixture();
        for k in ["open", "blank", "blank", "patch", "all", "tab:4"] {
            s.desk_action(k).unwrap()
        }
        s.page_action("new").unwrap();
        s.page_action("flash").unwrap();
        s.page_action("edit").unwrap();
        s.desk_action("lock").unwrap();
        s.frame(s.size);
        let before = (s.serial, s.undo.len());
        let a = point(&s, "flash:0");
        contacts.contact(&mut s, 1, Started, a, 0.);
        assert!(s.desk.surface.held.is_some());
        contacts.contact(&mut s, 1, Cancelled, a, 0.1);
        assert!(s.desk.surface.held.is_none());
        s.down(a, false);
        assert!(s.desk.surface.held.is_some());
        s.abort_drag();
        assert!(s.desk.surface.held.is_none());
        contacts.contact(&mut s, 1, Started, a, 1.);
        contacts.contact(&mut s, 2, Started, a + p(5., 0.), 1.1);
        assert!(s.desk.surface.held.is_none());
        assert_eq!(before, (s.serial, s.undo.len()));
    }
    #[test]
    fn modal_scroll_uses_same_delta_for_touch_pad_and_wheel() {
        let (mut s, mut contacts) = fixture();
        let socket = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key.starts_with("socket:") && h.key.ends_with(":2:1:0"))
            .unwrap()
            .key
            .clone();
        s.action(&socket);
        s.frame(s.size);
        let pan = s.pan;
        let anchor = point(&s, "pick:search");
        let key = "pick:Spatial.Axis";
        let original = point(&s, key);
        let delta = p(0., -9.);
        contacts.contact(&mut s, 5, Started, original, 0.);
        contacts.contact(&mut s, 5, Moved, original + delta, 0.05);
        s.frame(s.size);
        assert_eq!(point(&s, key), original + delta);
        contacts.contact(&mut s, 5, Cancelled, original, 0.06);
        s.pad_gesture(original, delta, 1., 0.);
        s.frame(s.size);
        assert_eq!(point(&s, key), original + delta * 2.);
        s.wheel(original, delta, false);
        s.frame(s.size);
        assert_eq!(point(&s, key), original + delta * 3.);
        s.wheel(original, p(0., -10000.), false);
        s.frame(s.size);
        assert_eq!(anchor, point(&s, "pick:search"));
        assert!(!s.canvas.hits.iter().any(|h| h.key == "pick:next"));
        assert_eq!(pan, s.pan);
        assert!(s.undo.is_empty());
        s.key("escape", false);
        s.frame(s.size);
        assert!(s.picker.is_none());
    }
    #[test]
    fn quick_edit_vertical_swipe_moves_rows_without_scrubbing() {
        let (mut s, mut contacts) = fixture();
        // Exercise a long list of numeric controls without installing a project.
        for i in 0..16 {
            s.doc
                .selected()
                .unwrap()
                .properties
                .insert(format!("Extra{i}"), json!(0.5));
        }
        s.show_quick(true);
        s.frame(s.size);
        let rows = |s: &Studio| {
            s.canvas
                .hits
                .iter()
                .filter(|h| h.key.starts_with("inline:3:slider:"))
                .cloned()
                .collect::<Vec<_>>()
        };
        let old = rows(&s);
        assert!(old.len() >= 6);
        let pt = old[4].r.center();
        let end = pt - p(0., 18.);
        let data = s.doc.project.clone();
        contacts.contact(&mut s, 1, Started, pt, 0.);
        contacts.contact(&mut s, 1, Moved, end, 0.055);
        s.frame(s.size);
        assert_eq!(s.quick.window.offset, 18.);
        assert_eq!(point(&s, &old[4].key), end);
        assert!(s.drag.is_none());
        contacts.contact(&mut s, 1, Ended, end, 0.2);
        assert_eq!(s.doc.project, data);
        assert!(s.undo.is_empty());
    }
    #[test]
    fn wheel_and_momentum_stop_at_the_last_drawable_row() {
        let (mut s, mut contacts) = fixture();
        let q = point(&s, "open:Fixture setup");
        let pane = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "open:Fixture setup")
            .unwrap()
            .pane;
        let limit = s.canvas.scroll_limits[&pane];
        for _ in 0..3 {
            s.wheel(q, p(0., -1800.), false);
            assert_eq!(s.scroll[&pane], limit);
            s.frame(p(1440., 900.));
            assert!(
                s.canvas
                    .hits
                    .iter()
                    .any(|h| h.pane == pane && h.key == "fixturepick:fixture-8")
            );
        }
        contacts.origin = q;
        contacts.coast = Some((TargetList::Panel(pane), -500., 0.));
        contacts.animate(&mut s, 0.02);
        assert!(!contacts.scrolling());
        assert_eq!(s.scroll[&pane], limit);
        s.wheel(q, p(0., 1800.), false);
        assert_eq!(s.scroll[&pane], 0.);
    }
    #[test]
    fn pane_growth_drops_stale_draws_and_hit_boxes_in_first_frame() {
        let mut s = Studio::new();
        let paint = |s: &mut Studio, height| {
            let mut c = Canvas::default();
            let r = rect(0., 0., 240., height);
            c.clip(r);
            s.panel(&mut c, 1, r, "Fixtures");
            c.pop();
            assert!(c.clips.is_empty());
            (
                s.scroll[&1],
                c.hits
                    .into_iter()
                    .filter(|h| h.key.starts_with("fixturepick:"))
                    .map(|h| (h.key, h.r.y, h.r.h))
                    .collect::<Vec<_>>(),
            )
        };
        let original = paint(&mut s, 450.);
        assert_eq!(original.1.len(), 8);
        s.scroll.insert(1, 10000.);
        let short = paint(&mut s, 144.);
        assert!(short.0 > 0.);
        assert_eq!(short.1.last().unwrap().0, "fixturepick:fixture-8");
        assert_eq!(paint(&mut s, 450.), original);
    }
    #[test]
    fn layer_tab_touch_drag_keeps_destination_and_source() {
        let (mut s, mut c) = fixture();
        let source = s.doc.layers()[0].clone();
        s.doc.layers_mut()[2] = source.clone();
        s.action("stacklayer:1");
        s.frame(p(390., 844.));
        let start = point(&s, "stacklayer:2");
        let end = point(&s, "pan");
        c.contact(&mut s, 8, Started, start, 0.);
        c.contact(&mut s, 8, Moved, end, 0.1);
        assert!(s.drag.as_ref().unwrap().preview.is_some());
        c.contact(&mut s, 8, Ended, end, 0.2);
        assert_eq!(s.doc.layer, 1);
        assert_eq!(s.doc.node().unwrap().behavior, crate::layers::ABOVE);
        assert_eq!(s.doc.layers()[2], source);
        s.action("undo");
        assert!(s.doc.layers()[1].is_none());
    }
    #[test]
    fn second_finger_aborts_drop_and_trailing_finger_cannot_click() {
        let (mut s, mut c) = fixture();
        let start = point(&s, "block:5");
        let target = point(&s, "block:8");
        c.contact(&mut s, 41, Started, start, 0.);
        c.contact(&mut s, 41, Moved, target, 0.08);
        assert!(s.drag.as_ref().unwrap().moved);
        let other = target + p(100., 0.);
        c.contact(&mut s, 7, Started, other, 0.10);
        assert!(s.drag.is_none());
        c.contact(&mut s, 7, Moved, other + p(50., 0.), 0.12);
        assert!((s.zoom - 1.5).abs() < 0.001);
        c.contact(&mut s, 41, Ended, target, 0.15);
        c.contact(&mut s, 7, Moved, start, 0.16);
        c.contact(&mut s, 7, Ended, start, 0.22);
        assert!(!c.active() && s.undo.is_empty());
        assert_eq!(s.doc.selection, 3);
    }
    #[test]
    fn cancelled_slider_restores_project_and_releases_input() {
        let (mut s, mut c) = fixture();
        let data = json!(s.doc.project);
        let a = point(&s, "slider:prop:Minimum");
        c.contact(&mut s, 1, Started, a, 0.);
        c.contact(&mut s, 1, Moved, a + p(60., 0.), 0.1);
        assert!(s.drag.as_ref().unwrap().moved);
        c.contact(&mut s, 1, Cancelled, P::ZERO, 0.11);
        assert!(!c.active() && s.drag.is_none() && s.undo.is_empty());
        assert_eq!(json!(s.doc.project), data);
    }
    #[test]
    fn tap_stops_inertia_without_adding_a_block_and_reduce_motion_skips_it() {
        let (mut s, mut c) = fixture();
        let a = point(&s, "add:Create.Value.LFO");
        let swipe = |s: &mut Studio, c: &mut Contacts| {
            c.contact(s, 9, Started, a, 1.);
            c.contact(s, 9, Moved, a - p(0., 85.), 1.045);
            c.contact(s, 9, Ended, a - p(0., 85.), 1.05);
        };
        swipe(&mut s, &mut c);
        assert!(c.scrolling());
        c.animate(&mut s, 1.07);
        assert!(s.scroll[&2] > 85.);
        c.contact(&mut s, 3, Started, a, 1.08);
        c.contact(&mut s, 3, Ended, a, 1.11);
        assert!(!c.scrolling() && s.undo.is_empty());
        s.reduced = true;
        swipe(&mut s, &mut c);
        assert!(!c.scrolling());
    }
    #[test]
    fn library_help_only_appears_on_hover_and_hold_does_not_add() {
        let (mut s, mut c) = fixture();
        let size = s.size;
        let key = "Create.Value.LFO";
        let pos = point(&s, &format!("add:{key}"));
        let count = |s: &Studio| {
            s.canvas
                .hits
                .iter()
                .filter(|h| h.pane == 2 && h.key.starts_with("guide:"))
                .count()
        };
        assert_eq!(count(&s), 0);
        s.motion(pos);
        s.frame(size);
        assert_eq!(count(&s), 1);
        let help = point(&s, &format!("guide:{key}"));
        assert_eq!(s.canvas.find(help).unwrap().key, format!("guide:{key}"));
        s.motion(p(2., 2.));
        s.frame(size);
        assert_eq!(count(&s), 0);
        c.contact(&mut s, 1, Started, pos, 1.);
        s.frame(size);
        assert_eq!(count(&s), 0);
        c.contact(&mut s, 1, Ended, pos, 1.6);
        assert_eq!(s.nav.guide.key, key);
        assert!(s.undo.is_empty() && s.drag.is_none());
    }

    #[test]
    fn short_tap_tolerates_jitter_and_holding_enables_vertical_pickup() {
        let (mut s, mut c) = fixture();
        let a = point(&s, "block:5");
        c.contact(&mut s, 2, Started, a, 0.);
        c.contact(&mut s, 2, Ended, a + p(3., 4.), 0.09);
        assert_eq!(s.doc.selection, 5);
        let b = point(&s, "add:Create.Value.LFO");
        c.contact(&mut s, 4, Started, b, 1.);
        c.contact(&mut s, 4, Moved, b - p(0., 45.), 1.4);
        assert_eq!(s.drag.as_ref().unwrap().key, "add:Create.Value.LFO");
        c.reset(&mut s);
        assert!(s.drag.is_none() && s.undo.is_empty());
    }
}
