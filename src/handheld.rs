//! Studio adapter for the framework encoder and navigation actions.
//! This is transient view state. Values and history always belong to existing controls.
use crate::*;
#[path = "handheld_grid.rs"]
mod grid;
#[path = "handheld_params.rs"]
mod params;
use params::{Kind, Parameter};
#[path = "handheld_edit.rs"]
mod structure;
pub(crate) use structure::reveal;
#[cfg(test)]
#[path = "handheld_tests.rs"]
mod tests;
#[path = "encoder_view.rs"]
mod view;
use ui_core::interaction::{Step, tree_step_from};
use ui_core::precision::{Direction::*, Encoder, Intent, Scale, step};

#[derive(Default)]
pub(crate) struct Deck {
    open: bool,
    hand: bool,
    fine: bool,
    key: String,
    fields: Vec<Parameter>,
    revision: u64,
    anchor: Option<(String, usize, u64, u32, bool, usize)>,
    last_child: Option<u64>,
    edit: Option<structure::Panel>,
}
pub(crate) fn sheet(size: P, hand: bool) -> Box2 {
    let mobile = phone::compact(size);
    let bottom = if mobile && hand {
        phone::hand_nav(size)
    } else if mobile {
        phone::nav(size)
    } else {
        42.
    };
    let side = size.x >= 550. && size.y < 530.;
    let w = (size.x - 12.).min(if side {
        size.x * if hand { 0.54 } else { 0.48 }
    } else {
        412.
    });
    let max = if mobile && !side && hand {
        (size.y - bottom - 250.).max(212.)
    } else {
        size.y - bottom - 68.
    };
    // Leave the Stack visible above a deck that scales with the usable viewport.
    let cap = if hand && mobile && !side {
        (size.y * 0.5).round().clamp(294., 344.)
    } else if hand {
        344.
    } else {
        248.
    };
    let h = max.min(cap).max(1.);
    rect(
        if mobile && !side {
            (size.x - w) * 0.5
        } else {
            size.x - w - 6.
        },
        size.y - bottom - h - 5.,
        w,
        h,
    )
}
// VisualViewport can remain short for several frames after a text field closes.
// Suspend the deck until it fits again without discarding navigation or selection.
fn has_room(size: P) -> bool {
    size.x >= 290. && size.y >= 310.
}
pub fn workspace(q: Box2, size: P) -> Box2 {
    if !has_room(size) {
        return q;
    }
    let b = sheet(size, true);
    if size.x >= 550. && size.y < 530. {
        q.part(0., 0., b.x - q.x - 5., q.h)
    } else {
        q.part(0., 0., q.w, (b.y - q.y - 6.).max(1.))
    }
}
pub fn relative(r: Box2, at: P) -> [f64; 2] {
    ((at - r.center()) / (r.w * 0.5)).as_dvec2().to_array()
}
fn scale(k: &str, [min, max]: [f64; 2]) -> Scale {
    if k.starts_with("rgb:") {
        return Scale {
            min: 0.,
            max: if k.starts_with("rgb:Hue:") {
                359.
            } else {
                255.
            },
            quantum: 1.,
        };
    }
    let whole = matches!(
        k,
        "tx:fps" | "tx:universe" | "event:Index" | "op:Count" | "op:Universe" | "op:Address"
    ) || k.starts_with("probe:")
        || k.starts_with("dmx:");
    let quantum = if whole {
        1.
    } else if max - min < 0.1 {
        0.00001
    } else {
        0.001
    };
    Scale { min, max, quantum }
}
impl Studio {
    fn dial_anchor(&self) -> (String, usize, u64, u32, bool, usize) {
        (
            self.doc.fixture.clone(),
            self.doc.layer,
            self.doc.selection,
            self.active,
            self.desk.open,
            self.desk.tab as usize,
        )
    }
    pub fn close_dial(&mut self) {
        if self.editing_hand() {
            self.dismiss_picker();
        }
        self.dial = Deck::default();
        self.layout.phone.handheld = false;
    }
    pub fn sync_dial(&mut self) {
        self.check_hand_edit();
        if self.dial.open
            && (if self.dial.hand {
                self.desk.open
            } else {
                !has_room(self.size)
            })
        {
            self.close_dial();
        }
        self.layout.phone.handheld = self.dial.hand;
        if !self.dial.open {
            return;
        }
        let anchor = self.dial_anchor();
        if self.dial.anchor.as_ref() != Some(&anchor) {
            if self.drag.as_ref().is_some_and(|d| d.encoder.is_some()) {
                self.abort_drag()
            }
            if !self.dial.hand {
                self.close_dial();
                return;
            }
            self.dial.anchor = Some(anchor);
            self.refresh_parameters();
        } else if self.dial.hand && self.serial != self.dial.revision {
            self.refresh_parameters();
        }
    }
    fn refresh_parameters(&mut self) {
        self.dial.fields = self.parameters_for_dial(self.dial.hand);
        self.dial.revision = self.serial;
        if !self.dial.fields.iter().any(|p| p.key == self.dial.key) {
            self.dial.key = self
                .dial
                .fields
                .first()
                .map(|p| p.key.clone())
                .unwrap_or_default();
        }
    }
    pub fn wheel_rgb(&self, key: &str, new: Option<f64>) -> Option<(String, String, u16)> {
        let (component, k) = key.strip_prefix("rgb:")?.split_once(':')?;
        let property = format!("prop:{k}");
        let raw = self.read(&property);
        let before = raw.as_str()?;
        let rgb = color_input::parse(before).ok()?;
        if component == "Hue" {
            let mut hsv = color_input::to_hsv(rgb);
            let old = hsv[0].round() as u16 % 360;
            if let Some(h) = new {
                hsv[0] = h;
            }
            let after = color_input::hex(color_input::from_hsv(hsv));
            return Some((property, color_input::normalize(&after, before).ok()?, old));
        }
        let shift = match component {
            "Red" => 16,
            "Green" => 8,
            "Blue" => 0,
            _ => return None,
        };
        let old = ((rgb >> shift) & 255) as u8;
        let val = new.map_or(old, |x| x.round().clamp(0., 255.) as u8);
        let after = color_input::hex((rgb & !(255 << shift)) | ((val as u32) << shift));
        Some((
            property,
            color_input::normalize(&after, before).ok()?,
            old.into(),
        ))
    }
    pub fn dial_target(&self) -> Option<String> {
        if !self.dial.open || self.dial.anchor.as_ref() != Some(&self.dial_anchor()) {
            return None;
        }
        let k = &self.dial.key;
        if self.dial.hand {
            return self.hand_field().map(|p| p.key.clone());
        }
        if k.is_empty() || !self.read(k).is_number() {
            return None;
        }
        if matches!(k.split(':').next(), Some("prop" | "min" | "max" | "rgb"))
            && !self.dial.fields.iter().any(|p| p.key == *k)
        {
            return None;
        }
        Some(k.clone())
    }
    pub fn open_wheel(&mut self, k: &str) -> bool {
        if !self.read(k).is_number()
            || k.starts_with("sample:")
            || (k.starts_with("prop:")
                && !self.parameters_for_dial(false).iter().any(|p| p.key == k))
        {
            return false;
        }
        if !matches!(k.split(':').next(), Some("prop" | "min" | "max" | "rgb")) {
            self.dial.hand = false;
            self.layout.phone.handheld = false;
        }
        self.focus.clear();
        self.dial.open = true;
        self.dial.key = k.to_string();
        self.dial.fields = self.parameters_for_dial(self.dial.hand);
        self.dial.revision = self.serial;
        self.dial.anchor = Some(self.dial_anchor());
        true
    }
    pub fn start_turn(&self, k: &str, v: f64, b: [f64; 2], r: Box2, q: P) -> Option<Encoder> {
        Encoder::begin_swipe(
            self.wheel_scale(k, b),
            v,
            self.dial.fine && !k.starts_with("choice:"),
            relative(r, q),
        )
    }
    pub fn dial_key(&mut self, k: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        if !self.dial.open || ctrl || shift || alt || self.browser.editing {
            return false;
        }
        if self.editing_hand() {
            match k {
                "escape" => self.action("dial:edit-close"),
                "arrowleft" => self.action("dial:edit-prev"),
                "arrowright" => self.action("dial:edit-next"),
                "arrowup" | "arrowdown" | "-" | "=" | "," | "." => {}
                _ => return false,
            }
            return true;
        }
        let a = match k {
            "escape" => "close",
            "arrowleft" if self.dial.hand => "left",
            "arrowright" if self.dial.hand => "right",
            "arrowup" if self.dial.hand => "child",
            "arrowdown" if self.dial.hand => "parent",
            "arrowleft" | "arrowdown" | "-" => "minus",
            "arrowright" | "arrowup" | "=" => "plus",
            "," if !self.desk.open => "prev",
            "." if !self.desk.open => "next",
            _ => return false,
        };
        self.action(&format!("dial:{a}"));
        true
    }
    fn return_to_owner(&mut self) {
        if let Some((_, property)) = self.doc.route.last().cloned() {
            self.action("outer");
            self.sync_dial();
            self.focus_property(&property);
        }
    }
    pub fn dial_action(&mut self, a: &str) -> Result<(), String> {
        use Intent::*;
        let intent = Intent::parse(a);
        if intent == Some(Cancel) {
            self.close_dial();
            return Ok(());
        }
        if self.drag.is_some() {
            return Ok(());
        }
        if self.desk.open && !matches!(a, "exact" | "turn" | "minus" | "plus" | "fine" | "body") {
            return Err("Return to the editor to navigate Blocks".into());
        }
        match a {
            "body" => return Ok(()),
            "activate" => self.navigate_dial(Intent::Confirm)?,
            k if k == "edit" || k.starts_with("edit-") => return self.hand_action(k),
            "hand" | "wheel" => {
                if self.dial.open && self.dial.hand == (a == "hand") {
                    self.close_dial();
                    return Ok(());
                }
                self.show_quick(false);
                self.nav.keyboard = false;
                self.dial.open = true;
                self.dial.hand = a == "hand";
                if let Some(k) = self.focus.strip_prefix("slider:") {
                    self.dial.key = k.to_string()
                }
                self.refresh_parameters();
                self.focus.clear();
                self.dial.anchor = Some(self.dial_anchor());
                self.layout.phone.handheld = self.dial.hand;
            }
            "driver" => {
                let key = self.hand_field().map(|p| p.property.as_str()).unwrap_or("");
                if self.doc.node().is_some_and(|n| n.drivers.contains_key(key)) {
                    self.action(&format!("drive:{key}"));
                } else if !self.doc.route.is_empty() {
                    self.return_to_owner()
                }
            }
            "color" => {
                if let Some((key, _, _)) = self.wheel_rgb(&self.dial.key, None) {
                    self.action(&format!("field:{key}"))
                }
            }
            _ => self.navigate_dial(intent.ok_or("Unknown precision command")?)?,
        }
        self.sync_dial();
        Ok(())
    }
    pub(crate) fn jump_dial(&mut self, key: &str, id: &str) -> Result<(), String> {
        match key {
            "dial-fixture" if self.multi => {
                return Err("Finish multiple selection before switching fixtures".into());
            }
            "dial-fixture" if self.doc.fixture != id => self.action(&format!("fixturepick:{id}")),
            "dial-layer" if id != self.doc.layer.to_string() => self.action(&format!("layer:{id}")),
            _ => return Ok(()),
        }
        self.dial.last_child = None;
        self.sync_dial();
        Ok(())
    }
    fn navigate_dial(&mut self, intent: Intent) -> Result<(), String> {
        use Intent::*;
        match intent {
            Parent | Child | Across(_) => {
                let id = self.doc.selection;
                let movement = match intent {
                    Parent => Step::Parent,
                    Child => Step::Child,
                    Across(Previous) => Step::Previous,
                    _ => Step::Next,
                };
                if intent == Child {
                    self.folded.remove(&id);
                }
                let all = self.stack_order();
                if let Some(to) = tree_step_from(&all, id, movement, self.dial.last_child) {
                    if intent == Parent {
                        self.dial.last_child = Some(id)
                    }
                    self.action(&format!("block:{to}"));
                    self.focus = format!("block:{to}");
                    if !self.canvas.hits.iter().any(|h| h.key == self.focus) {
                        self.action("fit")
                    }
                } else if intent == Parent && !self.doc.route.is_empty() {
                    self.return_to_owner()
                }
            }
            Source(dir) => {
                let count = self.doc.project.fixtures.len();
                let index = self.doc.fixture_index().unwrap_or(count);
                let Some(to) = step(index, count + 1, dir, true) else {
                    return Ok(());
                };
                let fixture = self
                    .doc
                    .project
                    .fixtures
                    .get(to)
                    .map(|f| f.id.as_str())
                    .unwrap_or(DIR)
                    .to_owned();
                self.jump_dial("dial-fixture", &fixture)?;
            }
            Layer(dir) => {
                if let Some(i) = step(self.doc.layer, self.doc.layers().len(), dir, true) {
                    self.jump_dial("dial-layer", &i.to_string())?;
                }
            }
            Parameter(dir) => {
                if !self.dial.hand
                    && !matches!(
                        self.dial.key.split(':').next(),
                        Some("prop" | "min" | "max" | "rgb")
                    )
                {
                    return Ok(());
                }
                let fields = &self.dial.fields;
                let current = fields.iter().position(|p| p.key == self.dial.key);
                if let Some(i) = ui_core::interaction::next(fields.len(), current, dir == Previous)
                {
                    self.dial.key = fields[i].key.clone();
                    self.focus.clear();
                }
            }
            Fine => self.dial.fine = !self.dial.fine,
            Cancel => self.close_dial(),
            Confirm | Adjust(_) => {
                if self.adjust_field(if let Adjust(dir) = intent {
                    Some(dir)
                } else {
                    None
                })? {
                    return Ok(());
                }
                let key = self.dial_target().ok_or("Select a parameter first")?;
                if let Adjust(dir) = intent {
                    let x = self.read(&key).as_f64().ok_or("Invalid parameter")?;
                    let s = self.wheel_scale(&key, self.range(&key, x));
                    if s.valid() {
                        let next = s.nudge(x, dir, self.dial.fine);
                        if next != x {
                            self.write(&key, json!(next))?
                        }
                    }
                } else {
                    self.action(&format!("slider:{key}"));
                }
            }
        }
        Ok(())
    }
}
