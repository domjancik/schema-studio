use super::*;
use schema_rs::model::OutputConfig;

#[derive(Clone, Default)]
pub(crate) struct State {
    pub active: bool,
    pub stopping: bool,
    pub frames: u64,
    pub rate: f32,
    pub note: String,
    pub failed: bool,
}
impl State {
    pub fn busy(&self) -> bool {
        self.active
    }
    pub fn label(&self) -> &'static str {
        if self.stopping {
            "Stopping"
        } else if self.active && self.frames == 0 {
            "Starting"
        } else if self.active {
            "Live"
        } else if self.failed {
            "Failed"
        } else if !self.note.is_empty() {
            "Stopped"
        } else {
            "Capture only"
        }
    }
    pub fn tone(&self) -> u32 {
        if self.failed {
            ROSE
        } else if self.active || !self.note.is_empty() {
            GOLD
        } else {
            MINT
        }
    }
}
#[derive(PartialEq, Clone)]
pub(crate) struct Plan {
    pub config: OutputConfig,
    pub authored: OutputConfig,
    pub serial: u64,
    pub routes: BTreeMap<String, BTreeSet<u16>>,
    pub slots: BTreeMap<(String, u16), Vec<bool>>,
    pub held: BTreeMap<(String, u16), Vec<bool>>,
    omitted: bool,
}
impl Plan {
    pub(super) fn new(p: &Project, serial: u64) -> Result<Self, String> {
        p.validate()?;
        let config = p.output.clone();
        let mut routes = BTreeMap::<String, BTreeSet<u16>>::new();
        let mut omitted = false;
        let mut slots = BTreeMap::new();
        for f in &p.fixtures {
            for span in spans(p, f)? {
                if config.transport.is_art_net()
                    || (f.output.is_empty() && span.universe == config.universe)
                {
                    let mask = slots
                        .entry((f.output.clone(), span.universe))
                        .or_insert_with(|| vec![false; 512]);
                    mask[span.start..span.start + span.length].fill(true);
                    routes
                        .entry(f.output.clone())
                        .or_default()
                        .insert(span.universe);
                } else {
                    omitted = true
                }
            }
        }
        if routes.is_empty() {
            return Err(if config.transport.is_art_net() {
                "Patch a fixture first".into()
            } else {
                format!("No fixtures on Main U{}", config.universe)
            });
        }
        Ok(Self {
            authored: config.clone(),
            config,
            serial,
            routes,
            slots,
            held: Default::default(),
            omitted,
        })
    }
    pub(super) fn summary(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.config != self.authored {
            lines.push("This computer · output overrides".into());
        }
        if self.config.transport.is_art_net() {
            for (id, universes) in &self.routes {
                let address = self
                    .config
                    .destinations
                    .get(id)
                    .map_or(&self.config.target, |d| &d.target);
                lines.push(format!("{} · {address}", route_name(id)));
                let names = universes
                    .iter()
                    .map(|u| format!("U{u}"))
                    .collect::<Vec<_>>();
                lines.push(names.join("  "));
            }
        } else {
            lines.push(format!("USB · {}", self.config.device));
            lines.push(format!("Main · U{} only", self.config.universe));
            if self.omitted {
                lines.push("Other routes stay off".into())
            }
        }
        lines
    }
}
pub(super) struct Review {
    pub(super) plan: Plan,
    pub(super) until: f64,
}
impl Studio {
    pub(crate) fn output_state(&self) -> State {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.link.port.bus.state()
        }
        #[cfg(target_arch = "wasm32")]
        {
            State::default()
        }
    }
    pub(crate) fn stop_output(&mut self, _reason: &str) {
        self.transport.live.stop(_reason, &self.output_state());
        self.transport.review = None;
        self.transport.notice.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.link.port.bus.stop(_reason);
    }
    pub(super) fn restriction(&self) -> Option<&'static str> {
        if cfg!(target_arch = "wasm32") {
            return Some("Use desktop for local output");
        }
        if self.node.devices_remote() {
            return Some("Disconnect node to send locally");
        }
        if !self.mode.is_empty()
            || setting("ATELIER_CAPTURE").is_some()
            || setting("trial").is_some()
        {
            return Some("Capture session · output off");
        }
        #[cfg(feature = "dev-reload")]
        if crate::dev_reload::client() {
            return Some("Dev reload · output off");
        }
        if !self.doc.project.output.transport.is_art_net()
            && !cfg!(any(windows, target_os = "macos"))
        {
            return Some("USB requires Windows or macOS");
        }
        if self.debug {
            return Some("Exit debug before output");
        }
        if self.rig.test.is_some() {
            return Some("Release channel test first");
        }
        if self.node.devices.busy() {
            return Some("Waiting for USB discovery");
        }
        None
    }
    pub(super) fn reviewed_plan(&self) -> Result<Plan, String> {
        if let Some(reason) = self.restriction() {
            return Err(reason.into());
        }
        if self.output_state().busy() {
            return Err("Output already active".into());
        }
        if self.rig.tick == 0 || self.rig.revision != self.serial || !self.rig.message.is_empty() {
            return Err("Wait for a valid engine frame".into());
        }
        self.sender_plan(&self.doc.project, self.serial)
    }
    pub(super) fn output_action(&mut self, k: &str) -> Result<(), String> {
        match k {
            "quick" | "details" | "apply" | "auto" | "policy" | "next" | "prev" => {
                self.live_action(k)
            }
            "setup" => {
                self.transport.live.close();
                self.transport.review = None;
                self.desk_action("graph")?;
                self.show("Transport");
                Ok(())
            }
            "stop" => {
                self.stop_output("");
                Ok(())
            }
            "cancel" => {
                self.transport.live.close();
                self.transport.review = None;
                Ok(())
            }
            "review" => {
                self.transport.review = None;
                let plan = self.reviewed_plan()?;
                self.transport.choosing = false;
                self.transport.review = Some(Review {
                    plan,
                    until: now() + 60.,
                });
                Ok(())
            }
            "confirm" => {
                let review = self.transport.review.take().ok_or("Review output first")?;
                if now() >= review.until || self.reviewed_plan()? != review.plan {
                    return Err("Review the current routing again".into());
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.start_reviewed(review.plan)
                }
                #[cfg(target_arch = "wasm32")]
                Err("Use desktop for local output".into())
            }
            _ => Err("Unknown output action".into()),
        }
    }
    pub(super) fn output_controls(
        &self,
        c: &mut Canvas,
        take: &mut impl FnMut(f32) -> Box2,
        w: f32,
        state: &State,
    ) -> bool {
        let button = |c: &mut Canvas, q: Box2, k: &str, icon: &'static str, text: &str, tone| {
            c.action(q.part(0., 0., w, 32.), k, icon, text, tone);
        };
        let message = |c: &mut Canvas, take: &mut dyn FnMut(f32) -> Box2, text: &str, tone| {
            let mut start = 0;
            let mut width = 0.;
            for (i, ch) in text.char_indices() {
                let len = crate::panel_kit::width(&ch.to_string(), 12.);
                if width + len > w - 6. && i > start {
                    c.caption(take(19.), &text[start..i], 12., tone);
                    start = i;
                    width = 0.;
                }
                width += len;
            }
            c.caption(take(22.), &text[start..], 12., tone);
        };
        if state.busy() {
            button(c, take(38.), "tx:output:stop", "power", "Stop output", ROSE);
            let line = if self.black {
                "Blackout active".into()
            } else if state.frames == 0 {
                "Opening sender…".into()
            } else if state.rate > 0. {
                format!("{:.1} fps · {} sent", state.rate, state.frames)
            } else {
                format!("{} frames sent", state.frames)
            };
            c.caption(take(23.), &line, 12., GOLD);
            let on = self.auto_patch();
            button(
                c,
                take(38.),
                "tx:output:auto",
                "workflow",
                if on {
                    "Auto-apply patch · On"
                } else {
                    "Auto-apply patch · Off"
                },
                if on { GOLD } else { WHITE },
            );
            message(
                c,
                take,
                if on {
                    "Same routes only · hold freed channels"
                } else {
                    "Review channel changes while live"
                },
                DIM,
            );
            return false;
        }
        if let Some(reason) = self.restriction() {
            message(c, take, reason, DIM);
            return false;
        }
        if let Some(review) = &self.transport.review
            && review.plan.serial == self.serial
            && now() < review.until
        {
            let plan = &review.plan;
            let name = if plan.config.transport.is_art_net() {
                "Art-Net"
            } else {
                "Open DMX"
            };
            c.section(
                take(30.),
                "cable",
                name,
                &format!("{} fps", plan.config.fps),
            );
            for line in plan.summary() {
                message(c, take, &line, WHITE)
            }
            message(c, take, "This will control physical fixtures.", GOLD);
            if self.black {
                message(c, take, "Blackout is active.", ROSE)
            }
            if self.paused {
                message(c, take, "Playback is paused.", GOLD)
            }
            button(c, take(38.), "tx:output:cancel", "x", "Cancel", WHITE);
            button(
                c,
                take(38.),
                "tx:output:confirm",
                "power",
                "Start sending",
                GOLD,
            );
            return true;
        }
        if !self.transport.notice.is_empty() {
            message(c, take, &self.transport.notice, ROSE)
        } else if !state.note.is_empty() {
            message(c, take, &state.note, state.tone())
        }
        button(
            c,
            take(39.),
            "tx:output:review",
            "power",
            "Enable output…",
            MINT,
        );
        false
    }
}
