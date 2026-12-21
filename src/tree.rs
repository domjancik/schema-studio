use crate::block::face;
#[cfg(test)]
use crate::block::{HEIGHT, WIDTH};
use crate::drivers::{GUTTER, Grid, LINK};
use crate::ports::{Joint, Ports};
use crate::*;
mod destination;
// The connector, destination and zoom tools share the space below the tree.
// Pointer zoom must use the same pivot as layout, including in pinned panes.
fn shared_footer(r: Box2) -> bool {
    // A 180px destination fits between Quick edit and the zoom buttons.
    r.h < 300. && r.w >= 610.
}
fn stack_margins(r: Box2) -> (f32, f32) {
    if shared_footer(r) {
        (12., 56.)
    } else if r.w < 500. || r.h < 300. {
        (12., 90.)
    } else {
        (18., 90.)
    }
}
pub(super) fn pivot(r: Box2) -> P {
    let (top, bottom) = stack_margins(r);
    r.center() - p(0., (bottom - top) * 0.5)
}
// Each branch owns a full column. Inset every face equally so siblings
// separate while their outer edges still line up with the spanning parent.
fn block_bounds(cell: Box2, zoom: f32) -> Box2 {
    // A preview of a very wide tree can be much smaller than the current zoom.
    let dx = crate::block::gutter(cell.h, zoom) * 0.5;
    cell.part(dx, 0., cell.w - 2. * dx, cell.h)
}
fn scale_for(r: Box2, w: f32, h: f32, zoom: f32, drivers: bool, pitch: P) -> f32 {
    let min_width_scale = if drivers {
        0.01
    } else if r.w < 500. || r.h < 290. {
        0.32
    } else {
        0.64
    };
    // Even short landscape panes need the complete vertical route at Fit.
    let width = ((r.w - 40.) / (w * pitch.x)).max(min_width_scale);
    let (top, bottom) = stack_margins(r);
    zoom * width
        .min((r.h - top - bottom) / (h * pitch.y))
        .clamp(0.01, 1.08)
}
fn origin(r: Box2, pan: P, w: f32, h: f32, unit: f32, rh: f32) -> P {
    pivot(r) + pan + p(-(w) * unit * 0.5, h * rh * 0.5 - rh)
}
struct Tree<'a> {
    grid: &'a Grid,
    s: &'a Studio,
    pane: u32,
    unit: f32,
    h: f32,
    targets: Vec<Target>,
    drag: bool,
    targets_only: bool,
    area: Box2,
    folded: &'a BTreeSet<u64>,
    carried: Option<&'a Node>,
}
impl Tree<'_> {
    fn preview_tone(&self, n: &Node) -> Option<u32> {
        let drag = self.s.drag.as_ref().filter(|d| d.preview.is_some())?;
        let slot = drag.slot.as_ref()?;
        let source = Ports::for_node(self.carried.unwrap_or(n));
        Some(slot.preview_color(slot.warning(source).is_some()))
    }

    fn selection(&self, n: &Node) -> Option<u32> {
        let id = self.s.drag.as_ref().filter(|d| d.preview.is_some()).map_or(
            self.s.doc.selection,
            |d| {
                d.key
                    .strip_prefix("block:")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| {
                        d.slot
                            .as_ref()
                            .filter(|t| t.replace)
                            .map_or_else(|| self.s.doc.fresh(), |t| t.slot.owner)
                    })
            },
        );
        (n.id == id).then(|| self.preview_tone(n).unwrap_or(MINT))
    }

    fn paint(
        &mut self,
        c: &mut Canvas,
        a: P,
        n: &Node,
        parent: Option<&Node>,
        motion: &mut crate::motion::Motion,
    ) {
        let f = self.folded.contains(&n.id);
        let span = self.grid.span(n);
        let w = span.w * self.unit;
        let inputs = rect(a.x, a.y, span.inputs * self.unit, self.h);
        let h = self.h;
        let r = rect(a.x, a.y, w, h);
        let body = block_bounds(r, self.s.zoom);
        let seam = h - body.h;
        let clip = c.clips.last().copied().unwrap_or(self.area);
        // A leaf's raised input can still be visible above its face.
        let input = |body: Box2| {
            Ports::for_node(n).input.map(|channel| Joint {
                at: p(body.x + body.w * 0.5 * span.inputs / span.w, body.y),
                ..Joint::on(body, channel)
            })
        };
        if !self.targets_only
            && (clip.intersects(body)
                || (!f
                    && n.children.is_empty()
                    && input(body).is_some_and(|j| clip.intersects(j.stud_bounds()))))
        {
            let (body, opacity) = motion.place(n.id, body, self.s.time, self.drag);
            let carrying = self
                .carried
                .is_some_and(|src| src.id == n.id || (!self.s.single && src.find(n.id).is_some()));
            let opacity = if carrying && self.s.drag.as_ref().is_some_and(|d| d.preview.is_none()) {
                opacity * 0.47
            } else {
                opacity
            };
            if opacity < 1. {
                c.ops.push(Shape::Fade(body.inset(-26.), opacity, P::ZERO));
            }
            let first = c.ops.len();
            let first_hit = c.hits.len();
            let selection = self.selection(n);
            let focus = selection.is_some();
            let ports = Ports::for_node(n);
            let joint = Joint::on(body, ports.output);
            if let Some(owner) = parent {
                let receiver = Ports::for_node(owner);
                let tab = Joint {
                    channel: receiver.mate(ports.output),
                    ..joint
                };
                let y = motion
                    .position(owner.id)
                    .map_or(body.end().y + seam, |r| r.y);
                if (y - joint.at.y).abs() < 2. + seam {
                    tab.stud(c, y, self.selection(owner));
                }
            }
            if !self.drag {
                let hint = parent
                    .and_then(|p| Ports::for_node(p).warning(ports))
                    .unwrap_or_else(|| format!("{} output", ports.output.name()));
                joint.hover(c, hint);
            }
            if !f && n.children.is_empty() {
                if let Some(top) = input(body) {
                    top.stud(c, body.y, selection);
                    top.hover(c, format!("{} input", top.channel.name()));
                }
            }
            joint.clip_face(c, body);
            // A catalog replacement keeps the destination ID. Its old live signal
            // belongs to the outgoing behavior until the drop is committed.
            let changing = focus
                && self.s.drag.as_ref().is_some_and(|d| {
                    d.preview.is_some() && d.slot.as_ref().is_some_and(|t| t.replace)
                });
            let live = self.s.output(n.id);
            let label = crate::layers::source_number(n, self.s.doc.layer)
                .map_or_else(|| title(&n.behavior), |l| format!("L{l} · Above"));
            c.hit(body, format!("block:{}", n.id), &label);
            let quick = focus && !self.drag && crate::inline::needs_float(n, body, self.s.inline);
            if quick && (c.quick_anchor.is_none() || self.s.quick.pane == Some(self.pane)) {
                let anchor = c.clips.last().map_or(body, |r| r.crop(body));
                if anchor.w > 12. && anchor.h > 12. {
                    c.quick_anchor = Some((anchor, n.id));
                }
            }
            face(
                c,
                body,
                n,
                &label,
                selection,
                f,
                changing,
                live,
                (!self.drag
                    && self.s.inline
                    && crate::inline::fits_first(n,body)
                    && !(quick && self.s.quick.enabled))
                    .then_some(self.s),
                quick.then_some(self.s.quick.enabled),
                (self.s.rig.source == self.s.doc.fixture)
                    .then(|| self.s.traces.get(&format!("{}/{}", self.s.doc.layer, n.id)))
                    .flatten(),
            );
            c.ops.push(Shape::Pop);
            joint.rim(c, selection);
            motion.record(n.id, first..c.ops.len());
            if opacity < 0.15 {
                c.hits.truncate(first_hit);
            }
            if opacity < 1. {
                c.ops.push(Shape::Pop);
            }
            if let Some((_, start)) = self
                .s
                .edited
                .filter(|(id, _)| *id == n.id && !self.drag && !self.s.reduced)
            {
                let u = ((self.s.time - start) / 0.24).clamp(0., 1.);
                if u < 1. {
                    c.ops
                        .push(Shape::Fade(body.inset(-18.), (1. - u).powi(2), P::ZERO));
                    joint.highlight(c, MINT);
                    c.ops.push(Shape::Pop);
                }
            }
            if (focus || carrying)
                && let Some(tone) = self.preview_tone(n)
            {
                let v = body.inset(3.5);
                for (a, dir) in [
                    (v.at(), P::ONE),
                    (v.end(), -P::ONE),
                    (p(v.x, v.end().y), p(1., -1.)),
                    (p(v.end().x, v.y), p(-1., 1.)),
                ] {
                    c.line(a, a + dir * P::X * 13., 2., tone);
                    c.line(a, a + dir * P::Y * 9., 2., tone)
                }
            }
        }
        let mut x = a.x;
        let y = a.y - h;
        // Keep the pointer map on the original layout while the proposal moves.
        let collect = self.targets_only || self.s.drag.as_ref().is_none_or(|d| d.preview.is_none());
        let len = if f { 0 } else { n.children.len() };
        let receiver = Ports::for_node(n);
        let room = n.behavior != LOOK_MODIFIER || n.children.is_empty();
        if !f {
            for (index, ch) in n.children.iter().enumerate() {
                if collect && room {
                    self.target(n.id, receiver, index, false, false, inputs, x);
                }
                self.paint(c, p(x, y), ch, Some(n), motion);
                x += self.grid.span(ch).w * self.unit;
            }
        }
        if self.s.inline_drivers {
            let mut dx = inputs.end().x;
            for (key, driver) in &n.drivers {
                dx += GUTTER * self.unit;
                let start = p(dx, y - LINK * h);
                let span = self.grid.span(driver);
                self.paint(c, start, driver, None, motion);
                if !self.targets_only {
                    let top = motion.position(driver.id).unwrap_or_else(|| {
                        block_bounds(rect(start.x, start.y, span.w * self.unit, h), self.s.zoom)
                    });
                    let base = motion.position(n.id).unwrap_or(body);
                    let label = motion.attachment(c, driver.id, true, self.s.time, |c| {
                        let px = top.x - (body.x - r.x) - GUTTER * top.w / span.w * 0.5;
                        if px > base.x && top.y < base.y {
                            c.line(
                                p(px, top.y - (span.h - 1.) * top.h),
                                p(px, base.y - 4.),
                                1.,
                                0x433b60,
                            );
                        }
                        self.s
                            .driver_link(c, n, key, driver, top, base, self.selection(n))
                    });
                    if let Some(label) = label
                        && !self.drag
                        && let Some(wrap) = self.targets.last_mut()
                        && wrap.slot.owner == driver.id
                        && wrap.slot.wrap
                    {
                        // At overview scale, the lower half of the wrap hotspot can
                        // reach into the label. Keep the full magnetic zone during drag.
                        wrap.zone.h = wrap.zone.h.min((label.y - wrap.zone.y - 0.5).max(0.));
                    }
                }
                dx += span.w * self.unit;
            }
        }
        if collect {
            if room {
                self.target(n.id, receiver, len, false, len == 0, inputs, x);
            }
            if let Some(t) = Target::over(self.pane, self.area, body, n.id, receiver) {
                self.targets.push(t);
            }
            self.target(n.id, receiver, 0, true, false, r, r.center().x);
        }
    }
    fn target(
        &mut self,
        owner: u64,
        receiver: Ports,
        index: usize,
        wrap: bool,
        open: bool,
        r: Box2,
        x: f32,
    ) {
        let slot = Slot { owner, index, wrap };
        if let Some(target) =
            Target::on(self.pane, self.area, r, self.unit, x, slot, receiver, open)
        {
            self.targets.push(target)
        }
    }
}
impl Studio {
    // Share one workspace preference across all Stack panes. The small
    // control shows the current proportions and switches to the other size.
    fn shape_switch(&self, c: &mut Canvas, top: Box2, controls: f32) -> f32 {
        let room = top.w - controls;
        if room < 120. {
            return 0.;
        }
        let current = self.layout.square_blocks;
        let pair = room >= 368.;
        let text = room >= 182.;
        let w = if text { 80. } else { 34. };
        let total = if pair { 2. * w + 2. } else { w };
        let left = room - total - 10.;
        for square in [false, true] {
            if !pair && square != current {
                continue;
            }
            let name = if square { "Square" } else { "Wide" };
            let key = if pair {
                if square {
                    "blockshape:square"
                } else {
                    "blockshape:wide"
                }
            } else {
                "blockshape"
            };
            let q = top.part(left + if square && pair { w + 2. } else { 0. }, 5., w, 26.);
            let active = pair && current == square;
            let hot = q.has(c.at);
            let fill = if active {
                0x1c3739
            } else if hot {
                HOVER
            } else {
                0x192334
            };
            let fg = if active || hot { MINT } else { DIM };
            c.outline(
                q,
                6.,
                fill,
                if hot {
                    MINT
                } else if active {
                    0x397268
                } else {
                    0x344156
                },
            );
            let (iw, ih) = if square { (12., 12.) } else { (16., 9.) };
            c.outline(
                q.part(17. - iw * 0.5, 13. - ih * 0.5, iw, ih),
                2.5,
                fill,
                fg,
            );
            if text {
                c.caption(
                    q.part(30., 0., w - 32., 26.),
                    name,
                    12.,
                    if active { MINT } else { WHITE },
                );
            }
            let hint = if pair {
                format!("{name} Blocks{}", if active { " · Selected" } else { "" })
            } else if current {
                "Square Blocks · Switch to Wide".into()
            } else {
                "Wide Blocks · Switch to Square".into()
            };
            if hot {
                c.port_hint = Some(hint.clone());
            }
            c.hit(q, key, hint);
        }
        total + 10.
    }
    pub fn tree(&mut self, c: &mut Canvas, r: Box2, pane: u32) {
        if self.layout.phone.handheld && phone::compact(self.size) {
            self.stack_content(c,r,pane);
            return
        }
        let r = self.layer_strip(c, r, pane);
        let mut top = r.part(0., 0., r.w, 37.);
        // Short landscape layouts omit the regular Stack title bar.
        if self.size.y < 500. {
            c.action(
                top.part(1., 0., 38., 37.),
                format!("pane:{pane}"),
                "panels-top-left",
                "Change or split Stack",
                MINT,
            );
            top = top.part(38., 0., top.w - 38., top.h);
            if self.layout.phone.maximized == Some(pane)
                || self.layout.phone_tiles(self.size).panes.len() > 1
            {
                self.panel_button(c, top.part(0., 0., 37., 37.), pane, format!("solo:{pane}"));
                top = top.part(38., 0., top.w - 38., top.h);
            }
        }
        let both = top.w >= 355.;
        let toggle = !both && top.w >= 193.;
        let controls = if both {
            195.
        } else if toggle {
            127.
        } else {
            51.
        };
        let shape_width = self.shape_switch(c, top, controls);
        let label_width = (top.w - controls - shape_width - 18.).max(0.);
        if let Some((_, key)) = self.doc.route.last() {
            let full = label_width >= 208.;
            let label = if full {
                "< Owner".into()
            } else {
                format!("< {key}")
            };
            let owner_w = if full { 74. } else { label_width.min(165.) };
            c.btn(top.part(7., 5., owner_w, 26.), "outer", &label, true);
            if full {
                c.caption(
                    top.part(93., 0., label_width - 86., 37.),
                    &format!("Driver  /  {key}"),
                    13.,
                    MINT,
                );
            }
        } else if label_width > 0. {
            let name = self.doc.stack().map_or("Empty layer", |s| s.name.as_str());
            c.caption(top.part(12., 0., label_width, 37.), name, 13., WHITE);
        }
        if both {
            c.btn(
                top.part(top.w - controls, 5., 69., 26.),
                "mode:branch",
                "Branch",
                !self.single,
            );
            c.btn(
                top.part(top.w - controls + 70., 5., 60., 26.),
                "mode:block",
                "Block",
                self.single,
            );
        } else if toggle {
            c.btn(
                top.part(top.w - controls, 5., 69., 26.),
                "one",
                if self.single { "Block" } else { "Branch" },
                self.single,
            );
        }
        c.btn(
            top.part(top.w - 51., 5., 40., 26.),
            "blockmenu",
            "•••",
            false,
        );
        self.stack_content(c,r.part(0.,37.,r.w,r.h-37.),pane)
    }
    fn stack_content(&mut self,c:&mut Canvas,r:Box2,pane:u32){
        let pitch=self.block_size();
        let nested=!self.doc.route.is_empty();
        self.stack_area = r;
        c.clip(r);
        c.fill(r, 0., BG);
        c.hit(r, "pan", "Pan stack");
        for i in 0..(r.w / 24.) as i32 + 1 {
            for j in 0..(r.h / 24.) as i32 + 1 {
                c.dot(
                    r.at()
                        + p(
                            i as f32 * 24. + self.pan.x.rem_euclid(24.),
                            j as f32 * 24. + self.pan.y.rem_euclid(24.),
                        ),
                    0.9,
                    0x263247,
                )
            }
        }
        let lift = self
            .drag
            .as_ref()
            .is_some_and(|d| d.moved && (d.key.starts_with("block:") || d.key.starts_with("add:")));
        let first_slot = self.slots.len();
        self.last_stack = pane;
        let mut motion = self.motions.remove(&pane).unwrap_or_default();
        motion.begin(self, r);
        let mut destination_bounds = None;
        if let Some(root) = self.doc.visible_root(self.inline_drivers) {
            let grid = Grid::new(root, &self.folded, self.inline_drivers);
            let span = grid.span(root);
            let (w, h) = (span.w, span.h);
            let scale = scale_for(
                r,
                w,
                h,
                self.zoom,
                self.inline_drivers,
                self.grid_cell(1., 1.),
            );
            self.fit_scale = scale / self.zoom;
            let hand = self.hand_preview(pane);
            let [unit, rh] = self.grid_cell(scale, self.zoom).to_array();
            let a = origin(r, self.pan, w, h, unit, rh);
            let detailed = self.inline && rh >= crate::inline::MIN_H && !lift && hand.is_none();
            if detailed && !shared_footer(r) {
                c.clip(r.part(0., 0., r.w, r.h - 40.));
            }
            let base_ops = c.ops.len();
            let carried = self
                .drag
                .as_ref()
                .filter(|_| lift)
                .and_then(|d| d.key.strip_prefix("block:")?.parse().ok())
                .and_then(|id| root.find(id));
            let mut t = Tree {
                grid: &grid,
                carried,
                folded: &self.folded,
                s: self,
                pane,
                unit,
                h: rh,
                targets: vec![],
                drag: lift,
                targets_only: hand.is_some() || self.drag.as_ref().is_some_and(|d| d.preview.is_some()),
                area: r,
            };
            if let Some(pre) = hand.or_else(|| self.drag.as_ref().and_then(|d| d.preview.as_ref())) {
                t.paint(c, a, root, None, &mut motion);
                let mut folded = self.folded.clone();
                if hand.is_some() {
                    crate::handheld::reveal(pre, self.doc.selection, &mut folded);
                }
                if let Some(t) = self.drag.as_ref().and_then(|d| d.slot.as_ref()) {
                    if !t.replace {
                        folded.remove(&t.slot.owner);
                    }
                }
                let proposal = Grid::new(pre, &folded, self.inline_drivers);
                let span = proposal.span(pre);
                let (w, h) = (span.w, span.h);
                // Preview the actual post-drop scale and origin. Constrain only
                // proposals too large for the viewport. Original sockets stay fixed.
                let proposed = scale_for(
                    r,
                    w,
                    h,
                    self.zoom,
                    self.inline_drivers,
                    self.grid_cell(1., 1.),
                );
                let gap = if self.layout.square_blocks {
                    crate::block::gutter(proposed * pitch.y, self.zoom)
                } else {
                    0.
                };
                let fit = proposed.min(
                    (((r.w - 20.) / w - gap) / pitch.x)
                        .min((r.h - 46.) / (h * pitch.y))
                        .max(0.01),
                );
                let [unit, rh] = self.grid_cell(fit, self.zoom).to_array();
                let a = origin(r, self.pan, w, h, unit, rh)
                    .min(r.end() - p(w * unit + 10., rh + 36.))
                    .max(r.at() + p(8., (h - 1.) * rh + 6.));
                Tree {
                    grid: &proposal,
                    s: self,
                    carried,
                    folded: &folded,
                    pane,
                    unit,
                    h: rh,
                    targets: vec![],
                    drag: true,
                    targets_only: false,
                    area: r,
                }
                .paint(c, a, pre, None, &mut motion)
            } else {
                t.paint(c, a, root, None, &mut motion)
            }
            if !lift && hand.is_none() {
                // The root may already be above the viewport while its output is in view.
                let body = motion
                    .position(root.id)
                    .unwrap_or_else(|| block_bounds(rect(a.x, a.y, span.w * unit, rh), self.zoom));
                destination_bounds = motion.attachment(c, root.id, false, self.time, |c| {
                    self.draw_destination(c, r, body, root)
                });
            }
            motion.finish(c, &self.canvas, base_ops, self.time);
            if detailed && !shared_footer(r) {
                c.pop();
                c.fill(r.part(0., r.h - 40., r.w, 40.), 0., 0x101722);
            }
            self.slots.extend(t.targets);
        } else {
            let base_ops = c.ops.len();
            if let Some(pre) = self.drag.as_ref().and_then(|d| d.preview.as_ref()) {
                let scale = scale_for(
                    r,
                    1.,
                    1.,
                    self.zoom,
                    self.inline_drivers,
                    self.grid_cell(1., 1.),
                );
                let [unit, rh] = self.grid_cell(scale, self.zoom).to_array();
                let a = origin(r, self.pan, 1., 1., unit, rh);
                Tree {
                    grid: &Grid::new(pre, &self.folded, self.inline_drivers),
                    s: self,
                    pane,
                    unit,
                    h: rh,
                    targets: vec![],
                    drag: true,
                    targets_only: false,
                    area: r,
                    folded: &self.folded,
                    carried: None,
                }
                .paint(c, a, pre, None, &mut motion);
            } else if !lift && !self.layout.phone.handheld {
                c.label(
                    r.part(30., r.h * 0.4, r.w - 60., 36.),
                    "Click + to add a Block or drag one here",
                    15.,
                    DIM,
                );
            }
            motion.finish(c, &self.canvas, base_ops, self.time);
            self.slots.push(Target {
                replace: false,
                receiver: None,
                slot: Slot {
                    owner: 0,
                    index: 0,
                    wrap: false,
                },
                zone: r,
                area: r,
                pane,
                mark: r.center(),
                connection: r.center(),
                open: true,
            })
        }
        self.motions.insert(pane, motion);
        if self.hand_preview(pane).is_some() {
            c.hit(r, "dial:edit-back", "Cancel move");
            c.pop();
            return;
        }
        if lift {
            c.pop();
            self.drop_guides(c, r, pane, &self.slots[first_slot..]);
            return;
        }
        self.connection_spots(c, &self.slots[first_slot..]);
        for (j, (k, t)) in [("zoom:out", "-"), ("fit", "Fit"), ("zoom:in", "+")]
            .iter()
            .enumerate()
        {
            c.btn(
                r.part(r.w - 115. + j as f32 * 35., r.h - 34., 32., 26.),
                *k,
                t,
                false,
            )
        }
        let scale = self.fit_scale * self.zoom;
        let cell = self.grid_cell(scale, self.zoom);
        let enabled = self.inline
            && crate::inline::room(block_bounds(rect(0., 0., cell.x, cell.y), self.zoom));
        if r.w > 208. {
            let edit = r.part(10., r.h - 34., 84., 26.);
            c.outline(
                edit,
                5.,
                if enabled { 0x20403e } else { BASE },
                if edit.has(c.at) { MINT } else { EDGE },
            );
            c.icon(
                edit.at() + p(8., 6.),
                if enabled { "check" } else { "pencil" },
                14.,
                if enabled { MINT } else { DIM },
            );
            c.label(
                edit.part(28., 0., 55., 26.),
                "Inline",
                12.5,
                if enabled { MINT } else { WHITE },
            );
            c.hit(
                edit,
                "inline",
                if enabled {
                    "Hide inline controls"
                } else {
                    "Edit inline"
                },
            );
        }
        let show_edit = r.w > 322. && c.quick_anchor.is_some();
        if show_edit {
            let edit = r.part(100., r.h - 34., 96., 26.);
            c.btn(edit, "quick", "Quick edit", self.quick.enabled);
        }
        let shift = if show_edit { 104. } else { 0. };
        let hint = r.part(104. + shift, r.h - 32., (r.w - 230. - shift).max(0.), 24.);
        if destination_bounds.is_none_or(|q| !hint.intersects(q)) {
            c.label(
                hint,
                if (nested && !enabled) || r.w - shift < 375. {
                    ""
                } else if self.touch_input {
                    "Pinch to zoom"
                } else if enabled && r.w - shift >= 495. {
                    "Drag a value   /   Click to type"
                } else if r.w - shift < 515. {
                    if crate::host::apple_keyboard() { "Cmd + wheel" } else { "Ctrl + wheel" }
                } else {
                    "Click a connector   /   Drag to connect"
                },
                11.5,
                MUTED,
            );
        }
        c.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stack_header_keeps_drag_controls_and_actions_clear_of_driver_return() {
        let mut s = Studio::new();
        for size in [p(320., 568.), p(390., 844.), p(844., 390.), p(1440., 900.)] {
            s.frame(size);
            let hits = &s.canvas.hits;
            let button = |key| hits.iter().find(|h| h.key == key).map(|h| h.r);
            let owner = button("outer").unwrap();
            let menu = button("blockmenu").unwrap();
            let start = button("mode:branch").or_else(|| button("one")).unwrap();
            let end = button("mode:block").unwrap_or(start);
            let shape = button("blockshape")
                .or_else(|| button("blockshape:wide"))
                .unwrap();
            assert!(owner.end().x <= shape.x && shape.end().x <= start.x);
            if let Some(square) = button("blockshape:square") {
                assert!(shape.end().x <= square.x && square.end().x <= start.x);
            }
            assert!(owner.end().x <= start.x && end.end().x <= menu.x);
            assert!(
                !hits
                    .iter()
                    .any(|h| matches!(h.key.as_str(), "variant" | "mode:stack" | "mode:flow"))
            );
        }
    }

    #[test]
    fn shape_switch_preserves_selection_history_and_driver_view() {
        let mut s = Studio::new();
        let initial = serde_json::to_value(&s.doc).unwrap();
        let serial = s.serial;
        let size = p(1440., 900.);
        s.frame(size);
        let pane = s.last_stack;
        let face = |s: &Studio| s.motions[&pane].position(3).unwrap();
        let wide = face(&s);
        s.action("blockshape:square");
        s.frame(size);
        assert_eq!(face(&s).size(), wide.size());
        assert!(s.motions[&pane].moving);
        s.last -= 0.32;
        s.frame(size);
        let square = face(&s);
        assert!((square.w - square.h).abs() < 0.001);
        assert!(wide.w > square.w * 2.);
        let mut saved = json!(s.layout);
        assert!(
            serde_json::from_value::<Layout>(saved.clone())
                .unwrap()
                .square_blocks
        );
        saved.as_object_mut().unwrap().remove("square_blocks");
        assert!(
            !serde_json::from_value::<Layout>(saved)
                .unwrap()
                .square_blocks
        );
        s.action("blockshape");
        assert!(!s.layout.square_blocks);
        assert_eq!(s.serial, serial);
        assert!(s.undo.is_empty() && s.redo.is_empty());
        assert_eq!(initial, json!(s.doc));
    }
    #[test]
    fn square_faces_stay_square_at_zoom_and_span_unequal_siblings() {
        let mut s = Studio::new();
        s.action("blockshape:square");
        for (fit, zoom) in [(0.2, 1.), (0.9, 0.18), (1.08, 1.), (0.75, 2.5)] {
            let [w, h] = s.grid_cell(fit * zoom, zoom).to_array();
            let face = |x, y, span: f32| block_bounds(rect(x, y, w * span, h), zoom);
            let a = face(0., 0., 1.);
            let b = face(w, 0., 2.);
            let parent = face(0., h, 3.);
            assert!((a.w - a.h).abs() < 0.001);
            assert!(b.x > a.end().x);
            assert!((parent.end().x - b.end().x).abs() < 0.001);
            assert_eq!(parent.y, a.end().y);
        }
    }
    #[test]
    fn sibling_gap_preserves_parent_span_and_vertical_connections() {
        for zoom in [0.18, 0.64, 1., 1.55, 2.5] {
            let w = WIDTH * zoom;
            let h = HEIGHT * zoom;
            let bounds = |x, y, width| block_bounds(rect(x, y, width, h), zoom);
            let left = bounds(0., 0., w);
            let right = bounds(w, 0., 2. * w);
            let owner = bounds(0., h, 3. * w);
            assert!(right.x - left.end().x >= 1.99);
            assert!((owner.end().x - right.end().x).abs() < 0.001);
            assert_eq!(left.x, owner.x);
            assert_eq!(left.end().y, owner.y);
            assert_eq!(right.end().y, owner.y);
            assert!(!left.has(p(w, h * 0.5)) && !right.has(p(w, h * 0.5)));
        }
    }
}
