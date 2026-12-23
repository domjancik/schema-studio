use crate::block::compact_number;
use crate::*;

impl Studio {
    pub(crate) fn look_button(&self, c: &mut Canvas, r: Box2, n: &Node, key: &str, inline: bool) {
        let exposed = if let Some(k) = key.strip_prefix("range:") {
            self.exposed(n.id, &format!("min:{k}")) || self.exposed(n.id, &format!("max:{k}"))
        } else {
            self.exposed(n.id, key)
        };
        let action = if inline {
            format!("inline:{}:expose:{key}", n.id)
        } else {
            format!("expose:{key}")
        };
        let label = if key.starts_with("range:") {
            "Expose driver range to Looks"
        } else if exposed {
            "Open Look controls"
        } else {
            "Expose to Looks"
        };
        c.action(
            r,
            action,
            "looks",
            label,
            if exposed { MINT } else { WHITE },
        );
        if r.has(c.at) {
            c.port_hint = Some(label.into())
        }
    }
    pub(crate) fn value_row(&self, c: &mut Canvas, r: Box2, key: &str, name: &str, val: Value) {
        if c.clips.last().is_some_and(|clip| clip.crop(r).h <= 0.) {
            return;
        }
        let slider = format!("slider:{key}");
        let active = self
            .drag
            .as_ref()
            .filter(|d| c.scope == self.active && d.key == slider && d.moved);
        let num = active.map(|d| d.change).or_else(|| val.as_f64());
        let property = key.strip_prefix("prop:");
        let node = property.and_then(|_| self.doc.node());
        let driven = property.is_some_and(|k| node.is_some_and(|n| n.drivers.contains_key(k)));
        let opts = node
            .and_then(|n| scenic::catalog().iter().find(|b| b.key == n.behavior))
            .and_then(|b| b.info.get("options")?.get(property?)?.as_array());
        let reference = match key {
            "groupnames" | "op:Group" => Some(
                val.as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("None")
                    .to_owned(),
            ),
            _ => node.and_then(|n| references::label(&self.doc.project, n, property?, &val)),
        };
        let slide = reference.is_none()
            && num.is_some()
            && opts.is_none()
            && !matches!(
                key,
                "fixture:address" | "fixture:universe" | "fixture:setup_channel"
            );
        let tone = if driven || key.starts_with("min:") || key.starts_with("max:") {
            LILAC
        } else {
            MINT
        };
        let mut right = r.w;
        if self.doc.fixture != DIR
            && let Some(n) = self.doc.node()
        {
            let endpoint = key.starts_with("min:") || key.starts_with("max:");
            let component = key.starts_with("component:") && key.contains(":prop:");
            let publish = property.is_some()
                && !driven
                && opts.is_none()
                && reference.is_none()
                && (slide || val.is_boolean() || val.as_str().is_some_and(|s| s.starts_with('#')));
            if publish || endpoint || component && slide {
                right -= 31.;
                self.look_button(c, r.part(right + 4., 0., 27., 27.), n, key, false);
            }
        }
        if let Some(k) = property {
            if slide {
                right -= 31.;
                c.action(
                    r.part(right + 4., 0., 27., 27.),
                    format!("pin:{k}"),
                    "bookmark",
                    "Pin control",
                    WHITE,
                );
            }
            if !driven && node.is_some_and(|n| crate::drivers::eligible(n, k, &val)) {
                if node.is_some_and(|n| !drivers::grouped(n, k) && drivers::suggested(n, k)) {
                    right -= 27.;
                    let choices = r.part(right + 3., 0., 24., 27.);
                    c.action(
                        choices,
                        format!("driversfor:{k}"),
                        "chevron-down",
                        "Driver recipes",
                        LILAC,
                    );
                    if choices.has(c.at) {
                        c.port_hint = Some(format!("Suggested drivers for {k}"))
                    }
                }
                right -= 31.;
                c.driver_button(
                    r.part(right + 4., 0., 27., 27.),
                    format!("drive:{k}"),
                    k,
                    driven,
                );
            }
        }
        let span = if slide {
            (right * 0.44).clamp(40., 76.)
        } else if val.is_boolean() {
            49.
        } else {
            right * 0.54
        };
        let b = r.part(right - span, 0., span, 27.);
        let label = r.part(0., 0., right - span - 5., 27.);
        if driven
            && let (Some(n), Some(k)) = (node, property)
            && drivers::grouped(n, k)
        {
            let live = self.driven_label(n, k);
            c.caption(label.part(0., -1., label.w, 14.), name, 11.5, LILAC);
            c.caption(
                label.part(0., 13., label.w, 15.),
                &format!("Live {live}"),
                11.8,
                MINT,
            );
        } else {
            c.caption(
                label,
                if driven { "Fallback" } else { name },
                12.7,
                if driven { DIM } else { WHITE },
            );
        }
        if label.has(c.at) {
            c.port_hint = Some(name.into())
        }
        if let Some(on) = val.as_bool() {
            let rail = b.part(b.w - 38., 3., 38., 21.);
            c.fill(rail, 10.5, if on { tone } else { EDGE });
            c.dot(
                rail.at() + p(if on { 27.5 } else { 10.5 }, 10.5),
                7.5,
                if on { BG } else { DIM },
            );
            c.hit(
                b,
                format!("switch:{key}"),
                format!("{name}  ·  {}", if on { "On" } else { "Off" }),
            );
        } else {
            let text = if let Some(name) = &reference {
                name.clone()
            } else if key.strip_prefix("op:").is_some_and(|k| self.mixed(k)) && active.is_none() {
                "Mixed".into()
            } else if key == "prop:Layer"
                && node.is_some_and(|n| n.behavior == crate::layers::ABOVE)
            {
                self.doc.layer_choice(num.unwrap_or_default() as usize)
            } else if let Some(options) = opts {
                options
                    .get(num.unwrap_or_default() as usize)
                    .and_then(Value::as_str)
                    .unwrap_or("Select")
                    .to_string()
            } else if let Some(x) = num {
                compact_number(x)
            } else if val.is_null() {
                "Set…".into()
            } else {
                val.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| val.to_string())
            };
            let hot = b.has(c.at);
            c.outline(
                b,
                6.,
                if hot { HOVER } else { BG },
                if hot || active.is_some() {
                    tone
                } else {
                    0x354358
                },
            );
            let k = if reference.is_some() || opts.is_some() {
                c.icon(b.at() + p(span - 20., 6.), "chevron-down", 15., DIM);
                c.caption(b.part(7., 0., span - 28., 27.), &text, 12., WHITE);
                if reference.is_some() {
                    format!("refs:{key}")
                } else {
                    format!("enum:{}", property.unwrap())
                }
            } else {
                if num.is_some() && text.parse::<f64>().is_ok() {
                    c.parameter(
                        b.part(4., 0., span - 10., 27.),
                        &text,
                        12.5,
                        if active.is_some() { tone } else { BLUE },
                        false,
                    )
                } else if num.is_some() {
                    c.right(
                        b.part(4., 0., span - 10., 27.),
                        &text,
                        12.5,
                        if active.is_some() { tone } else { BLUE },
                    )
                } else if color_picker::is_color(key, &text) {
                    let swatch = b.part(6., 5., 17., 17.);
                    if let Ok(rgb) = color_input::parse(&text) {
                        c.outline(swatch, 5., rgb, 0x506079);
                    } else {
                        c.icon(swatch.at(), "palette", 17., DIM);
                    }
                    c.caption(
                        b.part(29., 0., span - 34., 27.),
                        if text.is_empty() { "Choose…" } else { &text },
                        12.2,
                        WHITE,
                    );
                } else {
                    c.caption(b.part(7., 0., span - 12., 27.), &text, 12.2, DIM)
                }
                format!("field:{key}")
            };
            if hot {
                c.port_hint = Some(if driven {
                    format!("Fallback · {name}    /    {text}")
                } else {
                    format!("{name}    /    {text}")
                })
            }
            c.hit(b, k, format!("{name}    {text}"))
        }
        if slide && !key.starts_with("min:") && !key.starts_with("max:") {
            let x = num.unwrap();
            let [lo, hi] = self.range(key, x);
            let level = (((x - lo) / (hi - lo)) as f32).clamp(0., 1.);
            let q = r.part(0., 28., r.w, 22.);
            let rail = q.part(6., 9., r.w - 12., 4.);
            c.meter(rail, level, if driven { MUTED } else { tone });
            let center = rail.at() + p(rail.w * level, 2.);
            let hot = q.has(c.at) || active.is_some();
            c.dot(
                center,
                if hot { 7. } else { 6. },
                if hot { tone } else { 0x33465b },
            );
            c.dot(center, 4.5, WHITE);
            if hot {
                c.port_hint = Some(format!(
                    "{name}    /    {} – {}    ·    Drag, tap to type or hold for wheel",
                    compact_number(lo),
                    compact_number(hi)
                ))
            }
            c.hit(q, slider, name);
        }
    }
    fn pinned(&self, c: &mut Canvas, id: u32, r: Box2, offset: f32) -> f32 {
        let Some((pin, n)) = self
            .layout
            .pins
            .get(&id)
            .and_then(|pin| Some((pin, pin.target(&self.doc)?)))
        else {
            c.section(
                r.part(12., 10., r.w - 24., 30.),
                "unplug",
                "Source unavailable",
                "",
            );
            c.caption(
                r.part(12., 42., r.w - 24., 28.),
                "Pin a number in Inspector",
                12.,
                DIM,
            );
            return -offset;
        };
        let w = r.w - 24.;
        let panel = r.part(12., 10. - offset, w, 178.);
        let source = self
            .doc
            .project
            .fixtures
            .iter()
            .find(|f| f.id == pin.fixture)
            .map_or("Director", |f| f.name.as_str());
        let tag = format!(
            "{}  /  L{}  /  {}",
            source,
            pin.layer + 1,
            title(&pin.behavior)
        );
        let val = prop(n, &pin.key);
        let drive = crate::drivers::eligible(n, &pin.key, &val);
        let top = panel.part(0., 0., if drive { w - 34. } else { w }, 28.);
        if drive {
            c.driver_button(
                panel.part(w - 29., 0., 29., 28.),
                format!("pindrive:{id}"),
                &pin.key,
                n.drivers.contains_key(&pin.key),
            );
        }
        c.row(top, format!("pinhome:{id}"), false, &format!("Go to {tag}"));
        block::chip(c, top.at(), &pin.behavior, 26.);
        c.caption(top.part(34., 0., top.w - 56., 28.), &tag, 12., DIM);
        c.icon(top.at() + p(top.w - 17., 6.), "locate", 16., MINT);
        let key = format!("bind:{id}");
        let v = val.as_f64().unwrap_or(0.);
        let current = self
            .drag
            .as_ref()
            .filter(|d| d.key == format!("slider:{key}") && d.moved)
            .map_or(v, |d| d.change);
        let [lo, hi] = self.range(&key, v);
        let f = ((current - lo) / (hi - lo)).clamp(0., 1.) as f32;
        let dial = panel.part(0., 36., w, 96.);
        c.fill(dial, 8., BG);
        let rad = (w * 0.21).min(36.);
        let mid = dial.at() + p(rad + 12., 49.);
        for j in 0..=40 {
            let dir = P::from_angle(2.35 + j as f32 * 0.118);
            c.line(
                mid + dir * (rad - 5.),
                mid + dir * rad,
                2.,
                if j as f32 <= f * 40. { MINT } else { EDGE },
            )
        }
        let dir = P::from_angle(2.35 + f * 4.72);
        c.dot(mid, rad - 9., HOVER);
        c.line(mid + dir * 7., mid + dir * (rad - 12.), 3., MINT);
        c.dot(mid, 3., WHITE);
        let start = rad * 2. + 23.;
        c.caption(
            dial.part(start, 16., w - start - 4., 24.),
            &pin.key,
            13.,
            WHITE,
        );
        let font = ((w - start - 6.) / 5.1).clamp(12., 24.);
        c.scalar(
            dial.part(start, 40., w - start - 4., 34.),
            current,
            font,
            BLUE,
            3,
            false,
        );
        c.hit(dial, format!("slider:{key}"), format!("Adjust {}", pin.key));
        if dial.has(c.at) {
            c.port_hint = Some("Drag dial to adjust   ·   Click to enter value".into())
        }
        let cell = (w - 12.) / 3.;
        for (i, (k, val)) in [("min", lo), ("mid", (lo + hi) * 0.5), ("max", hi)]
            .into_iter()
            .enumerate()
        {
            c.action(
                panel.part(i as f32 * (cell + 6.), 141., cell, 30.),
                format!("preset:{k}:{key}"),
                "",
                &compact_number(val),
                if (current - val).abs() < 1e-6 {
                    MINT
                } else {
                    WHITE
                },
            )
        }
        181. - offset
    }
    pub fn inspector_panel(
        &self,
        c: &mut Canvas,
        id: u32,
        r: Box2,
        kind: &str,
        offset: f32,
    ) -> f32 {
        if kind == "Control" {
            return self.pinned(c, id, r, offset);
        }
        let w = r.w - 24.;
        let mut y = 10. - offset;
        let mut next = |h| {
            let b = r.part(12., y, w, h);
            y += h;
            b
        };
        let half = (w - 6.) * 0.5;
        let Some(n) = self.doc.node() else {
            c.section(next(33.), "blocks", "Choose a Block", "");
            let b = next(36.);
            c.action(
                b.part(0., 0., half, 30.),
                "open:Block library",
                "grid-3x3",
                "Browse",
                MINT,
            );
            c.action(
                b.part(half + 6., 0., half, 30.),
                "paste",
                "clipboard",
                "Paste",
                WHITE,
            );
            return y;
        };
        let top = next(48.);
        if top.has(c.at) {
            c.port_hint = Some(n.behavior.clone())
        }
        let tw = if w > 235. { 86. } else { 30. };
        block::chip(c, top.at(), &n.behavior, 36.);
        c.caption(
            top.part(45., 0., w - tw - 51., 20.),
            &title(&n.behavior),
            15.5,
            WHITE,
        );
        c.caption(
            top.part(45., 20., w - tw - 51., 17.),
            n.behavior.rsplit_once('.').map_or("", |x| x.0),
            11.5,
            DIM,
        );
        c.action(
            top.part(w - tw, 4., tw, 28.),
            "bypass",
            "power",
            if n.bypassed { "Bypassed" } else { "Active" },
            if n.bypassed { GOLD } else { MINT },
        );
        if let Some((id, key)) = self.doc.route.last()
            && let Some(owner) = self.doc.stack().and_then(|s| s.root.find(*id))
        {
            let q = next(35.).part(0., 0., w, 28.);
            let text = format!("Owner  ·  {}  /  {key}", title(&owner.behavior));
            c.row(q, "driverhome", false, &text);
            let tip = q.at() + p(10., 14.);
            for dy in [-5., 5.] {
                c.line(tip, tip + p(5., dy), 1.7, LILAC);
            }
            c.caption(q.part(27., 0., w - 53., 28.), &text, 12., LILAC);
            c.icon(q.at() + p(w - 21., 6.), "cable", 16., LILAC);
            if q.has(c.at) {
                c.port_hint = Some(format!("Return to {key} on {}", title(&owner.behavior)));
            }
        }
        if let Some(number) = crate::layers::source_number(n, self.doc.layer) {
            let source = self.doc.layers().get(number - 1).and_then(Option::as_ref);
            let b = next(37.).part(0., 0., w, 31.);
            if let Some(s) = source {
                let name = if s.enabled {
                    s.name.as_str()
                } else {
                    "Disabled"
                };
                c.action(
                    b,
                    format!("layer:{}", number - 1),
                    "layers",
                    &format!("Open L{number}  ·  {name}"),
                    if s.enabled { MINT } else { GOLD },
                );
            } else {
                c.caption(b, &format!("L{number}  ·  No source stack"), 12., GOLD);
            }
        }
        if drivers::script(n) {
            let row = next(38.);
            c.action(
                row.part(0., 0., half, 30.),
                "newparam",
                "plus",
                "Parameter",
                MINT,
            );
            c.action(
                row.part(half + 6., 0., half, 30.),
                "params",
                "sliders-horizontal",
                "Manage",
                WHITE,
            );
        }
        let props = select_block::parameters(n);
        let meta = scenic::catalog().iter().find(|b| b.key == n.behavior);
        if select_block::array_key(n).is_some() && n.children.is_empty() {
            let hint = if n.behavior == select_block::SELECT {
                "Add inputs to set thresholds"
            } else {
                "Add inputs to edit their cases"
            };
            c.caption(next(30.), hint, 12., DIM);
        }
        for (k, v) in props {
            if let Some(i) = select_block::slot(n, &k, &v) {
                if i == 0 {
                    let label = if n.behavior == select_block::SELECT {
                        "Input thresholds"
                    } else {
                        "Input cases"
                    };
                    c.section(next(29.), "sliders-horizontal", label, "");
                }
                let b = next(35.);
                let label = select_block::label(&self.doc.project, n, i);
                let split = b.w * 0.52;
                c.caption(b.part(0., 0., split - 6., 28.), &k, 12., DIM);
                let cell = b.part(split, 0., b.w - split, 28.);
                c.outline(cell, 6., BG, if cell.has(c.at) { MINT } else { EDGE });
                c.caption(cell.part(8., 0., cell.w - 30., 28.), &label, 12., WHITE);
                c.icon(
                    cell.at() + p(cell.w - 20., 7.),
                    if select_block::selector(n).is_some() {
                        "chevron-down"
                    } else {
                        "pencil"
                    },
                    14.,
                    MINT,
                );
                c.hit(cell, format!("caseat:{i}"), format!("{k} · {label}"));
                continue;
            }
            let key = format!("prop:{k}");
            if n.drivers.contains_key(&k) && !drivers::grouped(n, &k) {
                self.mapping_header(c, next(30.), n, &k, false);
                self.mapping_strip(c, next(41.).part(0., 0., w, 33.), n, &k, false);
            }
            let opts =
                meta.is_some_and(|b| b.info.get("options").is_some_and(|o| o.get(&k).is_some()));
            self.value_row(
                c,
                next(
                    if v.is_number()
                        && !opts
                        && references::label(&self.doc.project, n, &k, &v).is_none()
                    {
                        55.
                    } else {
                        35.
                    },
                ),
                &key,
                if n.behavior == crate::layers::ABOVE && k == "Layer" {
                    "Source layer"
                } else {
                    &k
                },
                v.clone(),
            );
            if let Some(vector) = v
                .as_array()
                .filter(|a| (2..=4).contains(&a.len()) && a.iter().all(Value::is_number))
            {
                for (j, b) in vector.iter().enumerate() {
                    self.value_row(
                        c,
                        next(53.),
                        &format!("component:{j}:{key}"),
                        ["X", "Y", "Z", "W"][j],
                        b.clone(),
                    )
                }
            }
            if let Some(s) = v.as_str().filter(|s| {
                s.starts_with('#') && references::label(&self.doc.project, n, &k, &v).is_none()
            }) {
                let b = next(36.);
                for (j, sw) in SWATCH.iter().enumerate() {
                    let cell = b.part(j as f32 * w / 8., 0., w / 8. - 4., 26.);
                    c.fill(cell, 5., *sw);
                    if col(s) == *sw {
                        c.icon(cell.center() - P::splat(7.), "check", 14., BG)
                    }
                    c.hit(
                        cell,
                        format!("swatch:#{sw:06x}:{key}"),
                        format!("Choose #{sw:06x}"),
                    )
                }
            }
            let children: Vec<_> = drivers::components(n, &k).collect();
            if !children.is_empty() {
                let row = next(38.);
                let gap = 4.;
                let lead = (w * 0.34).clamp(48., 104.);
                let cell = (w - lead) / children.len() as f32;
                c.action(
                    row.part(0., 0., lead, 30.),
                    format!("driversfor:{k}"),
                    "cable",
                    "Whole",
                    if n.drivers.contains_key(&k) {
                        LILAC
                    } else {
                        MINT
                    },
                );
                for (i, child) in children.iter().enumerate() {
                    let r = row.part(lead + i as f32 * cell + gap, 0., cell - gap, 30.);
                    c.action(
                        r,
                        format!("driversfor:{child}"),
                        "",
                        child.rsplit('.').next().unwrap_or(child),
                        if n.drivers.contains_key(*child) {
                            LILAC
                        } else {
                            WHITE
                        },
                    );
                    if r.has(c.at) {
                        c.port_hint = Some(format!("Driver · {child}"));
                    }
                }
                for child in children {
                    if n.drivers.contains_key(child) {
                        self.mapping_header(c, next(30.), n, child, false);
                        self.mapping_strip(c, next(42.).part(0., 0., w, 33.), n, child, false);
                    }
                }
            }
            if let Some(driver) = n.drivers.get(&k) {
                let b = next(36.);
                let grouped = drivers::grouped(n, &k);
                let reset = !grouped && !select_block::raw(n, &k);
                c.action(
                    b.part(0., 0., w - if reset { 68. } else { 34. }, 28.),
                    format!("drive:{k}"),
                    "cable",
                    &title(&driver.behavior),
                    LILAC,
                );
                if reset {
                    c.action(
                        b.part(w - 62., 0., 28., 28.),
                        format!("clear:{k}"),
                        "rotate-ccw",
                        "Reset range",
                        WHITE,
                    );
                }
                c.action(
                    b.part(w - 28., 0., 28., 28.),
                    format!("undrive:{k}"),
                    "unplug",
                    "Disconnect driver",
                    ROSE,
                );
                if grouped {
                    c.caption(
                        next(25.),
                        "Whole value first · components override",
                        12.,
                        DIM,
                    );
                    continue;
                }
                c.line(
                    p(r.x + 12., b.end().y),
                    p(r.end().x - 12., b.end().y),
                    1.,
                    EDGE,
                );
                next(7.);
            }
        }
        let key = format!("{}/{}", self.doc.layer, n.id);
        let output = self.output(n.id);
        let signal = output.and_then(|v| v.value);
        let extras = output.map_or(&[][..], |o| o.extra.as_slice());
        if signal.is_some() || extras.is_empty() {
            let history = self.traces.get(&key).filter(|v| {
                self.rig.source == self.doc.fixture && signal.is_some() && v.len() > 1 && r.h > 305.
            });
            let h = if history.is_some() {
                if r.h > 415. { 98. } else { 74. }
            } else {
                55.
            };
            let b = next(h + 10.);
            let surface = b.part(0., 0., w, h);
            let value = signal.or_else(|| {
                self.doc
                    .fixture_index()
                    .map(|i| self.rgb(i).max_element() as f64)
            });
            c.fill(surface, 6., BG);
            let value_text = value.map_or_else(|| "—".into(), |v| format!("{v:.4}"));
            c.caption(
                b.part(10., 4., w - 98., 24.),
                if signal.is_some() {
                    "Block signal"
                } else {
                    "Fixture peak"
                },
                12.,
                DIM,
            );
            c.readout(b.part(w - 90., 4., 81., 24.), &value_text, 14., MINT, false);
            if let Some(samples) = history {
                let plot = b.part(11., 33., w - 22., h - 44.);
                let (lo, hi) = samples
                    .iter()
                    .fold((0f32, 1f32), |(a, b), &(_, v)| (a.min(v), b.max(v)));
                // Maintain a fixed time axis even while the first trace fills.
                let end = samples.back().unwrap().0;
                let dx = plot.w / 95.;
                let pos = |i: usize| {
                    plot.at()
                        + p(
                            plot.w - (end - samples[i].0) as f32 * dx,
                            (hi - samples[i].1) / (hi - lo) * plot.h,
                        )
                };
                for i in 0..=2 {
                    let at = plot.at() + p(0., plot.h * 0.5 * i as f32);
                    c.line(at, at + p(plot.w, 0.), 1., EDGE);
                }
                for i in 1..samples.len() {
                    c.line(pos(i - 1), pos(i), 1.8, MINT);
                }
                c.dot(pos(samples.len() - 1), 3.2, MINT);
                if plot.has(self.at) && self.at.x >= pos(0).x {
                    let t = end.saturating_sub(((plot.end().x - self.at.x) / dx).round() as u64);
                    let i = (0..samples.len())
                        .min_by_key(|&i| samples[i].0.abs_diff(t))
                        .unwrap();
                    let at = pos(i);
                    c.line(p(at.x, plot.y), p(at.x, plot.end().y), 1., BLUE);
                    c.dot(at, 4., WHITE);
                    let tag = rect(
                        (at.x - 30.).clamp(b.x + 5., b.end().x - 64.),
                        plot.y - 9.,
                        59.,
                        20.,
                    );
                    c.pill(tag, &format!("{:.4}", samples[i].1), BLUE);
                    c.port_hint = Some(format!(
                        "{:.2} s ago  ·  Click to inspect signal",
                        (end - samples[i].0) as f64 / 30.
                    ));
                }
            } else {
                let count = ((w - 18.) / 6.).max(1.) as usize;
                let stride = (w - 18.) / count as f32;
                for j in 0..count {
                    let hot = (j as f64) < value.unwrap_or(0.) * count as f64;
                    c.fill(
                        b.part(10. + j as f32 * stride, 33., stride - 2., 12.),
                        1.5,
                        if hot { MINT } else { EDGE },
                    )
                }
            }
            c.hit(surface, "open:Diagnostics", "Inspect live signal");
        }
        if !extras.is_empty() {
            let area = next(37. + extras.len() as f32 * 28.);
            c.fill(area.part(0., 0., w, area.h - 7.), 6., BG);
            c.section(
                area.part(10., 3., w - 20., 22.),
                "activity",
                "Live output",
                "",
            );
            for (i, v) in extras.iter().enumerate() {
                v.row(c, area.part(10., 25. + i as f32 * 28., w - 20., 28.));
            }
            c.hit(area, "open:Diagnostics", "Inspect output attributes");
        }
        for (a, icon, left, d, symbol, right) in [
            (
                "duplicate",
                "copy-plus",
                "Duplicate",
                "blockmenu",
                "ellipsis",
                "Actions",
            ),
            (
                "open:Diagnostics",
                "activity",
                "Inspect",
                "field:script",
                "code-xml",
                "ScenicScript",
            ),
        ] {
            let b = next(36.);
            c.action(b.part(0., 0., half, 30.), a, icon, left, WHITE);
            c.action(b.part(half + 6., 0., half, 30.), d, symbol, right, WHITE)
        }
        y
    }
}
