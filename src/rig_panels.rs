use crate::*;

fn column(row: Box2, i: usize, n: usize) -> Box2 {
    let span = (row.w + 6.) / n as f32;
    row.part(i as f32 * span, 0., span - 6., row.h)
}

// The primary button chooses the value. The adjacent button opens its editor.
fn setup_row(
    c: &mut Canvas,
    r: Box2,
    key: &str,
    title: &str,
    detail: &str,
    tool: (&str, &'static str, &str),
) {
    let side = if r.w >= 335. {
        104.
    } else if r.w >= 260. {
        88.
    } else {
        38.
    };
    let q = r.part(0., 0., r.w - side - 6., r.h - 6.);
    let hot = q.has(c.at);
    c.outline(
        q,
        7.,
        if hot { HOVER } else { BG },
        if hot { MINT } else { 0x354358 },
    );
    c.caption(q.part(10., 3., q.w - 34., 21.), title, 13., WHITE);
    c.caption(q.part(10., 23., q.w - 16., 18.), detail, 11., DIM);
    c.icon(
        q.at() + p(q.w - 22., 7.),
        if key.starts_with("open:") {
            "chevron-right"
        } else {
            "chevron-down"
        },
        15.,
        if hot { MINT } else { DIM },
    );
    let label = format!("{title} · {detail}");
    if hot {
        c.port_hint = Some(label.clone());
    }
    c.hit(q, key, label);
    c.action(
        r.part(r.w - side, 0., side, q.h),
        tool.0,
        tool.1,
        tool.2,
        BLUE,
    );
}

impl Studio {
    pub fn rig_panel(&self, c: &mut Canvas, _id: u32, r: Box2, kind: &str, offset: f32) -> f32 {
        let w = r.w - 24.;
        let mut y = 10. - offset;
        let index = self.doc.fixture_index();
        macro_rules! next {
            ($h:expr) => {{
                let row = r.part(12., y, w, $h);
                y += $h;
                row
            }};
        }
        match kind {
            "Fixtures" => {
                // Keep setup and navigation in reach even when the list is hundreds of rows long.
                let bar = r.part(12., 10., w, 28.);
                let count = self.doc.project.fixtures.len();
                let short = r.h < 125.;
                let columns = if short { 4 } else { 3 };
                let tools = if !short && w >= 275. { 232. } else { w };
                let actions = bar.part(w - tools, 0., tools, 28.);
                if w - tools >= 39. {
                    let t = if self.group.is_empty() {
                        format!("{count} lights")
                    } else {
                        format!("{} picked", self.group.len())
                    };
                    c.caption(
                        bar.part(0., 0., w - tools - 4., 28.),
                        if w - tools >= 64. {
                            &t
                        } else {
                            t.split(' ').next().unwrap()
                        },
                        12.,
                        DIM,
                    );
                }
                c.action(column(actions, 0, columns), "open:Map", "locate", "Map", WHITE);
                c.action(
                    column(actions, 1, columns),
                    "open:Fixture setup",
                    "settings-2",
                    "Setup",
                    WHITE,
                );
                c.action(
                    column(actions, 2, columns),
                    "led",
                    "grid-3x3",
                    "LEDs",
                    if index.is_some() { MINT } else { DIM },
                );
                let top = if short {
                    self.director_button(c, column(actions, 3, columns));
                    44.
                } else {
                    let row = r.part(12., 44., w, 30.);
                    let active = self.doc.fixture == DIR;
                    let tone = if active { MINT } else { WHITE };
                    c.row(row, "director", active, "Open Director stack");
                    c.icon(row.at() + p(7., 7.), "clapperboard", 16., tone);
                    c.caption(row.part(28., 0., w - 54., 30.), "Director", 13., tone);
                    if w > 205. {
                        c.right(row.part(100., 0., w - 128., 30.), "Project stack", 11., DIM);
                    }
                    c.icon(row.at() + p(w - 21., 8.), "chevron-right", 14., tone);
                    80.
                };
                y = top - offset;
                let list = r.part(0., top, r.w, (r.h - top).max(0.));
                c.clip(list);
                if count == 0 {
                    c.action(next!(30.), "newfixture", "plus", "Add fixture", MINT);
                }
                let rows = ((list.h + offset) / 32.).ceil() as usize;
                for (j, _) in self
                    .doc
                    .project
                    .fixtures
                    .iter()
                    .enumerate()
                    .take(rows)
                    .skip((offset / 32.) as usize)
                {
                    let a = r.part(12., y + j as f32 * 32., w, 31.);
                    self.fixture_row(c, a, list, j);
                }
                y += count as f32 * 32.;
                c.pop();
            }
            "Fixture setup" => {
                let Some(j) = index else {
                    c.section(next!(30.), "lamp-ceiling", "Select a fixture", "");
                    c.action(
                        next!(30.),
                        "open:Fixtures",
                        "lamp-ceiling",
                        "Fixtures",
                        MINT,
                    );
                    return y;
                };
                let f = &self.doc.project.fixtures[j];
                if self.selection_ui.adjust {
                    return self.selection_panel(c, r, offset, j);
                }
                let values = json!(f);
                macro_rules! field {
                    ($key:literal, $title:literal) => {{
                        let key = concat!("fixture:", $key);
                        let h = if $key == "dimmer" { 56. } else { 35. };
                        self.value_row(c, next!(h), key, $title, values[$key].clone());
                    }};
                }
                let header = next!(30.);
                c.dot(header.at() + p(7., 15.), 6., self.marker(j));
                c.caption(
                    header.part(21., 0., w - 115., 30.),
                    &format!("Fixture {:02}", j + 1),
                    13.,
                    WHITE,
                );
                c.action(
                    header.part(w - 88., 0., 88., 26.),
                    "selection:adjust",
                    "sliders-horizontal",
                    "Adjust",
                    MINT,
                );
                field!("name", "Name");
                let pjt = &self.doc.project;
                let count = f.pixel_positions.len();
                let key = map_add::model_key(f);
                let stride = map_add::model_channels(pjt, &key).unwrap_or_default();
                let footprint = pjt.footprint(f).unwrap_or_default();
                c.section(next!(27.), "box", "Model", &format!("{footprint} ch total"));
                let custom = f.dmx_model.as_deref();
                setup_row(
                    c,
                    next!(51.),
                    "refs:fixturemodel",
                    map_add::model_name(pjt, &key),
                    &format!("{stride} ch/px · {}", custom.unwrap_or("Built-in")),
                    if custom.is_some() {
                        ("modeldetails", "pencil", "Edit")
                    } else {
                        ("modeldetails", "box", "Library")
                    },
                );
                c.section(next!(27.), "grid-3x3", "Geometry", &format!("{count} px"));
                let (shape, dimensions) = pixel::geometry(f, self.doc.led.get(&f.id));
                setup_row(
                    c,
                    next!(51.),
                    "open:Pixel map",
                    &shape,
                    &dimensions,
                    ("pixelpoints", "circle-dot", "Pixels"),
                );
                field!("pixel_reverse", "Reverse pixels");
                c.section(next!(27.), "cable", "Patch", &repatch::occupied(pjt, f));
                setup_row(
                    c,
                    next!(51.),
                    "place:route",
                    map_add::output_name(&f.output),
                    if f.output == map_add::NO_OUTPUT {
                        "Unpatched"
                    } else {
                        "Output"
                    },
                    ("open:Transport", "cable", "Outputs"),
                );
                if f.output != map_add::NO_OUTPUT {
                    if w >= 278. {
                        let row = next!(37.);
                        for (i, (key, label)) in [("universe", "Universe"), ("address", "Address")]
                            .iter()
                            .enumerate()
                        {
                            self.value_row(
                                c,
                                column(row, i, 2),
                                &format!("fixture:{key}"),
                                label,
                                values[*key].clone(),
                            );
                        }
                    } else {
                        field!("universe", "Universe");
                        field!("address", "Address");
                    }
                }
                if f.setup_channel.is_some() {
                    field!("setup_channel", "Legacy channel offset");
                    c.action(next!(32.), "usepatchoffset", "link", "Use patch address", BLUE);
                }
                c.section(next!(28.), "lamp-ceiling", "Fixture", "");
                self.value_row(
                    c,
                    next!(35.),
                    "groupnames",
                    "Groups",
                    json!(f.groups.join(", ")),
                );
                field!("marker_color", "Marker");
                let palette = next!(32.);
                for (i, color) in SWATCH.iter().copied().enumerate() {
                    let cell = column(palette, i, SWATCH.len());
                    let q = cell.part(0., 1., cell.w, 22.);
                    c.fill(q, 5., color);
                    if f.marker_color.as_deref().map(col) == Some(color) {
                        c.icon(q.center() - P::splat(7.), "check", 14., BG);
                    } else if q.has(c.at) {
                        c.fill(q.inset(3.), 3., WHITE);
                        c.fill(q.inset(4.), 2., color);
                    }
                    c.hit(
                        q,
                        format!("swatch:#{color:06x}:fixture:marker_color"),
                        format!("Marker #{color:06X}"),
                    );
                }
                field!("dimmer", "Fixture gain");
                c.section(next!(30.), "axis-3d", "Transform", "Drag values");
                for (key, label) in [("position", "Position"), ("rotation", "Rotation")] {
                    let wide = w >= 304.;
                    let a = next!(if wide { 36. } else { 66. });
                    let b = a.part(0., 0., if wide { 84. } else { w }, 29.);
                    c.action(b, format!("field:fixture:{key}"), "", label, WHITE);
                    let axes = if wide {
                        a.part(90., 0., w - 90., 29.)
                    } else {
                        a.part(0., 34., w, 29.)
                    };
                    for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                        let q = column(axes, i, 3);
                        let k = format!("component:{i}:fixture:{key}");
                        let slider = format!("slider:{k}");
                        let drag = self.drag.as_ref().filter(|d| d.key == slider && d.moved);
                        let value =
                            drag.map_or(values[key][i].as_f64().unwrap_or(0.), |d| d.change);
                        let tone = [BLUE, LILAC, GOLD][i];
                        c.outline(
                            q,
                            6.,
                            if q.has(c.at) { HOVER } else { BG },
                            if drag.is_some() { MINT } else { EDGE },
                        );
                        c.label(q.part(6., 0., 12., q.h), axis, 11., tone);
                        let text = if q.w >= 60. {
                            format!("{value:.2}")
                        } else if q.w < 51. && value <= -9.95 {
                            format!("{value:.0}")
                        } else {
                            format!("{value:.1}")
                        };
                        c.readout(q.part(16., 0., q.w - 20., q.h), &text, 12., WHITE, false);
                        let [lo, hi] = self.range(&k, value);
                        let level = ((value - lo) / (hi - lo)).clamp(0., 1.) as f32;
                        c.meter(q.part(5., q.h - 4., q.w - 10., 2.), level, tone);
                        let title = format!("{label} {axis}");
                        if q.has(c.at) || drag.is_some() {
                            c.port_hint = Some(format!(
                                "{title}   /   {}   /   Drag or click to type",
                                block::compact_number(value)
                            ));
                        }
                        c.hit(q, slider, &title);
                        c.hit(q.part(0., 0., 16., q.h), format!("field:{k}"), title);
                    }
                }
                let scope = if self.group.is_empty() {
                    "All fixtures".to_owned()
                } else {
                    format!("{} picked", self.group.len())
                };
                c.section(next!(28.), "grid-3x3", "Arrange", &scope);
                let row = next!(36.);
                for (i, (key, icon, title)) in [
                    ("align:snap", "grid-3x3", "Snap"),
                    ("align:y", "align-horizontal-justify-center", "Align Y"),
                    ("align:spread", "grip-horizontal", "Spread"),
                ]
                .into_iter()
                .enumerate()
                {
                    c.action(
                        column(row.part(0., 0., w, 30.), i, 3),
                        key,
                        icon,
                        title,
                        WHITE,
                    );
                }
                if !self.group.is_empty() && self.active == 0 {
                    c.action(
                        next!(36.).part(0., 0., w, 30.),
                        "refs:mapgroups",
                        "combine",
                        &format!("Edit groups · {} picked", self.group.len()),
                        MINT,
                    );
                }
                c.action(next!(30.), "deletefixture", "x", "Remove fixture", ROSE);
            }
            "Layers" => {
                let toolbar = next!(36.);
                let bar = toolbar.part(0., 0., w, 30.);
                self.director_button(c, column(bar, 0, 2));
                c.action(column(bar, 1, 2), "addlayer", "plus", "Layer", MINT);
                let layers = self.doc.layers();
                let target =
                    index.map_or("Director", |j| self.doc.project.fixtures[j].name.as_str());
                let head = next!(28.);
                if let Some(j) = index {
                    c.dot(head.at() + p(7., 14.), 5., self.marker(j));
                    c.section(
                        head.part(21., 0., w - 21., 28.),
                        "",
                        target,
                        &format!("{} / 32", layers.len()),
                    );
                } else {
                    c.section(head, "layers", target, &format!("{} / 32", layers.len()));
                }
                let paths = crate::operator::routing::paths(layers);
                if index.is_some() {
                    c.caption(
                        next!(23.),
                        if self.debug {
                            "Debug focus overrides L1"
                        } else {
                            "Layer links · L1 to DMX"
                        },
                        12.,
                        GOLD,
                    );
                }
                for (j, stack) in layers.iter().enumerate() {
                    let a = next!(36.);
                    let selected = self.doc.layer == j;
                    let label = stack.as_ref().map_or("Empty", |s| s.name.as_str());
                    let on = stack.as_ref().is_some_and(|s| s.enabled);
                    let b = a.part(0., 0., w, 34.);
                    c.row(
                        b,
                        format!("layer:{j}"),
                        selected,
                        &format!("Layer {}  {label}", j + 1),
                    );
                    c.label(
                        b.part(11., 0., 20., b.h),
                        &format!("{:02}", j + 1),
                        12.,
                        if selected { MINT } else { MUTED },
                    );
                    let mut start = 37.;
                    let removable = layers.len() > 1 || stack.is_some();
                    let controls = if removable { w - 35. } else { w };
                    if removable {
                        let verb = if layers.len() > 1 { "Remove" } else { "Clear" };
                        c.action(
                            b.part(w - 32., 3., 30., 28.),
                            format!("removelayer:{j}"),
                            "trash",
                            &format!("{verb} layer L{}", j + 1),
                            ROSE,
                        );
                    }
                    let mut end = controls - if stack.is_some() { 40. } else { 4. };
                    if let Some(s) = stack {
                        let root = &s.root.behavior;
                        if controls >= 176. {
                            block::chip(c, b.at() + p(start, 6.), root, 22.);
                            start += 29.;
                        }
                        if controls > 277. {
                            end -= 104.;
                            c.right(b.part(end, 6., 100., 22.), &title(root), 12., tint(root));
                        }
                        if b.has(c.at) {
                            c.port_hint = Some(format!(
                                "{label}   /   {}   /   {}",
                                title(root),
                                if on {
                                    "Drag onto a lower-numbered stack"
                                } else {
                                    "Disabled"
                                }
                            ));
                        }
                        let key = if selected {
                            "enable".into()
                        } else {
                            format!("enable:{j}")
                        };
                        c.action(
                            b.part(controls - 32., 3., 30., 28.),
                            key,
                            if on { "eye" } else { "eye-off" },
                            if on { "Disable layer" } else { "Enable layer" },
                            if on { MINT } else { WHITE },
                        );
                    } else if controls >= 176. {
                        c.icon(b.at() + p(start + 4., 10.), "circle", 14., MUTED);
                        start += 29.;
                    }
                    c.caption(
                        b.part(start, 0., end - start - 3., b.h),
                        label,
                        13.,
                        if selected {
                            MINT
                        } else if on {
                            WHITE
                        } else {
                            DIM
                        },
                    );
                    if index.is_some() && stack.is_some() {
                        let link = next!(32.);
                        let show = j > self.doc.layer && on;
                        let size = if show && w > 365. { w * 0.45 } else { w };
                        c.caption(
                            link.part(9., 0., size - 12., 26.),
                            &paths[j],
                            12.,
                            if paths[j].starts_with("to ") || j == 0 && on {
                                MINT
                            } else {
                                DIM
                            },
                        );
                        if show {
                            let a = if size == w {
                                next!(34.)
                            } else {
                                link.part(size, 0., w - size, 32.)
                            };
                            match self.doc.source_label(j) {
                                Ok(label) => c.action(
                                    a.part(0., 0., a.w, 28.),
                                    format!("usesource:{j}"),
                                    "cable",
                                    &label,
                                    BLUE,
                                ),
                                Err(e) => c.caption(a, &e, 11.5, GOLD),
                            }
                        }
                    }
                }
                y += 6.;
                if self.doc.stack().is_some() {
                    c.action(
                        next!(38.).part(0., 0., w, 32.),
                        "applygroups",
                        "workflow",
                        "Apply stack to groups",
                        MINT,
                    );
                }
                let save = next!(36.);
                if self.doc.stack().is_some() {
                    c.action(
                        save.part(0., 0., w, 30.),
                        "savecontent",
                        "save",
                        "Save stack",
                        MINT,
                    );
                } else {
                    c.action(
                        save.part(0., 0., w, 30.),
                        "open:Block library",
                        "blocks",
                        "Block library",
                        WHITE,
                    );
                }
                let bar = next!(30.);
                c.action(
                    column(bar, 0, 2),
                    "open:Projects",
                    "folder",
                    "Projects",
                    WHITE,
                );
                c.action(
                    column(bar, 1, 2),
                    "field:script",
                    "code-xml",
                    "ScenicScript",
                    WHITE,
                );
            }
            "Map" => {
                self.fixture_map(c, r);
                return -offset;
            }
            _ => {}
        }
        y
    }

    // Preserve the default seven-unit span plus marker clearance in narrow panes.
    // Pointer release uses this same conversion factor to avoid jumps on drop.
    pub(crate) fn map_unit(width: f32) -> f32 {
        (width - 44.).clamp(40., 226.) / 226.
    }

    fn fixture_map(&self, c: &mut Canvas, r: Box2) {
        self.map_toolbar(c, r);
        let view = map_selection::viewport(r);
        let selecting = self.map_selection.active() && !self.image_move_mode();
        let selection = self.map_selection.preview(&self.group);
        let center = view.center() + self.map_pan;
        let scale = self.map_scale * Self::map_unit(r.w);
        c.clip(view);
        c.fill(view, 0., BG);
        self.paint_art(c, view, center, scale);
        c.hit(view, "map", "Double-click to add · Drag to pan");
        let (a, b, sign) = self.map_axes();
        let axes = ["X", "Y", "Z"];
        // Generate only visible grid lines. At low zoom, omit intermediate lines.
        let step = scale * map_add::grid(scale);
        for (origin, start, length, axis, extent) in [
            (center.x, view.x, view.w, P::X, P::Y * view.h),
            (center.y, view.y, view.h, P::Y, P::X * view.w),
        ] {
            let first = (origin - start).rem_euclid(step);
            for i in 0..=(length / step) as usize {
                let a = view.at() + axis * (first + i as f32 * step);
                let zero = ((a - center).dot(axis)).abs() < 0.5;
                c.line(a, a + extent, 1., if zero { EDGE } else { BASE });
            }
        }
        if view.h >= 200. {
            let origin = view.at() + p(16., if sign < 0. { 87. } else { 52. });
            for (axis, label, tone) in [(P::X, axes[a], BLUE), (P::Y * sign, axes[b], GOLD)] {
                let tip = origin + axis * 20.;
                c.line(origin, tip, 1.5, tone);
                c.dot(tip, 2., tone);
                c.text(tip + axis * 10. - p(3.5, 6.), label, 11., tone);
            }
            let end = view.end() - p(14., 13.);
            let start = end - p(step, 0.);
            c.line(start, end, 1., DIM);
            for point in [start, end] {
                c.line(point - p(0., 3.), point + p(0., 3.), 1., DIM);
            }
            c.right(
                rect(start.x - 60., start.y - 9., 54., 18.),
                &format!("{:.0} m", step / scale),
                11.,
                DIM,
            );
        }
        let index = self.doc.fixture_index();
        let drag = self
            .drag
            .as_ref()
            .filter(|d| d.moved && view.has(d.start))
            .and_then(|d| Some((d.key.strip_prefix("fixturepick:")?, self.at - d.start)));
        let mut active = None;
        let mut hover = None;
        let mut moving = None;
        for (j, f) in self.doc.project.fixtures.iter().enumerate() {
            let grouped = selection.contains(&f.id);
            let delta = drag
                .filter(|(key, _)| *key == f.id || grouped && self.group.contains(*key))
                .map_or(P::ZERO, |(_, shift)| shift);
            let pos = p(f.position[a] as f32, sign * f.position[b] as f32) + delta / scale;
            let q = center + pos * scale;
            let selected = index == Some(j) && (!selecting || grouped);
            if selected {
                active = Some((j, pos));
            }
            if drag.is_some_and(|(key, _)| key == f.id) {
                moving = Some((j, pos));
            }
            let radius = (scale * 0.72).clamp(5., 13.);
            let hit = rect(q.x - radius, q.y - radius, 2. * radius, 2. * radius);
            if hit.crop(view).size().min_element() <= 0. {
                continue;
            }
            let hot = hit.has(c.at) && view.has(c.at);
            if hot {
                hover = Some((j, pos));
            }
            if delta != P::ZERO {
                c.line(q - delta, q, 1.5, BLUE);
                c.dot(q - delta, 3., BLUE);
            }
            if selected || grouped || hot {
                c.dot(
                    q,
                    radius + 4.,
                    if selected || grouped { MINT } else { WHITE },
                );
                c.dot(q, radius + 2., BG);
            }
            c.dot(q, radius, self.marker(j));
            if radius >= 10. {
                c.dot(q, radius - 2., if selected { HOVER } else { BASE });
                if j < 99 {
                    c.bold(q - p(7., 6.5), format!("{:02}", j + 1), 11., WHITE);
                } else {
                    c.dot(q, 3., WHITE);
                }
            }
            c.hit(hit, format!("fixturepick:{}", f.id), &f.name);
        }
        let moving_image = self.image_move_mode();
        if moving_image {
            c.hit(view, "artmove", "Drag image to align");
        }
        if selecting {
            c.hit(
                view,
                "mapsweep",
                "Drag to select fixtures · Shift adds · Right-drag pans",
            );
            self.map_selection.overlay(c, view);
        }
        let placing = !selecting && !moving_image && self.paint_map_target(c, view, c.pane);
        let art = if view.w > 265. { 78. } else { 34. };
        let step = (view.w - 12. - art) / 3.;
        for (i, label) in ["Top", "Front", "Side"].iter().enumerate() {
            c.btn(
                view.part(6. + step * i as f32, 5., step - 3., 28.),
                format!("plane:{i}"),
                label,
                self.desk.plane == i,
            );
        }
        self.image_handle(c, view.part(view.w - art - 4., 5., art - 2., 28.));
        c.pop();
        let bar = r.part(12., r.h - 38., r.w - 24., 30.);
        if selecting {
            self.map_selection.footer(c, bar);
            return;
        }
        let reset = if bar.w > 320. { 84. } else { 32. };
        c.action(
            bar.part(bar.w - reset, 0., reset, 30.),
            "maphome",
            "locate",
            "Reset",
            WHITE,
        );
        let add = if self.desk.locked {
            0.
        } else if bar.w > 420. {
            104.
        } else {
            38.
        };
        if add > 0. {
            c.action(
                bar.part(bar.w - reset - add, 0., add - 6., 30.),
                "place:center",
                "plus",
                "Add fixture",
                MINT,
            );
        }
        let info = bar.part(0., 0., bar.w - reset - add - 6., 30.);
        if moving_image {
            c.caption(info, "Drag image · Done to finish", 12., MINT);
        } else if placing {
            c.caption(
                info,
                if self.popup.is_some() || self.field.is_some() {
                    "Placement preview"
                } else if info.w >= 172. {
                    "Double-click to add a fixture"
                } else {
                    "Double-click to add"
                },
                12.,
                MINT,
            );
        } else if let Some((j, pos)) = moving.or(hover).or(active) {
            let f = &self.doc.project.fixtures[j];
            let wide = info.w >= 220.;
            let coords = format!(
                "{} {:.2}  {} {:.2} m",
                axes[a],
                pos.x,
                axes[b],
                pos.y * sign
            );
            if wide {
                c.dot(info.at() + p(6., 15.), 5., self.marker(j));
                c.caption(info.part(18., 0., info.w - 146., 30.), &f.name, 13., WHITE);
                c.right(info.part(info.w - 128., 0., 128., 30.), &coords, 12., BLUE);
            } else {
                c.dot(info.at() + p(6., 6.), 5., self.marker(j));
                c.caption(info.part(18., -2., info.w - 18., 16.), &f.name, 12., WHITE);
                c.caption(info.part(0., 15., info.w, 16.), &coords, 11., BLUE);
            }
            if hover.is_some() || moving.is_some() {
                c.port_hint = Some(format!(
                    "{}   /   {}   /   {coords}",
                    f.name,
                    map_add::address(f)
                ));
            }
        } else if self.doc.project.fixtures.is_empty() {
            c.caption(
                info,
                if self.touch_input {
                    "Double-tap to add"
                } else {
                    "Double-click to add"
                },
                12.,
                DIM,
            );
        } else if self.touch_input || crate::phone::compact(self.size) {
            crate::touch::camera_hint(c, info);
        } else {
            c.label(info, "Drag to pan", 12., DIM);
        }
    }
}
