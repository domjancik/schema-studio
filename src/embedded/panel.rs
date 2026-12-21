//! Compact composition using the host's one canvas, hit testing and field editor.
use super::*;
use ports::{Joint, Ports};
const FACE: f32 = 46.;
impl Host {
    pub(crate) fn present(
        &mut self,
        pane: u32,
        area: Box2,
        viewport: Box2,
        topic: &str,
        frame: u64,
        now: f64,
    ) {
        let Some(o) = self
            .open
            .as_mut()
            .filter(|o| o.pane == pane && o.topic == topic)
        else {
            return;
        };
        if area
            .part(
                0.,
                0.,
                area.w,
                stack_height(&o.workspace.session().stack.root) + 100.,
            )
            .intersects(viewport)
        {
            if let Err(e) = o.workspace.present(frame, now) {
                o.error = e;
                o.workspace.pause(true)
            }
        }
    }
    pub(crate) fn panel(&self, c: &mut Canvas, area: Box2, topic: &str, studio: &Studio) -> f32 {
        let width = area.w;
        let Some(o) = self
            .open
            .as_ref()
            .filter(|o| o.pane == c.pane && o.topic == topic)
        else {
            c.action(
                area.part(0., 0., width, 36.),
                format!("example:run:{}:{topic}", c.pane),
                "play",
                "Try live example",
                MINT,
            );
            return 36.;
        };
        let ws = &o.workspace;
        let s = ws.session();
        let id = ws.id();
        let act = |key: &str| format!("example:{id}:{key}");
        let mut y = 0.;
        let mut row = |h| {
            let q = area.part(0., y, width, h);
            y += h;
            q
        };
        let bar = row(39.);
        let left = width - 114.;
        c.dot(
            bar.at() + p(6., 15.),
            3.5,
            if ws.paused() { GOLD } else { MINT },
        );
        c.caption(
            bar.part(16., 0., left - 16., 31.),
            if ws.paused() {
                "Paused"
            } else if width > 248. {
                "Local · capture only"
            } else {
                "Local"
            },
            12.,
            if ws.paused() { GOLD } else { MINT },
        );
        for (i, (key, icon, label)) in [
            (
                "pause",
                if ws.paused() { "play" } else { "pause" },
                if ws.paused() { "Resume" } else { "Pause" },
            ),
            ("reset", "rotate-ccw", "Reset example"),
            ("stop", "x", "Close example"),
        ]
        .iter()
        .enumerate()
        {
            if *key == "pause" && !ws.continuous() {
                continue;
            }
            let b = bar.part(left + 39. * i as f32, 0., 34., 32.);
            c.action(b, act(key), icon, label, WHITE);
            if b.has(c.at) {
                c.port_hint = Some(label.to_string())
            }
        }
        if let Some(dest) = &o.review {
            let label = studio
                .doc
                .project
                .fixtures
                .iter()
                .find(|f| f.id == dest.fixture)
                .map_or("Director", |f| f.name.as_str());
            let target = studio
                .doc
                .node()
                .map_or("Empty layer".into(), |n| title(&n.behavior));
            c.section(row(27.), "plus", "Copy to project", "");
            c.caption(
                row(24.),
                &format!("{} · Layer {}", label, dest.layer + 1),
                12.5,
                WHITE,
            );
            if dest.matches(studio) && !studio.node.previewing() {
                let label = if dest.selection == 0 {
                    "Fill empty layer".into()
                } else {
                    format!("Add input to {target}")
                };
                c.action(row(36.), act("insert"), "plus", &label, MINT);
                row(5.);
                if studio.doc.layers().len() < 32 {
                    c.action(row(36.), act("layer"), "layers", "Add as new layer", WHITE);
                    row(5.);
                }
            } else {
                c.caption(row(30.), "Target changed · review again", 12., GOLD);
            }
            c.action(row(33.), act("cancel"), "x", "Cancel", WHITE);
            row(10.);
        }
        for panel in ws.panels() {
            match panel {
                Panel::Stack => {
                    let q = row(stack_height(&s.stack.root) + 18.);
                    c.outline(q, 8., BG, EDGE);
                    draw_tree(c, ws, &s.stack.root, q.inset(9.));
                    row(6.);
                }
                Panel::Output => {
                    let q = row(32.);
                    c.caption(q.part(0., 0., 68., 32.), "Output", 12., DIM);
                    let output = s.outputs.get(&s.stack.root.id);
                    if let Some(o) = output.filter(|o| o.value.is_some() || !o.extra.is_empty()) {
                        let strip = q.part(
                            65.,
                            8.,
                            q.w - 65. - if o.value.is_some() { 62. } else { 0. },
                            16.,
                        );
                        c.fill(strip, 3., BG);
                        o.compact(c, strip, MINT);
                        if let Some(v) = o.value {
                            c.parameter(
                                q.part(q.w - 62., 0., 62., 32.),
                                &format!("{v:.3}"),
                                12.5,
                                MINT,
                                false,
                            );
                        }
                        for signal in o.extra.iter().take(2) {
                            signal.row(c, row(24.))
                        }
                    } else {
                        c.right(q, "No signal", 12., DIM)
                    }
                    row(5.);
                }
                Panel::Inspector => {
                    let n = s.node();
                    let bar = row(37.);
                    c.caption(
                        bar.part(0., 0., width - 88., 30.),
                        &title(&n.behavior),
                        13.,
                        MINT,
                    );
                    c.action(
                        bar.part(width - 84., 0., 84., 30.),
                        act("bypass"),
                        "power",
                        if n.bypassed { "Enable" } else { "Bypass" },
                        if n.bypassed { GOLD } else { WHITE },
                    );
                    for (name, val) in &n.properties {
                        // This example demonstrates Crossfade with a pair of running inputs.
                        if n.behavior == select_block::SELECT && !matches!(name.as_str(),"Fader"|"Shape") { continue; }
                        if n.behavior == DIMMER && name == "Value" {
                            let driven = n.drivers.contains_key(name);
                            c.action(
                                row(33.),
                                act("driver"),
                                "audio-waveform",
                                if driven {
                                    "Use manual Value"
                                } else {
                                    "Drive Value"
                                },
                                if driven { LILAC } else { WHITE },
                            );
                            row(6.);
                            if let Some([lo, hi]) = n.driver_ranges.get(name) {
                                for (key, v) in [("Low", lo), ("High", hi)] {
                                    studio.value_row(
                                        c,
                                        row(56.),
                                        &format!("sample:{id}:{}:{key}", n.id),
                                        key,
                                        json!(v),
                                    )
                                }
                                continue;
                            }
                        }
                        let field = format!("{}:{name}", n.id);
                        let key = format!("sample:{id}:{field}");
                        if let Some(opts) = s.options(name).filter(|o| !o.is_empty()) {
                            let q = row(37.);
                            let x = q.w * 0.4;
                            c.caption(q.part(0., 0., x - 3., 31.), name, 12., WHITE);
                            let label = opts
                                .get(val.as_u64().unwrap_or_default() as usize)
                                .and_then(Value::as_str)
                                .unwrap_or("Next");
                            c.action(
                                q.part(x, 0., q.w - x, 31.),
                                act(&format!("next:{field}")),
                                "chevron-right",
                                label,
                                WHITE,
                            );
                        } else if let Some(color) = val.as_str().filter(|v| v.starts_with('#')) {
                            studio.value_row(c, row(32.), &key, name, val.clone());
                            let q = row(35.);
                            let step = width / SWATCH.len() as f32;
                            for (i, rgb) in SWATCH.iter().enumerate() {
                                let b = q.part(i as f32 * step, 0., step, 30.);
                                c.outline(
                                    b.inset(2.),
                                    5.,
                                    *rgb,
                                    if *rgb == col(color) || b.has(c.at) {
                                        WHITE
                                    } else {
                                        EDGE
                                    },
                                );
                                c.hit(
                                    b,
                                    format!("swatch:#{rgb:06x}:{key}"),
                                    format!("Choose #{rgb:06x}"),
                                )
                            }
                        } else if val.is_number() || val.is_boolean() {
                            studio.value_row(
                                c,
                                row(if val.is_boolean() { 35. } else { 56. }),
                                &key,
                                name,
                                val.clone(),
                            )
                        }
                    }
                    if n.properties.is_empty() {
                        c.caption(row(26.), "Select an input to change its value.", 12., DIM)
                    }
                }
            }
        }
        if !o.error.is_empty() {
            c.caption(row(30.), &o.error, 12., GOLD)
        }
        if o.review.is_none() {
            if studio.node.previewing() {
                c.caption(row(32.), "Insert after ending live preview", 12., GOLD);
            } else {
                c.action(
                    row(35.),
                    act("review"),
                    "plus",
                    "Insert into project…",
                    MINT,
                );
            }
        }
        y
    }
}
fn stack_height(n: &Node) -> f32 {
    FACE + n
        .children
        .iter()
        .chain(n.drivers.values())
        .map(stack_height)
        .fold(0., f32::max)
}
fn draw_tree(c: &mut Canvas, ws: &Mini, n: &Node, r: Box2) {
    let s = ws.session();
    let b = r.part(0., r.h - FACE, r.w, FACE);
    let selected = n.id == s.selected;
    let count = n.children.len() + n.drivers.len();
    let step = (r.w + 5.) / count.max(1) as f32;
    let tone = if selected {
        MINT
    } else if b.has(c.at) {
        WHITE
    } else {
        0x415164
    };
    c.outline(
        b.inset(0.6),
        6.,
        if n.bypassed {
            BASE
        } else if selected {
            0x193538
        } else {
            0x1b2636
        },
        tone,
    );
    for (i, child) in n.children.iter().chain(n.drivers.values()).enumerate() {
        let slot = r.part(i as f32 * step, 0., step - 5., r.h - FACE);
        draw_tree(c, ws, child, slot);
        let driver = i >= n.children.len();
        let joint = Joint::on(
            slot.part(0., slot.h - FACE, slot.w, FACE),
            Ports::for_node(child).output,
        );
        let active = if driver {
            Some(LILAC)
        } else if selected || child.id == s.selected {
            Some(MINT)
        } else {
            None
        };
        joint.rim(c, active);
        joint.stud(c, b.y, active)
    }
    let is_driver = s.stack.root.drivers.values().any(|d| d.id == n.id);
    let label = if is_driver && b.w > 154. {
        "Driver · Oscillator".to_string()
    } else if is_driver {
        "Driver".to_string()
    } else {
        title(&n.behavior)
    };
    let icon = if b.w >= 102. {
        block::chip(c, b.at() + p(7., 6.), &n.behavior, 22.);
        32.
    } else {
        6.
    };
    c.caption(
        b.part(icon, 4., b.w - icon - 6., 22.),
        &label,
        12.,
        if n.bypassed {
            GOLD
        } else if is_driver {
            LILAC
        } else {
            WHITE
        },
    );
    if let Some(o) = s.outputs.get(&n.id) {
        let rail = b.part(9., 30., b.w - 18., 5.);
        c.fill(rail, 2., BG);
        o.compact(c, rail, if is_driver { LILAC } else { MINT });
    }
    c.hit(
        b,
        format!("example:{}:select:{}", ws.id(), n.id),
        format!("Inspect {} in example", title(&n.behavior)),
    );
}
