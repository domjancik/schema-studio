//! Quick navigation and references into the engine's higher-layer banks.
use crate::*;
mod removal;
pub(crate) use removal::LayerChange;

pub const ABOVE: &str = "Create.Layer.Above";
pub(crate) fn reach() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| {
        scenic::catalog()
            .iter()
            .find(|b| b.key == ABOVE)
            .and_then(|b| b.info.get("options")?.get("Layer")?.as_array())
            .map_or(0, Vec::len)
    })
}
impl Doc {
    pub fn layer_choice(&self, offset: usize) -> String {
        let i = self.layer + 1 + offset;
        let name = match self.layers().get(i) {
            Some(Some(s)) if s.enabled => s.name.as_str(),
            Some(Some(_)) => "Disabled",
            Some(None) => "Empty",
            None => "Missing",
        };
        format!("L{}  ·  {name}", i + 1)
    }
}
#[derive(Clone)]
pub struct LayerSource {
    pub fixture: String,
    pub index: usize,
}
impl LayerSource {
    pub(crate) fn offset(&self, doc: &Doc) -> Result<usize, String> {
        if self.fixture != doc.fixture {
            return Err("Layers must belong to the same fixture".into());
        }
        let Some(source) = doc.layers().get(self.index).and_then(Option::as_ref) else {
            return Err(format!("L{} is empty", self.index + 1));
        };
        if !source.enabled {
            return Err(format!("Enable L{} before linking", self.index + 1));
        }
        if self.index > doc.layer + reach() {
            return Err(format!(
                "Layer above reaches only the next {} layers",
                reach()
            ));
        }
        // higher[0] is the next layer. Empty and disabled slots still count.
        self.index
            .checked_sub(doc.layer + 1)
            .ok_or_else(|| format!("L{} needs a higher-numbered source", doc.layer + 1))
    }
}
impl Target {
    pub fn apply_drag(
        &self,
        doc: &mut Doc,
        drivers: bool,
        add: Option<&str>,
        id: u64,
        single: bool,
        layer: Option<&LayerSource>,
    ) -> Result<(), String> {
        let Some(source) = layer else {
            return self.apply(doc, drivers, add, id, single);
        };
        let offset = source.offset(doc)?;
        if self.slot.wrap {
            return Err("Use an input or replace a Block".into());
        }
        let retarget = self.replace
            && doc
                .visible_root(drivers)
                .and_then(|r| r.find(self.slot.owner))
                .is_some_and(|n| n.behavior == ABOVE);
        if retarget {
            doc.drop_scope(drivers, None, self.slot.owner)?;
            doc.selection = self.slot.owner;
        } else {
            self.apply(doc, drivers, Some(ABOVE), 0, false)?;
        }
        let n = doc.selected().ok_or("Layer reference unavailable")?;
        if n.drivers.contains_key("Layer") {
            return Err("Layer offset has a driver".into());
        }
        n.properties.insert("Layer".into(), json!(offset));
        Ok(())
    }
}

pub fn source_number(n: &Node, layer: usize) -> Option<usize> {
    if n.behavior != ABOVE || n.drivers.contains_key("Layer") {
        return None;
    }
    let skip = prop(n, "Layer").as_f64()? as usize;
    skip.checked_add(layer + 2)
}

pub fn strip_height(body: Box2) -> f32 {
    if body.h < 163. || body.w < 156. {
        0.
    } else {
        38.
    }
}

impl Studio {
    pub fn layer_strip(&self, c: &mut Canvas, body: Box2, pane: u32) -> Box2 {
        let h = strip_height(body);
        if h == 0. {
            return body;
        }
        let r = body.part(0., 0., body.w, h);
        c.fill(r, 0., 0x101722);
        let layers = self.doc.layers();
        let n = layers.len().max(1);
        let current = self.doc.layer;
        let eye = body.w >= 284.;
        let mut end = r.w - 6.;
        if n < 32 {
            end -= 32.;
            c.action(
                r.part(end, 4., 32., 30.),
                "addlayer",
                "plus",
                "Add layer",
                MINT,
            );
            end -= 5.;
        }
        if body.w >= 202. && (layers.len() > 1 || self.doc.stack().is_some()) {
            end -= 32.;
            let verb = if layers.len() > 1 { "Remove" } else { "Clear" };
            c.action(
                r.part(end, 4., 32., 30.),
                "removelayer",
                "trash",
                &format!("{verb} layer L{}", current + 1),
                ROSE,
            );
            end -= 5.;
        }
        if body.w >= 242. && self.doc.stack().is_some() {
            let span = if body.w >= 665. { 90. } else { 32. };
            end -= span;
            let key = "applygroups";
            let q = r.part(end, 4., span, 30.);
            c.action(q, key, "workflow", "Groups", MINT);
            if let Some(hit) = c.hits.last_mut().filter(|hit| hit.key == key) {
                hit.label = format!("Apply L{} stack to groups", current + 1)
            }
            if q.has(c.at) {
                c.port_hint = Some("Apply stack to groups".into())
            }
            end -= 5.;
        }
        if eye {
            end -= 32.;
            if let Some(stack) = self.doc.stack() {
                let enabled = stack.enabled;
                c.action(
                    r.part(end, 4., 32., 30.),
                    "enable",
                    if enabled { "eye" } else { "eye-off" },
                    if enabled {
                        "Disable current layer"
                    } else {
                        "Enable current layer"
                    },
                    if enabled { MINT } else { GOLD },
                );
            } else {
                c.icon(r.at() + p(end + 8., 11.), "circle", 16., MUTED);
            }
            end -= 5.;
        }
        let mut start = 6.;
        if crate::phone::compact(self.size) && self.size.y < 500. && r.w >= 310. {
            // Landscape phones collapse the title bar into the layer strip.
            let width = if r.w >= 505. { 86. } else { 31. };
            self.director_button(c, r.part(start, 4., width, 30.));
            start += width + 5.;
        } else if r.w >= 505. {
            c.icon(r.at() + p(12., 11.), "layers", 16., DIM);
            c.caption(r.part(34., 0., 56., h), "LAYERS", 11., DIM);
            c.hit(r.part(4., 1., 80., 36.), "open:Layers", "Open Layers");
            start = 88.;
        }
        let min = if r.w >= 505. { 72. } else { 46. };
        let overflow = (end - start) < min * n as f32;
        if overflow {
            start += 33.;
            end -= 33.;
        }
        let count = (((end - start) / min).floor() as usize).clamp(1, n);
        let first = self
            .layer_pages
            .get(&pane)
            .copied()
            .unwrap_or_else(|| current.saturating_sub(count / 2))
            .min(n - count);
        let step = ((end - start) / count as f32).min(161.);
        if overflow {
            for (x, delta, sign, label) in [
                (
                    start - 33.,
                    first.saturating_sub(count),
                    "<",
                    "Previous layers",
                ),
                (end, (first + count).min(n - count), ">", "More layers"),
            ] {
                let q = r.part(x, 4., 30., 30.);
                if delta == first {
                    c.caption(q.part(10., 0., 19., 30.), sign, 14., MUTED);
                } else {
                    let key = format!("layerpage:{pane}:{delta}");
                    c.btn(q, key, sign, false);
                    if q.has(c.at) {
                        c.port_hint = Some(label.into());
                    }
                }
            }
        }
        for j in first..first + count {
            let b = r.part(start + (j - first) as f32 * step, 4., step - 4., 30.);
            let stack = layers.get(j).and_then(Option::as_ref);
            let selected = j == current;
            let on = stack.is_some_and(|s| s.enabled);
            let name = stack.map_or("Empty", |s| s.name.as_str());
            let hot = b.has(c.at);
            let tone = if selected {
                MINT
            } else if stack.is_some() && !on {
                GOLD
            } else if hot || on {
                WHITE
            } else {
                DIM
            };
            c.outline(
                b,
                6.,
                if selected {
                    0x1b3538
                } else if hot {
                    HOVER
                } else {
                    BASE
                },
                if selected {
                    0x448878
                } else if hot {
                    0x52637b
                } else {
                    EDGE
                },
            );
            let label = format!("L{}", j + 1);
            let offset = if j >= 9 { 34. } else { 27. };
            let compact = b.w < 72.;
            let left = if compact {
                (b.w - crate::panel_kit::width(&label, 12.)) / 2.
            } else {
                8.
            };
            c.caption(b.part(left, 0., b.w - left, 30.), &label, 12., tone);
            if !compact {
                let mut x = offset;
                if b.w > 116. {
                    if let Some(s) = stack {
                        block::chip(c, b.at() + p(x, 5.), &s.root.behavior, 20.);
                    } else {
                        c.icon(b.at() + p(x + 3., 8.), "circle", 14., MUTED);
                    }
                    x += 25.;
                }
                c.caption(
                    b.part(x, 0., b.w - x - 5., 30.),
                    name,
                    12.,
                    if on { WHITE } else { DIM },
                );
            }
            if selected {
                c.fill(b.part(7., b.h - 2., b.w - 14., 2.), 1., MINT);
            }
            let hint = if stack.is_none() {
                "Empty layer"
            } else if !on {
                "Disabled"
            } else if j > current + reach() {
                "Too far above the current layer"
            } else if j > current {
                "Drag onto the board to add Layer Above"
            } else {
                "Drag to a lower-numbered stack"
            };
            c.hit(
                b,
                format!("stacklayer:{j}"),
                format!("{label}  {name}  ·  {hint}"),
            );
            if hot {
                c.port_hint = Some(format!("{label}  /  {name}    ·    {hint}"));
            }
        }
        let rest = start + step * count as f32;
        if end - rest > 168.
            && layers
                .iter()
                .skip(current + 1)
                .take(reach())
                .flatten()
                .any(|s| s.enabled)
        {
            c.caption(
                r.part(rest + 7., 0., end - rest - 10., h),
                "Drag a layer onto the board",
                11.5,
                DIM,
            );
        }
        body.part(0., h, body.w, body.h - h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offset_matches_engine_and_counts_unoccupied_slots() {
        let mut doc = Doc::new(seed());
        let source = doc.layers()[0].clone();
        doc.layers_mut().resize(6, source.clone());
        doc.layers_mut()[1] = source.clone();
        doc.layers_mut()[1].as_mut().unwrap().enabled = false;
        assert_eq!(reach(), 4);
        let layer = |index| LayerSource {
            fixture: doc.fixture.clone(),
            index,
        };
        for i in [0, 1, 2, 5] {
            assert!(layer(i).offset(&doc).is_err());
        }
        assert_eq!(layer(4).offset(&doc).unwrap(), 3);
        let mut node = scenic::new_node(ABOVE, 1).unwrap();
        node.properties.insert("Layer".into(), json!(3));
        doc.set_root(Some(node)).unwrap();
        doc.validate().unwrap();
        doc.root_mut()
            .unwrap()
            .properties
            .insert("Layer".into(), json!(4));
        assert!(doc.validate().is_err());
    }

    #[test]
    fn drag_between_pinned_panes_only_references_same_fixture() {
        for same in [true, false] {
            let mut s = Studio::new();
            s.doc.layers_mut()[2] = s.doc.layers()[0].clone();
            s.action("stacklayer:2");
            s.action("compare:4");
            if !same {
                s.action("fixturepick:fixture-2");
            }
            s.action("stacklayer:1");
            let original = s.doc.project.clone();
            s.frame(p(1600., 960.));
            let center = |i, key: &str| {
                s.canvas
                    .hits
                    .iter()
                    .find(|h| h.pane == i && h.key == key)
                    .unwrap()
                    .r
                    .center()
            };
            let start = center(4, "stacklayer:2");
            let end = center(7, "pan");
            s.down(start, false);
            s.motion(end);
            assert_eq!(s.drag.as_ref().unwrap().preview.is_some(), same);
            s.up(end);
            if same {
                assert_eq!(s.doc.layer, 1);
                assert_eq!(s.doc.node().unwrap().properties["Layer"], 0);
                s.action("undo");
            }
            assert_eq!(s.doc.project, original);
            assert!(s.undo.is_empty());
        }
    }
}
