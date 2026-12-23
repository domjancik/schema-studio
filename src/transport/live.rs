//! Session-only live output actions. A pending edit is not the active document.
use super::{
    output::{Plan, State},
    *,
};
use schema_rs::model::Fixture;

#[derive(Default)]
pub(super) struct Session {
    pub open: bool,
    page: usize,
    pub(super) approved: Option<Plan>,
    pub auto: bool,
    change: Option<Box<Change>>,
    applying: bool,
    zero: bool,
}
type AfterPatch = Box<dyn FnOnce(&mut Studio) + Send + Sync>;
struct Change {
    after: Option<AfterPatch>,
    serial: u64,
    next: Doc,
    what: String,
    history: Option<bool>,
    lines: Vec<String>,
    stop: bool,
    vacated: usize,
}

impl Session {
    pub fn close(&mut self) {
        self.open = false;
        self.page = 0;
        self.change = None;
        self.zero = false;
    }
    pub fn stop(&mut self, reason: &str, state: &State) {
        if !reason.is_empty() || !state.note.is_empty() || state.failed || state.frames == 0 {
            self.approved = None;
        }
        self.auto = false;
        self.close();
    }
}

fn patched(p: &Project) -> BTreeMap<&str, &Fixture> {
    p.fixtures
        .iter()
        .filter(|f| f.output != map_add::NO_OUTPUT)
        .map(|f| (f.id.as_str(), f))
        .collect()
}
fn describe(p: &Project, f: &Fixture) -> String {
    let model = f
        .dmx_model
        .clone()
        .unwrap_or_else(|| format!("{:?}", f.model));
    format!(
        "{} · {} · {}",
        model,
        route_name(&f.output),
        repatch::occupied(p, f)
    )
}
fn changes(a: &Project, b: &Project) -> Vec<String> {
    let mut lines = vec![];
    if a.output != b.output {
        for (label, p) in [("From", a), ("To", b)] {
            lines.push(format!("{label} {} · {} fps", destination(p), p.output.fps));
            for (id, dest) in &p.output.destinations {
                lines.push(format!("{} · {}", route_name(id), dest.target));
            }
        }
    }
    let old = patched(a);
    let new = patched(b);
    for id in old
        .keys()
        .chain(new.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let (prev, next) = (old.get(id), new.get(id));
        if let (Some(x), Some(y)) = (prev, next) {
            if x.address == y.address
                && x.universe == y.universe
                && x.output == y.output
                && x.model == y.model
                && x.dmx_model == y.dmx_model
                && x.pixel_positions.len() == y.pixel_positions.len()
                && x.dmx_model
                    .as_ref()
                    .is_none_or(|k| a.dmx_models.get(k) == b.dmx_models.get(k))
            {
                continue;
            }
        }
        let name = next.or(prev).unwrap().name.as_str();
        lines.push(format!(
            "{name}  ·  {}",
            prev.map_or_else(|| "New".into(), |f| describe(a, f))
        ));
        lines.push(format!(
            "→ {}",
            next.map_or_else(|| "Removed from patch".into(), |f| describe(b, f))
        ));
    }
    lines
}
fn destination(p: &Project) -> String {
    let c = &p.output;
    if c.transport.is_art_net() {
        format!("Art-Net · {}", c.target)
    } else {
        format!("USB · {} · U{}", c.device, c.universe)
    }
}

impl Studio {
    // Apply selection and layout changes only after the edit itself succeeds.
    pub(crate) fn after_patch(
        &mut self,
        result: Result<(), String>,
        after: impl FnOnce(&mut Studio) + Send + Sync + 'static,
    ) -> Result<(), String> {
        if result.is_ok() {
            after(self);
        } else if let Some(pending) = &mut self.transport.live.change {
            pending.after = Some(Box::new(after));
        }
        result
    }
    pub(crate) fn auto_patch(&self) -> bool {
        self.transport.live.auto
    }
    pub(crate) fn live_open(&self) -> bool {
        self.transport.live.open
    }
    pub(crate) fn live_armed(&self) -> bool {
        let state = self.output_state();
        self.transport.live.approved.is_some() && !state.failed && state.note.is_empty()
    }
    pub(crate) fn output_footer(&self, c: &mut Canvas, r: Box2, state: &State) {
        let (k, label, tone) = if state.busy() {
            (
                "tx:output:stop",
                if state.stopping {
                    "Stopping…"
                } else {
                    "Stop output"
                },
                ROSE,
            )
        } else if state.failed || !state.note.is_empty() || !self.transport.notice.is_empty() {
            ("tx:output:details", "Output issue", ROSE)
        } else if self.live_armed() {
            ("tx:output:quick", "Resume output", GOLD)
        } else {
            ("tx:output:quick", "Enable output…", MINT)
        };
        c.action(r, k, "power", label, tone);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_reviewed(&mut self, plan: Plan) -> Result<(), String> {
        self.link.port.start(plan.clone())?;
        self.transport.live.auto = false;
        self.transport.live.approved = Some(plan);
        self.transport.live.close();
        Ok(())
    }

    pub(super) fn live_action(&mut self, k: &str) -> Result<(), String> {
        match k {
            "quick" | "details" => {
                self.transport.live.close();
                self.transport.review = None;
                self.transport.live.open = true;
                if !self.output_state().busy() {
                    let plan = self.reviewed_plan()?;
                    #[cfg(not(target_arch = "wasm32"))]
                    if k == "quick"
                        && self.live_armed()
                        && self.transport.live.approved.as_ref().is_some_and(|p| {
                            p.authored == plan.authored
                                && p.config == plan.config
                                && p.routes == plan.routes
                                && p.slots == plan.slots
                        })
                    {
                        return self.start_reviewed(plan);
                    }
                    self.transport.review = Some(super::output::Review {
                        plan,
                        until: now() + 60.,
                    });
                }
            }
            "prev" => self.transport.live.page = self.transport.live.page.saturating_sub(1),
            "next" => self.transport.live.page += 1,
            "policy" => self.transport.live.zero = !self.transport.live.zero,
            "auto" if self.output_state().busy() => {
                self.transport.live.auto = !self.transport.live.auto;
            }
            "apply" => {
                let change = self
                    .transport
                    .live
                    .change
                    .take()
                    .ok_or("Review a patch first")?;
                self.transport.live.open = false;
                if self.serial != change.serial || self.desk.open && self.desk.locked {
                    self.transport.live.close();
                    return Err("Project changed · review the patch again".into());
                }
                if change.stop {
                    self.stop_output("Routing changed · review before enabling");
                }
                self.transport.live.applying = true;
                let result = if let Some(redo) = change.history {
                    self.history_step(redo);
                    Ok(())
                } else {
                    let after = change.after;
                    self.commit(change.next, &change.what).map(|()| {
                        if let Some(after) = after {
                            after(self);
                        }
                    })
                };
                self.transport.live.applying = false;
                self.transport.live.zero = false;
                return result;
            }
            _ => return Err("Output is not active".into()),
        }
        Ok(())
    }

    // Called before the history cursor or the running engine moves.
    pub(crate) fn guard_patch(
        &mut self,
        next: &Doc,
        what: &str,
        history: Option<bool>,
    ) -> Result<Option<Plan>, String> {
        if replaces_project(what) {
            return Ok(None);
        }
        let state = self.output_state();
        if !state.busy() && self.transport.live.approved.is_none() {
            return Ok(None);
        }
        let a = &self.doc.project;
        let b = &next.project;
        if a.output == b.output && a.fixtures == b.fixtures && a.dmx_models == b.dmx_models {
            return Ok(None);
        }
        let lines = changes(a, b);
        if lines.is_empty() {
            return Ok(None);
        }
        if self.preview {
            return Err("Release to review routing".into());
        }
        if !state.busy() || state.stopping {
            self.transport.live.approved = None;
            return Ok(None);
        }
        let next_plan = self.sender_plan(b, self.serial + 1).ok();
        let old = self.sender_plan(a, self.serial)?;
        let validation = schema_rs::output_patch::plan_repatch(
            &self.doc.playback_project(),
            &next.playback_project(),
        );
        let stop = a.output != b.output
            || next_plan.is_none()
            || validation.is_err()
            || self
                .transport
                .live
                .approved
                .as_ref()
                .is_some_and(|p| p.config != old.config);
        let vacated = validation
            .as_ref()
            .map_or(0, |plan| plan.vacated.iter().map(|s| s.length).sum());
        let same_routes = next_plan.as_ref().is_some_and(|p| p.routes == old.routes);
        let auto = self.auto_patch() && same_routes && !stop;
        if !self.transport.live.applying && !auto {
            self.transport.live.close();
            self.transport.live.open = true;
            self.transport.live.change = Some(Box::new(Change {
                after: None,
                serial: self.serial,
                next: next.clone(),
                what: what.into(),
                history,
                lines,
                stop,
                vacated,
            }));
            return Err("Live patch pending · original routing still running".into());
        }
        if stop {
            return Err("Stop output before changing destination".into());
        }
        Ok(next_plan)
    }

    // Only queue a switch after history accepts the transaction, immediately
    // before publishing its first engine job. A rejected edit cannot arm a
    // later, unrelated revision.
    pub(crate) fn queue_patch(&mut self, _patch: Option<Plan>) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(plan) = _patch {
            if let Err(reason) = self
                .link
                .port
                .bus
                .repatch(plan.clone(), !self.transport.live.zero)
            {
                self.stop_output(&reason);
                return;
            }
            self.transport.live.approved = self.transport.live.applying.then_some(plan);
        }
    }

    pub(crate) fn paint_output_review(&self, c: &mut Canvas) {
        let live = &self.transport.live;
        let state = self.output_state();
        let mut lines = Vec::new();
        let mut apply = None;
        let mut policy = false;
        let mut details = true;
        let heading = if let Some(change) = &live.change {
            lines.clone_from(&change.lines);
            details = false;
            apply = Some((
                "tx:output:apply",
                if change.stop {
                    "Stop & apply"
                } else {
                    "Apply live patch"
                },
            ));
            policy = !change.stop && change.vacated > 0;
            if change.stop {
                lines.push("Sender will stop. Review output to restart.".into());
            }
            if state.busy() {
                "Live patch · old routing still running"
            } else {
                "Patch · output stopped"
            }
        } else if state.busy() {
            lines.push(format!(
                "{} frames sent · {:.1} fps",
                state.frames, state.rate
            ));
            if let Some(plan) = &live.approved {
                lines.extend(plan.summary());
            }
            "Live output"
        } else if let Some(review) = &self.transport.review {
            lines.extend(review.plan.summary());
            lines.push(format!(
                "{} fps · controls physical fixtures",
                review.plan.config.fps
            ));
            if self.black {
                lines.push("Blackout is active".into());
            }
            if self.paused {
                lines.push("Playback is paused".into());
            }
            if review.plan.serial == self.serial && now() < review.until {
                apply = Some(("tx:output:confirm", "Start sending"));
            } else {
                lines.push("Review expired · reopen output".into());
            }
            "Review output"
        } else {
            lines.push(destination(&self.doc.project));
            "Output setup"
        };
        if !self.transport.notice.is_empty() {
            lines.insert(0, self.transport.notice.clone());
        } else if !state.note.is_empty() {
            lines.insert(0, state.note.clone());
        }
        let w = (self.size.x - 16.).min(482.);
        let inner = w - 24.;
        let count = ((self.size.y - 198.) / 22.).floor().clamp(1., 8.) as usize;
        let mut wrapped = vec![];
        for line in lines {
            wrapped.extend(ui_core::interaction::wrap(&line, inner - 4., |t| {
                panel_kit::width(t, 12.)
            }));
        }
        let pages = wrapped.len().div_ceil(count).max(1);
        let page = live.page.min(pages - 1);
        let rows = wrapped.len().min(count).max(1);
        let h = 126.
            + rows as f32 * 22.
            + if policy || details && state.busy() {
                36.
            } else {
                0.
            };
        let bottom = if self.desk.open {
            38.
        } else if phone::compact(self.size) {
            8.
        } else {
            32.
        };
        let q = rect(
            if self.desk.open {
                (self.size.x - w - 8.).max(8.)
            } else {
                8.
            },
            (self.size.y - h - bottom).max(6.),
            w,
            h,
        );
        c.hits.clear();
        c.text_area = None;
        c.hit(
            rect(0., 0., self.size.x, self.size.y),
            "tx:output:cancel",
            "Close review",
        );
        c.outline(q, 10., BASE, EDGE);
        c.hit(q, "body", "Output review");
        let row = |y, h| q.part(12., y, inner, h);
        if state.busy() {
            c.caption(
                row(8., 26.).part(0., 0., inner - 106., 26.),
                heading,
                14.,
                GOLD,
            );
            c.btn(
                row(6., 28.).part(inner - 100., 0., 100., 28.),
                "black",
                if self.black {
                    "Release black"
                } else {
                    "Blackout"
                },
                self.black,
            );
        } else {
            c.caption(row(8., 26.), heading, 14., GOLD);
        }
        for (i, line) in wrapped.iter().skip(page * count).take(rows).enumerate() {
            c.caption(
                row(38. + i as f32 * 22., 22.),
                line,
                12.,
                if i == 0 && (!self.transport.notice.is_empty() || state.failed) {
                    ROSE
                } else {
                    WHITE
                },
            );
        }
        let y = 38. + rows as f32 * 22.;
        if pages > 1 {
            c.btn(
                row(y, 29.).part(0., 0., 44., 29.),
                "tx:output:prev",
                "‹",
                false,
            );
            c.caption(
                row(y, 29.).part(54., 0., 65., 29.),
                &format!("{} / {}", page + 1, pages),
                12.,
                DIM,
            );
            c.btn(
                row(y, 29.).part(119., 0., 44., 29.),
                "tx:output:next",
                "›",
                false,
            );
        }
        if details && !state.busy() {
            c.action(
                row(y, 30.).part(inner - 104., 0., 104., 30.),
                "tx:output:setup",
                "settings-2",
                "Transport",
                WHITE,
            );
        }
        if state.busy() {
            c.action(
                row(y, 30.).part(inner - 106., 0., 106., 30.),
                "tx:output:stop",
                "power",
                "Stop output",
                ROSE,
            );
        }
        if policy {
            let n = live.change.as_ref().unwrap().vacated;
            c.btn(
                row(y + 34., 30.),
                "tx:output:policy",
                &format!(
                    "{n} freed channels · {}",
                    if live.zero {
                        "Send zero"
                    } else {
                        "Hold last sent"
                    }
                ),
                live.zero,
            );
        } else if details && state.busy() {
            c.btn(
                row(y + 34., 30.),
                "tx:output:auto",
                if live.auto {
                    "Auto-apply on same routes · On"
                } else {
                    "Auto-apply on same routes · Off"
                },
                live.auto,
            );
        }
        let buttons = row(h - 46., 34.);
        let half = (inner - 8.) * 0.5;
        c.btn(
            buttons.part(0., 0., half, 34.),
            "tx:output:cancel",
            if details { "Close" } else { "Discard" },
            false,
        );
        if let Some((k, label)) = apply {
            c.action(
                buttons.part(half + 8., 0., half, 34.),
                k,
                "check",
                label,
                GOLD,
            );
        } else if state.busy() {
            c.action(
                buttons.part(half + 8., 0., half, 34.),
                "tx:output:setup",
                "settings-2",
                "Transport",
                WHITE,
            );
        }
    }
}
