//! A transient editor for hovered or selected Blocks with hidden parameters.
use crate::*;

const DWELL: f32 = 0.14;
const FADE: f32 = 0.105;

#[derive(Clone, Copy)]
struct Hover {
    anchor: Box2,
    id: u64,
    since: f32,
}

#[derive(Default)]
pub struct QuickEdit {
    pub enabled: bool,
    pub bounds: Option<Box2>,
    pub pane: Option<u32>,
    pub window: crate::scroll::Rows,
    pub opened: f32,
    id: u64,
    hover: Option<Hover>,
    dismissed: Option<P>,
}
impl QuickEdit {
    pub fn animating(&self, time: f32) -> bool {
        self.hover.is_some_and(|h| time - h.since <= DWELL)
            || self.bounds.is_some() && time - self.opened <= FADE
    }

    // A pointer can cross the 14 px space to any row of the float slowly.
    // Keep this bridge visual only so it never steals clicks from connectors.
    fn bridge(a: Box2, b: Box2, at: P) -> bool {
        (a.inset(-16.).has(at) && b.inset(-16.).has(at))
            || (at.x >= a.end().x && at.x <= b.x || at.x >= b.end().x && at.x <= a.x)
                && at.y >= a.y.min(b.y)
                && at.y <= a.end().y.max(b.end().y)
            || (at.y >= a.end().y && at.y <= b.y || at.y >= b.end().y && at.y <= a.y)
                && at.x >= a.x.min(b.x)
                && at.x <= a.end().x.max(b.end().x)
    }

    fn capacity(height: f32) -> usize {
        (((height - 188.) / 35.) as usize).clamp(1, 5)
    }
    pub fn show_row(&mut self, id: u64, index: usize) {
        self.id = id;
        self.window.offset = index as f32 * 35.;
    }
    pub fn turn(&mut self, forward: bool) {
        self.window.page(forward)
    }
}

pub(crate) fn position(screen: P, anchor: Box2, size: P, hits: &[Hit]) -> Box2 {
    let margin = p(10., 10.);
    let limit = (screen - size - margin).max(margin);
    let center = anchor.center() - size * 0.5;
    let options = [
        p(anchor.end().x + 14., center.y),
        p(anchor.x - size.x - 14., center.y),
        p(center.x, anchor.end().y + 14.),
        p(center.x, anchor.y - size.y - 14.),
    ];
    let mut best = Box2::default();
    let mut cost = f32::INFINITY;
    for (i, pt) in options.into_iter().enumerate() {
        let q = pt.clamp(margin, limit);
        let b = rect(q.x, q.y, size.x, size.y);
        let area = |a: Box2| {
            let s = b.crop(a);
            s.w * s.h
        };
        let covered = hits
            .iter()
            .filter(|h| h.key.starts_with("block:"))
            .map(|h| area(h.r))
            .sum::<f32>();
        let score = area(anchor) * 1000.
            + covered
            + if i > 1 { size.x * size.y * 0.80 } else { 0. }
            + pt.distance(q) * 5.;
        if score < cost {
            cost = score;
            best = b;
        }
    }
    best
}
impl Studio {
    pub fn show_quick(&mut self, enable: bool) {
        let pinning = enable
            && self.quick.hover.is_some_and(|h| h.id == self.doc.selection)
            && self.quick.bounds.is_some();
        self.quick.hover = None;
        self.quick.dismissed = (!enable).then_some(self.at);
        self.quick.enabled = enable;
        if pinning {
            return;
        }
        self.quick.window.offset = 0.;
        self.quick.opened = self.time;
        if !enable {
            self.quick.bounds = None;
        }
    }
    fn hover_quick(&mut self, c: &Canvas) -> Option<(Box2, u64)> {
        let previous = self.quick.hover.take();
        if self.touch_input
            || self.selector.is_some()
            || self.picker.is_some()
            || self.browser.editing
            || self
                .quick
                .dismissed
                .is_some_and(|at| at.distance(self.at) < 5.)
        {
            return None;
        }
        self.quick.dismissed = None;
        let busy = self.field.is_some() || self.popup.is_some() || self.drag.is_some();
        if let (Some(h), Some(b)) = (previous, self.quick.bounds) {
            let editing = self.focus.starts_with("inline:") && busy;
            let on_face = h.anchor.has(self.at) && c.output_hover.is_none();
            let in_float = b.has(self.at)
                || QuickEdit::bridge(h.anchor, b, self.at)
                || on_face
                    && c.find(self.at).is_some_and(|hit| {
                        hit.key.starts_with("fold:")
                            || hit.key.starts_with("more:")
                            || hit.key == "quick:toggle"
                    });
            if (editing
                || in_float && (!busy || self.drag.as_ref().is_some_and(|d| b.has(d.start))))
                && c.hits.iter().any(|hit| {
                    hit.r.has(h.anchor.center())
                        && hit.key.strip_prefix("block:").and_then(|s| s.parse().ok()) == Some(h.id)
                })
            {
                self.quick.hover = Some(h);
                return Some((h.anchor, h.id));
            }
        }
        if busy || c.output_hover.is_some() {
            return None;
        }
        let hit = c.find(self.at)?;
        let (anchor, id) = if hit.key == "quick:toggle" {
            c.quick_anchor?
        } else {
            (hit.r, hit.key.strip_prefix("block:")?.parse().ok()?)
        };
        if anchor.w <= 12. || anchor.h <= 12. {
            return None;
        }
        let n = self.visible_root()?.find(id)?;
        if !crate::inline::needs_float(n, anchor, self.inline) {
            return None;
        }
        let same = previous.filter(|h| h.id == id && h.anchor.has(anchor.center()));
        let since = same.map_or(self.time, |h| h.since);
        self.quick.hover = Some(Hover { anchor, id, since });
        if self.time - since < DWELL {
            return None;
        }
        if self.quick.bounds.is_none() {
            self.quick.window.offset = 0.;
            self.quick.opened = self.time;
        }
        Some((anchor, id))
    }

    pub fn paint_quick(&mut self, c: &mut Canvas) {
        let target = if self.quick.enabled {
            c.quick_anchor
        } else {
            self.hover_quick(c)
        };
        self.quick.bounds = None;
        if self.selector.is_some()
            || self.picker.is_some()
            || self.field.as_ref().is_some_and(|f| f.color.is_some())
            || (self.field.is_some() && crate::phone::compact(self.size))
            || self.drag.as_ref().is_some_and(|d| {
                d.moved
                    && (d.key.starts_with("block:")
                        || d.key.starts_with("add:")
                        || d.key.starts_with("pane:"))
            })
        {
            return;
        }
        let Some((anchor, id)) = target else {
            return;
        };
        let Some(n) = self
            .doc
            .visible_root(self.inline_drivers)
            .and_then(|root| root.find(id))
        else {
            return;
        };
        if self.quick.id != id {
            self.quick.id = id;
            self.quick.window.offset = 0.;
            self.quick.opened = self.time;
        }
        let width = (self.size.x - 20.).min(346.);
        let count = crate::inline::row_count(n, width);
        if count == 0 || width < 210. {
            return;
        }
        let capacity =
            QuickEdit::capacity(self.size.y).max(if crate::inline::has_range(n) { 2 } else { 1 });
        self.quick.window.layout(count, capacity, 35.);
        let window = self.quick.window;
        let rows = count.min(capacity);
        let pagebar = window.limit() > 0.;
        let editing = self.field.is_some() && self.focus.starts_with(&format!("inline:{id}:"));
        // Only offer a palette when it has one unambiguous destination.
        let mut colors = n.properties.iter().filter(|(key, v)| {
            select_block::active(n, key) && !n.drivers.contains_key(*key)
                && v.as_str()
                    .is_some_and(|s| s.starts_with('#') && scenic::color(s).is_ok())
        });
        let palette = colors
            .next()
            .filter(|_| colors.next().is_none() && !editing && !pagebar);
        let h = 92. + 35. * rows as f32 + if palette.is_some() { 11. } else { 0. };
        let b = position(self.size, anchor, p(width, h), &c.hits);
        self.quick.bounds = Some(b);
        let alpha = if self.reduced {
            1.
        } else {
            ((self.time - self.quick.opened) / FADE).clamp(0., 1.)
        };
        if alpha < 1. {
            c.ops.push(Shape::Fade(b.inset(-20.), alpha, P::ZERO))
        }
        let a = anchor
            .center()
            .clamp(b.at() + P::splat(10.), b.end() - P::splat(10.));
        let z = a.clamp(anchor.at(), anchor.end());
        c.line(z, a, 1.6, MINT);
        c.dot(z, 3., MINT);
        c.fill(b.shift(p(0., 5.)).inset(-2.), 13., 0x080e17);
        c.outline(b, 11., 0x192332, 0x538a84);
        c.hit(b, "body", "Quick edit");
        c.clip(b);
        let tint = crate::block::theme(&n.behavior).1;
        crate::block::chip(c, b.at() + p(12., 10.), &n.behavior, 28.);
        let swap_w = if b.w >= 300. { 94. } else { 32. };
        let swap = b.part(b.w - 44. - swap_w, 8., swap_w, 31.);
        c.action(
            swap,
            format!("quickexchange:{id}"),
            "convert",
            "Exchange",
            MINT,
        );
        c.heading(
            b.at() + p(49., 14.),
            short(&title(&n.behavior), ((b.w - 100. - swap_w) / 8.6) as usize),
            16.,
            WHITE,
        );
        let close = b.part(b.w - 40., 8., 31., 31.);
        if close.has(c.at) {
            c.fill(close, 6., HOVER)
        }
        c.icon(close.at() + p(7., 7.), "x", 17., DIM);
        c.hit(close, "quick:close", "Close quick edit");
        let viewport = b.part(0., 48., b.w, 35. * rows as f32);
        c.clip(viewport);
        let first_control = c.hits.len();
        self.parameter_rows(
            c,
            b.shift(p(0., -window.inset())),
            n,
            tint,
            window.range().len(),
            window.first(),
            true,
        );
        c.pop();
        window.thumb(c, viewport);
        if editing {
            let q = b.part(12., h - 39., width - 24., 28.);
            c.label(q.part(0., 0., q.w - 154., q.h), "Enter to apply", 11.7, DIM);
            c.btn(q.part(q.w - 149., 0., 72., 28.), "cancel", "Cancel", false);
            c.btn(q.part(q.w - 72., 0., 72., 28.), "done", "Apply", true);
        } else if pagebar {
            let q = b.part(12., h - 39., width - 24., 28.);
            c.label(
                q,
                &format!("{}–{} of {}", window.first() + 1, window.range().end, count),
                12.,
                DIM,
            );
            if window.offset > 0. {
                c.btn(
                    q.part(q.w - 150., 0., 81., 28.),
                    "quick:prev",
                    "Previous",
                    false,
                )
            }
            if window.offset < window.limit() {
                c.btn(q.part(q.w - 64., 0., 64., 28.), "quick:next", "Next", false)
            }
        } else if let Some((key, value)) = palette {
            let row = b.part(9., h - 48., width - 18., 40.);
            let w = row.w / SWATCH.len() as f32;
            for (i, color) in SWATCH.iter().enumerate() {
                let q = row.part(i as f32 * w, 0., w, row.h);
                let hex = format!("#{color:06x}");
                c.fill(q.inset(2.), 6., *color);
                if value.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&hex)) {
                    c.icon(q.center() - P::splat(9.), "check", 18., BG);
                }
                c.hit(
                    q,
                    format!("inline:{id}:swatch:{hex}:prop:{key}"),
                    format!("Set {key} to {hex}"),
                );
            }
        } else {
            let hint = width >= 280.
                && c.hits[first_control..]
                    .iter()
                    .any(|hit| hit.key.contains(":drive:"));
            let line = b.part(14., h - 38., width - 28., 27.);
            if hint {
                c.icon(line.at() + p(line.w - 88., 6.), "cable", 15., DIM);
                c.label(
                    line.part(line.w - 67., 0., 67., 27.),
                    "Add driver",
                    11.8,
                    DIM,
                );
            }
            c.label(
                line.part(0., 0., line.w - if hint { 94. } else { 0. }, 27.),
                if !hint
                    && c.hits[first_control..]
                        .iter()
                        .any(|hit| hit.key.contains(":rangebar:"))
                {
                    "From / To   ·   Drag carets or edit numbers"
                } else if self.touch_input {
                    "Drag or tap a value"
                } else {
                    "Drag or click a value"
                },
                11.8,
                DIM,
            );
        }
        c.pop();
        if alpha < 1. {
            c.ops.push(Shape::Pop)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_toggle_has_room_beside_a_color_and_exposure_controls() {
        let s = Studio::new();
        let n = scenic::new_node("Create.Color", 9).unwrap();
        assert_eq!(crate::inline::row_count(&n, 346.), 2);
        let mut c = Canvas::default();
        s.inline_rows(&mut c, rect(0., 0., 346., 138.), &n, MINT);
        let toggle = c
            .hits
            .iter()
            .find(|h| h.key == "inline:9:switch:prop:Dim by incoming value")
            .unwrap();
        let color = c
            .hits
            .iter()
            .find(|h| h.key == "inline:9:field:prop:Color")
            .unwrap();
        assert!(toggle.r.w >= 240. && toggle.r.y >= color.r.end().y);
    }
    #[test]
    fn mapping_rows_keep_the_rail_and_labels_together_at_each_width() {
        let s = Studio::new();
        let mut n = s.doc.node().unwrap().clone();
        for (i, key) in ["Minimum", "Maximum"].iter().enumerate() {
            n.drivers.insert(
                key.to_string(),
                scenic::new_node("Create.Value", 20 + i as u64).unwrap(),
            );
        }
        assert_eq!(crate::inline::mapping_row(&n, "Minimum"), 2);
        for width in [214., 274., 346., 520.] {
            let mut c = Canvas::default();
            s.parameter_rows(&mut c, rect(0., 0., width, 165.), &n, MINT, 2, 2, true);
            let bounds = |suffix: &str| c.hits.iter().find(|h| h.key.ends_with(suffix)).unwrap().r;
            let bar = bounds("rangebar:Minimum");
            let name = bounds("owner:3:Minimum");
            let lo = bounds("slider:min:Minimum");
            let hi = bounds("slider:max:Minimum");
            assert!(name.end().y <= bar.y);
            assert!(bar.w >= width * 0.38);
            assert!(lo.end().x <= bar.x && bar.end().x <= hi.x);
            assert!(lo.w >= 45. && lo.w == hi.w && hi.end().x <= width);
            assert!(!c.hits.iter().any(|h| h.key.ends_with("Maximum")));
        }
        assert!(!crate::inline::fits_first(&n, rect(0., 0., 340., 124.)));
        assert!(crate::inline::fits_first(&n, rect(0., 0., 340., 137.)));
    }
    #[test]
    fn hover_waits_for_intent_and_preserves_selection() {
        let mut s = Studio::new();
        let size = p(1440., 900.);
        s.frame(size);
        let target = s.canvas.hits.iter().find(|h| h.key == "block:5").unwrap().r;
        s.motion(target.center());
        s.frame(size);
        assert!(s.quick.bounds.is_none());
        s.time += DWELL + 0.01;
        s.frame(size);
        let b = s.quick.bounds.unwrap();
        assert_eq!(s.doc.selection, 3);
        assert!(s.undo.is_empty());
        let edge = b.center().clamp(target.at(), target.end());
        s.motion((edge + edge.clamp(b.at(), b.end())) * 0.5);
        s.frame(size);
        assert!(s.quick.bounds.is_some());
        s.motion(b.center());
        s.frame(size);
        assert!(s.quick.bounds.is_some());
        s.motion(p(0., 0.));
        s.frame(size);
        assert!(s.quick.bounds.is_none());
    }

    #[test]
    fn dismissed_hover_stays_closed_and_touch_never_arms_it() {
        let mut s = Studio::new();
        let size = p(1440., 900.);
        s.frame(size);
        let at = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "quick:toggle")
            .unwrap()
            .r
            .center();
        s.motion(at);
        s.frame(size);
        s.time += DWELL + 0.01;
        s.frame(size);
        assert!(s.quick.bounds.is_some());
        s.key("escape", false);
        for _ in 0..2 {
            s.time += DWELL + 0.01;
            s.frame(size);
            assert!(s.quick.bounds.is_none());
        }
        s.touch_input = true;
        s.motion(
            s.canvas
                .hits
                .iter()
                .find(|h| h.key == "block:5")
                .unwrap()
                .r
                .center(),
        );
        s.frame(size);
        assert!(s.quick.hover.is_none());
    }

    #[test]
    fn quick_editor_avoids_selection_and_screen_edges() {
        for screen in [p(1440., 900.), p(720., 540.), p(480., 410.)] {
            for x in [10., screen.x * 0.5 - 102., screen.x - 214.] {
                for y in [10., screen.y - 90.] {
                    let a = rect(x, y, 204., 80.);
                    let b = position(screen, a, p(346., 128.), &[]);
                    assert!(
                        b.x >= 10. && b.y >= 10. && b.end().cmple(screen - P::splat(10.)).all()
                    );
                    assert_eq!(b.crop(a).w * b.crop(a).h, 0.);
                }
            }
        }
    }
}
