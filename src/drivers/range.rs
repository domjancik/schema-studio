//! Render the engine's driven property, independent of its editable fallback.
use super::*;
use crate::signals::Output;
use schema_rs::runtime::EngineSession;

pub(crate) fn capture(
    session: &EngineSession,
    project: &Project,
    fixture: &str,
    outputs: &mut BTreeMap<String, Output>,
) {
    fn visit(s: &EngineSession, f: &str, l: usize, n: &Node, out: &mut BTreeMap<String, Output>) {
        if !n.drivers.is_empty()
            && !n.bypassed
            && let Some(o) = out.get_mut(&format!("{l}/{}", n.id))
        {
            for k in n.drivers.keys() {
                if let Some(v) = s.driven_property(f, l, n.id, k) {
                    o.driven.insert(k.clone(), v.clone());
                }
            }
        }
        for child in n.children.iter().chain(n.drivers.values()) {
            visit(s, f, l, child, out)
        }
    }
    if outputs.is_empty() {
        return;
    }
    let layers = if fixture == DIR {
        &project.director
    } else if let Some(ls) = project.content.get(fixture) {
        ls
    } else {
        return;
    };
    for (l, layer) in layers.iter().enumerate() {
        if let Some(stack) = layer.as_ref().filter(|v| v.enabled) {
            visit(session, fixture, l, &stack.root, outputs)
        }
    }
}

pub(crate) fn driven_text(v: &Value) -> String {
    if let Some(x) = v.as_f64() {
        return block::compact_number(x);
    }
    if let Some(flag) = v.as_bool() {
        return if flag { "On".into() } else { "Off".into() };
    }
    if let Some(vector) = v
        .as_array()
        .filter(|a| a.len() == 3 && a.iter().all(Value::is_number))
    {
        return vector
            .iter()
            .map(driven_text)
            .collect::<Vec<_>>()
            .join(" · ");
    }
    if let Ok(color) = serde_json::from_value::<[f64; 4]>(v.clone()) {
        return format!("#{:06X}", crate::signals::rgb(&color));
    }
    v.as_str().unwrap_or("—").into()
}
fn at(r: Box2, [lo, hi]: [f64; 2], v: f64) -> f32 {
    r.x + 8. + (r.w - 16.).max(1.) * ((v - lo) / (hi - lo)).clamp(0., 1.) as f32
}
impl Studio {
    pub fn range_domain(n: &Node, k: &str) -> [f64; 2] {
        let [a, b] = n.driver_ranges.get(k).copied().unwrap_or([0., 1.]);
        let [lo, hi] = Self::property_range(&n.behavior, &format!("prop:{k}"), 0.);
        [lo.min(a).min(b), hi.max(a).max(b)]
    }
    pub fn nearest_caret(&self, n: &Node, k: &str, r: Box2, q: P) -> &'static str {
        let range = n.driver_ranges.get(k).copied().unwrap_or([0., 1.]);
        let bounds = Self::range_domain(n, k);
        let [a, b] = range.map(|x| at(r, bounds, x));
        let from = (q.x - a).abs();
        let to = (q.x - b).abs();
        let choose_from = if (from - to).abs() < 2. {
            q.y < r.center().y
        } else {
            from < to
        };
        if choose_from { "min" } else { "max" }
    }
    pub fn driven_label(&self, n: &Node, k: &str) -> String {
        self.output(n.id)
            .and_then(|o| o.driven.get(k))
            .map_or_else(|| "—".into(), driven_text)
    }
    pub fn mapping_header(&self, c: &mut Canvas, r: Box2, n: &Node, k: &str, inline: bool) {
        let right = if self.doc.fixture != DIR && !select_block::raw(n, k) {
            let area = r.part(r.w - 27., 0., 27., r.h);
            let exposed =
                self.exposed(n.id, &format!("min:{k}")) || self.exposed(n.id, &format!("max:{k}"));
            let key = if inline {
                format!("inline:{}:expose:range:{k}", n.id)
            } else {
                format!("expose:range:{k}")
            };
            if area.has(c.at) {
                c.fill(area, 5., HOVER)
            }
            c.icon(
                area.center() - P::splat(7.5),
                "looks",
                15.,
                if exposed || area.has(c.at) { MINT } else { DIM },
            );
            c.hit(area, key, "Expose range to Looks");
            if area.has(c.at) {
                c.port_hint = Some("Expose range to Looks".into())
            }
            r.w - 35.
        } else {
            r.w
        };
        let live = self.driven_label(n, k);
        let owner = r.part(0., 0., right, r.h);
        let num_w = 57f32.min(right * 0.43);
        let tag = if right >= 195. { 25. } else { 0. };
        let label_w = right - num_w - tag - 25.;
        let tone = if owner.has(c.at) { MINT } else { LILAC };
        c.icon(p(r.x + 1., r.center().y - 8.), "cable", 16., tone);
        c.caption(r.part(23., 0., label_w, r.h), k, 13., WHITE);
        if tag > 0. {
            c.caption(r.part(right - num_w - tag, 0., tag, r.h), "Live", 11.5, DIM);
        }
        c.parameter(
            r.part(right - num_w, 0., num_w, r.h),
            &live,
            13.5,
            MINT,
            true,
        );
        let key = if inline {
            format!("owner:{}:{k}", n.id)
        } else {
            format!("drive:{k}")
        };
        c.hit(owner, key, format!("Open {k} driver · Live {live}"));
        if owner.has(c.at)
            && let Some(source) = n.drivers.get(k)
        {
            c.port_hint = Some(format!("Open {}  ·  {k} driver", title(&source.behavior)))
        }
    }

    // The two values and the rail share a single surface. The end labels
    // keep their side even when the actual mapping is reversed.
    pub fn mapping_strip(&self, c: &mut Canvas, r: Box2, n: &Node, k: &str, inline: bool) {
        if select_block::raw(n, k) {
            let command = if k == "Value" {
                "mapvalue".into()
            } else {
                format!("mapvalue:{k}")
            };
            let action = if inline {
                format!("inline:{}:{command}", n.id)
            } else {
                command
            };
            c.caption(r.part(0., 0., r.w - 124., r.h), "Raw input", 12., MINT);
            c.action(
                r.part(r.w - 120., 0., 120., r.h),
                action,
                "sliders-horizontal",
                "Map range",
                WHITE,
            );
            return;
        }
        let (values, active) = self.displayed_range(c.scope, n, k);
        let wide = r.w >= 396.;
        let w = if wide {
            102.
        } else {
            (r.w * 0.20).clamp(47., 65.)
        };
        c.outline(
            r,
            6.,
            BG,
            if active.is_some() { 0x537779 } else { 0x38475b },
        );
        for (i, (tag, label)) in [("min", "From"), ("max", "To")].into_iter().enumerate() {
            let end = r.part((r.w - w) * i as f32, 0., w, r.h);
            let key = if inline {
                format!("inline:{}:slider:{tag}:{k}", n.id)
            } else {
                format!("field:{tag}:{k}")
            };
            let editing = self
                .field
                .as_ref()
                .filter(|_| inline && self.focus == key && self.active == c.scope);
            let text = block::compact_number(values[i]);
            let tone = if active == Some(i) || end.has(c.at) {
                MINT
            } else if i == 0 {
                LILAC
            } else {
                WHITE
            };
            if editing.is_some() || end.has(c.at) {
                c.fill(end.inset(1.), 5., HOVER)
            }
            let split = if i == 0 { end.end().x } else { end.x };
            c.line(p(split, r.y + 6.), p(split, r.end().y - 6.), 1., EDGE);
            if let Some(f) = editing {
                f.editor
                    .draw(c, end.part(5., 1., w - 10., r.h - 2.), &f.text, 12.5, "");
            } else {
                if wide {
                    c.caption(end.part(8., 0., 34., r.h), label, 11.5, DIM)
                }
                let width = if wide { 60. } else { w };
                c.parameter(
                    end.part(w - width + 2., 0., width - 10., r.h),
                    &text,
                    12.5,
                    tone,
                    true,
                );
            }
            c.hit(end, key, format!("{k} · {label} {text}"));
            if end.has(c.at) {
                c.port_hint = Some(format!("{label}  ·  {text}    /    Edit exact value"))
            }
        }
        self.range_bar(
            c,
            r.part(w + 2., 1., r.w - 2. * w - 4., r.h - 2.),
            n,
            k,
            inline,
        )
    }
    fn range_bar(&self, c: &mut Canvas, r: Box2, n: &Node, k: &str, inline: bool) {
        if r.w < 28. {
            return;
        }
        let domain = Self::range_domain(n, k);
        let (range, active) = self.displayed_range(c.scope, n, k);
        let [a, b] = range.map(|x| at(r, domain, x));
        let y = r.center().y;
        let hot = r.has(c.at);
        c.fill(r, 5., if hot { HOVER } else { BG });
        c.line(p(r.x + 7., y), p(r.end().x - 7., y), 3., EDGE);
        c.line(p(a, y), p(b, y), 3., LILAC);
        if let Some(val) = self.output(n.id).and_then(|o| o.driven.get(k))
            && let Some(v) = val
                .as_f64()
                .or_else(|| val.as_bool().map(|b| if b { 1. } else { 0. }))
        {
            let x = at(r, domain, v);
            c.dot(p(x, y), 4.6, BG);
            c.dot(p(x, y), 3.3, MINT);
        }
        // Keep identity even when endpoints coincide or reverse order.
        for (j, x, direction) in [(0, a, -1.), (1, b, 1.)] {
            let fg = if active == Some(j) {
                MINT
            } else if j == 0 {
                LILAC
            } else {
                WHITE
            };
            let tip = p(x, y + direction * 2.5);
            for sign in [-1., 1.] {
                c.line(tip, p(x + sign * 4., y + direction * 8.), 2.3, fg);
            }
        }
        let key = if inline {
            format!("inline:{}:rangebar:{k}", n.id)
        } else {
            format!("rangebar:{k}")
        };
        let label = format!(
            "{k}  ·  From {}  /  To {}  ·  Live {}",
            block::compact_number(range[0]),
            block::compact_number(range[1]),
            self.driven_label(n, k)
        );
        if hot {
            c.port_hint = Some(format!("{label}    /    Drag top for From, bottom for To"))
        }
        c.hit(r, key, label)
    }
}
