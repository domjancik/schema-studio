use crate::operator::{CONTROLS, FIXTURES, TABS};
use crate::*;
mod look_controls;
mod pages;
mod perform;

struct ShowLayout {
    stage: Box2,
    selection: Box2,
    controls: Box2,
}

impl ShowLayout {
    // Keep fixture picking, editing and stage navigation in the same places
    // across Patch, Program, Spatial and Looks, even when content changes.
    fn new(area: Box2, small: bool) -> Self {
        let w = area.w;
        let h = area.h;
        let gap = 10.;
        if !small && w >= 1420. {
            let controls = (w * 0.36).round().clamp(552., 740.);
            let selection = (w * 0.18).round().clamp(288., 420.);
            let stage = w - controls - selection - 2. * gap;
            return Self {
                stage: area.part(0., 0., stage, h),
                selection: area.part(stage + gap, 0., selection, h),
                controls: area.part(w - controls, 0., controls, h),
            };
        }
        let left = if small {
            w
        } else {
            ((w + 20.) * 0.39).round().max(w - 770.)
        };
        let top = (h * 0.49).min((h - 215.).max(0.));
        Self {
            stage: area.part(0., 0., left, top),
            selection: area.part(0., top + gap, left, h - top - gap),
            controls: if small {
                area
            } else {
                area.part(left + gap, 0., w - left - gap, h)
            },
        }
    }
}
fn cell(r: Box2, i: usize, n: usize) -> Box2 {
    let w = (r.w + 7.) / n as f32;
    r.part(w * i as f32, 0., w - 7., r.h)
}
fn row(c: &mut Canvas, r: Box2, buttons: &[(&str, &'static str, &str, u32)]) {
    for (i, (k, icon, t, tone)) in buttons.iter().enumerate() {
        c.action(cell(r, i, buttons.len()), *k, icon, t, *tone)
    }
}
fn scroll_mark(c: &mut Canvas, r: Box2, limit: f32, offset: f32) {
    if limit > 0. {
        let h = (r.h * r.h / (r.h + limit)).max(16.);
        c.fill(
            r.part(r.w + 4., (r.h - h) * (offset / limit).min(1.), 3., h),
            1.5,
            MINT,
        );
    }
}
impl Studio {
    pub fn paint_desk(&mut self, c: &mut Canvas) {
        let w = self.size.x;
        let h = self.size.y;
        let live = self.desk.tab == 4;
        let small = if live {
            w < 1080. || h < 480.
        } else {
            w < 850.
        };
        let compact = live && h < 550.;
        self.desk.list_box = Box2::default();
        self.desk.controls_box = Box2::default();
        let desk = &self.desk;

        c.fill(rect(0., 0., w, 57.), 0., 0x101722);
        if w >= 850. {
            Self::studio_wordmark(c);
            c.caption(
                rect(166., 9., (w - 857.).max(0.), 39.),
                &self.doc.project.name,
                15.,
                DIM,
            );
        }
        let bar = rect(
            if w < 850. { 50. } else { w - 686. },
            10.,
            if w < 850. { w - 58. } else { 674. },
            36.,
        );
        row(
            c,
            bar,
            &[
                ("palette", "commands", "Commands", WHITE),
                ("op:graph", "blocks", "Stack", WHITE),
                ("op:outline", "overview", "Outline", WHITE),
                ("undo", "undo-2", "Undo", WHITE),
                ("redo", "redo-2", "Redo", WHITE),
                ("save", "save", "Save", WHITE),
                ("load", "folder-open", "Reopen", WHITE),
                (
                    "black",
                    if self.black { "eye" } else { "eye-off" },
                    if self.black { "Unmute" } else { "Blackout" },
                    if self.black {
                        ROSE
                    } else if live {
                        GOLD
                    } else {
                        WHITE
                    },
                ),
            ],
        );
        let strip = rect(10., 62., w - 20., if compact { 32. } else { 40. });
        for (i, t) in TABS.iter().enumerate() {
            let icon = [
                "cable",
                "sliders-horizontal",
                "audio-waveform",
                "looks",
                "play",
            ][i];
            c.action(
                cell(strip, i, 5),
                format!("op:tab:{i}"),
                icon,
                t,
                if desk.tab == i { MINT } else { WHITE },
            );
        }
        let y = if compact { 100. } else { 112. };
        let area = rect(10., y, w - 20., h - y - if compact { 30. } else { 38. });
        let perform =
            (live && !small).then(|| perform::Layout::new(area, self.doc.project.fixtures.len()));
        let extra = if live && !desk.compact_list { 0. } else { 44. };
        let offset = if small { extra } else { 0. };
        let layout = ShowLayout::new(area.part(0., offset, area.w, area.h - offset), small);
        if small && extra > 0. {
            c.action(
                area.part(0., 0., area.w, 36.),
                "op:list",
                "lamp-ceiling",
                if desk.compact_list {
                    "Back to controls"
                } else {
                    "Stage & selection"
                },
                WHITE,
            );
        }
        if !small || desk.compact_list {
            let stage = perform.as_ref().map_or(layout.stage, |g| g.stage);
            if stage.h > 30. {
                self.stage_bounds(stage);
                c.clip(self.stage);
                self.paint_stage(c, self.stage);
                c.pop();
            }
            let desk = &self.desk;
            let bg = perform.as_ref().map_or(layout.selection, |g| g.selection);
            c.outline(bg, 10., BASE, EDGE);
            let r = bg.inset(14.);
            let director = if desk.locked {
                0.
            } else if r.w >= 313. {
                94.
            } else {
                39.
            };
            if director > 0. {
                self.director_button(c, r.part(r.w - director + 8., -1., director - 8., 26.));
            }
            c.section(
                r.part(0., 0., r.w - director, 24.),
                "lamp-ceiling",
                "Selection",
                &format!(
                    "{} / {} fixtures",
                    self.targets().len(),
                    self.doc.project.fixtures.len()
                ),
            );
            self.value_row(
                c,
                r.part(0., 32., r.w, 28.),
                "op:Search",
                "Find a fixture",
                desk.settings["Search"].clone(),
            );

            row(
                c,
                r.part(0., 68., r.w, 31.),
                &[
                    ("op:all", "grid-3x3", "All", WHITE),
                    (
                        "op:multi",
                        "check",
                        "Multi",
                        if desk.multi { MINT } else { WHITE },
                    ),
                    ("refs:showgroup", "layers", "Group", BLUE),
                ],
            );
            let names = r.part(0., 108., r.w, r.h - 108.);
            c.clip(names);
            let search = desk.settings["Search"]
                .as_str()
                .unwrap_or("")
                .to_lowercase();
            let matches = self
                .doc
                .project
                .fixtures
                .iter()
                .enumerate()
                .filter(|(_, f)| {
                    search.is_empty()
                        || format!("{} {}", f.name, f.groups.join(" "))
                            .to_lowercase()
                            .contains(&search)
                });
            let filtered =
                (!search.is_empty()).then(|| matches.map(|(j, _)| j).collect::<Vec<_>>());
            let count = filtered
                .as_ref()
                .map_or(self.doc.project.fixtures.len(), Vec::len);
            let limit = (count as f32 * 36. - names.h).max(0.);
            c.scroll_limits.insert(FIXTURES, limit);
            let shift = self
                .scroll
                .get(&FIXTURES)
                .copied()
                .unwrap_or_default()
                .clamp(0., limit);
            for row in (shift / 36.) as usize..count.min(((shift + names.h) / 36.).ceil() as usize)
            {
                let j = filtered.as_ref().map_or(row, |indices| indices[row]);
                self.fixture_row(
                    c,
                    names.part(0., row as f32 * 36. - shift, names.w, 34.),
                    names,
                    j,
                );
            }
            if count == 0 {
                c.caption(
                    names.part(0., 0., names.w, 34.),
                    "No fixtures in this selection",
                    13.,
                    DIM,
                )
            }
            c.pop();
            self.scroll.insert(FIXTURES, shift);
            scroll_mark(c, names, limit, shift);
            self.desk.list_box = bg;
        }
        if let Some(layout) = perform {
            self.paint_perform(c, layout.transport, Some(layout.mixer));
        } else if !small || !self.desk.compact_list {
            let frame = layout.controls;
            if live {
                self.paint_perform(c, frame, None);
            } else {
                c.outline(frame, 10., BASE, EDGE);
                let r = frame.inset(if small { 11. } else { 22. });
                c.clip(r);
                let shift = self.scroll.get(&CONTROLS).copied().unwrap_or_default();
                let (shift, limit) = c.scroll_rows(CONTROLS, shift, |c, shift| {
                    self.paint_controls(c, r.shift(p(0., -shift))) - r.h
                });
                c.pop();
                self.scroll.insert(CONTROLS, shift);
                scroll_mark(c, r, limit, shift);
                self.desk.controls_box = frame;
            }
        }
        let output = self.output_state();
        let mut footer = w - 20.;
        if output.busy() {
            c.action(rect(w - 148.,h - 31.,138.,30.),"tx:output:stop","power","Stop output",ROSE);
            footer -= 146.;
        } else if !cfg!(target_arch="wasm32") && !self.node.devices_remote() {
            c.action(rect(w - 148.,h - 31.,138.,30.),"tx:output:setup","cable","Set up output",MINT);
            footer -= 146.;
        }
        if self.paused {
            c.action(
                rect(10., h - 31., footer, 30.),
                "op:resume",
                "play",
                "Engine paused · Resume",
                GOLD,
            );
            return;
        }
        c.dot(p(18., h - 16.), 4., if self.black { ROSE } else { output.tone() });
        let live_label = format!("{}  ·  {}  ·  {} frames sent",output.label(),if self.doc.project.output.transport.is_art_net(){"Art-Net"}else{"Open DMX"},output.frames);
        c.caption(
            rect(31., h - 32., footer - 22., 30.),
            if self.toast > 0. {
                &self.info
            } else if output.busy() {
                if self.black {"BLACKOUT  ·  Local output"} else {&live_label}
            } else if !output.note.is_empty() {
                &output.note
            } else if self.black {
                "BLACKOUT   /   Capture muted"
            } else {
                if cfg!(target_arch="wasm32") { "Capture only  ·  Use desktop for standalone output" }
                else { "Local capture  ·  Output off" }
            },
            12.,
            if output.busy() || output.failed {output.tone()} else if self.toast > 0. { MINT } else { DIM },
        );
    }
    fn paint_controls(&self, c: &mut Canvas, r: Box2) -> f32 {
        let desk = &self.desk;
        let p = &desk.settings;
        let tab = desk.tab;
        if tab == 3 && desk.editing_controls {
            return self.paint_look_controls(c, r, true);
        }
        let w = r.w;
        let mut y = 0.;
        macro_rules! take {
            ($h:expr) => {{
                let b = r.part(0., y, w, $h);
                y += $h + 9.;
                b
            }};
        }
        macro_rules! field {
            ($a:expr,$name:literal) => {
                self.value_row(c, $a, concat!("op:", $name), $name, self.desk_read($name))
            };
        }
        let head = take!(38.);
        c.heading(
            head.at(),
            [
                "Patch fixtures",
                "Program selection",
                "Spatial pulse",
                "Capture a look",
            ][tab],
            if w > 440. { 24. } else { 18. },
            WHITE,
        );
        if tab == 0 {
            c.action(
                head.part(w - 116., 0., 116., 32.),
                "op:blank",
                "plus",
                if desk.armed {
                    "Confirm new"
                } else {
                    "New show"
                },
                if desk.armed { ROSE } else { MINT },
            )
        } else {
            c.action(
                head.part(w - 108., 0., 108., 32.),
                "op:edit",
                "blocks",
                "Edit Stack",
                BLUE,
            )
        }
        let count = self.targets().len();
        let targets = if matches!(tab, 1 | 2) {
            self.program_ids()
        } else {
            vec![]
        };
        let ready =
            !targets.is_empty() && targets.iter().all(|id| self.doc.show_issue(id).is_none());
        let color_ok = ready
            || (!targets.is_empty()
                && targets.iter().all(|id| {
                    self.doc.stack_color_editable(id) || self.doc.show_issue(id).is_none()
                }));
        if (tab == 1 || tab == 2) && !ready && !targets.is_empty() {
            c.action(
                take!(36.),
                "op:attributes",
                "looks",
                if tab == 1 && color_ok {
                    "Optional setup for intensity & aim"
                } else {
                    "Optional L1 setup for manual controls"
                },
                GOLD,
            );
        }
        if tab == 0 {
            c.section(
                take!(23.),
                "lamp-ceiling",
                "Batch",
                &format!("{} patched", self.doc.project.fixtures.len()),
            );
            let names = take!(33.);
            field!(cell(names, 0, 2), "Name");
            field!(cell(names, 1, 2), "Group");
            let pattern = take!(32.);
            for (i, label) in ["Line", "Grid", "Ring"].iter().enumerate() {
                c.btn(
                    cell(pattern, i, 3),
                    format!("op:pattern:{label}"),
                    label,
                    p["Pattern"] == *label,
                )
            }
            let opts = take!(32.);
            c.btn(
                cell(opts, 0, 2),
                "op:copies",
                &format!("Copy selection · {count}"),
                p["Copies"] == true,
            );
            c.btn(
                cell(opts, 1, 2),
                "op:split",
                "Split universes",
                p["Split"] == true,
            );
            if p["Copies"] == true {
                c.caption(
                    take!(27.),
                    "Copies geometry and stacks · new DMX patch",
                    12.,
                    BLUE,
                );
            } else {
                let models = take!(35.);
                for (j, (key, label)) in [
                    ("dimmer", "Dimmer · 1"),
                    ("rgb", "RGB · 3"),
                    ("rgbw", "RGBW · 4"),
                ]
                .iter()
                .enumerate()
                {
                    c.btn(
                        cell(models, j, 3),
                        format!("op:model:{key}"),
                        label,
                        p["Model"] == *key,
                    )
                }
            }
            if w < 436. {
                field!(take!(45.), "Count");
                let b = take!(45.);
                field!(cell(b, 0, 2), "Universe");
                field!(cell(b, 1, 2), "Address");
            } else {
                let patch = take!(44.);
                field!(cell(patch, 0, 3), "Count");
                field!(cell(patch, 1, 3), "Universe");
                field!(cell(patch, 2, 3), "Address");
            }
            c.section(take!(24.), "axis-3d", "Stage placement", "metres");
            if w < 436. {
                field!(take!(45.), "Spacing");
                let b = take!(45.);
                field!(cell(b, 0, 2), "Height");
                field!(cell(b, 1, 2), "Depth");
            } else {
                let place = take!(44.);
                field!(cell(place, 0, 3), "Spacing");
                field!(cell(place, 1, 3), "Height");
                field!(cell(place, 2, 3), "Depth");
            }
            let extra = take!(42.);
            field!(cell(extra, 0, 2), "Center");
            self.value_row(c, cell(extra, 1, 2), "op:Yaw", "Yaw °", p["Yaw"].clone());
            match self.patch_preview() {
                Ok(preview) if !preview.conflicts.is_empty() => {
                    let n = preview.conflicts.len();
                    let b = take!(26.);
                    c.caption(
                        b,
                        &format!(
                            "Conflict · {n} occupied {}",
                            if n == 1 { "range" } else { "ranges" }
                        ),
                        13.,
                        ROSE,
                    );
                    let action = take!(42.);
                    let left = (w * 0.34).min(150.);
                    c.outline(action.part(0., 0., left, action.h), 7., BG, EDGE);
                    c.label(action.part(0., 0., left, action.h), "Blocked", 13., DIM);
                    let right = action.part(left + 7., 0., w - left - 7., action.h);
                    if let Some((u, a)) = preview.next {
                        c.action(
                            right,
                            "op:nextpatch",
                            "cable",
                            &format!("Next free · U{u} / {a:03}"),
                            MINT,
                        );
                    } else {
                        c.caption(right, "No free range", 13., GOLD);
                    }
                    for conflict in &preview.conflicts {
                        c.caption(take!(20.), conflict, 12., ROSE);
                    }
                    if preview.fixtures.len() == 1 || self.desk.settings["Split"] == true {
                        c.action(
                            take!(34.),
                            "op:reviewpatch",
                            "cable",
                            "Review moves or disconnect",
                            WHITE,
                        );
                    }
                }
                Ok(preview) => {
                    let fixtures = preview.fixtures;
                    let a = &fixtures[0];
                    let b = fixtures.last().unwrap();
                    c.section(
                        take!(24.),
                        "check",
                        "DMX clear",
                        &format!(
                            "U{} / {:03} to U{} / {:03}",
                            a.universe,
                            a.address,
                            self.end_patch(b).0,
                            self.end_patch(b).1
                        ),
                    );
                    let action = take!(42.);
                    c.action(
                        action,
                        "op:patch",
                        "plus",
                        &format!(
                            "Patch {} {}",
                            fixtures.len(),
                            if fixtures.len() == 1 {
                                "fixture"
                            } else {
                                "fixtures"
                            }
                        ),
                        MINT,
                    );
                    for (i, f) in fixtures.iter().enumerate() {
                        if let Some(other) = self
                            .doc
                            .project
                            .fixtures
                            .iter()
                            .chain(&fixtures[..i])
                            .find(|old| old.position == f.position)
                        {
                            c.caption(
                                take!(19.),
                                &format!("Same stage position · {} and {}", f.name, other.name),
                                12.,
                                GOLD,
                            );
                        }
                        let q = take!(24.);
                        c.caption(
                            q.part(0., 0., if w > 510. { w * 0.32 } else { w - 157. }, 24.),
                            &f.name,
                            13.,
                            WHITE,
                        );
                        if w > 510. {
                            c.caption(
                                q.part(w * 0.33, 0., w * 0.33, 24.),
                                &format!(
                                    "{:.1}   {:.1}   {:.1} m",
                                    f.position[0], f.position[1], f.position[2]
                                ),
                                12.,
                                BLUE,
                            );
                        }
                        c.right(
                            q,
                            &format!(
                                "U{} / {:03} to U{} / {:03}",
                                f.universe,
                                f.address,
                                self.end_patch(f).0,
                                self.end_patch(f).1
                            ),
                            12.,
                            DIM,
                        );
                    }
                }
                Err(msg) => {
                    c.caption(take!(26.), &msg, 13., ROSE);
                    let b = take!(42.);
                    c.outline(b, 7., BG, EDGE);
                    c.label(b, "Patch blocked", 13., DIM);
                }
            }
        } else if tab == 1 || tab == 2 {
            if tab == 1 && self.live_mode() {
                y += self.live_strip(c, r.part(0., y, r.w, r.h));
            }
            c.section(
                take!(24.),
                "sliders-horizontal",
                if tab == 1 {
                    if !ready && color_ok {
                        "Stack color"
                    } else {
                        "Manual"
                    }
                } else {
                    "Sine · period in seconds"
                },
                &format!("{} of {count} selected", targets.len()),
            );
            if tab == 1 {
                if ready {
                    field!(take!(45.), "Intensity")
                } else {
                    c.caption(
                        take!(23.),
                        if color_ok {
                            "Edit Solid color · keeps motion and drivers"
                        } else if targets.is_empty() {
                            "Choose a fixture to edit"
                        } else {
                            "Open Stack to edit custom or driven sources"
                        },
                        12.,
                        if color_ok { MINT } else { GOLD },
                    );
                }
            } else {
                let b = take!(45.);
                field!(cell(b, 0, 2), "Period");
                field!(cell(b, 1, 2), "Spread");
                let b = take!(34.);
                for (j, label) in ["X", "Y", "Z"].iter().enumerate() {
                    c.btn(cell(b, j, 4), format!("op:axis:{j}"), label, p["Axis"] == j)
                }
                c.btn(cell(b, 3, 4), "op:reverse", "Reverse", p["Reverse"] == true);
            }
            if tab == 2 || color_ok {
                if tab == 1 {
                    field!(take!(29.), "Color")
                } else {
                    field!(take!(29.), "Tint")
                }
                let palette = take!(40.);
                for (i, col) in [
                    0xff6259, 0xffb347, 0xffeb85, 0x72dec2, 0x57a9ff, 0x9454ff, 0xff60b8, 0xffffff,
                ]
                .into_iter()
                .enumerate()
                {
                    let b = cell(palette, i, 8);
                    c.fill(b, 7., col);
                    let k = if tab == 1 { "Color" } else { "Tint" };
                    if !self.mixed(k)
                        && self
                            .desk_read(k)
                            .as_str()
                            .is_some_and(|v| v.eq_ignore_ascii_case(&format!("#{col:06x}")))
                    {
                        c.icon(b.center() - P::splat(9.), "check", 18., BG);
                    } else if b.has(c.at) {
                        c.fill(b.part(7., b.h - 6., b.w - 14., 2.), 1., BG);
                    }
                    c.hit(
                        b,
                        format!("op:color:{col:06x}"),
                        format!("Color #{col:06x}"),
                    );
                }
            }
            if tab == 1 && ready {
                c.section(take!(26.), "locate", "Live position", "World metres");
                let b = take!(44.);
                field!(cell(b, 0, 3), "X");
                field!(cell(b, 1, 3), "Y");
                field!(cell(b, 2, 3), "Z");
            } else if tab == 2 {
                c.caption(
                    take!(24.),
                    "Stage axis   to   phase offset   to   sine   to   intensity",
                    13.,
                    DIM,
                );
                if ready {
                    c.action(
                        take!(40.),
                        "op:pulse",
                        "audio-waveform",
                        "Apply spatial pulse",
                        MINT,
                    );
                } else {
                    c.caption(
                        take!(32.),
                        "Pulse needs a prepared L1 on each target",
                        13.,
                        GOLD,
                    );
                }
            }
            row(
                c,
                take!(36.),
                &[
                    ("op:release", "rotate-ccw", "Release", WHITE),
                    ("op:tab:3", "looks", "Capture look", MINT),
                ],
            );
            if tab == 1 {
                c.section(take!(25.), "axis-3d", "Stage placement", "Selection pivot");
                let tools = take!(34.);
                for (i, label) in ["Off", "Move", "Rotate"].iter().enumerate() {
                    c.btn(
                        cell(tools, i, 4),
                        format!("op:tool:{i}"),
                        label,
                        i == if !desk.transform {
                            0
                        } else if desk.rotate {
                            2
                        } else {
                            1
                        },
                    )
                }
                c.action(cell(tools, 3, 4), "op:map", "locate", "Map", BLUE);
                if desk.transform {
                    let b = take!(45.);
                    let (key, label) = if desk.rotate {
                        ("Degrees", "Angle °")
                    } else {
                        ("Shift", "Move m")
                    };
                    self.value_row(
                        c,
                        b.part(0., 0., w * 0.43, 45.),
                        &format!("op:{key}"),
                        label,
                        p[key].clone(),
                    );
                    let axes = b.part(w * 0.45, 0., w * 0.55, 36.);
                    for (i, name) in ["X", "Y", "Z"].iter().enumerate() {
                        c.btn(cell(axes, i, 3), format!("op:move:{i}"), name, false)
                    }
                    c.caption(
                        take!(22.),
                        if desk.rotate {
                            "Drag across a handle or apply angle by axis"
                        } else {
                            "Drag a handle or apply distance by axis"
                        },
                        12.,
                        DIM,
                    );
                }
            }
            if tab == 1 && self.doc.stack().is_some() && !desk.locked {
                c.action(
                    take!(36.),
                    "applygroups",
                    "workflow",
                    &format!("Apply L{} stack to groups", self.doc.layer + 1),
                    MINT,
                );
            }
            if tab == 1 && count > 1 {
                let from = self
                    .doc
                    .fixture_index()
                    .map_or("Source", |i| &self.doc.project.fixtures[i].name);
                c.action(
                    take!(36.),
                    "op:review",
                    "layers",
                    &format!(
                        "{} group edit · {from}",
                        if desk.review { "Close" } else { "Preview" }
                    ),
                    BLUE,
                );
                if desk.review {
                    c.caption(
                        take!(24.),
                        "Keep excludes a light from group controls and copies",
                        12.,
                        GOLD,
                    );
                    for (j, f) in self
                        .doc
                        .project
                        .fixtures
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| self.group.contains(&f.id))
                    {
                        let row = take!(31.);
                        let slots = self.doc.project.content.get(&f.id);
                        let label = slots
                            .and_then(|x| x.first()?.as_ref())
                            .map_or("Empty", |s| s.name.as_str());
                        let status = if f.id == self.doc.fixture {
                            "Source"
                        } else if self.doc.show.manual.contains_key(&f.id) {
                            "Manual"
                        } else {
                            "Target"
                        };
                        c.caption(
                            row.part(0., 0., w - 87., 30.),
                            &format!(
                                "{status} · {} · {} · {:.0}%",
                                f.name,
                                label,
                                self.fixture_peak(j) * 100.
                            ),
                            12.,
                            if f.id == self.doc.fixture {
                                MINT
                            } else {
                                WHITE
                            },
                        );
                        c.btn(
                            row.part(w - 82., 0., 82., 30.),
                            format!("op:keep:{j}"),
                            "Keep",
                            self.doc.show.keep.contains(&f.id),
                        );
                    }
                    c.caption(
                        take!(22.),
                        "Replaces all layers and manual stacks · keeps patch",
                        12.,
                        GOLD,
                    );
                    c.action(
                        take!(38.),
                        "op:applycopy",
                        "layers",
                        &format!("Copy stacks + routes to {}", self.copy_ids().len()),
                        MINT,
                    );
                }
            }
            if tab == 2 {
                let controls = take!(36.);
                c.btn(
                    cell(controls, 0, 2),
                    "op:inspect",
                    "Geometry + ranges",
                    desk.spatial,
                );
                c.btn(
                    cell(controls, 1, 2),
                    "pause",
                    if self.paused {
                        "Resume engine"
                    } else {
                        "Freeze engine"
                    },
                    self.paused,
                );
                if desk.spatial {
                    c.caption(
                        take!(21.),
                        "1 m axes · blue pixels · gold emitter range",
                        12.,
                        BLUE,
                    );
                    for e in self.rig.emitters.iter().take(64) {
                        let [x, y, z] = e.position;
                        c.caption(
                            take!(22.),
                            &format!(
                                "{} · {x:.2}  {y:.2}  {z:.2} m   /   {:.2} m",
                                e.fixture, e.range
                            ),
                            12.,
                            GOLD,
                        );
                    }
                    if self.rig.emitters.is_empty() {
                        c.caption(take!(21.), "No light emitters in this frame", 12., DIM);
                    }
                    let values = self.receiver_values();
                    if values.is_empty() {
                        c.caption(take!(21.), "No receiver trace on active fixture", 12., DIM);
                    }
                    for val in values {
                        c.caption(take!(21.), &val, 12., MINT)
                    }
                }
            }
            c.section(
                take!(26.),
                "activity",
                "Calculated output",
                &format!("{} manual · transport off", self.doc.show.manual.len()),
            );
            for (j, f) in self
                .doc
                .project
                .fixtures
                .iter()
                .enumerate()
                .filter(|(_, f)| {
                    if self.group.is_empty() {
                        f.id == self.doc.fixture
                    } else {
                        self.group.contains(&f.id)
                    }
                })
            {
                let direct_rgb = f.output.is_empty()
                    && f.dmx_model.is_none()
                    && f.model == schema_rs::model::FixtureModel::Rgb
                    && f.pixel_positions.len() == 1;
                let b = take!(if direct_rgb { 45. } else { 23. });
                if b.y < r.y - 32. || b.y > self.size.y {
                    continue;
                }
                let rgb = self.rgb(j).clamp(V::ZERO, V::ONE);
                let z = rgb * 255.;
                let color = ((z.x as u32) << 16) | ((z.y as u32) << 8) | z.z as u32;
                c.dot(b.at() + P::splat(11.), 7., color);
                c.caption(
                    b.part(27., 0., w * 0.38, 23.),
                    &format!("{}   ·   {}", f.name, map_add::address(f)),
                    13.,
                    WHITE,
                );
                let peak = self.fixture_peak(j);
                c.meter(
                    b.part(w * 0.44, 8., w * 0.23, 6.),
                    peak,
                    color.max(0x222222),
                );
                let tail = if w >= 440. {
                    c.readout(
                        b.part(w - 77., 0., 77., 23.),
                        &format!("#{color:06X}"),
                        12.,
                        DIM,
                        false,
                    );
                    77.
                } else {
                    0.
                };
                c.readout(
                    b.part(0., 0., w - tail, 23.),
                    &format!("{:.0}%", peak * 100.),
                    12.,
                    DIM,
                    false,
                );
                if direct_rgb {
                    let row = b.part(27., 22., w - 27., 22.);
                    if let Some([red, green, blue]) = self
                        .pose(j)
                        .light
                        .filter(|l| l.captured)
                        .and_then(|l| l.rgb.first())
                        .copied()
                    {
                        let cap = self.doc.project.output.channels_per_universe as usize;
                        for (i, (name, byte, tone)) in
                            [("R", red, ROSE), ("G", green, MINT), ("B", blue, BLUE)]
                                .into_iter()
                                .enumerate()
                        {
                            let slot = f.address as usize - 1 + i;
                            let q = cell(row, i, 3);
                            let text = if q.w > 112. {
                                format!(
                                    "U{} / {:03}  {name}",
                                    f.universe as usize + slot / cap,
                                    slot % cap + 1
                                )
                            } else {
                                format!("{:03} {name}", slot % cap + 1)
                            };
                            c.fill(q, 4., BG);
                            c.caption(q.part(5., 0., q.w - 34., q.h), &text, 11.5, tone);
                            c.readout(
                                q.part(0., 0., q.w - 4., q.h),
                                &byte.to_string(),
                                11.5,
                                tone,
                                false,
                            );
                        }
                    } else {
                        c.caption(row, "Waiting for RGB capture", 12., DIM);
                    }
                }
            }
        } else {
            let book = &self.doc.show;
            if tab == 3 {
                if !book.controls.is_empty() {
                    c.action(
                        take!(34.),
                        "look:edit",
                        "sliders-horizontal",
                        &format!("Look controls & macros · {}", book.controls.len()),
                        LILAC,
                    );
                }
                field!(take!(30.), "Look");
                c.caption(
                    take!(21.),
                    "Fade + follow in seconds   ·   0 follow waits for GO",
                    12.,
                    DIM,
                );
                let b = take!(45.);
                field!(cell(b, 0, 2), "Fade");
                field!(cell(b, 1, 2), "Follow");
                let ids = self.targets();
                let active = desk.play_requested || self.rig.performance["show"]["active"] == true;
                let editable = !desk.locked && !active;
                c.section(
                    take!(24.),
                    "looks",
                    "Capture from Stacks",
                    &format!("{count} selected"),
                );
                let cols = if r.w < 500. { 3 } else { 5 };
                let mut bar = take!(35.);
                for (j, (mask, label)) in [
                    (0, "Everything"),
                    (2, "Color"),
                    (1, "Intensity"),
                    (4, "Movement"),
                    (15, "Custom"),
                ]
                .iter()
                .enumerate()
                {
                    if j == cols {
                        bar = take!(35.)
                    }
                    let on = if desk.custom_scope {
                        *mask == 15
                    } else if desk.attributes {
                        *mask == desk.mask
                    } else {
                        *mask == 0
                    };
                    c.btn(
                        cell(bar, j % cols, if j >= cols { 2 } else { cols }),
                        format!("op:preset:{mask}"),
                        label,
                        on,
                    );
                }
                if active {
                    c.action(
                        take!(34.),
                        "op:stopshow",
                        "rotate-ccw",
                        "Release playback to edit looks",
                        GOLD,
                    );
                }
                if desk.locked {
                    c.caption(
                        take!(21.),
                        "Unlock edits in Perform to save looks",
                        12.,
                        GOLD,
                    );
                }
                if self.live_fields().is_some() {
                    c.btn(
                        take!(32.),
                        "op:include",
                        if desk.include_program {
                            "Include Program overrides · fixed values"
                        } else {
                            "Exclude live overrides"
                        },
                        desk.include_program,
                    );
                    c.caption(
                        take!(20.),
                        "Gains, live macros, FX trims and flash stay live only",
                        12.,
                        DIM,
                    );
                    if desk.include_program {
                        c.caption(
                            take!(20.),
                            "Fixed values replace drivers on those properties",
                            12.,
                            GOLD,
                        );
                    }
                }
                if editable && let Some(cue) = book.current.and_then(|i| book.cues.get(i)) {
                    c.action(
                        take!(32.),
                        "look:update",
                        "rotate-ccw",
                        &format!(
                            "Update {} · original scope · {} fixtures",
                            cue.name,
                            cue.items.len()
                        ),
                        LILAC,
                    );
                }
                if !desk.attributes {
                    let layers = ids
                        .iter()
                        .filter_map(|id| self.doc.project.content.get(id))
                        .flatten();
                    let total = layers.clone().count();
                    let stacks = layers.clone().flatten().count();
                    let disabled = layers.flatten().filter(|s| !s.enabled).count();
                    c.section(
                        take!(25.),
                        "layers",
                        "Fixture stacks",
                        &format!(
                            "{stacks} {} · {} empty",
                            if stacks == 1 { "stack" } else { "stacks" },
                            total - stacks
                        ),
                    );
                    c.caption(
                        take!(21.),
                        "All layers, drivers and effects · excludes gain & blackout",
                        12.,
                        DIM,
                    );
                    if count > 0 && editable {
                        c.action(
                            take!(41.),
                            "op:capture",
                            "looks",
                            &format!(
                                "New independent look · {count} {}",
                                if count == 1 { "fixture" } else { "fixtures" }
                            ),
                            MINT,
                        );
                        c.caption(
                            take!(21.),
                            "Recall replaces all layers on the captured fixtures",
                            12.,
                            DIM,
                        );
                        if book.controls.is_empty() {
                            c.action(
                                take!(32.),
                                "look:edit",
                                "sliders-horizontal",
                                "Advanced · Modifier & macros",
                                BLUE,
                            );
                        } else {
                            let mut ready = 0;
                            let mut omitted = 0;
                            for k in &book.controls {
                                let mut links = k
                                    .links
                                    .iter()
                                    .filter(|l| ids.contains(&l.fixture))
                                    .peekable();
                                if links.peek().is_none() {
                                    continue;
                                }
                                if links.all(|l| l.value(&self.doc).is_some()) {
                                    ready += 1
                                } else {
                                    omitted += 1
                                }
                            }
                            c.caption(take!(21.),&if omitted>0{format!("Controls included · {ready}   /   Unlinked skipped · {omitted}")}else{format!("Controls included for selected fixtures · {ready}")},12.,if omitted>0{GOLD}else{LILAC});
                        }
                        if disabled > 0 {
                            c.caption(
                                take!(21.),
                                &format!("Disabled layers preserved · {disabled}"),
                                12.,
                                GOLD,
                            );
                        }
                        if stacks == 0 {
                            c.caption(
                                take!(21.),
                                "Empty look · recall clears these fixture stacks",
                                12.,
                                GOLD,
                            );
                        }
                    } else if count == 0 {
                        c.caption(
                            take!(26.),
                            "Select fixtures to capture their stacks",
                            13.,
                            GOLD,
                        );
                    }
                } else {
                    if desk.custom_scope {
                        let b = take!(32.);
                        for (j, t) in ["Intensity", "Color", "Movement", "Effect"]
                            .iter()
                            .enumerate()
                        {
                            c.btn(
                                cell(b, j, 4),
                                format!("op:mask:{}", 1 << j),
                                t,
                                desk.mask & (1 << j) != 0,
                            )
                        }
                    }
                    let issues = ids
                        .iter()
                        .filter(|id| self.doc.show_issue(id).is_some())
                        .count();
                    let backups = ids
                        .iter()
                        .filter(|id| book.original.contains_key(*id))
                        .count();
                    c.section(
                        take!(25.),
                        "layers",
                        "Program layer",
                        &format!("{} of {count} ready", count - issues),
                    );
                    c.caption(
                        take!(20.),
                        &format!(
                            "Only {} · other layers unchanged",
                            ["level", "color", "aim XYZ", "level driver"]
                                .iter()
                                .enumerate()
                                .filter_map(|(j, t)| (desk.mask & (1 << j) != 0).then_some(*t))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        12.,
                        DIM,
                    );
                    // Keep capture in reach regardless of the selection length.
                    // Incompatible fixtures still need review before preparation.
                    if issues == 0 && editable {
                        if count > 0 && desk.mask != 0 {
                            c.action(
                                take!(41.),
                                "op:capture",
                                "looks",
                                &format!(
                                    "New independent look · {count} {}",
                                    if count == 1 { "fixture" } else { "fixtures" }
                                ),
                                MINT,
                            );
                        } else {
                            c.caption(take!(26.), "Choose fixtures and attributes", 13., GOLD)
                        }
                    }
                    for f in self
                        .doc
                        .project
                        .fixtures
                        .iter()
                        .filter(|f| ids.contains(&f.id))
                    {
                        let issue = self.doc.show_issue(&f.id);
                        let b = take!(24.);
                        c.dot(
                            b.at() + P::splat(10.),
                            5.,
                            if issue.is_some() { GOLD } else { MINT },
                        );
                        c.caption(
                            b.part(22., 0., w * 0.57 - 22., 24.),
                            &format!(
                                "{} · {} · {} px",
                                f.name,
                                map_add::address(f),
                                f.pixel_positions.len()
                            ),
                            12.,
                            WHITE,
                        );
                        c.right(
                            b,
                            issue.unwrap_or(if book.original.contains_key(&f.id) {
                                "L1 backed up"
                            } else if f.model.channels() == 1 && f.dmx_model.is_none() {
                                "Level output"
                            } else if book.manual.contains_key(&f.id) {
                                "Includes manual"
                            } else {
                                "Ready"
                            }),
                            12.,
                            if issue.is_some() { GOLD } else { MINT },
                        );
                    }
                    let armed = |restore: bool| {
                        desk.confirm.as_ref().is_some_and(|(rev, mode, targets)| {
                            *rev == self.serial
                                && *mode == restore
                                && targets.iter().all(|id| ids.contains(id))
                        })
                    };
                    if issues > 0 {
                        c.caption(
                            take!(21.),
                            "Session keeps original L1 · other layers stay put",
                            12.,
                            GOLD,
                        );
                        c.action(
                            take!(38.),
                            "op:prepare",
                            "layers",
                            &if armed(false) {
                                format!("Confirm new L1 on {issues}")
                            } else {
                                format!("Back up and prepare {issues} for L1 controls")
                            },
                            GOLD,
                        );
                    }
                    if backups > 0 {
                        c.action(
                            take!(34.),
                            "op:original",
                            "rotate-ccw",
                            if armed(true) {
                                "Confirm replacing Show L1"
                            } else {
                                "Restore original L1"
                            },
                            GOLD,
                        );
                    }
                }
                let b = take!(34.);
                c.action(
                    b.part(0., 0., if desk.still.is_some() { w - 90. } else { w }, 34.),
                    "op:still",
                    "eye",
                    "Inspect output snapshot",
                    BLUE,
                );
                if let Some(still) = &desk.still {
                    c.action(
                        b.part(w - 84., 0., 84., 34.),
                        "op:clearstill",
                        "x",
                        "Clear",
                        DIM,
                    );
                    c.caption(
                        take!(22.),
                        &format!(
                            "Frame {} · {} · view only",
                            still.tick,
                            if still.muted {
                                "blackout"
                            } else {
                                "post-patch"
                            }
                        ),
                        12.,
                        BLUE,
                    );
                    for f in self
                        .doc
                        .project
                        .fixtures
                        .iter()
                        .filter(|f| ids.contains(&f.id))
                    {
                        let Some(pixels) = still.pixels.get(&f.id) else {
                            continue;
                        };
                        let b = take!(20.);
                        c.caption(b.part(0., 0., w * 0.4, 20.), &f.name, 12., DIM);
                        let n = pixels.len().min(64);
                        for i in 0..n {
                            let [r, g, b8] = pixels[i * pixels.len() / n];
                            let span = w * 0.59 / n as f32;
                            c.fill(
                                b.part(w * 0.41 + span * i as f32, 3., span, 14.),
                                1.,
                                u32::from_be_bytes([0, r, g, b8]),
                            );
                        }
                    }
                }
            }
            c.section(
                take!(25.),
                "cues",
                "Cue order",
                &format!(
                    "{} {}",
                    book.cues.len(),
                    if book.cues.len() == 1 {
                        "look"
                    } else {
                        "looks"
                    }
                ),
            );
            for (i, cue) in book.cues.iter().enumerate() {
                let b = take!(50.);
                let active = book.current == Some(i);
                c.row(
                    b,
                    format!("op:jump:{i}"),
                    active,
                    &format!("Recall {}", cue.name),
                );
                c.action(
                    b.part(3., 7., 36., 36.),
                    format!("op:previewcue:{i}"),
                    "eye",
                    "Preview targets",
                    BLUE,
                );
                c.caption(
                    b.part(48., 0., 26., b.h),
                    &format!("{:02}", i + 1),
                    13.,
                    if active { MINT } else { DIM },
                );
                let space = if tab == 3 && !desk.locked {
                    if w < 500. { 45. } else { 102. }
                } else {
                    0.
                };
                let label = b.part(75., 0., w - 205. - space, b.h);
                c.caption(label.part(0., 0., label.w, 26.), &cue.name, 14., WHITE);
                let attrs = if cue.all_layers() {
                    "All layers".into()
                } else if cue.mask == 15 {
                    "Program layer".into()
                } else {
                    ["Level", "Color", "Position", "Effect"]
                        .into_iter()
                        .enumerate()
                        .filter_map(|(j, s)| (cue.mask & (1 << j) != 0).then_some(s))
                        .collect::<Vec<_>>()
                        .join(" + ")
                };
                c.caption(
                    label.part(0., 24., label.w, 21.),
                    &format!("{} · {}", cue.items.len(), attrs),
                    11.,
                    DIM,
                );
                if space > 0. {
                    c.action(
                        b.part(w - 46. - space, 7., space - 6., 35.),
                        format!("op:retime:{i}"),
                        "activity",
                        "Set timing",
                        BLUE,
                    );
                }
                c.right(
                    b.part(w - 132. - space, 0., 79., b.h),
                    &if cue.follow > 0. {
                        format!("{:.1} + {:.1}s", cue.fade, cue.follow)
                    } else {
                        format!("{:.1} s", cue.fade)
                    },
                    12.,
                    DIM,
                );
                if desk.preview_cue == Some(i) {
                    c.caption(
                        take!(22.),
                        &format!(
                            "Fade {:.2}s · follow {:.2}s · {}",
                            cue.fade, cue.follow, attrs
                        ),
                        12.,
                        BLUE,
                    );
                    self.sample_heading(c, take!(22.), i);
                    for (j, (label, ready)) in self.cue_preview(i).into_iter().enumerate() {
                        self.sample_row(c, take!(24.), i, j, &label, ready);
                    }
                }
                if !desk.locked && i > 0 {
                    c.action(
                        b.part(w - 42., 8., 34., 32.),
                        format!("op:up:{i}"),
                        "",
                        "↑",
                        WHITE,
                    );
                }
            }
            if book.cues.is_empty() {
                c.caption(take!(30.), "Capture a look to add the first cue.", 13., DIM);
            }
        }
        if tab == 0 {
            c.section(
                take!(25.),
                "save",
                "Session",
                &format!("Slot {}", self.slot_name),
            );
            c.action(
                take!(38.),
                "saveexport",
                "save",
                "Save + export engine bundle",
                MINT,
            );
            self.revision_rows(c, take!(88.));
            c.caption(
                take!(24.),
                "Cues and L1 backups stay in the local slot",
                12.,
                DIM,
            );
            c.action(
                take!(32.),
                "op:recover",
                "rotate-ccw",
                "Recover previous save",
                DIM,
            );
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_regions_fill_the_view_and_keep_controls_reachable() {
        for w in [830., 1260., 1419., 1420., 1900., 2540., 3420., 3820.] {
            for h in [310., 570., 750., 930., 1290., 2010.] {
                let frame = rect(10., 112., w, h);
                let g = ShowLayout::new(frame, false);
                assert_eq!(g.stage.at(), frame.at());
                assert_eq!(g.controls.end(), frame.end());
                assert_eq!(g.selection.end().y, frame.end().y);
                assert_eq!(g.selection.end().x + 10., g.controls.x);
                assert!(g.controls.w <= 800. && g.controls.w >= 480.);
                if w >= 1420. {
                    assert_eq!(g.stage.h, h);
                    assert_eq!(g.stage.end().x + 10., g.selection.x);
                } else {
                    assert_eq!(g.stage.end().y + 10., g.selection.y);
                }
                assert_eq!(ShowLayout::new(frame, true).controls.size(), frame.size());
            }
        }
    }
}
