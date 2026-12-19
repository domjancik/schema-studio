//! Initial placement only. Once created, a float belongs to the user's layout.
use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Launch {
    pub(crate) pane: u32,
    button: Box2,
    pub(crate) point: P,
}
impl Launch {
    pub fn new(pane: u32, button: Box2, point: P) -> Option<Self> {
        (pane != 0).then_some(Self {
            pane,
            button,
            point,
        })
    }
}

fn area(q: Box2) -> f32 {
    q.w * q.h
}

impl Layout {
    pub(crate) fn near_action(
        &self,
        size: P,
        desired: P,
        launch: Launch,
        preview: Option<Box2>,
    ) -> Option<Box2> {
        let tiles = self.tiles(size);
        let (_, panel) = *tiles.panes.iter().find(|(id, _)| *id == launch.pane)?;
        let root = self.float_root(launch.pane);
        let parent = root
            .and_then(|id| tiles.float_bounds.get(&id))
            .copied()
            .unwrap_or(panel);
        let button = launch.button;
        let point = launch.point;
        let low = p(10., 68.);
        let end = size - p(10., 33.);
        let mut wh = desired.min(end - low);
        let gap = 8.;
        // In a narrow desktop workspace, a centred trigger can leave less
        // than a full window on all four sides. Keep a usable control width.
        let room = (button.at() - low).max(end - button.end()) - P::splat(gap);
        if room.x < wh.x && room.y < wh.y && room.x >= 304. {
            wh.x = room.x.floor();
        }
        let high = (end - wh).max(low);
        // Align the first row of controls with the launch point. Try the
        // outer edges of the whole parent, including split floating groups.
        let row = point.y - 64.;
        let col = point.x - wh.x * 0.5;
        let mut best = None;
        let mut cost = f32::INFINITY;
        let mut consider = |x: f32, y: f32| {
            let a = p(x, y).round().clamp(low, high);
            let q = rect(a.x, a.y, wh.x, wh.y);
            let reach = point.distance(point.clamp(q.at() + p(22., 56.), q.end() - p(22., 18.)));
            let mut score = reach + 0.2 * (a.y - row).abs();
            // Prefer short trips to clear space. With a large parent or a
            // crowded desktop, overlap its body before obscuring the trigger.
            if area(q.crop(button)) > 0. {
                score += 10000.;
            }
            if area(q.crop(parent)) > 0. {
                score += 260. + 200. * area(q.crop(parent)) / area(q);
            }
            if let Some(stage) = preview
                && q.inset(-20.).has(stage.center())
            {
                score += 420.;
            }
            for (&id, &other) in &tiles.float_bounds {
                if Some(id) != root {
                    score += 450. * area(q.crop(other)) / area(q).min(area(other)).max(1.);
                }
            }
            if score < cost {
                best = Some(q);
                cost = score;
            }
        };
        for anchor in [parent, button] {
            consider(anchor.end().x + gap, row);
            consider(anchor.x - wh.x - gap, row);
            consider(col, anchor.end().y + gap);
            consider(col, anchor.y - wh.y - gap);
        }
        if let Some(stage) = preview {
            // Keep the focus of the live preview visible during LED authoring.
            consider(stage.center().x + 125., row);
            consider(stage.center().x - 125. - wh.x, row);
        }
        // Slide along an edge to get past another window or the Stage preview.
        for other in tiles.float_bounds.values().copied().chain(preview) {
            for x in [parent.end().x + gap, parent.x - wh.x - gap] {
                consider(x, other.y - wh.y - gap);
                consider(x, other.end().y + gap);
            }
            for y in [parent.end().y + gap, parent.y - wh.y - gap] {
                consider(other.x - wh.x - gap, y);
                consider(other.end().x + gap, y);
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_uses_the_action_not_the_pointer_and_global_opens_stay_global() {
        let mut s = Studio::new();
        s.frame(p(1920., 1080.));
        let launch = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "open:Fixture setup")
            .unwrap()
            .clone();
        let parent = s.layout.tiles(s.size).panes[0].1;
        s.at = p(1900., 980.);
        s.focus = launch.key;
        s.key("enter", false);
        let (_, q) = s.layout.floats[0];
        assert_eq!(q.x, parent.end().x + 8.);
        assert!(!q.has(launch.r.center()));
        assert!((q.y + 64. - launch.r.center().y).abs() < 3.);
        s.action("close:7");
        s.action("open:Fixture setup");
        assert_eq!(s.layout.floats[0].1.center(), s.size * 0.5);
        assert!(s.undo.is_empty());
    }

    #[test]
    fn duplicate_floating_list_and_split_parent_use_the_actual_source() {
        let mut s = Studio::new();
        s.layout.add("Fixtures", rect(1460., 260., 420., 620.));
        s.frame(p(1920., 1080.));
        let at = s
            .canvas
            .hits
            .iter()
            .find(|h| h.pane == 7 && h.key == "open:Fixture setup")
            .unwrap()
            .r
            .center();
        s.down(at, false);
        s.up(at);
        let (_, q) = s.layout.floats[1];
        assert_eq!(q.end().x, 1452.);
        assert_eq!(s.layout.floats[0].1.at(), p(1460., 260.));
        s.action("close:8");
        let child = s.layout.split_widget(7, 0, "Fixtures").unwrap();
        let b = rect(1510., 310., 68., 26.);
        let q = s
            .layout
            .near_action(
                s.size,
                p(426., 514.),
                Launch::new(child, b, b.center()).unwrap(),
                None,
            )
            .unwrap();
        assert_eq!(q.end().x, 1452.);
    }

    #[test]
    fn desktop_edges_and_full_width_parent_leave_the_trigger_reachable() {
        let mut layout = Layout::default();
        layout.maximized = Some(1);
        for size in [p(850., 600.), p(1175., 740.), p(3440., 1440.)] {
            for a in [p(20., 110.), size - p(98., 80.), size * 0.5] {
                let b = rect(a.x, a.y, 70., 28.);
                let q = layout
                    .near_action(
                        size,
                        p(450., 600.),
                        Launch::new(1, b, b.center()).unwrap(),
                        None,
                    )
                    .unwrap();
                assert!(q.x >= 10. && q.y >= 68. && q.end().cmple(size - p(10., 33.)).all());
                assert_eq!(area(q.crop(b)), 0.);
            }
        }
    }

    #[test]
    fn pixel_editor_keeps_the_stage_centre_visible_on_a_short_desktop() {
        let mut s = Studio::new();
        s.frame(p(1024., 650.));
        let button = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "led")
            .unwrap()
            .r
            .center();
        s.down(button, false);
        s.up(button);
        assert!(s.stage.w > 0.);
        let (_, q) = s.layout.floats[0];
        assert!(!q.has(button));
        assert!(!q.has(s.stage.center()));
    }
}
