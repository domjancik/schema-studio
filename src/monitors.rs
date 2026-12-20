use crate::*;

struct Rows {
    view: Box2,
    y: f32,
}

type Action<'a> = (&'a str, &'static str, &'a str, u32);

impl Rows {
    fn take(&mut self, height: f32) -> Box2 {
        let a = self.view.part(12., self.y, self.view.w - 24., height);
        self.y += height;
        a
    }

    fn pair(&mut self, c: &mut Canvas, a: Action, b: Action) {
        let q = self.take(36.);
        let w = (q.w - 6.) / 2.;
        for (x, (key, icon, label, tone)) in [(0., a), (w + 6., b)] {
            c.action(q.part(x, 0., w, 30.), key, icon, label, tone)
        }
    }

    fn visible(&self, q: Box2) -> bool {
        q.end().y > self.view.y && q.y < self.view.end().y
    }

    // Preserve long engine messages and JSON strings, even in narrow docks.
    fn lines(&mut self, c: &mut Canvas, text: &str, tone: u32) {
        let width = self.take(0.).w;
        for line in text.lines() {
            let mut tail = line;
            while !tail.is_empty() {
                let mut advance = 0.;
                let mut end = 0;
                for (i, ch) in tail.char_indices() {
                    advance += panel_kit::width(ch.encode_utf8(&mut [0; 4]), 12.);
                    if advance > width && i > 0 {
                        break;
                    }
                    end = i + ch.len_utf8();
                }
                let q = self.take(18.);
                if self.visible(q) {
                    c.text(q.at() + p(0., 2.), &tail[..end], 12., tone)
                }
                tail = &tail[end..];
            }
        }
    }
}

impl Studio {
    pub fn monitor_panel(&self, c: &mut Canvas, id: u32, r: Box2, kind: &str, offset: f32) -> f32 {
        let mut rows = Rows {
            view: r,
            y: 10. - offset,
        };
        match kind {
            "Output" => self.output_panel(c, &mut rows, id),
            "Diagnostics" => self.diagnostics_panel(c, &mut rows),
            "Signals" => self.signals_panel(c, &mut rows),
            _ => {}
        }
        rows.y
    }

    // The upper scope shows individual bytes. The lower rail shows the peak in
    // every bank, including distant addresses that would otherwise be hidden.
    fn channel_scope(&self, c: &mut Canvas, q: Box2, id: u32) {
        c.fill(q, 6., BG);
        let data = &self.rig.channels;
        if data.is_empty() {
            c.label(q.inset(8.), "No channels captured", 12., DIM);
            return;
        }
        let scope = q.inset(8.);
        let banks = data.len().div_ceil(32);
        let compact = q.h < 64.;
        let rail = scope.part(0., scope.h - 8., scope.w, if compact { 0. } else { 16. });
        let step = rail.w / banks as f32;
        let pinned = self
            .channel_banks
            .get(&id)
            .copied()
            .unwrap_or(0)
            .min(banks - 1);
        let bank = if !compact && rail.has(c.at) {
            (((c.at.x - rail.x) / step) as usize).min(banks - 1)
        } else {
            pinned
        };
        let start = bank * 32;
        let bytes = &data[start..data.len().min(start + 32)];
        let plot = scope.part(0., 18., scope.w, scope.h - if compact { 18. } else { 31. });
        let dx = plot.w / 32.;
        let hovered = plot.has(c.at).then(|| ((c.at.x - plot.x) / dx) as usize);
        let (name, value) = if let Some(i) = hovered.filter(|i| *i < bytes.len()) {
            (
                format!("CH {:03}", start + i + 1),
                format!("{} / 255", bytes[i]),
            )
        } else {
            (
                format!("CH {:03}–{:03}", start + 1, start + bytes.len()),
                bytes.iter().max().unwrap().to_string(),
            )
        };
        let top = scope.part(0., -3., scope.w, 17.);
        c.label(top, &name, 11., DIM);
        let tone = if self.black { GOLD } else { MINT };
        if hovered.is_none_or(|i| i >= bytes.len()) {
            c.right(top.part(0., 0., top.w - 28., top.h), "Peak", 11., tone);
        }
        c.readout(top, &value, 11., tone, false);
        c.fill(plot.part(0., plot.h * 0.5, plot.w, 1.), 0., BASE);
        for (i, &byte) in bytes.iter().enumerate() {
            let h = (byte as f32 * plot.h / 255.).max(2.);
            let color = if hovered == Some(i) {
                WHITE
            } else if byte == 0 {
                EDGE
            } else {
                MINT
            };
            let x = i as f32 * dx;
            c.fill(plot.part(x, plot.h - h, (dx - 1.5).max(1.), h), 1., color)
        }
        if compact {
            return;
        }
        for (i, chunk) in data.chunks(32).enumerate() {
            let cell = rail.part(i as f32 * step, 1., step - 2., 5.);
            let peak = *chunk.iter().max().unwrap() as f32 / 255.;
            c.meter(cell, peak, BLUE);
            let label = format!(
                "Hold channels {:03}–{:03}",
                i * 32 + 1,
                i * 32 + chunk.len()
            );
            c.hit(
                rail.part(i as f32 * step, -2., step, 17.),
                format!("channelbank:{id}:{i}"),
                if i == pinned {
                    format!(
                        "Showing channels {:03}–{:03}",
                        i * 32 + 1,
                        i * 32 + chunk.len()
                    )
                } else {
                    label
                },
            );
            if i == bank || i == pinned {
                c.fill(
                    cell.part(0., 7., cell.w, 1.5),
                    1.,
                    if i == pinned { MINT } else { WHITE },
                )
            }
        }
        if rail.has(c.at) {
            c.port_hint = Some(format!(
                "Click to hold channels {:03}–{:03}",
                start + 1,
                start + bytes.len()
            ));
        }
    }

    fn output_panel(&self, c: &mut Canvas, rows: &mut Rows, id: u32) {
        let scope = rows.take((rows.view.h - 106.).clamp(48., 74.));
        if rows.visible(scope) {
            self.channel_scope(c, scope, id);
        }
        rows.y += 6.;
        self.value_row(c, rows.take(56.), "master", "Master", self.read("master"));
        rows.pair(
            c,
            if self.black {
                ("black", "eye", "Release", GOLD)
            } else {
                ("black", "eye-off", "Blackout", WHITE)
            },
            ("open:Transport", "cable", "Transport", WHITE),
        );
        rows.pair(
            c,
            ("open:Schedule", "sun", "Schedule", WHITE),
            ("open:DMX models", "box", "DMX models", WHITE),
        );
        c.section(rows.take(28.), "sun", "Daily master", "");
        c.caption(
            rows.take(26.),
            &self
                .rig
                .clock
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("  "),
            13.,
            if self.rig.clock.contains("Simulated") {
                GOLD
            } else {
                WHITE
            },
        );
        rows.pair(
            c,
            ("open:Schedule", "play", "Simulate", WHITE),
            ("clocklive", "rotate-ccw", "Use clock", WHITE),
        );
        let active = !matches!(self.rig.lease.as_str(), "" | "Inactive");
        c.section(
            rows.take(28.),
            "activity",
            "Channel test",
            if active { "Active" } else { "Inactive" },
        );
        rows.pair(
            c,
            ("open:Channel test", "scan", "Test", WHITE),
            (
                "release",
                "x",
                "Release test",
                if active { GOLD } else { WHITE },
            ),
        );
        if active {
            rows.lines(c, &self.rig.lease, GOLD)
        }

        let mut patch: Vec<_> = self.doc.project.fixtures.iter().enumerate().collect();
        patch.sort_by_key(|(_, f)| (&f.output, f.universe, f.address));
        c.section(rows.take(28.), "cable", "Patch", &patch.len().to_string());
        let mut last = None;
        for (j, f) in patch {
            if last != Some(&f.output) {
                last = Some(&f.output);
                let a = rows.take(22.);
                if rows.visible(a) {
                    c.caption(a, map_add::output_name(&f.output), 12., DIM)
                }
            }
            let q = rows.take(32.);
            if !rows.visible(q) {
                continue;
            }
            self.fixture_row(c, q, rows.view, j);
        }

        let bytes = &self.rig.channels;
        c.section(
            rows.take(30.),
            "grid-3x3",
            "Channels",
            &bytes.len().to_string(),
        );
        let cols = ((rows.take(0.).w + 6.) / 76.).floor().max(1.) as usize;
        for (j, chunk) in bytes.chunks(cols).enumerate() {
            let q = rows.take(34.);
            if !rows.visible(q) {
                continue;
            }
            let step = (q.w + 6.) / cols as f32;
            for (i, &byte) in chunk.iter().enumerate() {
                let cell = q.part(i as f32 * step, 0., step - 6., 30.);
                let ch = j * cols + i + 1;
                c.fill(cell, 5., if cell.has(c.at) { HOVER } else { BG });
                c.text(cell.at() + p(5., 4.), format!("{ch:03}"), 11., DIM);
                c.readout(
                    cell.part(0., 0., cell.w - 5., 21.),
                    &byte.to_string(),
                    12.,
                    if byte > 0 { BLUE } else { MUTED },
                    false,
                );
                c.meter(
                    cell.part(5., 22., cell.w - 10., 3.),
                    byte as f32 / 255.,
                    BLUE,
                );
            }
        }
    }

    fn diagnostics_panel(&self, c: &mut Canvas, rows: &mut Rows) {
        let r = &self.rig;
        let timings = rows.take(60.);
        let w = (timings.w - 6.) / 2.;
        c.stat(
            timings.part(0., 0., w, 54.),
            "Eval µs",
            &r.us.to_string(),
            BLUE,
        );
        c.stat(
            timings.part(w + 6., 0., w, 54.),
            "Late ms",
            &format!("{:.2}", r.late),
            if r.late > 16.667 { GOLD } else { WHITE },
        );
        let synced = self.serial == r.revision;
        for (title, value, tone) in [
            (
                "UI scale",
                format!("{:.0}%", self.display.applied * 100.),
                WHITE,
            ),
            (
                "UI / Stage",
                format!(
                    "{:.0}% / {:.0}%",
                    self.display.ink * 100.,
                    self.display.scene * 100.
                ),
                BLUE,
            ),
            (
                "Draw rate",
                if self.paused {
                    "Paused".into()
                } else {
                    format!("{:.0} fps", self.display.fps)
                },
                WHITE,
            ),
            ("Tick", r.tick.to_string(), WHITE),
            (
                "Missed",
                r.misses.to_string(),
                if r.misses > 0 { GOLD } else { WHITE },
            ),
            (
                "Revision",
                format!("{} / {}", r.revision, self.serial),
                if synced { MINT } else { GOLD },
            ),
        ] {
            let a = rows.take(24.);
            c.label(a, title, 12., DIM);
            c.readout(a.part(58., 0., a.w - 58., a.h), &value, 13., tone, false)
        }
        rows.y += 6.;
        rows.pair(
            c,
            if self.debug {
                ("debug", "locate", "Clear focus", MINT)
            } else {
                ("debug", "locate", "Focus output", WHITE)
            },
            ("open:Signals", "audio-waveform", "Signals", WHITE),
        );
        if !r.message.is_empty() {
            rows.lines(c, &r.message, ROSE)
        }
        if !r.log.is_empty() {
            c.section(rows.take(28.), "terminal", "Log", &r.log.len().to_string());
            for msg in &r.log {
                rows.lines(c, msg, GOLD);
                rows.y += 6.;
            }
        }
        c.section(rows.take(28.), "scan", "Selected block", "");
        let Some(node) = self.doc.node().filter(|_| !r.inspect.is_null()) else {
            c.caption(rows.take(28.), "No inspection data", 12., DIM);
            return;
        };
        let header = rows.take(38.);
        block::chip(c, header.at() + p(0., 3.), &node.behavior, 32.);
        let inspector = header.w > 206.;
        let title_box = header.part(
            40.,
            0.,
            header.w - 40. - if inspector { 94. } else { 0. },
            20.,
        );
        c.caption(title_box, &title(&node.behavior), 14., WHITE);
        let bypassed = r.inspect["bypassed"].as_bool().unwrap_or(node.bypassed);
        c.caption(
            title_box.shift(p(0., 17.)),
            if bypassed { "Bypassed" } else { "Active" },
            11.,
            if bypassed { GOLD } else { MINT },
        );
        if inspector {
            c.action(
                header.part(header.w - 88., 4., 88., 30.),
                "open:Inspector",
                "sliders-horizontal",
                "Inspector",
                WHITE,
            )
        }
        rows.y += 6.;
        for (key, label, tone) in [("incoming", "Input", BLUE), ("outgoing", "Output", MINT)] {
            let Some(stream) = r.inspect.get(key) else {
                continue;
            };
            let q = rows.take(26.);
            c.caption(q.part(0., 0., 50., q.h), label, 12., DIM);
            let attrs = &stream["attributes"];
            if let Some(x) = attrs["value"].as_f64() {
                let t = format!("{x:.4}");
                let available = q.w - readout::width("-99.0000", 12., false) - 64.;
                if available > 24. && (0.0..=1.0).contains(&x) {
                    c.meter(q.part(51., 11., available, 5.), x as f32, tone);
                }
                c.readout(q.part(49., 0., q.w - 49., q.h), &t, 12., tone, false);
            } else {
                let labels = attrs
                    .as_object()
                    .map(|m| m.keys().cloned().collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                c.right(
                    q.part(49., 0., q.w - 49., q.h),
                    if labels.is_empty() { "—" } else { &labels },
                    12.,
                    tone,
                );
            }
        }
        let frame = r.inspect["frame"]
            .as_u64()
            .map(|v| format!("Frame {v}"))
            .unwrap_or_default();
        c.section(rows.take(30.), "code-xml", "Raw data", &frame);
        let data = serde_json::to_string_pretty(&r.inspect).unwrap_or_default();
        for line in data.lines() {
            rows.lines(c, line, if line.contains("\":") { BLUE } else { DIM });
        }
    }

    fn signals_panel(&self, c: &mut Canvas, rows: &mut Rows) {
        c.section(
            rows.take(28.),
            "sliders-horizontal",
            "Controller 0",
            self.output_state().label(),
        );
        let strip = rows.take(60.);
        let gap = if strip.w < 190. { 3. } else { 6. };
        let step = (strip.w + gap) / 5.;
        for i in 0..=4 {
            let level = i * 25;
            let pad = strip.part(i as f32 * step, 0., step - gap, 54.);
            let hot = pad.has(c.at) && rows.view.has(c.at);
            let chosen = self.test_level == Some(level);
            let tone = if chosen {
                MINT
            } else if hot {
                WHITE
            } else {
                BLUE
            };
            c.outline(
                pad,
                6.,
                if chosen || hot { HOVER } else { BG },
                if chosen || hot { tone } else { EDGE },
            );
            let h = 2. + i as f32 * 5.;
            c.fill(pad.part(6., 29. - h, pad.w - 12., h), 2., tone);
            let text = format!("{level}%");
            let size = if pad.w < 34. { 10. } else { 12. };
            let x = (pad.w - panel_kit::width(&text, size)) * 0.5;
            c.text(
                pad.at() + p(x, 33.),
                &text,
                size,
                if chosen { MINT } else { WHITE },
            );
            let hint = format!("Send {text} to local controller 0");
            if hot {
                c.port_hint = Some(hint.clone());
            }
            c.hit(pad, format!("controller:{level}"), hint);
        }
        rows.pair(
            c,
            ("open:Event input", "paddles", "Inject event", MINT),
            ("open:Projects", "folder", "Bundles", WHITE),
        );
        rows.pair(
            c,
            ("open:Diagnostics", "activity", "Diagnostics", WHITE),
            ("open:Output", "cable", "Output", WHITE),
        );
        c.section(rows.take(30.), "unplug", "Disconnected", "");
        let sources = [
            "Audio",
            "MIDI",
            "Gamepad",
            "OSC",
            "Keyboard",
            "Plugin runner",
            "Position takeover",
        ];
        for (i, source) in sources.iter().enumerate() {
            let a = rows.take(34.);
            let socket = a.at() + p(10., 17.);
            if i + 1 < sources.len() {
                c.line(socket, socket + p(0., 34.), 1.5, EDGE)
            }
            c.dot(socket, 4., MUTED);
            c.dot(socket, 2.5, BASE);
            c.caption(a.part(24., 0., a.w - 24., a.h), source, 13., DIM);
        }
    }
}
