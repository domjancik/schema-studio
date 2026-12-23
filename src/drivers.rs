//! Driver trees are measured alongside inputs, never spliced into the child list.
use crate::*;
mod attach;
mod typed;
pub(crate) use typed::{components, grouped, parent, script, suggested};
// Legacy Group.XYZ pins refer to a scalar fallback in the new vector.
pub(crate) fn coordinate(n: &Node, k: &str) -> Option<usize> {
    if n.behavior != "Create.Position.Group.Bounds" || !k.starts_with("Coordinates.") {
        return None;
    }
    components(n, "Coordinates").position(|child| child == k)
}
pub(crate) fn property_write(n: &Node, k: &str, value: Value) -> (String, Value) {
    if let Some(i) = coordinate(n, k) {
        let mut vector = prop(n, "Coordinates");
        vector[i] = value;
        return ("Coordinates".into(), vector);
    }
    (k.into(), value)
}
mod range;
pub(crate) use attach::{color_driver, eligible};
pub(crate) use range::{capture, driven_text};

pub const GUTTER: f32 = 0.105;
pub const LINK: f32 = 0.64;
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub w: f32,
    pub h: f32,
    pub inputs: f32,
}
#[derive(Default)]
pub struct Grid(BTreeMap<u64, Span>);
impl Grid {
    pub fn new(root: &Node, fold: &BTreeSet<u64>, drivers: bool) -> Self {
        let mut grid = Self::default();
        grid.measure(root, fold, drivers);
        grid
    }
    fn measure(&mut self, n: &Node, fold: &BTreeSet<u64>, drivers: bool) -> Span {
        let mut w = 0f32;
        let mut h = 1f32;
        if !fold.contains(&n.id) {
            for child in &n.children {
                let s = self.measure(child, fold, drivers);
                w += s.w;
                h = h.max(1. + s.h);
            }
        }
        // Leave the normal input socket accessible even on an empty branch.
        let inputs = w.max(1.);
        w = inputs;
        if drivers {
            for branch in n.drivers.values() {
                let s = self.measure(branch, fold, true);
                w += GUTTER + s.w;
                h = h.max(1. + LINK + s.h);
            }
        }
        let span = Span { w, h, inputs };
        self.0.insert(n.id, span);
        span
    }
    pub fn span(&self, n: &Node) -> Span {
        self.0[&n.id]
    }
}

impl Doc {
    pub fn visible_root(&self, drivers: bool) -> Option<&Node> {
        if drivers {
            Some(&self.stack()?.root)
        } else {
            self.root()
        }
    }

    // Use the very same route for a preview and its eventual commit. A move
    // stays inside one property tree, so dragging cannot silently detach a driver.
    pub fn connect(
        &mut self,
        drivers: bool,
        add: Option<&str>,
        id: u64,
        single: bool,
        slot: Slot,
    ) -> Result<(), String> {
        self.drop_scope(drivers, add.is_none().then_some(id), slot.owner)?;
        if let Some(key) = add {
            let n = scenic::new_node(key, self.fresh())?;
            self.insert(n, slot)
        } else {
            self.move_to(id, single, slot)
        }
    }
    pub(crate) fn drop_scope(
        &mut self,
        drivers: bool,
        source: Option<u64>,
        owner: u64,
    ) -> Result<(), String> {
        if drivers && self.stack().is_some() {
            self.navigate(owner);
            if let Some(id) = source {
                let dest = self.route.clone();
                self.navigate(id);
                if self.route != dest {
                    return Err("Move within the same driver or stack".into());
                }
            }
        }
        Ok(())
    }
}

impl Studio {
    pub fn zoom_limit(&self) -> f32 {
        if self.inline_drivers || self.layout.square_blocks {
            2.5 / self.fit_scale.clamp(0.01, 1.)
        } else {
            2.5
        }
    }
    pub fn visible_root(&self) -> Option<&Node> {
        self.doc.visible_root(self.inline_drivers)
    }
    pub fn select_visible(&mut self, id: u64) {
        if self.inline_drivers {
            self.doc.navigate(id)
        } else {
            self.doc.selection = id
        }
    }
    pub fn drivers_button(&self, c: &mut Canvas, b: Box2) {
        let compact = b.w < 128.;
        let on = self.inline_drivers;
        let fg = if on { LILAC } else { DIM };
        c.outline(
            b,
            6.,
            if on { 0x30294b } else { 0x182333 },
            if b.has(c.at) {
                MINT
            } else if on {
                0x7967ab
            } else {
                EDGE
            },
        );
        c.icon(b.at() + p(8., 5.), "cable", 16., fg);
        if !compact {
            c.label(b.part(30., 0., 97., 26.), "Inline drivers", 12.3, fg)
        }
        c.hit(
            b,
            "drivers",
            if on {
                "Hide inline drivers"
            } else {
                "Show inline drivers"
            },
        );
        if b.has(c.at) {
            let key = self.bindings.hint("drivers");
            let label = "Show property drivers alongside the stack";
            c.port_hint = Some(if key.is_empty() {
                label.into()
            } else {
                format!("{key}    /    {label}")
            })
        }
    }

    // Slider previews go to the engine without changing the document. Read the
    // pending endpoint only in the view and Block that own this interaction.
    pub fn displayed_range(
        &self,
        scope: u32,
        owner: &Node,
        property: &str,
    ) -> ([f64; 2], Option<usize>) {
        let mut range = owner
            .driver_ranges
            .get(property)
            .copied()
            .unwrap_or([0., 1.]);
        if scope != self.active || self.doc.selection != owner.id {
            return (range, None);
        }
        let edit = if let Some(d) = self.drag.as_ref().filter(|d| d.moved) {
            d.key.strip_prefix("slider:").map(|key| (key, d.change))
        } else {
            self.field
                .as_ref()
                .and_then(|f| Some((f.key.as_str(), f.text.parse::<f64>().ok()?)))
        };
        if let Some((key, value)) = edit
            && value.is_finite()
            && let Some((op, k)) = key.split_once(':')
            && k == property
            && matches!(op, "min" | "max")
        {
            let index = usize::from(op == "max");
            range[index] = value;
            return (range, Some(index));
        }
        (range, None)
    }

    pub fn driver_link(
        &self,
        c: &mut Canvas,
        owner: &Node,
        property: &str,
        driver: &Node,
        top: Box2,
        base: Box2,
        owner_selection: Option<u32>,
    ) -> Option<Box2> {
        let at = p(top.center().x, top.end().y);
        let gap = base.y - at.y;
        if gap < 3. || at.x < base.x || at.x > base.end().x {
            return None;
        }
        let active = self
            .doc
            .route
            .iter()
            .any(|(id, k)| *id == owner.id && k == property);
        let z = (gap / 53.).clamp(0.48, 1.15);
        let half = (5.5 * z).min(gap * 0.16);
        let (range, editing) = self.displayed_range(c.scope, owner, property);
        let values = range.map(crate::block::compact_number);
        let color = color_driver(owner, property);
        let dormant = !select_block::active(owner, property);
        let range_label = if dormant {
            "Inactive".to_owned()
        } else if color {
            "First color".to_owned()
        } else if grouped(owner, property) {
            "Vector".to_owned()
        } else if select_block::raw(owner, property) {
            "Raw".to_owned()
        } else {
            format!("{} – {}", values[0], values[1])
        };
        let font = (gap * 0.34).clamp(8., 12.5);
        let h = (gap * 0.56).clamp(12., 26.).min(gap * 0.73);
        let available = top.w - 7.;
        let width = |s: &str| crate::panel_kit::width(s, font);
        let full = format!("{property}  ·  {range_label}");
        let text = if width(&full) + 13. <= available {
            full
        } else if dormant {
            range_label.clone()
        } else if let Some(i) = editing {
            if width(&range_label) + 13. <= available {
                range_label.clone()
            } else {
                format!("{} {}", if i == 0 { "From" } else { "To" }, values[i])
            }
        } else {
            property.to_owned()
        };
        let icon = (h - 4.).min(16.);
        let show_icon = h >= 15. && width(&text) + icon + 19. <= available;
        let pad = if show_icon { icon + 11. } else { 6. };
        let w = (width(&text) + pad + 8.).min(available);
        let b = rect(at.x - w * 0.5, at.y + (gap - h) * 0.5, w, h);
        let tone = if editing.is_some() || b.has(c.at) {
            MINT
        } else if dormant {
            DIM
        } else {
            LILAC
        };
        let end = p(at.x, base.y);
        crate::ports::Joint::on(top, crate::ports::Ports::for_node(driver).output).stud(
            c,
            at.y,
            owner_selection,
        );
        c.line(at, end, (2.4 * z).max(1.5), tone);
        for dir in [-1., 1.] {
            c.line(end + p(dir * half, -half), end, 2. * z, tone)
        }
        c.fill(rect(end.x - 10. * z, end.y, 20. * z, 2.), 1., tone);
        if w > 20. && h >= 8. {
            c.outline(
                b,
                6.,
                if active { 0x362e52 } else { 0x241f3b },
                if active || editing.is_some() || b.has(c.at) {
                    tone
                } else {
                    0x76639f
                },
            );
            if show_icon {
                c.icon(b.at() + p(6., (h - icon) * 0.5), "cable", icon, tone);
            }
            c.caption(
                b.part(pad, 0., w - pad - 3., h),
                &text,
                font,
                if editing.is_some() {
                    MINT
                } else if active {
                    WHITE
                } else {
                    tone
                },
            );
            if dormant {
                let hint = format!(
                    "{property} inactive · Change Mode on {}",
                    title(&owner.behavior)
                );
                let mode = select_block::mode_key(&owner.behavior);
                c.hit(b, format!("inline:{}:enum:{mode}", owner.id), hint.clone());
                if b.has(c.at) {
                    c.port_hint = Some(hint);
                }
                return Some(b);
            }
            c.hit(
                b,
                format!("mapping:{}:{property}", owner.id),
                format!(
                    "{} drives {property} on {} · {range_label}",
                    title(&driver.behavior),
                    title(&owner.behavior)
                ),
            );
            if b.has(c.at) {
                c.port_hint = Some(format!(
                    "{} → {}  /  {property}    ·    {range_label}    ·    {}",
                    title(&driver.behavior),
                    title(&owner.behavior),
                    if grouped(owner, property) {
                        "Open driver"
                    } else {
                        "Click to edit range"
                    }
                ))
            }
            return Some(b);
        }
        None
    }
}
