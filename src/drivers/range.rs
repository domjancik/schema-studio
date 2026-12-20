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
    pub fn range_bar(&self, c: &mut Canvas, r: Box2, n: &Node, k: &str, inline: bool) {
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
