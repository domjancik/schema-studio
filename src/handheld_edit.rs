//! One-handed structural editing. Proposals never replace the authored tree.
use super::*;

pub(super) struct Panel {
    revision: u64,
    page: Page,
}

enum Page {
    Menu,
    Remove,
    Driver {
        key: String,
        source: Option<u64>,
        confirm: bool,
    },
    Move(Box<Move>),
}

struct Move {
    one: bool,
    slots: Vec<Slot>,
    index: usize,
    preview: Option<Node>,
    caption: String,
}

// Unfold only ancestors of the moved Block. The preview uses a private fold set.
pub(crate) fn reveal(n: &Node, id: u64, folded: &mut BTreeSet<u64>) -> bool {
    if n.id == id {
        return true;
    }
    if n.children
        .iter()
        .chain(n.drivers.values())
        .any(|c| reveal(c, id, folded))
    {
        folded.remove(&n.id);
        return true;
    }
    false
}

fn parent(n: &Node, id: u64) -> Option<(&Node, usize)> {
    n.children
        .iter()
        .position(|c| c.id == id)
        .map(|i| (n, i))
        .or_else(|| n.children.iter().find_map(|c| parent(c, id)))
}

// Enumerate only this property tree. Reordering neighbors comes first.
// Keep indices in the original tree, just like a drag to Doc::move_to.
fn placements(doc: &Doc, one: bool) -> Vec<Slot> {
    let mut slots = vec![];
    let (Some(root), Some(src)) = (doc.root(), doc.node()) else {
        return slots;
    };
    if root.id == src.id && (!one || src.children.len() != 1) {
        return slots;
    }
    let from = parent(root, src.id);
    if one && src.children.len() > 1 && from.is_some_and(|(p, _)| p.behavior == LOOK_MODIFIER) {
        return slots;
    }
    fn visit(n: &Node, src: &Node, one: bool, out: &mut Vec<Slot>) {
        if n.id == src.id && !one {
            return;
        }
        if n.id != src.id {
            let here = n.children.iter().position(|c| c.id == src.id);
            if n.behavior != LOOK_MODIFIER || n.children.is_empty() {
                for index in 0..=n.children.len() {
                    if (!one || src.children.is_empty())
                        && here.is_some_and(|i| i == index || i + 1 == index)
                    {
                        continue;
                    }
                    out.push(Slot {
                        owner: n.id,
                        index,
                        wrap: false,
                    });
                }
            }
            if (one || src.behavior != LOOK_MODIFIER || src.children.is_empty())
                && !(one && src.children.len() == 1 && src.children[0].id == n.id)
            {
                out.push(Slot {
                    owner: n.id,
                    index: 0,
                    wrap: true,
                });
            }
        }
        for c in &n.children {
            visit(c, src, one, out)
        }
    }
    visit(root, src, one, &mut slots);
    if let Some((owner, i)) = from {
        slots.sort_by_key(|s| {
            if s.owner == owner.id && !s.wrap {
                s.index.abs_diff(i + 1)
            } else {
                usize::MAX
            }
        });
    }
    slots
}

impl Move {
    fn new(doc: &Doc, one: bool, inline: bool) -> Result<Self, String> {
        let mut m = Self {
            one,
            slots: placements(doc, one),
            index: 0,
            preview: None,
            caption: String::new(),
        };
        m.show(doc, inline)?;
        Ok(m)
    }
    fn show(&mut self, doc: &Doc, inline: bool) -> Result<(), String> {
        self.preview = None;
        let Some(slot) = self.slots.get(self.index).copied() else {
            self.caption = "No other position in this tree".into();
            return Ok(());
        };
        let mut draft = doc.clone();
        draft.move_to(doc.selection, self.one, slot)?;
        let root = draft.root().ok_or("No stack")?;
        let dest = root.find(slot.owner).ok_or("Missing destination")?;
        let label = title(&dest.behavior);
        self.caption = if slot.wrap {
            format!("Wrap below {label}  #{}", dest.id)
        } else {
            let at = dest
                .children
                .iter()
                .position(|c| c.id == doc.selection)
                .ok_or("Missing input")?;
            format!("Input {} of {label}  #{}", at + 1, dest.id)
        };
        self.preview = draft.visible_root(inline).cloned();
        Ok(())
    }
}

impl Studio {
    pub(crate) fn editing_hand(&self) -> bool {
        self.dial.edit.is_some()
    }
    pub(crate) fn hand_preview(&self, pane: u32) -> Option<&Node> {
        let Page::Move(m) = &self.dial.edit.as_ref()?.page else {
            return None;
        };
        if self.view_scope(pane) != self.active {
            return None;
        }
        m.preview.as_ref()
    }
    pub(super) fn hand_driver(&self) -> Option<&str> {
        let field = self.hand_field()?;
        let n = self.doc.node()?;
        let k = &field.property;
        (field.kind != Kind::Case
            && (n.drivers.contains_key(k) || drivers::eligible(n, k, &prop(n, k))))
        .then_some(k)
    }

    pub(super) fn focus_property(&mut self, key: &str) {
        if let Some(field) = self.hand_fields().iter().find(|p| p.property == key) {
            self.dial.key = field.key.clone();
            self.focus.clear();
        }
    }

    fn show_hand_driver(&mut self) {
        let Some(key) = self.hand_driver() else {
            return;
        };
        let source = self
            .doc
            .node()
            .and_then(|n| n.drivers.get(key))
            .map(|d| d.id);
        self.dial.edit = Some(Panel {
            revision: self.serial,
            page: Page::Driver {
                key: key.into(),
                source,
                confirm: false,
            },
        });
    }

    fn driver_action(&mut self, k: &str) -> Result<(), String> {
        let Some(Panel {
            page:
                Page::Driver {
                    key,
                    source,
                    confirm,
                },
            ..
        }) = &mut self.dial.edit
        else {
            return Ok(());
        };
        let key = key.clone();
        match k {
            "edit-driver-choices" => {
                self.dial.edit = None;
                self.driver_choices(&key)?;
            }
            "edit-driver-cancel" => *confirm = false,
            "edit-driver-remove" if source.is_some() => *confirm = true,
            "edit-driver-detach" if *confirm => {
                self.dial.edit = None;
                self.action(&format!("undrive:{key}"));
                self.sync_dial();
                self.focus_property(&key);
            }
            "edit-driver-add" if source.is_none() => {
                self.edit(&format!("Attached driver · {key}"), |d| {
                    d.attach_driver(&key).map(|_| ())
                })?;
                self.sync_dial();
                self.show_hand_driver();
            }
            "edit-driver-open" if source.is_some() => {
                self.dial.edit = None;
                self.drive_parameter(&format!("prop:{key}"), None)?;
                self.sync_dial();
            }
            "edit-driver-reset" if source.is_some() => {
                self.dial.edit = None;
                self.action(&format!("clear:{key}"));
                self.sync_dial();
                self.focus_property(&key);
                self.show_hand_driver();
            }
            "edit-driver-min" | "edit-driver-max" if source.is_some() => {
                let endpoint = if k == "edit-driver-min" { "min" } else { "max" };
                self.choose_parameter(&format!("{endpoint}:{key}"))?;
                self.dial.edit = None;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn check_hand_edit(&mut self) {
        // Range drags and exact entry commit through the same controls as Inspector.
        // Keep the mapping open only while it still addresses the same driver.
        if let Some(panel) = &mut self.dial.edit
            && panel.revision != self.serial
            && let Page::Driver {
                key,
                source: Some(id),
                confirm: false,
            } = &panel.page
            && self
                .doc
                .node()
                .and_then(|n| n.drivers.get(key))
                .is_some_and(|d| d.id == *id)
        {
            panel.revision = self.serial;
        }
        if let Some(panel) = &self.dial.edit
            && (!self.dial.hand
                || panel.revision != self.serial
                || self.dial.anchor.as_ref() != Some(&self.dial_anchor())
                || self.desk.open)
        {
            // Exchange preserves identity but may replace every numeric field.
            if panel.revision != self.serial {
                self.dial.anchor = None;
            }
            self.dial.edit = None;
            self.dismiss_picker();
        }
    }
    pub(super) fn hand_action(&mut self, k: &str) -> Result<(), String> {
        self.check_hand_edit();
        if !self.dial.hand || self.picker.is_some() {
            return Ok(());
        }
        if k == "edit-driver" {
            self.show_quick(false);
            self.show_hand_driver();
            return Ok(());
        }
        if k.starts_with("edit-driver-") {
            return self.driver_action(k);
        }
        if k == "edit-start" && self.doc.node().is_none() {
            self.hand_action("edit")?;
            return self.hand_picker("input");
        }
        if k == "edit" {
            self.show_quick(false);
            self.dial.edit = Some(Panel {
                revision: self.serial,
                page: Page::Menu,
            });
            return Ok(());
        }
        let Some(panel) = &mut self.dial.edit else {
            return Ok(());
        };
        match k {
            "edit-params" => {
                self.dial.edit = None;
                self.script_parameters()?;
            }
            "edit-close" => self.dial.edit = None,
            "edit-back" => panel.page = Page::Menu,
            "edit-remove" if self.doc.node().is_some() => panel.page = Page::Remove,
            "edit-branch" | "edit-one" if matches!(panel.page, Page::Remove) => {
                self.dial.edit = None;
                self.action(if k == "edit-one" {
                    "remove:one"
                } else {
                    "remove"
                });
            }
            "edit-undo" | "edit-redo" | "edit-duplicate" | "edit-bypass" => {
                self.dial.edit = None;
                self.action(&k[5..]);
            }
            "edit-input" | "edit-wrap" | "edit-exchange" => self.hand_picker(&k[5..])?,
            "edit-move" | "edit-single" | "edit-whole" => {
                let one = k == "edit-single"
                    || (k == "edit-move"
                        && self.doc.root().is_some_and(|r| r.id == self.doc.selection));
                panel.page = Page::Move(Box::new(Move::new(&self.doc, one, self.inline_drivers)?));
            }
            "edit-prev" | "edit-next" => {
                let Page::Move(m) = &mut panel.page else {
                    return Ok(());
                };
                if let Some(i) = step(
                    m.index,
                    m.slots.len(),
                    if k == "edit-prev" { Previous } else { Next },
                    true,
                ) {
                    m.index = i;
                    m.show(&self.doc, self.inline_drivers)?;
                }
            }
            "edit-place" => {
                let Page::Move(m) = &panel.page else {
                    return Ok(());
                };
                if m.preview.is_none() {
                    return Ok(());
                }
                let slot = m.slots[m.index];
                let one = m.one;
                self.edit(if one { "Block moved" } else { "Branch moved" }, |d| {
                    d.move_to(d.selection, one, slot)
                })?;
                if let Some(root) = self.doc.root() {
                    reveal(root, self.doc.selection, &mut self.folded);
                }
                self.dial.edit = None;
            }
            _ => {}
        }
        self.sync_dial();
        Ok(())
    }
}

use super::grid::cell;
impl Studio {
    fn paint_hand_driver(&self, c: &mut Canvas, q: Box2, key: &str, confirm: bool) {
        let Some(n) = self.doc.node() else { return };
        let heading = cell(q, 0, 0, 1);
        c.icon(
            p(heading.x + 5., heading.center().y - 9.),
            "cable",
            18.,
            LILAC,
        );
        let live = n.drivers.contains_key(key) && !confirm;
        if live {
            let r = heading.part(heading.w - 94., 0., 90., heading.h);
            c.parameter(r, &self.driven_label(n, key), 14., MINT, true);
        }
        c.caption(
            heading.part(
                32.,
                0.,
                heading.w - if live { 130. } else { 35. },
                heading.h,
            ),
            &format!("Driver  ·  {key}"),
            15.,
            WHITE,
        );
        let row = |i| cell(q, i, 0, 1);
        let color = drivers::color_driver(n, key);
        let grouped = drivers::grouped(n, key);
        let choices = |c: &mut Canvas| {
            c.action(
                row(2),
                "dial:edit-driver-choices",
                "cable",
                if grouped {
                    "Components & recipes"
                } else {
                    "Driver recipes"
                },
                LILAC,
            )
        };
        let Some(driver) = n.drivers.get(key) else {
            c.caption(
                row(1),
                if color {
                    "Start with the current color."
                } else if grouped {
                    "Start with the current vector."
                } else {
                    "Start with an oscillator."
                },
                14.,
                WHITE,
            );
            if grouped || drivers::suggested(n, key) {
                choices(c)
            } else {
                c.caption(row(2), "Open the driver to edit or replace it.", 12., DIM);
            }
            c.action(
                row(3),
                "dial:edit-driver-add",
                "plus",
                if color {
                    "Add color driver"
                } else if grouped {
                    "Add vector driver"
                } else {
                    "Add oscillator"
                },
                MINT,
            );
            c.btn(row(4), "dial:edit-close", "Cancel", false);
            return;
        };
        let name = title(&driver.behavior);
        if confirm {
            c.caption(
                row(1),
                &format!("Remove {name} and its entire tree?"),
                14.,
                WHITE,
            );
            c.caption(
                row(2),
                &format!(
                    "Return to fallback  ·  {}",
                    drivers::driven_text(&prop(n, key))
                ),
                13.,
                DIM,
            );
            c.action(
                row(3),
                "dial:edit-driver-detach",
                "trash",
                "Remove driver",
                ROSE,
            );
            c.btn(row(4), "dial:edit-driver-cancel", "Keep driver", false);
            return;
        }
        c.action(
            row(1),
            "dial:edit-driver-open",
            "cable",
            &format!("Open  ·  {name}"),
            LILAC,
        );
        let mapped = n.driver_ranges.contains_key(key) && !grouped;
        if grouped {
            choices(c);
        } else {
            self.mapping_strip(c, row(2), n, key, false);
            if select_block::raw(n, key) {
                c.caption(row(3), "Unmapped values pass through unchanged.", 12., DIM);
            } else {
                c.action(
                    cell(q, 3, 0, 2),
                    "dial:edit-driver-min",
                    "sliders-horizontal",
                    "From",
                    WHITE,
                );
                c.action(
                    cell(q, 3, 1, 2),
                    "dial:edit-driver-max",
                    "sliders-horizontal",
                    "To",
                    WHITE,
                );
            }
        }
        let count = if grouped { 2 } else { 3 };
        c.action(
            cell(q, 4, 0, count),
            "dial:edit-driver-remove",
            "trash",
            "Remove",
            ROSE,
        );
        if mapped {
            c.btn(
                cell(q, 4, 1, 3),
                "dial:edit-driver-reset",
                if select_block::raw_default(n, key) {
                    "Use raw"
                } else {
                    "Reset range"
                },
                false,
            );
        } else if !grouped {
            c.caption(
                cell(q, 4, 1, 3).inset(5.),
                if select_block::raw(n, key) {
                    "Raw"
                } else {
                    "Default"
                },
                12.,
                DIM,
            );
        }
        c.action(
            cell(q, 4, count - 1, count),
            "dial:edit-close",
            "check",
            "Done",
            MINT,
        );
    }

    pub(super) fn paint_hand_edit(&self, c: &mut Canvas, q: Box2) {
        let Some(panel) = &self.dial.edit else { return };
        let node = self.doc.node();
        let heading = cell(q, 0, 0, 1);
        let banner = match &panel.page {
            Page::Driver { key, confirm, .. } => {
                return self.paint_hand_driver(c, q, key, *confirm);
            }
            Page::Menu => "Edit",
            Page::Move(_) => "Move",
            Page::Remove => "Remove",
        };
        let root = self.doc.root().is_some_and(|n| n.id == self.doc.selection);
        let count = node.map_or(0, |n| n.children.len());
        if let Some(n) = node {
            block::chip(c, p(q.x + 4., heading.center().y - 12.), &n.behavior, 24.);
            c.caption(
                heading.part(
                    37.,
                    0.,
                    q.w - if drivers::script(n) && matches!(panel.page, Page::Menu) {
                        132.
                    } else {
                        40.
                    },
                    heading.h,
                ),
                &format!("{banner}  ·  {}  #{}", title(&n.behavior), n.id),
                15.,
                WHITE,
            );
        } else {
            c.caption(
                heading,
                &format!("Layer {}  ·  Empty", self.doc.layer + 1),
                14.,
                WHITE,
            );
        }
        match &panel.page {
            Page::Driver { .. } => unreachable!(),
            Page::Menu => {
                if let Some(n) = node {
                    if drivers::script(n) {
                        c.action(
                            heading.part(q.w - 94., 0., 94., heading.h),
                            "dial:edit-params",
                            "sliders-horizontal",
                            "Params",
                            MINT,
                        );
                    }
                    if n.behavior != LOOK_MODIFIER || count == 0 {
                        c.action(
                            cell(q, 1, 0, 2),
                            "dial:edit-input",
                            "plus",
                            "Add input",
                            MINT,
                        );
                    } else {
                        c.caption(cell(q, 1, 0, 2), "Input full", 12., DIM);
                    }
                    c.action(
                        cell(q, 1, 1, 2),
                        "dial:edit-wrap",
                        "layers",
                        "Wrap below",
                        MINT,
                    );
                    c.action(
                        cell(q, 2, 0, 2),
                        "dial:edit-exchange",
                        "convert",
                        "Exchange",
                        WHITE,
                    );
                    if root
                        || parent(self.doc.root().unwrap(), n.id)
                            .is_some_and(|(p, _)| p.behavior == LOOK_MODIFIER)
                    {
                        c.action(
                            cell(q, 2, 1, 2),
                            "dial:edit-bypass",
                            "power",
                            if n.bypassed { "Enable" } else { "Bypass" },
                            WHITE,
                        );
                    } else {
                        c.action(
                            cell(q, 2, 1, 2),
                            "dial:edit-duplicate",
                            "copy-plus",
                            "Duplicate",
                            WHITE,
                        );
                    }
                    if !root || count == 1 {
                        c.action(
                            cell(q, 3, 0, 2),
                            "dial:edit-move",
                            "git-branch",
                            "Move",
                            WHITE,
                        );
                    } else {
                        c.caption(cell(q, 3, 0, 2), "Root fixed", 12., DIM);
                    }
                    c.action(
                        cell(q, 3, 1, 2),
                        "dial:edit-remove",
                        "trash",
                        "Remove…",
                        ROSE,
                    );
                } else {
                    c.action(
                        cell(q, 2, 0, 1),
                        "dial:edit-input",
                        "plus",
                        "Start Stack",
                        MINT,
                    );
                }
                for (i, key, icon, text, empty) in [
                    (0, "dial:edit-undo", "undo-2", "Undo", self.undo.is_empty()),
                    (1, "dial:edit-redo", "redo-2", "Redo", self.redo.is_empty()),
                ] {
                    let r = cell(q, 4, i, 3);
                    c.action(
                        r,
                        if empty { "dial:body" } else { key },
                        icon,
                        text,
                        if empty { DIM } else { WHITE },
                    );
                }
                c.action(cell(q, 4, 2, 3), "dial:edit-close", "check", "Done", MINT);
            }
            Page::Remove => {
                let hint = if root && !self.doc.route.is_empty() {
                    "Removing the branch disconnects the driver."
                } else if root {
                    "Removing the branch clears this layer."
                } else if count > 0 {
                    "Remove the Block or include its inputs."
                } else {
                    "Remove this Block and its drivers?"
                };
                c.caption(cell(q, 3, 0, 1), hint, 12., DIM);
                if count > 0
                    && (count == 1
                        || (!root
                            && parent(self.doc.root().unwrap(), self.doc.selection)
                                .is_none_or(|(p, _)| p.behavior != LOOK_MODIFIER)))
                {
                    c.action(
                        cell(q, 1, 0, 1),
                        "dial:edit-one",
                        "minus",
                        "Remove Block · keep inputs",
                        WHITE,
                    );
                }
                c.action(
                    cell(q, 2, 0, 1),
                    "dial:edit-branch",
                    "trash",
                    if count == 0 {
                        "Remove Block"
                    } else {
                        "Remove entire branch"
                    },
                    ROSE,
                );
                c.action(cell(q, 4, 0, 1), "dial:edit-back", "x", "Cancel", WHITE);
            }
            Page::Move(m) => {
                if count > 0 && !root {
                    c.btn(cell(q, 1, 0, 2), "dial:edit-whole", "Branch", !m.one);
                    c.btn(cell(q, 1, 1, 2), "dial:edit-single", "Block only", m.one);
                } else {
                    c.caption(
                        cell(q, 1, 0, 1),
                        if root {
                            "Move Block · promote its input"
                        } else {
                            "Preview · Place here applies the move"
                        },
                        12.,
                        DIM,
                    );
                }
                let r = cell(q, 2, 0, 1);
                let caption = if m.preview.is_some() {
                    format!("{} / {}   ·   {}", m.index + 1, m.slots.len(), m.caption)
                } else {
                    m.caption.clone()
                };
                c.caption(r, &caption, 13., MINT);
                if m.slots.len() > 1 {
                    let rail = r.part(1., r.h - 5., r.w - 2., 2.);
                    c.fill(rail, 1., EDGE);
                    c.fill(
                        rail.part(
                            0.,
                            0.,
                            rail.w * (m.index + 1) as f32 / m.slots.len() as f32,
                            2.,
                        ),
                        1.,
                        MINT,
                    );
                }
                if m.slots.len() > 1 {
                    for (col, key, label, dir) in [
                        (0, "dial:edit-prev", "Previous", -1.),
                        (1, "dial:edit-next", "Next", 1.),
                    ] {
                        let b = cell(q, 3, col, 2);
                        c.btn(b, key, label, false);
                        let point = b.center() + p(dir * (b.w * 0.5 - 14.), 0.);
                        for dy in [-4., 4.] {
                            c.line(point, point + p(-dir * 4., dy), 1.6, MINT)
                        }
                    }
                }
                c.action(cell(q, 4, 0, 2), "dial:edit-back", "x", "Cancel", WHITE);
                if m.preview.is_some() {
                    c.action(
                        cell(q, 4, 1, 2),
                        "dial:edit-place",
                        "check",
                        "Place here",
                        MINT,
                    );
                }
            }
        }
    }
}
