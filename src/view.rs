use crate::*;
impl Studio {
    pub fn frame(&mut self, size: P) {
        #[cfg(target_arch = "wasm32")]
        self.receive();
        self.poll_scene();
        self.poll_map_art();
        let current = now();
        // Finish short transitions on a late frame rather than slowing the UI clock.
        let dt = (current - self.last).clamp(0., 1.) as f32;
        if self.mode != "" && current - self.start >= 10. {
            self.metrics.push((current - self.last) * 1000.)
        }
        if self.reduced
            || self
                .edited
                .is_some_and(|(_, start)| self.time - start > 0.26)
        {
            self.edited = None;
        }
        self.mirrors.clear();
        self.last = current;
        if self.size != size
            && self.popup.as_ref().is_some_and(|m| {
                m.rows
                    .first()
                    .is_some_and(|r| r.0.starts_with("direction:"))
            })
        {
            self.popup = None;
            self.focus.clear();
        }
        self.size = size;
        #[cfg(target_arch = "wasm32")]
        self.receive_pairing_link();
        self.sync_dial();
        if let Some(m) = &mut self.selector {
            m.layout(size)
        }
        if let Some(m) = &mut self.palette {
            m.layout(size)
        }
        if crate::phone::compact(size) || !self.layout.views.contains_key(&self.active) {
            self.activate_view(0);
        }
        self.sync_view();
        let stale = self.layout.views.len();
        self.layout.views.retain(|_, v| {
            v.fixture == DIR || self.doc.project.fixtures.iter().any(|f| f.id == v.fixture)
        });
        if stale != self.layout.views.len() {
            self.activate_view(0);
            self.publish(false);
            self.say("Released unavailable fixture pins");
        }
        self.tick += 1;
        self.nav.guide.host.retain(&self.layout);
        self.time += dt;
        self.toast -= dt;
        self.pulse -= dt;
        if let Some(r) = self.link.poll() {
            self.ingest(r);
        }
        #[cfg(not(target_arch="wasm32"))]
        self.sharing.poll();
        self.sync_node();
        self.sync_audition();
        if let Some(d) = &mut self.drag {
            d.tilt *= (-dt * 12.).exp()
        }
        if !self.mode.is_empty() {
            self.replay((current - self.start) as f32)
        }
        let mut c = Canvas {
            at: self.at,
            focus: self.focus.clone(),
            ..Default::default()
        };
        self.slots.clear();
        self.stage = Box2::default();
        if self.desk.open {
            self.paint_desk(&mut c);
            self.enter_show_region(&c);
            self.paint_dial(&mut c);
            self.paint_focus(&mut c);
            self.overlay(&mut c);
            self.canvas = c;
            #[cfg(target_arch = "wasm32")]
            self.web();
            return;
        }
        let tiles = self.layout.tiles(self.size);
        if !tiles
            .panes
            .iter()
            .any(|(i, _)| *i == self.selection_ui.camera && self.layout.kind(*i) == Some("Stage"))
            && let Some((id, _)) = tiles
                .panes
                .iter()
                .find(|(i, _)| self.layout.kind(*i) == Some("Stage"))
        {
            self.camera_for(*id);
        }
        self.split_bars(&mut c, &tiles, 0);
        for &(i, q) in &tiles.panes {
            let Some(k) = self.layout.kind(i).map(str::to_owned) else {
                continue;
            };
            let mobile = crate::phone::compact(size);
            let group = (!mobile && self.layout.maximized.is_none())
                .then(|| self.layout.float_root(i))
                .flatten();
            let float = group.is_some();
            if let Some(bounds) = tiles.float_bounds.get(&i) {
                c.fill(bounds.shift(p(3., 6.)).inset(-3.), 11., 0x070b13);
                self.split_bars(&mut c, &tiles, i);
            }
            let scope = self.view_scope(i);
            c.scope = scope;
            c.pane = i;
            c.clip(q);
            c.hit(q, "body", "Panel");
            let is_stage = k == "Stage";
            if !is_stage {
                c.outline(q, 9., BASE, if float { 0x46647a } else { EDGE })
            }
            let b = crate::phone::body(size, q, &k, self.layout.phone.handheld);
            c.clip(b);
            let inactive = scope != self.active;
            let old = (
                self.stack_area,
                self.last_stack,
                self.fit_scale,
                self.edited,
                c.quick_anchor,
                self.slots.len(),
            );
            let mut saved = self.swap_for_draw(scope);
            let mut drag = None;
            if inactive {
                if k == "Stack" {
                    drag = self.drag.take();
                    c.quick_anchor = None;
                }
                self.edited = None;
            }
            if is_stage {
                if i == self.selection_ui.camera || self.trace_mode {
                    if self.stage.w == 0. {
                        self.stage_bounds(b);
                    } else {
                        self.mirrors.push((b, self.camera));
                    }
                    self.paint_stage(&mut c, b);
                } else {
                    let primary = (self.stage, self.camera, self.scenery.fitted);
                    let (cam, fitted) = self
                        .selection_ui
                        .cameras
                        .get(&i)
                        .copied()
                        .unwrap_or((Camera::default(), None));
                    self.camera = cam;
                    self.scenery.fitted = fitted;
                    self.stage_bounds(b);
                    self.paint_stage(&mut c, b);
                    self.selection_ui
                        .cameras
                        .insert(i, (self.camera, self.scenery.fitted));
                    self.mirrors.push((b, self.camera));
                    (self.stage, self.camera, self.scenery.fitted) = primary;
                }
            } else if k == "Stack" {
                self.tree(&mut c, b, i)
            } else {
                self.panel(&mut c, i, b, &k)
            }
            c.pop();
            if inactive {
                if k == "Stack" {
                    self.drag = drag.take();
                    if self
                        .drag
                        .as_ref()
                        .is_some_and(|d| d.key.starts_with("block:"))
                    {
                        self.slots.truncate(old.5);
                    }
                    self.stack_area = old.0;
                    self.last_stack = old.1;
                    self.fit_scale = old.2;
                    c.quick_anchor = old.4;
                }
                self.edited = old.3;
            }
            if let Some(mut v) = saved.take() {
                v.exchange(self);
            }
            if b.y - q.y < 2. {
                c.pop();
                continue;
            }
            let h = q.part(0., 0., q.w, 39.);
            c.fill(h, 0., 0x161f2d);
            c.fill(h.part(0., 38., h.w, 1.), 0., EDGE);
            let header = h;
            let can_expand = !mobile && (tiles.panes.len() > 1 || self.layout.maximized == Some(i));
            let temporary = !mobile && self.nav.windows.transient.contains_key(&i);
            let h = if temporary {
                header.part(0., 0., header.w - 64., header.h)
            } else if can_expand {
                header.part(0., 0., header.w - 32., header.h)
            } else {
                header
            };
            let accent = match k.as_str() {
                "Stack" => LILAC,
                "Inspector" => BLUE,
                "Output" => GOLD,
                _ => MINT,
            };
            let toggle = h.part(4., 5., 31., 28.);
            let hot = toggle.has(self.at)
                || self.popup.as_ref().is_some_and(|m| {
                    m.rows
                        .first()
                        .is_some_and(|row| row.0 == format!("direction:{i}:4"))
                });
            c.fill(toggle, 6., if hot { HOVER } else { BASE });
            c.icon(
                h.at() + p(7., 11.),
                crate::menu::widget(&k),
                16.,
                if hot || k == "Output" { MINT } else { DIM },
            );
            c.icon(
                h.at() + p(23., 14.),
                "chevron-down",
                11.,
                if hot { MINT } else { DIM },
            );
            if !mobile && h.w > 415. && k != "Stage" && !crate::fixture_views::supported(&k) {
                for j in 0..2 {
                    for l in 0..3 {
                        c.dot(
                            h.at() + p(h.w * 0.5 - 6. + l as f32 * 5., 17. + j as f32 * 5.),
                            1.3,
                            0x728299,
                        )
                    }
                }
            }
            let budget = h.w
                - if !mobile && crate::fixture_views::supported(&k) {
                    if k == "Inspector" {
                        148.
                    } else if k == "Stack" && h.w >= 203. {
                        h.w - 94.
                    } else {
                        109.
                    }
                } else if k == "Stage" {
                    if h.w < 299. { 151. } else { 242. }
                } else if matches!(k.as_str(), "Inspector" | "Fixtures") {
                    116.
                } else {
                    77.
                };
            if k != "Stack" || h.w >= 236. {
                if budget >= crate::panel_kit::width(&k, 15.) {
                    c.heading(h.at() + p(37., 10.), &k, 15., WHITE);
                } else {
                    c.caption(h.part(35., 0., budget + 2., 38.), &k, 13., WHITE);
                }
            }
            c.hit(header, format!("pane:{i}"), &format!("Change or split {k}"));
            if k == "Stage" && h.w < 299. {
                let width = ((h.w - 79.) * 0.5).clamp(16., 32.);
                c.action(
                    h.part(h.w - 42. - width * 2., 6., width, 26.),
                    "reference",
                    "eye",
                    if self.trace_mode {
                        "Live view"
                    } else {
                        "Reference"
                    },
                    if self.trace_mode { MINT } else { WHITE },
                );
                c.action(
                    h.part(h.w - 38. - width, 6., width, 26.),
                    "home",
                    "rotate-ccw",
                    "Fit scene",
                    WHITE,
                );
            } else if k == "Stage" {
                c.btn(
                    h.part(h.w - 202., 6., 98., 26.),
                    "reference",
                    if self.trace_mode {
                        "Live view"
                    } else {
                        "Reference"
                    },
                    self.trace_mode,
                );
                c.btn(h.part(h.w - 97., 6., 56., 26.), "home", "Fit", false)
            }
            if !mobile && crate::fixture_views::supported(&k) {
                let swap = self.swap_for_draw(scope);
                self.view_header(&mut c, h, i, &k);
                if let Some(mut v) = swap {
                    v.exchange(self);
                }
            }
            if mobile && k == "Stack" {
                self.stack_controls(&mut c, h, h.w - 40., false);
            }
            if k == "Fixtures" {
                c.action(
                    h.part(h.w - 74., 6., 32., 26.),
                    "newfixture",
                    "plus",
                    "Add fixture",
                    MINT,
                )
            }
            if k == "Block library" && h.w > 205. {
                c.text(
                    h.at() + p(142., 13.),
                    self.browser.choices.len().to_string(),
                    11.,
                    accent,
                )
            }
            if k == "Inspector" && h.w>265. {
                let b=h.part(h.w-if mobile{112.}else{145.},2.,32.,35.);
                c.dot(b.center(),10.,EDGE);
                c.dot(b.center(),8.,BASE);
                c.line(b.center()+p(0.,-8.),b.center()+p(0.,-4.),2.,MINT);
                c.dot(b.center(),2.,MINT);
                c.hit(b,"dial:wheel","Precision wheel");
            }
            if k == "Inspector" {
                let width = if !mobile && h.w < 150. { 26. } else { 32. };
                c.action(
                    h.part(h.w - 42. - width, 6., width, 26.),
                    "blockmenu",
                    "ellipsis",
                    "Block actions",
                    WHITE,
                )
            }
            if k == "Output" && h.w >= 210. {
                let state = self.output_state();
                c.dot(h.at() + p(h.w - 110., 19.), 3., state.tone());
                c.text(h.at() + p(h.w - 100., 12.), if state.busy() || state.failed {state.label()} else {"Capture"}, 12., state.tone())
            }
            if mobile {
                self.phone_header(&mut c, h, &k);
                c.pop();
                continue;
            }
            if can_expand {
                self.panel_button(
                    &mut c,
                    header.part(header.w - 66., 3., 31., 32.),
                    i,
                    format!("solo:{i}"),
                );
            }
            if temporary {
                let keep = header.part(header.w - 98., 4., 30., 30.);
                c.action(
                    keep,
                    format!("keep:{i}"),
                    "bookmark",
                    "Keep in workspace",
                    MINT,
                );
                c.fill(
                    header.part(0., 37., header.w, 2.),
                    0.,
                    panel_kit::blend(EDGE, MINT, 48),
                );
            }
            let close = header.part(header.w - 34., 3., 30., 31.);
            c.label(
                close.part(9., 0., 20., 30.),
                "×",
                18.,
                if close.has(self.at) { ROSE } else { MUTED },
            );
            c.hit(close, format!("close:{i}"), "Close widget");
            if group
                .and_then(|g| tiles.float_bounds.get(&g))
                .is_some_and(|r| q.end().distance(r.end()) < 1.)
            {
                let a = q.end();
                for x in [7., 12.] {
                    c.line(a - p(x, 4.), a - p(4., x), 1.6, MINT)
                }
                c.hit(
                    q.part(q.w - 19., q.h - 19., 19., 19.),
                    format!("resize:{i}"),
                    "Resize widget",
                )
            }
            c.pop()
        }
        self.motions.retain(|_, m| m.tick == self.tick);
        c.pane = 0;
        c.scope = self.active;
        self.toolbar(&mut c);
        if !self.quick.enabled
            && self.field.is_none()
            && self.drag.is_none()
            && self.popup.is_none()
        {
            if let Some(hit) = self.canvas.find(self.at).filter(|h| {
                self.quick.bounds.is_some_and(|b| b.has(self.at))
                    || self.layout.kind(h.pane) == Some("Stack")
            }) {
                c.scope = hit.scope;
            }
        }
        let swap = self.swap_for_draw(c.scope);
        self.paint_quick(&mut c);
        self.output_hint(&mut c);
        if let Some(mut v) = swap {
            v.exchange(self);
        }
        c.scope = self.active;
        self.paint_dial(&mut c);
        self.paint_picker(&mut c);
        self.paint_focus(&mut c);
        self.paint_guide_hint(&mut c);
        self.paint_arrange(&mut c);
        self.paint_keyboard(&mut c);
        self.overlay(&mut c);
        self.canvas = c;
        #[cfg(target_arch = "wasm32")]
        self.web();
        if !self.mode.is_empty() && current - self.start > self.seconds {
            let trace = json!({"name":self.mode,"elapsed":current-self.start,"intervals":self.metrics,"ticks":self.rig.tick,"late":self.rig.peak,"misses":self.rig.misses,"revision":self.serial,"commands":self.events,"fixtures":self.doc.project.fixtures.len(),"last_us":self.rig.us,"busy_us":self.rig.busy,"channels":self.rig.channels,"size":[size.x,size.y],"engine_revision":self.rig.revision,"stage":[self.stage.w,self.stage.h],"error":self.rig.message});
            store("trace", Some(&trace.to_string()));
            self.mode.clear();
            #[cfg(not(target_arch = "wasm32"))]
            if setting("autoexit").is_some() {
                std::process::exit(0)
            }
        }
    }
    fn toolbar(&self, c: &mut Canvas) {
        if crate::phone::compact(self.size) {
            self.phone_toolbar(c);
            return;
        }
        let w = self.size.x;
        let h = self.size.y;
        c.fill(rect(0., 0., w, 59.), 0., 0x101722);
        c.fill(rect(0., 58., w, 1.), 0., EDGE);
        Self::studio_wordmark(c);
        c.text(p(155., 20.), "/", 15., MUTED);
        c.label(
            rect(179., 9., (w - 800.).clamp(94., 150.), 40.),
            &self.doc.project.name,
            16.,
            WHITE,
        );
        c.hit(rect(174., 11., 145., 37.), "open:Projects", "Projects");
        let mut anchor = if w < 930. { 277. } else { 306. };
        if w > 1200. {
            anchor = 550.;
            c.action(
                rect(342., 13., 101., 33.),
                "open:Projects",
                crate::menu::widget("Projects"),
                "Projects",
                WHITE,
            );
            c.action(
                rect(451., 13., 91., 33.),
                "open:Layers",
                crate::menu::widget("Layers"),
                "Layers",
                WHITE,
            )
        }
        c.action(
            rect(anchor, 13., if w < 930. { 34. } else { 99. }, 33.),
            "op:open",
            "clapperboard",
            "Show",
            MINT,
        );
        let mut end = w - 14.;
        let temporary = self.node.previewing();
        let space = if temporary {
            ((end - anchor - if w < 930. { 34. } else { 99. } - 536.) / 2.).clamp(0., 34.)
        } else {
            0.
        };
        for (t, k, width, active) in [
            ("+ Widget", "widgets", 98., true),
            ("Save", "save", 36., false),
            ("Redo", "redo", 36., false),
            ("Undo", "undo", 36., false),
            ("Help", "help", 74., false),
            (
                if temporary {
                    "Local blackout"
                } else {
                    "Blackout"
                },
                "black",
                96. + space,
                self.black,
            ),
            (
                if temporary {
                    if self.paused {
                        "Local resume"
                    } else {
                        "Local pause"
                    }
                } else if self.paused {
                    "Resume"
                } else {
                    "Pause"
                },
                "pause",
                92. + space,
                self.paused,
            ),
        ] {
            end -= width;
            let r = rect(end, 12., width, 34.);
            if k == "widgets" {
                c.fill(r, 7., if r.has(self.at) { 0x9aebd6 } else { MINT });
                c.icon(r.at() + p(10., 8.), crate::menu::widget("Widgets"), 18., BG);
                c.bold(r.at() + p(34., 8.), "Widgets", 13.5, BG);
                c.hit(r, k, t)
            } else {
                if matches!(k, "save" | "undo" | "redo") {
                    let icon = self.action_icon(k);
                    let dim = (k == "undo" && self.undo.is_empty())
                        || (k == "redo" && self.redo.is_empty());
                    if r.has(c.at) {
                        c.fill(r, 6., HOVER);
                        c.label(r.part(-1., 33., 45., 15.), t, 10., WHITE);
                    }
                    c.icon(
                        r.at() + p(9., 8.),
                        icon,
                        18.,
                        if dim { MUTED } else { WHITE },
                    );
                    c.hit(r, k, t)
                } else {
                    c.action(
                        r,
                        k,
                        self.action_icon(k),
                        t,
                        if active { MINT } else { WHITE },
                    )
                }
            }
            end -= 7.;
        }
        c.fill(rect(0., h - 26., w, 26.), 0., BG);
        let (status, tone) = self.node.badge();
        let badge = rect(8., h - 25., 132., 24.);
        let output = self.output_state();
        let label = match status {
            "Local" if output.busy() => if self.black {"Blackout"} else if output.frames==0 {"Starting…"} else if self.doc.project.output.transport.is_art_net() {"Live · Art-Net"} else {"Live · USB"},
            "Local" => "Local · Capture",
            "Connected" => "Node · Online",
            _ => status,
        };
        let label = self.node.edit_badge().unwrap_or(label);
        let pending = self.node.previewing() || self.node.has_changes();
        c.action(
            badge,
            if output.busy() { "tx:output:details" } else if pending { "node:changes" } else { "open:Node" },
            if output.busy() { "cable" } else if pending { "eye" } else { "workflow" },
            label,
            if pending || output.busy() {
                GOLD
            } else if status == "Local" {
                MINT
            } else {
                tone
            },
        );
        if end - anchor > 240. {
            let x = anchor + 107.;
            let width = (end - x).min(184.);
            let a = rect(x, 12., width, 34.);
            c.action(a, "palette", "commands", "Commands", WHITE);
        }
        let hint = c.port_hint.take();
        let palette_key = self.bindings.hint("palette");
        let default_hint = format!(
            "Drag headers to dock     /     Right-click a Block     /     {palette_key}  Commands"
        );
        let msg = if self.rig.late > 100. && self.toast <= 0. {
            "Engine behind    /    Check Diagnostics"
        } else if !self.rig.message.is_empty() {
            self.rig.message.as_str()
        } else if let Some(text) = hint.as_deref() {
            text
        } else if self.toast > 0. {
            &self.info
        } else if self.touch_input {
            "Swipe to scroll    /    Drag sideways from library    /    Hold a Block for actions"
        } else {
            default_hint.as_str()
        };
        let left = if output.busy() || !cfg!(target_arch="wasm32") && !self.node.devices_remote() && !pending {
            self.output_footer(c,rect(145., h - 25., 132., 24.),&output);
            if w >= 1120. {
                let cfg=&self.doc.project.output;
                let label=if output.busy() && output.rate>0. {format!("{:.1} fps", output.rate)}
                    else if cfg.transport.is_art_net(){cfg.target.clone()}else{format!("USB · U{}",cfg.universe)};
                c.action(rect(282.,h-25.,147.,24.),"tx:output:details","cable",&label,DIM);
                438.
            } else {286.}
        } else if temporary && w >= 700. && self.node.can_stop() {
            c.action(
                rect(145., h - 25., 132., 24.),
                "node:stop",
                "x",
                "Stop preview",
                GOLD,
            );
            286.
        } else {
            150.
        };
        #[cfg(not(target_arch="wasm32"))]
        let left=if self.sharing.busy() {
            c.action(rect(left,h-25.,110.,24.),"share:settings","scan",if self.rig.remote_preview {"Preview"}else{"Sharing"},GOLD);
            left+116.
        }else{left};
        c.label(
            rect(left, h - 26., (w - 410. - left).max(0.), 26.),
            msg,
            12.,
            DIM,
        );
        if w < left + 400. {return}
        let display = rect(w - 393., h - 25., 80., 24.);
        c.action(
            display,
            "display",
            "settings-2",
            &format!("{:.0}%", self.display.applied * 100.),
            DIM,
        );
        let status = rect(w - 302., h - 26., 292., 26.);
        c.caption(
            status.part(0., 0., 94., 26.),
            &format!("{} fixtures", self.doc.project.fixtures.len()),
            11.5,
            DIM,
        );
        c.readout(
            status.part(90., 0., 62., 26.),
            &self.rig.us.to_string(),
            11.5,
            DIM,
            false,
        );
        c.caption(status.part(155., 0., 20., 26.), "µs", 11.5, DIM);
        c.readout(
            status.part(179., 0., 113., 26.),
            &format!("Tick {:06}", self.rig.tick),
            11.5,
            DIM,
            false,
        );
    }
    pub(crate) fn paint_stage(&self, c: &mut Canvas, r: Box2) {
        c.hit(r, "orbit", "Orbit stage");
        if self.trace_mode {
            c.caption(
                self.status_rect(r),
                &format!("Study · {} spp · First 32 fixtures", self.spp),
                11.5,
                MINT,
            );
            self.scene_toolbar(c, r);
            return;
        }
        let (_, m) = self.camera.frame(self.view());
        if self.desk.spatial {
            self.spatial_overlay(c, r)
        }
        if !self.scenery.hide_handles {
            for j in 0..self.visible_count() {
                let f = &self.doc.project.fixtures[j];
                if let Some(pt) = project(m, self.position(j), self.view()) {
                    let a = pt * r.size() / self.view() + r.at();
                    if !r.inset(14.).has(a) {
                        continue;
                    }
                    let picked = f.id == self.doc.fixture || self.group.contains(&f.id);
                    if let Some(live) = project(m, self.pose(j).origin, self.view()) {
                        let end = live * r.size() / self.view() + r.at();
                        if end.distance(a) > 17. {
                            c.line(a, end, 1., if picked { MINT } else { 0x455270 });
                        }
                    }
                    let rgb = self.rgb(j);
                    let tone = if picked {
                        MINT
                    } else {
                        let z = rgb.max(V::splat(0.25)) * 255.;
                        ((z.x as u32) << 16) | ((z.y as u32) << 8) | (z.z as u32)
                    };
                    c.dot(a, if picked { 13. } else { 10.5 }, tone);
                    c.dot(a, if picked { 11.5 } else { 9.5 }, BG);
                    c.text(
                        a - p(6., 6.),
                        format!("{:02}", j + 1),
                        10.,
                        if picked { MINT } else { WHITE },
                    );
                    c.hit(
                        rect(a.x - 13., a.y - 13., 26., 26.),
                        format!("fixturepick:{}", f.id),
                        &f.name,
                    );
                    if a.distance(self.at) < 16. {
                        let tip = rect(a.x - 44., a.y + 17., 89., 25.);
                        c.fill(tip, 5., BASE);
                        c.label(tip.inset(5.), &f.name, 12., WHITE)
                    }
                }
            }
        }
        self.wiring(c, r, m);
        if !self.scenery.hide_handles {
            self.draw_gizmo(c, r)
        }
        self.scene_toolbar(c, r);
        let captured = self.rig.lights.iter().filter(|l| l.captured).count();
        let status = if self.black {
            "BLACKOUT"
        } else if self.paused {
            "PAUSED"
        } else if self.output_state().busy() {
            self.output_state().label()
        } else if captured == 0 {
            "NO CAPTURE"
        } else {
            "CAPTURE"
        };
        let name = if self.scenery.name.is_empty() {
            format!("{status}   /   3D")
        } else {
            format!("{status}   /   {}", self.scenery.name)
        };
        c.caption(
            self.status_rect(r),
            &name,
            11.5,
            if self.black { GOLD } else { MINT },
        );
        if !self.desk.open && self.doc.fixture_index().is_some() && r.h > 130. {
            self.stage_actions(c, r);
            return;
        }
        if r.h < 260. && self.scenery.until > self.time {
            return;
        }
        c.fill(
            r.part(7., r.h - 26., (r.w - 14.).min(307.), 22.),
            5.,
            0x0c1320,
        );
        let hint = r.part(12., r.h - 27., (r.w - 24.).min(298.), 24.);
        if self.touch_input || self.display.touch || crate::phone::compact(self.size) {
            let prefix = if hint.w >= 245. { 90. } else { 0. };
            if prefix > 0. {
                c.caption(hint, "Drag to orbit", 11., DIM);
            }
            crate::touch::camera_hint(c, hint.part(prefix,0.,hint.w-prefix,hint.h));
            return;
        }
        c.caption(
            hint,
            if r.w < 405. {
                "Drag to orbit · Wheel to zoom"
            } else {
                "Drag to orbit    ·    Right-drag to pan    ·    Wheel to zoom"
            },
            11.,
            DIM,
        )
    }
    pub(crate) fn studio_wordmark(c: &mut Canvas) {
        c.heading(p(57., 7.), "Schéma", 20., WHITE);
        c.text(p(58., 33.), "STUDIO", 11., MINT);
        if option_env!("SCHEMA_PREVIEW").is_some() {
            c.text(p(106., 33.), "Preview", 10., GOLD);
        }
    }
    fn overlay(&self, c: &mut Canvas) {
        if self.live_open() {
            self.paint_output_review(c);
            return;
        }
        if let Some(m) = &self.selector {
            c.scope = self.active;
            m.paint(c);
            return;
        }
        if let Some(m) = &self.palette {
            self.paint_palette(c, m);
            return;
        }
        if let Some(d) = self.drag.as_ref().filter(|d| d.moved) {
            if let Some(id) = d
                .key
                .strip_prefix("pane:")
                .filter(|_| !crate::phone::compact(self.size) && self.layout.maximized.is_none())
                .and_then(|v| v.parse::<u32>().ok())
            {
                let dest = self.layout.target(id, self.at, self.size);
                let pos = self.at - (d.start - d.r.at());
                let mut layout = d.layout.clone();
                let wh = layout
                    .tiles(self.size)
                    .panes
                    .into_iter()
                    .find(|x| x.0 == id)
                    .map_or(d.r.size(), |x| x.1.size());
                layout.place(id, dest.map(|t| (t.0, t.1)), rect(pos.x, pos.y, wh.x, wh.y));
                if let Some((_, q)) = layout
                    .tiles(self.size)
                    .panes
                    .into_iter()
                    .find(|x| x.0 == id)
                {
                    let r = q.inset(2.);
                    let a = r.at();
                    let b = r.end();
                    let z = p(b.x, a.y);
                    let w = p(a.x, b.y);
                    for (x, y) in [(a, z), (z, b), (b, w), (w, a)] {
                        c.line(x, y, 3., MINT)
                    }
                    let chip = r.part(8., 7., 96., 30.);
                    c.fill(chip, 5., BG);
                    c.label(
                        chip.inset(6.),
                        if dest.is_some() {
                            "Split here"
                        } else {
                            "Float"
                        },
                        13.,
                        MINT,
                    );
                }
                let name = &self.layout.items[&id];
                let a = (self.at + p(10., 10.)).min(self.size - p(161., 40.));
                let label = rect(a.x, a.y, 154., 33.);
                c.outline(label, 6., BG, MINT);
                c.icon(a + p(9., 8.), crate::menu::widget(name), 17., MINT);
                c.caption(label.part(34., 0., 112., 33.), name, 13., WHITE)
            }
            if d.preview.is_none() && (d.key.starts_with("add:") || d.key.starts_with("block:")) {
                let from = d
                    .key
                    .strip_prefix("block:")
                    .and_then(|n| n.parse::<u64>().ok());
                let branch = from.and_then(|id| self.visible_root()?.find(id));
                if let Some(key) = branch
                    .map(|n| n.behavior.as_str())
                    .or_else(|| d.key.strip_prefix("add:"))
                {
                    let source = branch
                        .map(crate::ports::Ports::for_node)
                        .unwrap_or_else(|| crate::ports::Ports::get(key));
                    let t = d.slot.as_ref();
                    let title = d
                        .layer_source
                        .as_ref()
                        .map_or_else(|| title(key), |s| format!("L{} · Layer above", s.index + 1));
                    let many = !self.single && branch.is_some_and(|n| !n.children.is_empty());
                    // Trail the pointer on the library side so it can lead into a socket.
                    let side =
                        ((self.at.x - self.stack_area.center().x) / self.stack_area.w.max(1.) * 2.
                            + 0.5)
                            .clamp(0., 1.);
                    let a = (self.at + p(-232. + 252. * side, 25.))
                        .min(self.size - p(224., 68.))
                        .max(P::splat(8.));
                    let tile = rect(a.x, a.y, 211., 55.);
                    let tone = if t.is_some() { ROSE } else { MINT };
                    c.ops.push(Shape::Rotate(tile.center(), d.tilt));
                    let joint = crate::ports::Joint::on(tile, source.output);
                    joint.clip_face(c, tile);
                    c.outline(tile, 9., 0x202938, tone);
                    block::chip(c, tile.at() + p(8., 9.), key, 30.);
                    c.heading(tile.at() + p(46., 5.), short(&title, 18), 14.5, WHITE);
                    c.text(
                        tile.at() + p(46., 25.),
                        if t.is_some() {
                            "Invalid placement".to_string()
                        } else {
                            format!(
                                "{}  ·  {} output",
                                if many { "Branch" } else { "Block" },
                                source.output.name()
                            )
                        },
                        11.,
                        tone,
                    );
                    c.ops.push(Shape::Pop);
                    joint.rim(c, Some(tone));
                    c.ops.push(Shape::Reset);
                }
            }
        }
        if self.pulse > 0. && !self.reduced {
            for j in 0..10 {
                c.dot(
                    self.flash_pos + P::from_angle(j as f32 * 0.628) * (1. - self.pulse * 2.) * 59.,
                    self.pulse * 5.,
                    MINT,
                )
            }
        }
        if let Some(m) = &self.popup {
            if let Some(topic) = m.help {
                self.paint_help(c, m, topic);
                return;
            }
            if m.rows.first().is_some_and(|r| r.0 == "repatch:cancel") {
                self.paint_repatch(c, m);
                return;
            }
            if m.rows.first().is_some_and(|r| r.0.starts_with("place:")) {
                self.paint_placement(c, m);
                return;
            }
            if m.rows
                .first()
                .is_some_and(|r| r.0.starts_with("direction:"))
            {
                self.paint_pane_menu(c, m);
                return;
            }
            if m.rows.first().is_some_and(|r| r.0.starts_with("category:")) {
                self.paint_categories(c, m);
                return;
            }
            if crate::phone::compact(self.size) {
                self.phone_menu(c, m);
                return;
            }
            if m.rows.len() == KINDS.len()
                && m.rows.first().is_some_and(|row| row.0 == "open:Fixtures")
            {
                self.widget_menu(c, m);
                return;
            }
            let step = ((self.size.y - 30.) / m.rows.len().max(1) as f32)
                .min(36.)
                .floor();
            let size = p(246., m.rows.len() as f32 * step + 14.);
            let mut a = m.pos.min(self.size - size - P::splat(8.)).max(P::splat(5.));
            if m.pos.y <= 59. && size.y + 66. <= self.size.y {
                a.y = 58.;
            }
            let r = rect(a.x, a.y, size.x, size.y);
            c.fill(r.shift(p(0., 4.)).inset(-2.), 12., BG);
            c.outline(r, 10., BASE, 0x46627c);
            c.hit(r, "body", "Menu");
            for (j, (k, t)) in m.rows.iter().enumerate() {
                let q = r.part(7., 7. + j as f32 * step, size.x - 14., step);
                self.menu_row(c, q, k, t)
            }
        }
        if let Some(f) = &self.field {
            if let Some(draft) = &f.color {
                self.paint_color(c, f, draft);
                return;
            }
            let compact =
                crate::phone::compact(self.size) || self.display.touch && self.touch_input;
            if !compact && c.hits.iter().any(|h| h.key == "done") {
                return;
            }
            if !compact
                && self.focus.starts_with("inline:")
                && c.hits
                    .iter()
                    .any(|x| x.key == self.focus && x.r.w > 85. && x.r.h > 24.)
            {
                let area = self.stack_area;
                let q = area.part(6., area.h - 38., area.w - 12., 34.);
                c.fill(q, 5., BASE);
                c.label(
                    q.part(8., 0., q.w - 156., 34.),
                    "Enter to apply   /   Esc to cancel",
                    12.,
                    DIM,
                );
                c.btn(q.part(q.w - 145., 3., 70., 28.), "cancel", "Cancel", false);
                c.btn(q.part(q.w - 70., 3., 68., 28.), "done", "Apply", true);
                return;
            }
            let multi = f.multiline();
            let width = (self.size.x - 22.).min(if multi { 760. } else { 472. });
            let height = if multi {
                (self.size.y - 28.).clamp(172., 470.)
            } else {
                172.
            };
            let pos = (self.size - p(width, height)) * 0.5;
            let r = rect(pos.x, pos.y, width, height);
            c.outline(r, 12., BASE, MINT);
            c.hit(r, "body", "Edit");
            let mut heading = r.part(19., 13., width - 40., 30.);
            if let Some(driven) = self.field_driver() {
                let action = r.part(width - 134., 12., 116., 32.);
                heading.w -= 122.;
                let edited = f.text != self.read(&f.key).to_string();
                c.action(
                    action,
                    "fielddrive",
                    "cable",
                    if edited {
                        "Apply + driver"
                    } else if driven {
                        "Open driver"
                    } else {
                        "Add driver"
                    },
                    if driven { LILAC } else { MINT },
                );
            }
            c.label(heading, &f.name.replace("prop:", ""), 17., WHITE);
            let line = r.part(18., 57., width - 36., height - 130.);
            c.hit(line, "edit:text", "Edit value");
            c.outline(line, 6., BG, EDGE);
            if f.key == "nodeauth" {
                // Mask before shaping so the renderer and glyph cache never receive a PIN.
                let masked = "*".repeat(f.text.len());
                f.editor.draw(c, line.inset(7.), &masked, 15., "");
                c.caption(
                    r.part(18., 96., width - 36., 20.),
                    &self.node.address,
                    12.,
                    DIM,
                );
            } else {
                f.editor
                    .draw(c, line.inset(7.), &f.text, 15., "Type a value…");
            }
            if multi && width > 420. {
                c.caption(
                    r.part(18., height - 54., width - 242., 34.),
                    "Shift+Enter for a new line",
                    12.,
                    DIM,
                );
            }
            c.btn(
                r.part(width - 210., height - 54., 87., 34.),
                "cancel",
                "Cancel",
                false,
            );
            c.btn(
                r.part(width - 115., height - 54., 98., 34.),
                "done",
                if f.key == "nodeauth" {
                    "Connect"
                } else {
                    "Apply"
                },
                true,
            )
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn web(&self) {
        self.phone_input();
        let doc = web_sys::window().unwrap().document().unwrap();
        let el = doc.get_element_by_id("studio").unwrap();
        if self.tick % 8 == 1 {
            self.browser_bridge()
        }
        if self.inspect.is_some()
            && (self.tick % 6 == 0 || self.inspect.as_deref() == Some("motion"))
        {
            let mut diagnostic = json!({"size":self.size,"fixture":self.doc.fixture,"showTab":self.desk.open.then_some(self.desk.tab),"day":self.rig.day,"lease":self.rig.test,"current":self.doc.show.current,"lights":self.rig.samples,"beam":self.rig.aim,"progress":self.rig.fades,"elapsed":self.rig.seconds,"display":self.display,"traceCount":self.trace_count,"channels":self.rig.channels.get(..16),"manual":self.doc.show.manual.len(),"group":self.group,"selection":self.doc.selection,"route":self.doc.route,"commands":self.undo.len(),"tick":self.rig.tick,"rev":self.rig.revision,"serial":self.serial,"error":self.rig.message,"notice":self.info,"focus":self.focus,"hits":self.canvas.hits,"outputs":self.rig.outputs,"sources":self.rig.extra_outputs.keys().collect::<Vec<_>>(),"pins":self.layout.views,"active":self.active,"stage":self.stage,"scene":self.scene_info(),"zoom":self.zoom,"pan":self.pan,"mapPan":self.map_pan,"mapScale":self.map_scale,"orbit":[self.camera.yaw,self.camera.pitch,self.camera.distance],"scroll":self.scroll,"drag":self.drag.as_ref().map(|d|&d.key),"samples":self.spp,"frame":self.tick,"fades":self.canvas.ops.iter().filter(|op|matches!(op,Shape::Fade(..))).count()});
            if self.performing() {
                diagnostic["current"] = json!(self.playing_index());
            }
            diagnostic["performance"] = self.rig.performance.clone();
            diagnostic["node"] = self.node.diagnostics();
            let _ = el.set_attribute("data-state", &diagnostic.to_string());
        }
    }
}
