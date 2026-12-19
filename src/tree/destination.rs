//! A route readout attached to the visible root. It is never a graph node.
use super::*;
use crate::panel_kit::{blend, width};

struct Destination {
    icon: &'static str,
    name: String,
    detail: String,
    action: String,
    accent: u32,
    sample: Option<u32>,
}

fn patch(doc: &Doc, j: usize) -> Option<String> {
    let f = &doc.project.fixtures[j];
    let spans = schema_rs::output_patch::spans(&doc.project, f).ok()?;
    let a = spans.first()?;
    let b = spans.last()?;
    let mut text = format!("U{} · {:03}", a.universe, a.start + 1);
    if b.universe != a.universe {
        text.push_str(&format!(" – U{} · {:03}", b.universe, b.start + b.length));
    } else if a.length > 1 {
        text.push_str(&format!("–{:03}", b.start + b.length));
    }
    Some(text)
}

impl Studio {
    fn destination(&self) -> Option<Destination> {
        let doc = &self.doc;
        let stack = doc.stack()?;
        let mut dst = Destination {
            icon: "layers",
            name: format!("Layer {}", doc.layer + 1),
            detail: String::new(),
            action: "open:Layers".into(),
            accent: MINT,
            sample: None,
        };
        if !self.inline_drivers
            && let Some((id, key)) = doc.route.last()
        {
            let owner = stack.root.find(*id)?;
            dst.icon = "cable";
            dst.name = title(&owner.behavior);
            dst.detail = key.clone();
            dst.action = "outer".into();
            dst.accent = LILAC;
            if !stack.enabled || owner.bypassed {
                dst.detail.push_str(if !stack.enabled {
                    " · Disabled"
                } else {
                    " · Bypassed"
                });
                dst.accent = GOLD;
            }
        } else if !stack.enabled {
            dst.detail = "Disabled".into();
            dst.accent = GOLD;
        } else if doc.fixture == DIR {
            dst.name = "Director".into();
            dst.detail = format!("L{} · Scene", doc.layer + 1);
        } else if doc.layer > 0 {
            // A higher bank can be consumed by more than one stack. A driven
            // offset is not a fixed route and must not imply a DMX connection.
            let mut readers = Vec::new();
            let mut dynamic = false;
            for i in doc.layer.saturating_sub(crate::layers::reach())..doc.layer {
                if let Some(s) = doc.layers()[i].as_ref().filter(|s| s.enabled) {
                    let mut refs = BTreeSet::new();
                    crate::operator::routing::sources(&s.root, i, &mut refs, &mut dynamic);
                    if refs.contains(&doc.layer) {
                        readers.push(i);
                    }
                }
            }
            match readers.as_slice() {
                [] => {
                    dst.detail = if dynamic {
                        "Dynamic link possible"
                    } else {
                        "No layer link"
                    }
                    .into();
                    dst.accent = GOLD;
                }
                [i] => {
                    dst.name = format!("To L{}", i + 1);
                    dst.detail = doc.layers()[*i].as_ref()?.name.clone();
                    dst.action = format!("stacklayer:{i}");
                }
                _ => {
                    dst.name = "To layers".into();
                    dst.detail = readers
                        .iter()
                        .map(|i| format!("L{}", i + 1))
                        .collect::<Vec<_>>()
                        .join(" · ");
                }
            }
        } else {
            let j = doc.fixture_index()?;
            let f = &doc.project.fixtures[j];
            dst.name = if f.name.is_empty() {
                f.id.clone()
            } else {
                f.name.clone()
            };
            dst.icon = "lamp-ceiling";
            dst.action = "open:Fixture setup".into();
            dst.detail = match patch(doc, j) {
                Some(range) if !f.output.is_empty() => format!("{} · {range}", f.output),
                Some(range) => range,
                None => {
                    dst.accent = GOLD;
                    "No output".into()
                }
            };
            if self.debug || self.black {
                dst.accent = GOLD;
                dst.detail = format!(
                    "{} · {}",
                    if self.black {
                        "Blackout"
                    } else {
                        "Debug focus"
                    },
                    dst.detail
                );
            }
            if let Some([r, g, b]) = self
                .pose(j)
                .light
                .filter(|l| l.captured)
                .and_then(|l| l.rgb.first())
                .copied()
            {
                dst.sample = Some(u32::from_be_bytes([0, r, g, b]));
            }
        }
        Some(dst)
    }
    pub(crate) fn destination_action(&self) -> Option<String> {
        self.destination().map(|d| d.action)
    }
    pub(super) fn draw_destination(
        &self,
        c: &mut Canvas,
        area: Box2,
        body: Box2,
        root: &Node,
    ) -> Option<Box2> {
        let x = body.center().x;
        let y = body.end().y;
        let clip = c.clips.last().copied().unwrap_or(area);
        let compact =
            crate::phone::compact(self.size) || area.w < 500. || area.h < 300. || body.h < 54.;
        let room = (area.w - 16.).clamp(48., if shared_footer(area) { 180. } else { 360. });
        let touch = self.touch_input || crate::phone::compact(self.size);
        let h = if compact {
            (body.h * 0.28 + 6.).clamp(15., 28.)
        } else if touch {
            36.
        } else {
            30.
        };
        let tap_h = if touch { 36. } else { h.max(24.) };
        let gap = if compact {
            (body.h * 0.17).clamp(11., 16.)
        } else {
            16.
        };
        // Reject distant roots before computing patch labels. Keep geometry
        // anchored to the stack, even when only the connector is visible.
        let joint = Joint::on(body, Ports::for_node(root).output);
        let stud = clip.intersects(joint.stud_bounds());
        let arrow = clip.intersects(rect(x - 4.5, y, 9., gap));
        let badge = clip.intersects(rect(x - room * 0.5, y + gap, room, h));
        if !stud && !arrow && !badge {
            return None;
        }
        let d = self.destination()?;
        let name = width(&d.name, 12.5).min(145.);
        let detail = width(&d.detail, 12.).min(192.);
        let font = (h * 0.55).clamp(10., 12.);
        let available = body.w.min(body.h * 3.6).clamp(48., 232.).min(room);
        let full = width(&d.name, font) + width(&d.detail, font) + 48.;
        // At a distance keep the most useful label. The full route remains
        // available to assistive navigation and the destination action.
        let brief = if d.action == "open:Fixture setup" && d.accent != GOLD {
            &d.name
        } else {
            &d.detail
        };
        let show_both = full <= available;
        let w = if compact {
            if show_both {
                full
            } else {
                (width(brief, font) + 34.).clamp(48., available)
            }
        } else {
            (name + detail + 70.).clamp(145., 360.).min(room)
        };
        let left = x - w * 0.5;
        let q = rect(left, y + gap, w, h);
        let hit = rect(left, q.y, w, tap_h);
        let hot = hit.crop(clip).has(c.at) || c.focus == "destination";
        let edge = if hot {
            d.accent
        } else {
            blend(EDGE, d.accent, 42)
        };
        if stud {
            joint.stud(c, y, (self.doc.selection == root.id).then_some(MINT));
        }
        if arrow {
            let v = p(x, y + gap - 3.);
            c.line(p(x, y + 1.), v, 1.6, edge);
            for dx in [-3.5, 3.5] {
                c.line(v + p(dx, -3.5), v, 1.6, d.accent);
            }
        }
        if !clip.intersects(q) {
            return None;
        }
        c.outline(
            q,
            8.,
            blend(0x101925, d.accent, if hot { 14 } else { 5 }),
            edge,
        );
        let center = q.center().y;
        if compact {
            let at = p(left + 10., center);
            if w < 64. {
                if let Some(rgb) = d.sample {
                    c.dot(p(left + 16., center), 5., DIM);
                    c.dot(p(left + 16., center), 4., rgb);
                } else {
                    c.icon(p(left + 10., center - 6.), d.icon, 12., d.accent);
                }
            } else if let Some(rgb) = d.sample {
                c.dot(at, 4.8, DIM);
                c.dot(at, 3.8, rgb);
            } else {
                c.icon(at - P::splat(5.5), d.icon, 11., d.accent);
            }
            if show_both {
                let split = width(&d.name, font);
                c.caption(q.part(19., 0., split + 2., h), &d.name, font, WHITE);
                c.caption(
                    q.part(29. + split, 0., w - split - 42., h),
                    &d.detail,
                    font,
                    d.accent,
                );
            } else if w >= 64. {
                c.caption(q.part(19., 0., w - 32., h), brief, font, d.accent);
            }
            c.icon(p(q.end().x - 13., center - 5.), "chevron-right", 10., DIM);
        } else {
            if let Some(rgb) = d.sample {
                c.dot(p(left + 16., center), 6.5, DIM);
                c.dot(p(left + 16., center), 5.3, rgb);
            } else {
                c.icon(p(left + 9., center - 7.), d.icon, 14., d.accent);
            }
            let split = (w - 70. - detail).max((w - 70.) * 0.34).min(name);
            c.caption(q.part(30., 0., split + 3., h), &d.name, 12.5, WHITE);
            c.line(
                p(left + split + 39., center - 6.),
                p(left + split + 39., center + 6.),
                1.,
                edge,
            );
            c.caption(
                q.part(split + 48., 0., w - split - 68., h),
                &d.detail,
                12.,
                d.accent,
            );
            c.icon(
                p(q.end().x - 18., center - 6.),
                "chevron-right",
                12.,
                if hot { WHITE } else { DIM },
            );
        }
        let verb = match d.action.as_str() {
            "outer" => "Return to owner",
            "open:Fixture setup" => "Open fixture setup",
            "open:Layers" => "Open layers",
            _ => "Open receiving layer",
        };
        c.hit(
            hit,
            "destination",
            format!("{verb} · {} · {}", d.name, d.detail),
        );
        Some(q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_clips_at_each_edge_independently_of_the_root() {
        let mut s = Studio::new();
        s.size = p(1280., 800.);
        s.inline = false;
        let draw = |s: &mut Studio, pan: P| {
            s.tick += 1;
            s.pan = pan;
            let mut c = Canvas::default();
            s.tree(&mut c, rect(50., 40., 780., 550.), 4);
            c
        };
        let hit = |c: &Canvas, key: &str| c.hits.iter().find(|h| h.key == key).map(|h| h.r);
        for touch in [false, true] {
            s.touch_input = touch;
            let c = draw(&mut s, P::ZERO);
            let pane = hit(&c, "pan").unwrap();
            let q = hit(&c, "destination").unwrap();
            for (direction, distance) in [
                (-P::X, q.end().x - pane.x),
                (P::X, pane.end().x - q.x),
                (-P::Y, q.end().y - pane.y),
                (P::Y, pane.end().y - q.y),
            ] {
                for remain in [5., 1., -1.] {
                    let pan = direction * (distance - remain);
                    let c = draw(&mut s, pan);
                    let actual = hit(&c, "destination");
                    if remain < 0. {
                        assert!(actual.is_none());
                    } else {
                        let expected = q.shift(pan).crop(pane);
                        let actual = actual.unwrap();
                        assert!(actual.at().distance(expected.at()) < 0.01);
                        assert!(actual.size().distance(expected.size()) < 0.01);
                        if direction == -P::Y {
                            assert!(!c.hits.iter().any(|h| h.key.starts_with("block:")));
                        }
                    }
                }
            }
            s.action("outer");
        }
    }

    #[test]
    fn patch_uses_actual_pixel_footprint_and_universe_packing() {
        let mut doc = Doc::new(seed());
        doc.project.output.channels_per_universe = 510;
        let f = &mut doc.project.fixtures[0];
        f.address = 509;
        f.universe = 7;
        f.pixel_positions = vec![[0.; 3]; 3];
        assert_eq!(patch(&doc, 0).as_deref(), Some("U7 · 509 – U8 · 007"));
        doc.project.output.channels_per_universe = 512;
        assert_eq!(patch(&doc, 0).as_deref(), Some("U7 · 509 – U8 · 005"));
        doc.project.fixtures[0].output = "unknown".into();
        assert_eq!(patch(&doc, 0), None);
    }
    #[test]
    fn receiving_layer_is_clickable_and_bypassed_links_are_not_reported() {
        let mut s = Studio::new();
        let id = s.doc.fixture.clone();
        s.doc.switch(id.clone(), 0);
        s.doc.layers_mut()[1] = s.doc.stack().cloned();
        s.doc.use_source(1).unwrap();
        let link = s.doc.selection;
        s.doc.switch(id.clone(), 1);
        assert_eq!(s.destination().unwrap().action, "stacklayer:0");
        let project = s.doc.project.clone();
        s.action("destination");
        assert_eq!(s.doc.layer, 0);
        assert_eq!(s.doc.project, project);
        assert!(s.undo.is_empty());
        s.doc.root_mut().unwrap().find_mut(link).unwrap().bypassed = true;
        s.doc.switch(id, 1);
        assert_eq!(s.destination().unwrap().detail, "No layer link");
        s.doc.layers_mut()[1].as_mut().unwrap().enabled = false;
        assert_eq!(s.destination().unwrap().detail, "Disabled");
    }
    #[test]
    fn phone_stack_uses_footer_space_and_preserves_the_route_target() {
        let mut s = Studio::new();
        s.touch_input = true;
        for (w, h) in [(320., 568.), (390., 844.), (667., 375.), (844., 390.)] {
            s.zoom = 1.;
            s.frame(p(w, h));
            let hit = |key: &str| s.canvas.hits.iter().find(|a| a.key == key).unwrap().r;
            let area = hit("pan");
            let badge = hit("destination");
            assert!(badge.h >= 35.);
            if shared_footer(area) {
                assert!(badge.w <= 180.);
                assert!(badge.end().y > area.end().y - 34.);
                assert!((area.h - 68.) / 4. <= s.fit_scale * s.block_size().y + 0.1);
            }
        }
    }

    #[test]
    fn fit_leaves_the_socket_and_controls_clear_on_small_screens() {
        let mut s = Studio::new();
        s.touch_input = true;
        for size in [
            p(320., 568.),
            p(390., 844.),
            p(844., 390.),
            p(1280., 800.),
            p(1440., 900.),
        ] {
            s.frame(size);
            let dest = s
                .canvas
                .hits
                .iter()
                .find(|h| h.key == "destination")
                .unwrap();
            assert!(dest.label.contains("Amount"));
            assert!(dest.r.h >= 35.);
            for other in &s.canvas.hits {
                if other.key.starts_with("socket:")
                    || matches!(other.key.as_str(), "inline" | "fit" | "quick")
                {
                    let overlap = dest.r.crop(other.r);
                    assert!(
                        overlap.w <= 0. || overlap.h <= 0.,
                        "{} at {size:?}",
                        other.key
                    );
                }
            }
        }
    }
}
