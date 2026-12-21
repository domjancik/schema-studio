//! A local Block library bound to a structural slot, independent of selection.
use crate::{
    drops::symbol,
    ports::{Joint, Ports},
    *,
};

impl Target {
    pub(crate) fn socket_key(&self) -> String {
        format!(
            "socket:{}:{}:{}:{}",
            self.pane,
            self.slot.owner,
            self.slot.index,
            u8::from(self.slot.wrap)
        )
    }
    fn caption(&self) -> String {
        if self.replace {
            "Exchange".into()
        } else if self.receiver.is_none() {
            "Start a stack".into()
        } else if self.slot.wrap {
            "Wrap below".into()
        } else {
            format!("Add input {}", self.slot.index + 1)
        }
    }
    fn color(&self) -> u32 {
        self.preview_color(false)
    }
    fn click_zone(&self, row_height: f32) -> Box2 {
        let at = self.connection;
        let half: f32 = if self.slot.wrap {
            22.
        } else if self.open {
            18.
        } else {
            12.
        };
        let y = if self.open {
            self.mark.y - 12.
        } else if self.slot.wrap {
            at.y - 17.
        } else {
            at.y - 12.
        };
        let half = half.min(self.zone.w * 0.48);
        let zone = rect(at.x - half, y, half * 2., at.y + 10. - y)
            .crop(self.area)
            .crop(self.zone);
        // The drag magnet has a minimum reach. At overview zoom it can
        // cover both adjacent signals. Keep taps on the seam itself.
        if self.slot.wrap {
            let reach = row_height * 0.30;
            zone.crop(rect(zone.x, at.y - reach, zone.w, reach * 2.))
        } else {
            zone
        }
    }
}

pub struct Picker {
    pub(crate) target: Target,
    pub filter: crate::browser::Filter,
    excluded: BTreeSet<&'static str>,
    keep: String,
    blocked: Option<String>,
    pub editor: crate::text_edit::Editor,
    choices: Vec<&'static str>,
    cursor: usize,
    window: crate::scroll::Rows,
    opened: f32,
    pub bounds: Box2,
}

impl Picker {
    fn new(target: Target, time: f32, filter: crate::browser::Filter) -> Self {
        let mut m = Self {
            target,
            excluded: Default::default(),
            keep: String::new(),
            blocked: None,
            editor: crate::text_edit::Editor::new(&filter.query, true),
            filter,
            choices: vec![],
            cursor: 0,
            window: crate::scroll::Rows {
                capacity: 6,
                ..Default::default()
            },
            opened: time,
            bounds: Box2::default(),
        };
        m.filter();
        m
    }
    fn exchange(mut target: Target, time: f32, old: &Node) -> Self {
        target.receiver = Some(Ports::get(&old.behavior));
        let mut m = Self::new(target, time, Default::default());
        // The picker never offers to silently discard a property-owned tree.
        // Compute eligibility once per opening, outside the fuzzy search loop.
        m.excluded = m
            .choices
            .iter()
            .copied()
            .filter(|&key| {
                key == old.behavior
                    || (!old.drivers.is_empty()
                        && !scenic::new_node(key, old.id)
                            .is_ok_and(|n| old.drivers.keys().all(|k| Target::keeps_driver(&n, k))))
            })
            .collect();
        m.keep = if !old.drivers.is_empty() {
            "Keeps drivers and inputs  ·  New defaults"
        } else if !old.children.is_empty() {
            "Keeps inputs  ·  New defaults"
        } else {
            "Keeps connections  ·  New defaults"
        }
        .into();
        m.filter();
        if m.choices.is_empty() {
            m.blocked = Some(old.drivers.keys().cloned().collect::<Vec<_>>().join(", "));
        }
        m
    }
    pub(crate) fn current_key(&self) -> Option<&'static str> {
        self.choices.get(self.cursor).copied()
    }
    pub fn opening(&self, now: f32) -> bool {
        now - self.opened < 0.11
    }
    pub fn filter(&mut self) {
        self.choices = self.filter.matches(Some(&self.target));
        self.choices.retain(|k| !self.excluded.contains(k));
        self.cursor = 0;
        self.window
            .layout(self.choices.len(), self.window.capacity, 40.);
        self.window.offset = 0.;
    }
    pub fn append(&mut self, text: &str) {
        self.editor
            .replace(&mut self.filter.query, text, 96, false, false);
        self.filter()
    }
    pub fn scroll(&mut self, delta: f32) -> bool {
        self.window.scroll(delta, Some(&mut self.cursor))
    }
    fn step(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.choices.len().saturating_sub(1));
        self.window.reveal(self.cursor);
    }
    fn turn(&mut self, forward: bool) {
        self.window.page(forward);
        let n = self.window.capacity as isize;
        self.step(if forward { n } else { -n });
    }
}

impl Studio {
    pub fn connection_spots(&self, c: &mut Canvas, targets: &[Target]) {
        if self.drag.is_some() || self.field.is_some() || self.popup.is_some() {
            return;
        }
        let height = self.block_size().y * self.fit_scale * self.zoom;
        for t in targets.iter().filter(|t| !t.replace) {
            let zone = t.click_zone(height);
            let key = t.socket_key();
            let hot = zone.has(c.at);
            let empty = t.receiver.is_none();
            let near = height >= 21. && zone.inset(-36.).has(c.at);
            if self.picker.is_none() && (hot || near || empty || c.focus == key) {
                let z = if hot {
                    1.04
                } else if empty {
                    1.12
                } else {
                    0.78
                };
                let pt = if t.open { t.mark } else { t.connection };
                let z = f32::min(z, (zone.w / 21.).min(zone.h / 21.).max(0.44));
                symbol(c, pt, t.slot.wrap, t.color(), z, false);
                if hot {
                    let desc = t.caption();
                    c.port_hint = Some(match c.port_hint.take() {
                        Some(channel) => {
                            format!("{channel}    /    Click to {}", desc.to_lowercase())
                        }
                        None => format!("Click to {}", desc.to_lowercase()),
                    });
                }
            }
            c.hit(
                zone,
                key,
                format!("{} on Block {}", t.caption(), t.slot.owner),
            );
        }
    }

    // The thumb controls address a Block by identity even when its socket is
    // clipped or folded. Only pointer-opened pickers follow screen geometry.
    pub(crate) fn hand_picker(&mut self, action: &str) -> Result<(), String> {
        let pane = self.stack_pane().ok_or("Open Stack first")?;
        let n = self.doc.node();
        let wrap = action == "wrap";
        let replace = action == "exchange";
        let area = self.stack_area;
        let target = Target {
            pane,
            area,
            zone: area,
            mark: area.center(),
            connection: area.center(),
            slot: Slot {
                owner: self.doc.selection,
                index: if wrap || replace {
                    0
                } else {
                    n.map_or(0, |n| n.children.len())
                },
                wrap,
            },
            open: !wrap && !replace && n.is_none_or(|n| n.children.is_empty()),
            receiver: n.map(Ports::for_node),
            replace,
        };
        self.picker = Some(if replace {
            Picker::exchange(target, self.time, n.ok_or("Choose a Block")?)
        } else {
            Picker::new(target, self.time, std::mem::take(&mut self.last_pick))
        });
        self.refresh_sources();
        self.focus.clear();
        self.last_click.1.clear();
        Ok(())
    }

    pub fn open_exchange(&mut self, id: u64) -> Result<(), String> {
        let target = self
            .slots
            .iter()
            .filter(|t| t.replace && t.slot.owner == id && self.view_scope(t.pane) == self.active)
            .max_by_key(|t| (Some(t.pane) == self.quick.pane, t.area.has(self.at)))
            .ok_or("Bring the Block into view in Stack")?;
        let old = self
            .visible_root()
            .and_then(|root| root.find(id))
            .ok_or("Choose a Block")?;
        let menu = Picker::exchange(target.clone(), self.time, old);
        self.show_quick(false);
        self.dismiss_picker();
        self.picker = Some(menu);
        self.focus.clear();
        self.last_click.1.clear();
        Ok(())
    }

    pub fn open_picker(&mut self, key: &str) {
        let Some(t) = self
            .slots
            .iter()
            .find(|t| !t.replace && t.socket_key() == key)
        else {
            return;
        };
        let target = t.clone();
        self.dismiss_picker();
        self.picker = Some(Picker::new(
            target,
            self.time,
            std::mem::take(&mut self.last_pick),
        ));
        self.refresh_sources();
        self.focus.clear();
        self.last_click.1.clear();
    }

    pub fn dismiss_picker(&mut self) {
        self.nav.guide.peek = false;
        if let Some(m) = self.picker.take()
            && !m.target.replace
        {
            self.last_pick = m.filter;
        }
    }
    pub fn picker_action(&mut self, action: &str) -> Result<(), String> {
        let Some(m) = &mut self.picker else {
            return Ok(());
        };
        match action {
            "close" => self.dismiss_picker(),
            "inspect" if m.blocked.is_some() => {
                let id = m.target.slot.owner;
                self.dismiss_picker();
                self.select_visible(id);
                self.publish(false);
                if crate::phone::compact(self.size)
                    || !self.layout.tiles(self.size).panes.iter().any(|(pane, _)| {
                        self.layout.kind(*pane) == Some("Inspector")
                            && self.view_scope(*pane) == self.active
                    })
                {
                    self.show("Inspector");
                }
            }
            "search" | "body" => {}
            "clear" => {
                m.editor.all(&m.filter.query);
                m.append("")
            }
            "next" => m.turn(true),
            "prev" => m.turn(false),
            k if m.choices.contains(&k) => {
                let target = m.target.clone();
                let at = target.mark;
                let drivers = self.inline_drivers;
                let label = if target.replace {
                    "Block exchanged"
                } else {
                    "Block inserted"
                };
                let preset = select_block::preset(k, &m.filter.query);
                self.edit(label, |doc| {
                    target.apply(doc, drivers, Some(k), 0, false)?;
                    select_block::apply(doc, preset)
                })?;
                if target.replace {
                    self.traces
                        .remove(&format!("{}/{}", self.doc.layer, target.slot.owner));
                } else {
                    self.folded.remove(&target.slot.owner);
                }
                self.dismiss_picker();
                self.pulse = 0.4;
                self.flash_pos = at;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn picker_key(&mut self, k: &str, ctrl: bool, shift: bool) {
        let Some(m) = &mut self.picker else { return };
        if m.blocked.is_some() {
            match k {
                "escape" => self.dismiss_picker(),
                "enter" => self.action("pick:inspect"),
                _ => {}
            }
            return;
        }
        match k {
            "escape" => self.dismiss_picker(),
            "enter" => {
                if let Some(&key) = m.choices.get(m.cursor) {
                    self.action(&format!("pick:{key}"))
                }
            }
            "arrowdown" | "tab" => m.step(1),
            "arrowup" => m.step(-1),
            "pageup" => m.turn(false),
            "pagedown" => m.turn(true),
            _ => {
                if m.editor.key(&mut m.filter.query, k, ctrl, shift, 96, false) {
                    m.filter()
                }
            }
        }
    }

    pub fn paint_picker(&mut self, c: &mut Canvas) {
        let hand = self.editing_hand();
        let Some(m) = &mut self.picker else { return };
        if !hand {
            let Some(t) = self
                .slots
                .iter()
                .find(|t| t.address() == m.target.address())
            else {
                self.dismiss_picker();
                return;
            };
            m.target = t.clone();
        }
        let t = &m.target;
        let tone = t.color();
        let at = if t.replace { t.mark } else { t.connection };
        let extra = if t.replace { 19. } else { 0. };
        let anchor = rect(at.x - 13., at.y - 13., 26., 26.);
        let w = (self.size.x - 20.).min(338.);
        let capacity = (((self.size.y - 198. - extra) / 40.) as usize).clamp(1, 6);
        let resized = m.window.capacity != capacity;
        m.window.layout(m.choices.len(), capacity, 40.);
        if resized {
            m.window.reveal(m.cursor)
        }
        let visible = if m.choices.is_empty() {
            2
        } else {
            m.choices.len().min(capacity)
        };
        let height = |rows| {
            if m.blocked.is_some() {
                144.
            } else {
                174. + extra + 40. * rows as f32
            }
        };
        let h = height(visible);
        let full_height = height(capacity);
        // Prefer the side of the whole destination branch, including its stud.
        // When the parent spans the viewport, keep the socket itself clear.
        let owner = self
            .motions
            .get(&t.pane)
            .and_then(|v| v.position(t.slot.owner))
            .map(|r| r.crop(t.area));
        let bounds = owner.map_or(anchor, |r| {
            let left = r.x.min(anchor.x);
            rect(
                left,
                anchor.y,
                r.end().x.max(anchor.end().x) - left,
                anchor.h,
            )
        });
        let mut b = crate::quick::position(self.size, bounds, p(w, full_height), &c.hits);
        if b.crop(anchor).w * b.crop(anchor).h > 0. || (b.x - at.x).max(at.x - b.end().x) > 300. {
            b = crate::quick::position(self.size, anchor, p(w, full_height), &c.hits);
        }
        if hand {
            let deck = crate::handheld::sheet(self.size, true);
            b.x = (deck.center().x - w * 0.5).clamp(8., (self.size.x - w - 8.).max(8.));
            b.y = (deck.end().y - full_height).max(8.);
            c.hit(
                rect(0., 0., self.size.x, self.size.y),
                "pick:close",
                "Cancel Block picker",
            );
        }
        b.h = h;
        m.bounds = b;
        let a = at.clamp(b.at() + P::splat(12.), b.end() - P::splat(12.));
        let delta = a - at;
        // Keep other connectors clear of the leader on wide parents.
        if !hand && !t.replace && delta.length() < 65. {
            c.line(at, a, 1.6, tone);
        } else if let Some(r) = owner.filter(|_| !hand) {
            let x = if a.x < at.x { r.x } else { r.end().x };
            let end = p(x, at.y);
            if (end - a).length() < 46. {
                c.line(end, a, 1.6, tone);
            }
            for (corner, dir) in [
                (r.at(), P::ONE),
                (r.end(), -P::ONE),
                (p(r.x, r.end().y), p(1., -1.)),
                (p(r.end().x, r.y), p(-1., 1.)),
            ] {
                let z = corner + dir * 3.;
                c.line(z, z + dir * P::X * 10., 2., tone);
                c.line(z, z + dir * P::Y * 7., 2., tone);
            }
        }
        if !hand && !t.replace {
            symbol(c, at, t.slot.wrap, tone, 1.08, false);
        }
        let fade = if self.reduced {
            1.
        } else {
            ((self.time - m.opened) / 0.105).clamp(0., 1.)
        };
        if fade < 1. {
            c.ops.push(Shape::Fade(b.inset(-14.), fade, P::ZERO))
        }
        c.fill(b.shift(p(0., 5.)).inset(-2.), 13., 0x080e17);
        c.outline(
            b,
            11.,
            0x192332,
            if t.replace {
                0x547da5
            } else if t.slot.wrap {
                0x7867a1
            } else {
                0x538a84
            },
        );
        c.hit(b, "pick:body", "Block picker");
        c.clip(b);
        let name = self
            .doc
            .visible_root(self.inline_drivers)
            .and_then(|n| n.find(t.slot.owner))
            .map(|n| title(&n.behavior))
            .unwrap_or_default();
        let caption = if name.is_empty() {
            t.caption()
        } else {
            format!("{}  ·  {}", t.caption(), name)
        };
        c.heading(b.at() + p(14., 12.), short(&caption, 32), 15., tone);
        let close = b.part(w - 39., 6., 31., 31.);
        if close.has(c.at) {
            c.fill(close, 6., HOVER)
        }
        c.icon(close.at() + p(7., 7.), "x", 17., DIM);
        c.hit(close, "pick:close", "Close Block picker");
        if let Some(names) = &m.blocked {
            c.caption(
                b.part(14., 42., w - 28., 20.),
                "No other Block can keep this mapping.",
                13.,
                WHITE,
            );
            c.icon(b.at() + p(14., 66.), "cable", 15., LILAC);
            c.caption(b.part(36., 63., w - 49., 21.), names, 12., LILAC);
            c.action(
                b.part(13., 97., w - 26., 33.),
                "pick:inspect",
                "sliders-horizontal",
                "Review in Inspector",
                MINT,
            );
            c.pop();
            if fade < 1. {
                c.ops.push(Shape::Pop)
            }
            return;
        }
        if t.replace {
            c.caption(b.part(14., 33., w - 25., 18.), &m.keep, 12., DIM);
        }
        let field = b.part(12., 44. + extra, w - 24., 34.);
        c.outline(field, 7., BG, tone);
        c.icon(field.at() + p(10., 9.), "search", 16., DIM);
        c.hit(field, "pick:search", "Find a Block");
        m.editor.draw(
            c,
            field.part(32., 3., field.w - 65., 28.),
            &m.filter.query,
            13.,
            "Find a Block…",
        );
        if !m.filter.query.is_empty() {
            let clear = field.part(field.w - 31., 2., 29., 30.);
            c.icon(clear.at() + p(7., 8.), "x", 14., DIM);
            c.hit(clear, "pick:clear", "Clear search")
        }
        crate::browser::category_button(
            c,
            b.part(12., 84. + extra, w - 24., 29.),
            &m.filter,
            "pick:categories",
        );
        let viewport = b.part(0., 120. + extra, w, 40. * visible as f32);
        c.clip(viewport);
        if m.choices.is_empty() {
            c.heading(
                b.at() + p(19., 145. + extra),
                if t.replace {
                    "No compatible matches"
                } else {
                    m.filter.empty()
                },
                14.,
                WHITE,
            );
            c.text(
                b.at() + p(19., 169. + extra),
                "Try a shorter name or clear the search.",
                12.,
                DIM,
            );
        }
        for i in m.window.range() {
            let k = m.choices[i];
            let row = viewport.part(9., i as f32 * 40. - m.window.offset, w - 18., 39.);
            let ports = Ports::get(k);
            let warning = t.warning(ports).is_some();
            let hot = !self.touch_input && viewport.has(c.at) && row.has(c.at);
            if i == m.cursor || hot {
                c.fill(
                    row,
                    7.,
                    if hot {
                        0x314153
                    } else if t.replace {
                        0x233c55
                    } else if t.slot.wrap {
                        0x302b4d
                    } else {
                        0x203d3d
                    },
                );
                if i == m.cursor {
                    c.fill(row.part(1., 9., 3., 21.), 1.5, tone)
                }
            }
            block::chip(c, row.at() + p(9., 5.), k, 28.);
            c.heading(
                row.at() + p(45., 2.),
                short(
                    &select_block::result_title(k, &m.filter.query),
                    ((row.w - 174.) / 7.5) as usize,
                ),
                13.6,
                WHITE,
            );
            c.label(
                row.part(45., 19., row.w - 174., 16.),
                select_block::subtitle(k, &m.filter.query),
                10.9,
                DIM,
            );
            let col = if warning { GOLD } else { DIM };
            Joint::miniature(c, row.at() + p(row.w - 99., 23.), ports.output);
            c.label(
                row.part(row.w - 82., 0., 52., 39.),
                ports.output.name(),
                11.4,
                col,
            );
            if warning {
                c.bold(row.at() + p(row.w - 124., 11.), "!", 13., GOLD)
            }
            c.hit(
                row,
                format!("pick:{k}"),
                format!(
                    "{} {} ({k})",
                    if t.replace { "Exchange for" } else { "Insert" },
                    title(k)
                ),
            );
            self.browser
                .bookmark_button(c, row.part(row.w - 30., 0., 30., 39.), k, "pick");
        }
        c.pop();
        m.window.thumb(c, viewport);
        let foot = b.part(13., h - 44., w - 26., 33.);
        c.fill(foot.part(0., -4., foot.w, 1.), 0., EDGE);
        let count = m.choices.len();
        let range = m.window.range();
        let text = if m.window.limit() > 0. {
            format!("{}–{} of {}", range.start + 1, range.end, count)
        } else {
            format!("{} {}", count, if count == 1 { "Block" } else { "Blocks" })
        };
        c.caption(foot.part(1., 0., foot.w - 140., 33.), &text, 12., DIM);
        if m.window.limit() > 0. {
            if m.window.offset > 0. {
                c.btn(
                    foot.part(foot.w - 136., 2., 65., 29.),
                    "pick:prev",
                    "Prev",
                    false,
                )
            }
            if m.window.offset < m.window.limit() {
                c.btn(
                    foot.part(foot.w - 65., 2., 65., 29.),
                    "pick:next",
                    "Next",
                    false,
                )
            }
        } else if !crate::phone::compact(self.size) {
            c.label(
                foot.part(foot.w - 74., 0., 74., 33.),
                "Esc   Close",
                12.,
                DIM,
            )
        }
        c.pop();
        if fade < 1. {
            c.ops.push(Shape::Pop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn menu(wrap: bool) -> Picker {
        Picker::new(
            Target::on(
                1,
                rect(0., 0., 700., 470.),
                rect(180., 170., 220., 90.),
                220.,
                180.,
                Slot {
                    owner: 3,
                    index: 0,
                    wrap,
                },
                Ports::get("Modify.Value.MapTo"),
                !wrap,
            )
            .unwrap(),
            0.,
            Default::default(),
        )
    }
    #[test]
    fn shift_tab_reverses_tab_in_the_block_picker() {
        let mut s = Studio::new();
        s.picker = Some(menu(false));
        s.key("tab", false);
        assert_eq!(s.picker.as_ref().unwrap().cursor, 1);
        s.key_event("tab", false, true, false, false);
        assert_eq!(s.picker.as_ref().unwrap().cursor, 0);
        assert!(s.undo.is_empty());
    }
    #[test]
    fn ranked_choices_and_search_keep_the_entire_catalog_available() {
        let mut add = menu(false);
        assert_eq!(add.choices.len(), scenic::catalog().len());
        assert_eq!(add.choices[0], "Create.Value.LFO");
        add.append("solid color");
        assert_eq!(add.choices[0], "Create.Color");
        add.editor.all(&add.filter.query);
        add.append("oscillator");
        assert_eq!(add.choices[0], "Create.Value.LFO");
        let mut below = menu(true);
        assert_eq!(below.choices[0], "Modify.Value.MapTo");
        below.step(999);
        assert_eq!(below.window.offset, below.window.limit());
        below.append("no such block");
        below.step(-1);
        assert_eq!(below.window.limit(), 0.);
        assert_eq!(below.cursor, 0);
    }
    #[test]
    fn exchanging_keeps_identity_inputs_fold_and_undo_separate_from_add() {
        let mut s = Studio::new();
        s.frame(p(1440., 900.));
        let before = s.doc.project.clone();
        let first = s.doc.root().unwrap().find(8).unwrap().clone();
        s.last_pick.query = "rainbow".into();
        s.folded.insert(8);
        s.open_exchange(8).unwrap();
        let m = s.picker.as_mut().unwrap();
        assert!(m.target.replace);
        assert!(m.filter.query.is_empty());
        assert!(!m.choices.contains(&first.behavior.as_str()));
        m.append("oscillator");
        assert_eq!(m.choices[0], "Create.Value.LFO");
        s.picker_key("enter", false, false);
        let swapped = s.doc.root().unwrap().find(8).unwrap();
        assert_eq!(swapped.behavior, "Create.Value.LFO");
        assert_eq!(swapped.children, first.children);
        assert!(s.folded.contains(&8));
        assert_eq!(s.last_pick.query, "rainbow");
        assert_eq!(s.undo.len(), 1);
        s.history_step(false);
        assert_eq!(s.doc.project, before);
    }

    #[test]
    fn exchange_only_offers_blocks_that_keep_the_driver() {
        let mut s = Studio::new();
        s.inline_drivers = true;
        s.frame(p(1440., 900.));
        let before = s.doc.project.clone();
        s.open_exchange(1).unwrap();
        let m = s.picker.as_ref().unwrap();
        assert!(!m.choices.contains(&"Create.Value.LFO"));
        // Dim now shares its scalar key with other Blocks. A replacement
        // must retain the actual driver and range, not just match its name.
        let replacement = m.current_key().unwrap();
        let target = m.target.clone();
        let mut old = s.doc.stack().unwrap().root.clone();
        s.picker_action(replacement).unwrap();
        let updated = &s.doc.stack().unwrap().root;
        assert_eq!(updated.behavior, replacement);
        assert_eq!(updated.drivers, old.drivers);
        assert_eq!(updated.driver_ranges, old.driver_ranges);
        s.history_step(false);
        assert_eq!(s.doc.project, before);

        // An unrecognized mapping still offers inspection instead of removal.
        let driver = old.drivers.remove("Value").unwrap();
        old.drivers.insert("Unavailable".into(), driver);
        let blocked = Picker::exchange(target, s.time, &old);
        assert_eq!(blocked.blocked.as_deref(), Some("Unavailable"));
        s.picker = Some(blocked);
        s.picker_action("inspect").unwrap();
        assert_eq!(s.doc.project, before);
        assert!(s.undo.is_empty());
        s.doc.navigate(3);
        let node = s.doc.selected().unwrap();
        node.drivers.insert(
            "Minimum".into(),
            scenic::new_node("Create.Value.LFO", 9).unwrap(),
        );
        node.driver_ranges.insert("Minimum".into(), [0.1, 0.8]);
        let before = s.doc.project.clone();
        s.frame(p(1440., 900.));
        s.open_exchange(3).unwrap();
        let m = s.picker.as_ref().unwrap();
        assert!(!m.choices.contains(&"Create.Value.LFO"));
        let key = "Spatial.Axis";
        assert!(m.choices.contains(&key));
        s.picker_action(key).unwrap();
        let a = s.doc.stack().unwrap().root.find(3).unwrap().clone();
        s.history_step(false);
        assert_eq!(s.doc.project, before);
        let b = s.doc.stack().unwrap().root.find(3).unwrap();
        assert_eq!(a.behavior, key);
        assert_eq!(a.drivers, b.drivers);
        assert_eq!(a.driver_ranges, b.driver_ranges);
        assert_eq!(a.children, b.children);
    }

    #[test]
    fn seam_clicks_leave_overview_signals_selectable() {
        let t = menu(true).target;
        for h in [5.184, 10.368, 16., 26.] {
            let seam = t.click_zone(h);
            assert!(seam.has(t.connection));
            assert!(!seam.has(t.connection - p(0., h * 0.5)));
            assert!(!seam.has(t.connection + p(0., h * 0.43)));
        }
    }
    #[test]
    fn click_accepts_both_the_stud_and_the_hover_guide() {
        for wrap in [true, false] {
            let t = menu(wrap).target;
            assert!(t.click_zone(90.).has(t.mark));
            assert!(t.click_zone(90.).has(t.connection - p(0., 6.)));
            assert!(!t.click_zone(90.).has(t.connection + p(0., 22.)));
        }
    }
}
