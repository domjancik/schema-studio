//! Drop guides and pointer picking share the same stationary coordinate map.
use crate::{ports::Ports, *};

impl Target {
    pub fn address(&self) -> (u32, Slot, bool) {
        (self.pane, self.slot, self.replace)
    }

    // Leave both seams available for input and wrap.
    pub fn over(pane: u32, area: Box2, body: Box2, owner: u64, receiver: Ports) -> Option<Self> {
        let margin = (body.w * 0.08).min(14.);
        let zone = body
            .part(margin, body.h * 0.245, body.w - 2. * margin, body.h * 0.455)
            .crop(area);
        if zone.w < 4. || zone.h < 3. {
            return None;
        }
        Some(Self {
            pane,
            area,
            zone,
            mark: zone.center(),
            connection: body.center(),
            slot: Slot {
                owner,
                index: 0,
                wrap: false,
            },
            receiver: Some(receiver),
            open: false,
            replace: true,
        })
    }

    pub(crate) fn keeps_driver(incoming: &Node, key: &str) -> bool {
        let value = prop(incoming, key);
        crate::drivers::eligible(incoming, key, &value) && !incoming.drivers.contains_key(key)
    }

    // Preview and release each operate on a private document copy. A rejected
    // replacement never publishes the intermediate detached state.
    pub fn apply(
        &self,
        doc: &mut Doc,
        drivers: bool,
        add: Option<&str>,
        id: u64,
        single: bool,
    ) -> Result<(), String> {
        if !self.replace {
            return doc.connect(drivers, add, id, single, self.slot);
        }
        let target = self.slot.owner;
        doc.drop_scope(drivers, add.is_none().then_some(id), target)?;
        let mut incoming = if let Some(key) = add {
            scenic::new_node(key, target)?
        } else {
            let from = doc
                .root()
                .and_then(|n| n.find(id))
                .ok_or("Missing source")?;
            if id == target || (!single && from.find(target).is_some()) {
                return Err("Cannot replace a Block inside its own branch".into());
            }
            doc.detach(id, single)?
        };
        let old = doc
            .root_mut()
            .and_then(|n| n.find_mut(target))
            .ok_or("Destination unavailable")?;
        if add.is_some() {
            if old.behavior == incoming.behavior {
                return Err("Already the same Block".into());
            }
            incoming.bypassed = old.bypassed;
        }
        if incoming.behavior == LOOK_MODIFIER && incoming.children.len() + old.children.len() > 1 {
            return Err("Look Modifier takes one input · wrap this Block instead".into());
        }
        for key in old.drivers.keys() {
            if !Self::keeps_driver(&incoming, key) {
                return Err(format!("Cannot keep the {key} driver"));
            }
            if let Some(range) = old.driver_ranges.get(key) {
                incoming.driver_ranges.insert(key.clone(), *range);
            }
        }
        incoming.drivers.append(&mut old.drivers);
        incoming.children.append(&mut old.children);
        let selected = incoming.id;
        *old = incoming;
        doc.selection = selected;
        Ok(())
    }

    pub fn on(
        pane: u32,
        area: Box2,
        body: Box2,
        unit: f32,
        x: f32,
        slot: Slot,
        receiver: Ports,
        open: bool,
    ) -> Option<Self> {
        let h = body.h;
        let (mark, zone) = if slot.wrap {
            let mark = p(body.center().x, body.end().y);
            let w = (body.w * 0.58).min(196.);
            let half = (h * 0.26).clamp(7., 24.);
            (mark, rect(mark.x - w / 2., mark.y - half, w, half * 2.))
        } else if open {
            let lift = (body.y - area.y - 14.).clamp(0., (h * 0.46).min(38.));
            let mark = p(body.center().x, body.y - lift);
            (
                mark,
                rect(body.x, body.y - h, body.w, h + (h * 0.18).min(16.)),
            )
        } else {
            // Opposite sides of a shared edge belong to different owners.
            let inset = (unit * 0.085).min(18.);
            let mark = p(x.clamp(body.x + inset, body.end().x - inset), body.y);
            let half = (unit * 0.18).min(38.);
            let reach = (h * 0.38).min(34.);
            (
                mark,
                rect(
                    mark.x - half,
                    mark.y - reach,
                    half * 2.,
                    reach + (h * 0.21).min(19.),
                ),
            )
        };
        let zone = zone.crop(area);
        if zone.w < 3. || zone.h < 3. {
            return None;
        }
        // Keep a partly visible target reachable at the edge of a panned stack.
        let pad = (zone.size() * 0.45).min(P::splat(11.));
        let mark = mark.clamp(zone.at() + pad, zone.end() - pad);
        Some(Self {
            replace: false,
            receiver: Some(receiver),
            slot,
            zone,
            area,
            pane,
            mark,
            connection: if open {
                p(mark.x, body.y.clamp(zone.y, zone.end().y))
            } else {
                mark
            },
            open,
        })
    }
    pub(crate) fn preview_color(&self, warning: bool) -> u32 {
        if self.replace {
            BLUE
        } else if warning {
            GOLD
        } else if self.slot.wrap {
            LILAC
        } else {
            MINT
        }
    }
    pub(crate) fn warning(&self, source: Ports) -> Option<String> {
        let owner = self.receiver?;
        if self.replace {
            None
        } else if self.slot.wrap {
            source.warning(owner)
        } else {
            owner.warning(source)
        }
    }
}

// A small release margin prevents jitter. A deliberate move onto a neighbor
// wins immediately, including when two siblings share their outside edge.
pub fn pick<'a>(all: &'a [Target], previous: Option<&Target>, q: P) -> Option<&'a Target> {
    let previous = previous.map(Target::address);
    all.iter()
        .filter(|t| {
            t.area.has(q)
                && t.zone
                    .inset(if !t.replace && Some(t.address()) == previous {
                        -9.
                    } else {
                        0.
                    })
                    .has(q)
        })
        .min_by(|a, b| {
            let cost = |t: &Target| {
                if t.replace {
                    return -1.;
                }
                t.mark.distance(q)
                    - if Some(t.address()) == previous {
                        4.
                    } else {
                        0.
                    }
            };
            cost(a).total_cmp(&cost(b))
        })
}

pub(crate) fn symbol(c: &mut Canvas, at: P, wrap: bool, tone: u32, z: f32, locked: bool) {
    let q = |x, y| at + p(x, y) * z;
    let button = rect(q(-10., -10.).x, q(-10., -10.).y, 20. * z, 20. * z);
    c.fill(button.inset(-2.), 8. * z, BG);
    c.outline(
        button,
        6. * z,
        if locked {
            tone
        } else if wrap {
            0x302b4d
        } else {
            0x132c30
        },
        tone,
    );
    let ink = if locked { BG } else { tone };
    let mut line = |a, b| c.line(a, b, 2. * z, ink);
    if locked && tone == GOLD {
        line(q(0., -5.), q(0., 1.));
        c.dot(q(0., 4.5), 1.25 * z, ink);
    } else if locked {
        line(q(-4.5, 0.), q(-1.3, 3.2));
        line(q(-1.3, 3.2), q(4.7, -3.4));
    } else if wrap {
        line(q(0., -4.5), q(0., 4.));
        line(q(-4., 0.), q(0., 4.));
        line(q(0., 4.), q(4., 0.));
    } else {
        line(q(-4., 0.), q(4., 0.));
        line(q(0., -4.), q(0., 4.));
    }
}

impl Studio {
    pub fn drop_guides(&self, c: &mut Canvas, area: Box2, pane: u32, targets: &[Target]) {
        let Some(d) = &self.drag else { return };
        let branch = d
            .key
            .strip_prefix("block:")
            .and_then(|s| s.parse().ok())
            .and_then(|id| self.visible_root()?.find(id));
        let Some(source) = branch
            .map(Ports::for_node)
            .or_else(|| d.key.strip_prefix("add:").map(Ports::get))
        else {
            return;
        };
        let latch = d.slot.as_ref().filter(|t| t.pane == pane);
        let valid = d.preview.is_some();
        c.clip(area);
        let mut message = None;
        if let Some(t) = latch {
            let owner = self.visible_root().and_then(|r| r.find(t.slot.owner));
            let name = owner.map(|n| title(&n.behavior)).unwrap_or_default();
            let warning = t.warning(source);
            let tone = if !valid {
                ROSE
            } else {
                t.preview_color(warning.is_some())
            };
            let action = if !valid {
                if d.layer_source.is_some() {
                    d.blocked
                        .clone()
                        .unwrap_or_else(|| "Cannot link this layer".into())
                } else if t.replace {
                    d.blocked
                        .clone()
                        .unwrap_or_else(|| "Cannot replace here".into())
                } else if branch.is_some_and(|b| b.find(t.slot.owner).is_some()) {
                    "Cannot connect to itself".into()
                } else {
                    "Cannot move here".into()
                }
            } else if t.replace {
                let key = branch
                    .map(|b| b.behavior.as_str())
                    .or_else(|| d.key.strip_prefix("add:"))
                    .unwrap_or("");
                format!("Replace {name} with {}", title(key))
            } else if owner.is_none() {
                "Start a new stack".into()
            } else if t.slot.wrap {
                format!("Wrap below  ·  {name}")
            } else {
                let id = branch.map(|n| n.id).unwrap_or_else(|| self.doc.fresh());
                let idx = d
                    .preview
                    .as_ref()
                    .and_then(|r| r.find(t.slot.owner))
                    .and_then(|n| n.children.iter().position(|c| c.id == id))
                    .unwrap_or(t.slot.index);
                format!("Insert at input {}  ·  {name}", idx + 1)
            };
            let label = if let Some(w) = warning.filter(|_| valid) {
                format!(
                    "{}   ·   {w}",
                    if t.slot.wrap {
                        "Wrap below"
                    } else {
                        "Add input"
                    }
                )
            } else {
                action
            };
            let label = if let Some(s) = d.layer_source.as_ref().filter(|_| valid) {
                let kind = self
                    .doc
                    .layers()
                    .get(s.index)
                    .and_then(Option::as_ref)
                    .map_or("Bank", |x| {
                        crate::ports::Ports::for_node(&x.root).output.name()
                    });
                let name = self
                    .doc
                    .root()
                    .and_then(|r| r.find(t.slot.owner))
                    .map_or("Root".into(), |n| title(&n.behavior));
                format!(
                    "L{} {kind} to L{} {name} · {label}",
                    s.index + 1,
                    self.doc.layer + 1
                )
            } else {
                label
            };
            message = Some((label, tone, t.slot.wrap));
            if t.replace && !valid {
                let b = t.zone;
                for x in [b.x, b.end().x] {
                    c.line(p(x, b.y), p(x, b.end().y), 3., ROSE);
                }
            } else if valid && !t.replace {
                let u = if self.reduced {
                    1.
                } else {
                    ((self.time - d.snapped_at) / 0.21).clamp(0., 1.)
                };
                let pop = (u * std::f32::consts::PI).sin() * (1. - u);
                symbol(c, t.mark, t.slot.wrap, tone, 1. + 0.4 * pop, true);
            }
        }
        if !valid {
            // A short overshoot on reveal, then continuous pointer attraction.
            let t = if self.reduced {
                1.
            } else {
                ((self.time - d.snapped_at) / 0.16).clamp(0., 1.)
            };
            let reveal = 1. + 0.6 * (t - 1.).powi(2) * (2.6 * t - 1.);
            for t in targets.iter().filter(|t| !t.replace) {
                let at = t.mark;
                let wrap = t.slot.wrap;
                let active = latch.is_some_and(|s| s.address() == t.address());
                let illegal = branch.is_some_and(|b| {
                    b.id == t.slot.owner || (!self.single && b.find(t.slot.owner).is_some())
                });
                if illegal && !active {
                    continue;
                }
                let tone = if active {
                    ROSE
                } else if t.warning(source).is_some() {
                    GOLD
                } else if wrap {
                    LILAC
                } else {
                    MINT
                };
                let near = if self.reduced {
                    0.
                } else {
                    (1. - at.distance(self.at) / 112.).clamp(0., 1.)
                };
                let z = if wrap {
                    (t.zone.h / 36.).clamp(0.46, 1.)
                } else if t.open {
                    (t.zone.w / 120.).clamp(0.46, 1.)
                } else {
                    (t.zone.w / 60.).clamp(0.46, 1.)
                };
                let z = z * (1. + 0.20 * near) * reveal;
                if t.open && t.zone.w > 135. && t.zone.h > 53. && at.y > area.y + 16. {
                    let w = if t.receiver.is_some() { 106. } else { 132. };
                    let x = (at.x - w / 2.).clamp(t.zone.x, t.zone.end().x - w);
                    let well = rect(x, at.y - 14., w, 28.);
                    c.outline(well, 8., 0x11232b, tone);
                    symbol(c, p(x + 15., at.y), false, tone, 0.87, false);
                    c.heading(
                        well.at() + p(31., 6.),
                        if t.receiver.is_some() {
                            "Add input"
                        } else {
                            "Start stack"
                        },
                        12.5,
                        tone,
                    );
                } else {
                    let axis = if wrap || t.open { P::X } else { P::Y };
                    let extent = if wrap { 29. } else { 14. };
                    for sign in [-1., 1.] {
                        let a = at + sign * axis * 9. * z;
                        let b = at + sign * axis * (extent + near * 5.) * z;
                        c.line(a, b, 5. * z, BG);
                        c.line(a, b, 2. * z, tone);
                    }
                    symbol(c, at, wrap, tone, z, false);
                }
            }
        }
        c.pop();
        // Borrow the toolbar while dragging so the lowest connector stays accessible.
        if area.w < 138. || area.h < 76. {
            return;
        }
        c.fill(area.part(0., -37., area.w, 37.), 0., BASE);
        let bar = area.part(7., -34., area.w - 14., 30.);
        c.outline(bar, 7., BASE, EDGE);
        let esc = if bar.w > 372. { 91. } else { 0. };
        if let Some((label, tone, wrap)) = message {
            if latch.is_some_and(|t| t.replace) {
                c.icon(bar.at() + p(9., 7.), "rotate-ccw", 16., tone)
            } else {
                symbol(c, bar.at() + p(17., 15.), wrap, tone, 0.8, valid);
            }
            c.label(
                bar.part(34., 0., bar.w - 42. - esc, 30.),
                &label,
                12.6,
                tone,
            );
        } else {
            let small = bar.w - esc < 342.;
            let second = if small { 71. } else { 126. };
            symbol(c, bar.at() + p(17., 15.), false, MINT, 0.8, false);
            c.label(
                bar.part(33., 0., 90., 30.),
                if small { "Add" } else { "Add input" },
                12.5,
                WHITE,
            );
            symbol(c, bar.at() + p(second, 15.), true, LILAC, 0.8, false);
            c.label(
                bar.part(second + 16., 0., bar.w - second - 18., 30.),
                if small { "Wrap" } else { "Wrap below" },
                12.5,
                WHITE,
            );
            let x = if small { 136. } else { 242. };
            if bar.w - esc > x + 67. {
                c.icon(bar.at() + p(x, 7.), "rotate-ccw", 16., BLUE);
                c.caption(
                    bar.part(x + 20., 0., bar.w - x - esc - 20., 30.),
                    if bar.w - esc > x + 141. {
                        "Center to replace"
                    } else {
                        "Replace"
                    },
                    12.5,
                    WHITE,
                );
            }
        }
        if esc > 0. {
            c.outline(bar.part(bar.w - 87., 5., 31., 20.), 4., HOVER, EDGE);
            c.text(bar.at() + p(bar.w - 82., 8.), "Esc", 11., DIM);
            c.text(bar.at() + p(bar.w - 50., 7.), "Cancel", 12., DIM)
        }
    }
}
