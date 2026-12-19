//! Fixed playback and bounded fader banks. Only the cue list scrolls within this view.
use super::*;
use crate::operator::GRIP;
use crate::panel_kit::{blend, width};

fn centered(c: &mut Canvas, r: Box2, s: &str, size: f32, tone: u32) {
    let x = ((r.w - width(s, size)) * 0.5).max(0.);
    c.caption(r.part(x, 0., r.w - x, r.h), s, size, tone)
}

// A single geometry pass feeds drawing, stage picking and both scroll regions.
// Size the mixer against the patch so changing selection never moves GO.
pub(super) struct Layout {
    pub stage: Box2,
    pub selection: Box2,
    pub transport: Box2,
    pub mixer: Box2,
}
impl Layout {
    pub(super) fn new(area: Box2, fixtures: usize) -> Self {
        let w = area.w;
        let h = area.h;
        let available = w - 20.;
        let controls = (available - ((w + 20.) * 0.26).floor()).min(1130.);
        let cues = (controls * 0.445).floor();
        let channels = fixtures.saturating_add(1).clamp(5, 14) as f32;
        let bank = (controls - cues)
            .min((channels * 104. + 24.).max(480.))
            .max((w * 0.36).min(channels * 96. + 24.))
            .min(available - cues - 270.);
        let left = available - cues - bank;
        let transport = area.part(left + 10., 0., cues, h);
        let mut mixer = area.part(w - bank, 0., bank, h);
        let (stage, selection) = if h >= 830. && left >= 430. {
            // Stack the fixture list and mixer when both have room, freeing
            // the full height for the preview and the running cue list.
            let rows = if h >= 1220. && fixtures >= columns(bank - 24.) {
                2.
            } else {
                1.
            };
            let mix_h = (h - 270.).min(146. + rows * 482.);
            let list_h = h - mix_h - 10.;
            mixer = area.part(w - bank, 0., bank, mix_h);
            (
                area.part(0., 0., left, h),
                area.part(w - bank, mix_h + 10., bank, list_h),
            )
        } else {
            let top = (h * 0.51).min((h - 228.).max(0.));
            (
                area.part(0., 0., left, top),
                area.part(0., top + 10., left, h - top - 10.),
            )
        };
        Self {
            stage,
            selection,
            transport,
            mixer,
        }
    }
}

fn columns(inside_width: f32) -> usize {
    ((inside_width + 6.) / 80.).floor().max(2.) as usize
}

impl Studio {
    pub(super) fn paint_perform(&mut self, c: &mut Canvas, r: Box2, mixer: Option<Box2>) {
        let small = mixer.is_none();
        let narrow = small && r.w < 690. && (r.h >= 340. || r.w < 520.);
        let h = if narrow && r.h < 356. && self.desk.mix {
            0.
        } else if r.h < 350. || narrow && r.h < 450. {
            118.
        } else if r.h < 490. || narrow && r.h < 570. {
            154.
        } else {
            196.
        };
        let w = if !small || narrow {
            r.w
        } else {
            (r.w * 0.445).floor().max(315.).min(r.w * 0.5)
        };
        if h > 0. {
            self.playback(c, r.part(0., 0., w, h), small);
        }
        if narrow {
            let switch = r.part(0., h + 8., w, 36.);
            let mix = self.desk.mix;
            if !self.doc.show.controls.is_empty() {
                row(
                    c,
                    switch,
                    &[
                        ("op:mix:0", "cues", "Cues", if !mix { MINT } else { WHITE }),
                        ("look:perform", "settings-2", "Edit macros", WHITE),
                        (
                            "op:mix:1",
                            "sliders-horizontal",
                            "Faders",
                            if mix { MINT } else { WHITE },
                        ),
                    ],
                );
            } else {
                row(
                    c,
                    switch,
                    &[
                        ("op:mix:0", "cues", "Cues", if mix { WHITE } else { MINT }),
                        (
                            "op:mix:1",
                            "sliders-horizontal",
                            "Faders",
                            if mix { MINT } else { WHITE },
                        ),
                    ],
                );
            }
            let panel = r.part(0., h + 52., w, r.h - h - 52.);
            if mix {
                self.gains(c, panel)
            } else {
                self.cues(c, panel, true)
            }
        } else {
            self.cues(c, r.part(0., h + 10., w, r.h - h - 10.), false);
            self.gains(
                c,
                mixer.unwrap_or_else(|| r.part(w + 10., 0., r.w - w - 10., r.h)),
            )
        }
    }

    pub(super) fn sample_heading(&self, c: &mut Canvas, r: Box2, i: usize) {
        match self
            .desk
            .sample
            .as_ref()
            .and_then(|s| s.get(self.serial, &i))
        {
            Some(Ok(_)) => c.caption(r, "Preview only · frame 1 · first pixel", 12., BLUE),
            Some(Err(e)) => c.caption(r, &format!("Unavailable · {e}"), 12., GOLD),
            None => c.caption(r, "Edited · reopen preview to refresh", 12., GOLD),
        }
    }
    pub(super) fn sample_row(
        &self,
        c: &mut Canvas,
        r: Box2,
        i: usize,
        j: usize,
        label: &str,
        ok: bool,
    ) {
        let sample = self
            .desk
            .sample
            .as_ref()
            .and_then(|s| s.get(self.serial, &i))
            .and_then(|s| s.as_ref().ok());
        let Some(data) = sample else {
            c.caption(r, label, 12., if ok { WHITE } else { GOLD });
            return;
        };
        let col = self.doc.show.cues[i]
            .items
            .keys()
            .nth(j)
            .and_then(|id| data.get(id));
        let pad = if r.w < 290. { 24. } else { 88. };
        if let Some(&v) = col {
            c.fill(r.part(0., 3., 16., 16.), 4., v);
            if pad > 24. {
                c.caption(r.part(22., 0., 64., r.h), &format!("#{v:06X}"), 12., DIM)
            }
        } else {
            c.caption(
                r.part(0., 0., pad, r.h),
                if pad > 24. { "No capture" } else { "—" },
                12.,
                GOLD,
            )
        }
        c.caption(
            r.part(pad, 0., r.w - pad, r.h),
            label,
            12.,
            if ok { WHITE } else { GOLD },
        );
    }
    fn playback(&self, c: &mut Canvas, r: Box2, small: bool) {
        let book = &self.doc.show;
        let show = &self.rig.performance["show"];
        let current = self.playing_index();
        let next = current.map_or(0, |i| i + 1);
        let held = show["held"] == true;
        let follow = show["follow_in"].as_f64();
        let tight = r.h < 130.;
        let pad = if tight { 7. } else { 12. };
        c.outline(r, 10., BASE, if self.black { ROSE } else { EDGE });
        let b = r.inset(pad);
        let head = if tight { 26. } else { 32. };
        let locked = self.desk.locked;
        let lock = if b.w < 355. { 76. } else { 96. };
        c.action(
            b.part(b.w - lock, 0., lock, head),
            "op:lock",
            "bookmark",
            if locked { "Unlock" } else { "Lock edits" },
            if locked { GOLD } else { WHITE },
        );
        let spare = if small {
            if b.w < 370. { 70. } else { 100. }
        } else {
            0.
        };
        if small {
            c.action(
                b.part(b.w - lock - spare - 6., 0., spare, head),
                "op:list",
                "lamp-ceiling",
                "Stage",
                WHITE,
            );
        }
        let status = b.part(0., 0., b.w - lock - spare - 12., head);
        let progress = show["progress"].as_f64().unwrap_or(1.);
        let info = if self.black {
            "BLACKOUT".into()
        } else if let Some(err) = show["error"].as_str() {
            err.to_owned()
        } else if show["releasing"] == true {
            "Releasing".into()
        } else if progress < 1. {
            "Fading".into()
        } else if held {
            "Follow held".into()
        } else if let Some(seconds) = follow {
            format!("Follow in {seconds:.1}s")
        } else if book.cues.is_empty() {
            "No cues".into()
        } else if next >= book.cues.len() {
            "End of show".into()
        } else {
            "Ready".into()
        };
        let tone = if self.black {
            ROSE
        } else if held || follow.is_some() {
            GOLD
        } else {
            MINT
        };
        if !self.black && progress < 1. {
            let w = status.w.min(40.);
            c.readout(
                status.part(0., 0., w, head),
                &format!("{:.0}%", progress * 100.),
                13.,
                tone,
                false,
            );
            c.caption(status.part(w, 0., status.w - w, head), &info, 13., tone);
        } else if status.w > 212. {
            c.section(status, "play", "Playback", "");
            c.readout(status, &info, 13., tone, false);
        } else {
            c.caption(status, &info, 13., tone);
        }
        let controls = if tight {
            34.
        } else if b.h < 150. {
            40.
        } else {
            50.
        };
        let names = b.part(0., head + 4., b.w, b.h - head - controls - 15.);
        for (j, index) in [current, Some(next)].into_iter().enumerate() {
            let a = cell(names, j, 2);
            let label = if j == 0 && progress < 1. {
                "FADING TO"
            } else if j == 0 {
                "CURRENT"
            } else {
                "NEXT"
            };
            let cue = index.and_then(|i| book.cues.get(i));
            let text = cue.map_or(if j == 0 { "Standby" } else { "—" }, |cue| {
                cue.name.as_str()
            });
            let ink = if j == 0 && cue.is_some() { MINT } else { WHITE };
            let title = if let Some(i) = index.filter(|_| cue.is_some()) {
                format!("{label}  {:02}", i + 1)
            } else {
                label.into()
            };
            if names.h >= 39. {
                c.caption(a.part(0., 0., a.w, 18.), &title, 11., DIM);
                c.caption(
                    a.part(0., 17., a.w, a.h - 17.),
                    text,
                    if a.h > 51. { 21. } else { 16. },
                    ink,
                );
            } else {
                c.caption(a, &format!("{title} · {text}"), 12., ink);
            }
        }
        c.meter(
            b.part(0., b.h - controls - 9., b.w, 4.),
            if current.is_some() {
                progress as f32
            } else {
                0.
            },
            tone,
        );
        let bar = b.part(0., b.h - controls, b.w, controls);
        let side = (bar.w * 0.285).floor();
        let back = bar.part(0., 0., side, bar.h);
        if current.unwrap_or(0) > 0 {
            c.action(back, "op:back", "undo-2", "Back", WHITE)
        } else {
            centered(c, back, "Back", 13., MUTED)
        }
        let go = bar.part(side + 6., 0., bar.w - 2. * side - 12., bar.h);
        if next < book.cues.len() {
            c.fill(
                go,
                7.,
                if go.has(c.at) {
                    blend(MINT, WHITE, 24)
                } else {
                    MINT
                },
            );
            c.icon(
                go.at() + p(go.w * 0.5 - 26., go.h * 0.5 - 9.),
                "play",
                18.,
                BG,
            );
            c.bold(
                go.at() + p(go.w * 0.5 - 3., go.h * 0.5 - 10.),
                "GO",
                17.,
                BG,
            );
            c.hit(go, "op:go", "GO · recall next cue");
        } else if book.cues.is_empty() {
            c.action(go, "op:tab:3", "looks", "Add a look", MINT)
        } else if progress < 1. {
            centered(c, go, "Final cue", 13., MINT)
        } else {
            centered(c, go, "End of show", 13., DIM)
        }
        let hold = bar.part(bar.w - side, 0., side, bar.h);
        if held || follow.is_some() {
            c.action(
                hold,
                "op:hold",
                if held { "play" } else { "pause" },
                if held { "Resume" } else { "Hold follow" },
                GOLD,
            )
        } else if current.is_some() {
            c.action(hold, "op:stopshow", "rotate-ccw", "Release", WHITE)
        } else {
            centered(c, hold, "Release", 12., MUTED)
        }
    }

    fn cues(&mut self, c: &mut Canvas, r: Box2, narrow: bool) {
        if self.desk.surface.showing {
            self.page_panel(c, r);
            return;
        }
        c.outline(r, 10., BASE, EDGE);
        let b = r.inset(12.);
        let book = &self.doc.show;
        let has_controls = !book.controls.is_empty();
        let top = if b.h >= 90. || has_controls { 36. } else { 0. };
        if top > 0. {
            let bar = b.part(0., 0., b.w, 29.);
            let n = if has_controls && !narrow { 3 } else { 2 };
            for (i, label) in ["Cues", "Pages", "Macros"].iter().take(n).enumerate() {
                let cell = cell(bar, i, n);
                if i == 0 {
                    c.outline(cell, 6., 0x183735, MINT);
                    centered(c, cell, label, 12., MINT);
                } else {
                    c.action(
                        cell,
                        if i == 1 { "page:open" } else { "look:perform" },
                        if i == 1 {
                            "layout-grid"
                        } else {
                            "sliders-horizontal"
                        },
                        label,
                        WHITE,
                    )
                }
            }
        }
        let list = b.part(0., top, b.w, (b.h - top).max(0.));
        if book.cues.is_empty() {
            c.caption(
                list.part(0., 0., list.w, 26.),
                "Capture your first look to start the show.",
                13.,
                DIM,
            );
            return;
        }
        let preview = self.desk.preview_cue.filter(|&i| i < book.cues.len());
        let details = preview.map(|i| self.cue_preview(i)).unwrap_or_default();
        let extra = (details.len() + 2) as f32 * 23.;
        let y = |i: usize| {
            i as f32 * 58.
                + if preview.is_some_and(|n| n < i) {
                    extra
                } else {
                    0.
                }
        };
        let limit = (y(book.cues.len()) - list.h).max(0.);
        let mut shift = self
            .scroll
            .get(&CONTROLS)
            .copied()
            .unwrap_or_default()
            .clamp(0., limit);
        if let Some(i) = self.desk.reveal.take() {
            if y(i) < shift || y(i) + 116. > shift + list.h {
                shift = (y(i) - (list.h - 116.).clamp(0., 58.)).clamp(0., limit);
            }
        }
        c.scroll_limits.insert(CONTROLS, limit);
        self.scroll.insert(CONTROLS, shift);
        self.desk.controls_box = r;
        c.clip(list);
        for (i, cue) in book.cues.iter().enumerate() {
            if y(i + 1) < shift {
                continue;
            }
            if y(i) > shift + list.h {
                break;
            }
            let a = list.part(0., y(i) - shift, list.w, 54.);
            let active = self.playing_index() == Some(i);
            let next = self.playing_index().map_or(0, |n| n + 1) == i;
            let tone = if active {
                MINT
            } else if next {
                BLUE
            } else {
                DIM
            };
            let tools = if !self.desk.locked && i > 0 { 84. } else { 44. };
            let main = a.part(0., 0., a.w - tools - 4., a.h);
            c.fill(main, 6., if next { 0x192b41 } else { 0x101924 });
            c.row(
                main,
                format!("op:jump:{i}"),
                active,
                &format!("Recall {}", cue.name),
            );
            c.caption(
                main.part(10., 0., 33., 54.),
                &format!("{:02}", i + 1),
                15.,
                tone,
            );
            let label = main.part(44., 0., main.w - 48., 54.);
            c.caption(
                label.part(0., 3., label.w, 24.),
                &cue.name,
                15.,
                if active { MINT } else { WHITE },
            );
            let timing = if cue.follow > 0. {
                format!("{:.1}s  +  {:.1}s follow", cue.fade, cue.follow)
            } else {
                format!("{:.1}s fade", cue.fade)
            };
            let override_active = active && cue.items.keys().any(|id| self.live_gain(id).is_some());
            let status = if active
                && self.rig.performance["show"]["progress"]
                    .as_f64()
                    .is_some_and(|v| v < 1.)
            {
                "Fading in".into()
            } else if override_active {
                "Live + override".into()
            } else if active {
                "Live".into()
            } else if next {
                "Next".into()
            } else {
                if cue.items.len() == 1 {
                    "1 target".into()
                } else {
                    format!("{} targets", cue.items.len())
                }
            };
            c.caption(
                label.part(0., 26., label.w, 23.),
                &format!("{status}  ·  {timing}"),
                12.,
                if override_active { GOLD } else { tone },
            );
            c.action(
                a.part(a.w - tools, 7., 40., 40.),
                format!("op:previewcue:{i}"),
                "eye",
                "Preview targets",
                if preview == Some(i) { BLUE } else { WHITE },
            );
            if tools > 44. {
                c.action(
                    a.part(a.w - 40., 7., 40., 40.),
                    format!("op:up:{i}"),
                    "",
                    "↑",
                    WHITE,
                )
            }
            if preview == Some(i) {
                c.caption(
                    a.part(6., 56., a.w - 12., 23.),
                    &format!(
                        "{} · {:.2}s fade · {:.2}s follow",
                        if cue.all_layers() {
                            "All layers"
                        } else {
                            "L1 attributes"
                        },
                        cue.fade,
                        cue.follow
                    ),
                    12.,
                    BLUE,
                );
                self.sample_heading(c, a.part(6., 79., a.w - 12., 23.), i);
                for (j, (label, ready)) in details.iter().enumerate() {
                    let l = a.part(6., 102. + j as f32 * 23., a.w - 12., 23.);
                    if l.end().y >= list.y && l.y <= list.end().y {
                        self.sample_row(c, l, i, j, label, *ready)
                    }
                }
            }
        }
        c.pop();
        scroll_mark(c, list, limit, shift);
    }

    fn gains(&mut self, c: &mut Canvas, r: Box2) {
        c.outline(r, 10., BASE, EDGE);
        let tight = r.h < 360.;
        if r.h < 184. {
            c.caption(
                r.inset(7.),
                "Increase window height to show faders",
                12.,
                DIM,
            );
            return;
        }
        let b = r.inset(if tight { 7. } else { 12. });
        let fixtures = &self.doc.project.fixtures;
        let selection = fixtures
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let selected = if self.group.is_empty() {
                    self.doc.fixture == f.id
                } else {
                    self.group.contains(&f.id)
                };
                selected.then_some(i)
            })
            .collect::<Vec<_>>();
        let group = self.program_ids();
        let linked = group.len() > 1;
        let count = selection.len();
        let columns = columns(b.w);
        let rows = if b.h >= 915. && count + usize::from(linked) > columns {
            2
        } else {
            1
        };
        let slots = columns * rows - usize::from(linked);
        let pages = count.div_ceil(slots).max(1);
        let page = self.desk.page.min(pages - 1);
        self.desk.page = page;
        let buttons = if tight { 32. } else { 38. };
        let head = b.part(0., 0., b.w, buttons);
        let selected = format!("{count} selected");
        c.section(
            head,
            "sliders-horizontal",
            if b.w < 290. && pages > 1 {
                "Gains"
            } else {
                "Fixture gains"
            },
            if pages > 1 { "" } else { &selected },
        );
        if pages > 1 {
            let span = if b.w >= 395. { 220. } else { 138. };
            let controls = head.part(head.w - span, 0., span, buttons);
            let btn = if span > 180. { 68. } else { 38. };
            centered(c, controls, &format!("{} / {pages}", page + 1), 13., WHITE);
            for (start, target, label, arrow) in [
                (0., page.checked_sub(1), "Prev", "←"),
                (
                    span - btn,
                    (page + 1 < pages).then_some(page + 1),
                    "Next",
                    "→",
                ),
            ] {
                let rect = controls.part(start, 0., btn, buttons);
                if let Some(target) = target {
                    c.action(
                        rect,
                        format!("op:page:{target}"),
                        "",
                        if btn > 50. { label } else { arrow },
                        BLUE,
                    );
                    if let Some(hit) = c.hits.last_mut() {
                        hit.label = format!("{label} fader bank");
                    }
                } else {
                    centered(c, rect, if btn > 50. { label } else { arrow }, 12., MUTED)
                }
            }
        }
        if count == 0 {
            c.action(
                b.part(0., buttons + 10., b.w, 40.),
                "op:tab:0",
                "cable",
                "Patch fixtures",
                MINT,
            );
            return;
        }
        let action_width = b.w.min(546.);
        let bottom = b.part(
            (b.w - action_width) * 0.5,
            b.h - buttons,
            action_width,
            buttons,
        );
        let total = group
            .iter()
            .filter(|id| self.live_gain(id).is_some())
            .count();
        row(
            c,
            bottom,
            &[
                ("op:stopshow", "rotate-ccw", "Release show", WHITE),
                (
                    "op:release",
                    "rotate-ccw",
                    "Release gains",
                    if total > 0 { GOLD } else { WHITE },
                ),
            ],
        );
        let note = if b.h > 430. { 34. } else { 0. };
        if note > 0. {
            c.caption(
                b.part(bottom.x - b.x, bottom.y - b.y - note, bottom.w, note),
                if total > 0 {
                    if b.w < 390. {
                        "Release gains returns to the program"
                    } else {
                        "Gains stay active across cues until released"
                    }
                } else {
                    "Drag to mix · Blue meters show output"
                },
                12.,
                DIM,
            );
        }
        let bank = b.part(0., buttons + 6., b.w, b.h - 2. * buttons - note - 12.);
        let strips = count.min(slots) + usize::from(linked);
        let across = strips.div_ceil(rows);
        let step = ((bank.w + 6.) / across as f32).min(132.);
        let x = if count == 1 && bank.w >= 382. && bank.h >= 245. {
            let w = (bank.w - step - 10.).min(320.);
            let inset = (bank.w - step - 10. - w) * 0.5;
            let panel = bank.part(inset + step + 10., 0., w, bank.h);
            let mut y = 0.;
            let mut take = |h: f32| {
                let r = panel.part(0., y, w, h);
                y += h + 8.;
                r
            };
            let selected = &fixtures[selection[0]];
            c.section(
                take(28.),
                "sliders-horizontal",
                "Live trim",
                if total > 0 { "Held" } else { "Neutral" },
            );
            c.caption(
                take(23.),
                &format!("Authored gain   {:.0}%", selected.dimmer * 100.),
                13.,
                DIM,
            );
            c.caption(take(23.), "Trim multiplies the output", 12., DIM);
            c.action(
                take(34.),
                "op:tab:1",
                "sliders-horizontal",
                "Edit program",
                WHITE,
            );
            if bank.h >= 322. {
                c.section(take(26.), "activity", "Capture", "Pixel 1");
                if let Some(&[r, g, b]) = self
                    .rig
                    .lights
                    .iter()
                    .find(|l| l.id == selected.id && l.captured)
                    .and_then(|l| l.rgb.first())
                {
                    let line = take(34.);
                    c.fill(
                        line.part(0., 0., 44., 34.),
                        6.,
                        u32::from_be_bytes([0, r, g, b]),
                    );
                    c.caption(line.part(54., 0., 36., 34.), "RGB", 14., WHITE);
                    for (i, byte) in [r, g, b].into_iter().enumerate() {
                        c.readout(
                            line.part(90. + i as f32 * 38., 0., 34., 34.),
                            &byte.to_string(),
                            14.,
                            WHITE,
                            false,
                        );
                    }
                } else {
                    c.caption(take(28.), "No capture", 13., DIM)
                }
            }
            inset
        } else {
            (bank.w + 6. - step * across as f32) * 0.5
        };
        let stride = (bank.h + 8.) / rows as f32;
        let strip = |n: usize| {
            bank.part(
                x + (n % across) as f32 * step,
                (n / across) as f32 * stride,
                step - 6.,
                stride - 8.,
            )
        };
        for (n, &j) in selection.iter().skip(page * slots).take(slots).enumerate() {
            self.fader(c, strip(n), Some(j), &group);
        }
        if linked {
            self.fader(c, strip(count.min(slots)), None, &group)
        }
    }

    fn fader(&self, c: &mut Canvas, r: Box2, index: Option<usize>, group: &[String]) {
        let fixture = index.map(|i| &self.doc.project.fixtures[i]);
        let name = fixture.map_or("Group", |f| f.name.as_str());
        let key = index.map_or("Gain".into(), |i| format!("level-{i}"));
        let slider = format!("slider:op:{key}");
        let mixed = fixture.is_none() && self.mixed("Gain");
        let changed = fixture.map_or_else(
            || group.iter().any(|id| self.live_gain(id).is_some()),
            |f| self.live_gain(&f.id).is_some(),
        );
        let preview = self.drag.as_ref().filter(|d| {
            d.moved
                && (d.key == slider
                    || (d.key == "slider:op:Gain"
                        && fixture.is_some_and(|f| group.contains(&f.id))))
        });
        let value = preview
            .map_or_else(|| self.desk_read(&key).as_f64().unwrap_or(0.), |d| d.change)
            .clamp(0., 1.) as f32;
        let tone = if fixture.is_none() { LILAC } else { MINT };
        let active = preview.is_some();
        c.outline(
            r,
            8.,
            if fixture.is_none() {
                0x201e35
            } else {
                0x0e1621
            },
            if active { tone } else { EDGE },
        );
        let wide = r.h >= 300.;
        let mid = r.h >= 175.;
        let title = if wide { 54. } else { 26. };
        if wide {
            let id =
                index.map_or_else(|| format!("× {}", group.len()), |j| format!("{:02}", j + 1));
            let a = r.part(0., 6., r.w, 21.);
            if let Some(j) = index {
                c.dot(a.at() + p(a.w * 0.5 - 17., 10.), 4., self.marker(j))
            }
            centered(c, a, &id, 12., tone);
        }
        centered(c, r.part(4., title - 25., r.w - 8., 24.), name, 13., WHITE);
        let number = r.part(5., title, r.w - 10., if mid { 32. } else { 22. });
        let text = if mixed && !active {
            "Mixed".into()
        } else {
            format!("{:.0}%", value * 100.)
        };
        c.action(
            number,
            format!("field:op:percent-{key}"),
            "",
            &text,
            if changed { GOLD } else { tone },
        );
        let base = if mid { 44. } else { 4. };
        let h = (r.h - title - number.h - base - 6.).clamp(34., 346.);
        let track = r.part(
            4.,
            number.end().y - r.y + 4. + (r.h - title - number.h - base - 6. - h).max(0.) * 0.5,
            r.w - 8.,
            h,
        );
        let cx = track.w * 0.5;
        let travel = h - 2. * GRIP;
        let y = GRIP + (1. - value) * travel;
        let rail = track.part(cx - 4., GRIP, 8., travel);
        c.fill(rail, 4., 0x34455b);
        c.fill(
            rail.part(1., travel * (1. - value), 6., travel * value),
            3.,
            tone,
        );
        for n in 0..=10 {
            let w = if n % 5 == 0 { 12. } else { 6. };
            let offset = GRIP + n as f32 * travel / 10.;
            c.fill(
                track.part(cx - 10. - w, offset, w, 1.),
                0.,
                if n % 5 == 0 { DIM } else { 0x43556c },
            );
        }
        if let Some(i) = index {
            let peak = self.fixture_peak(i);
            let bar = track.part(cx + 15., GRIP, 4., travel);
            c.fill(bar, 2., EDGE);
            c.fill(
                bar.part(0., travel * (1. - peak), 4., travel * peak),
                2.,
                BLUE,
            );
        }
        let cap = track.part(cx - 18., y - 11., 36., 22.);
        c.fill(cap.shift(p(0., 3.)), 5., BG);
        c.outline(
            cap,
            5.,
            if active || track.has(c.at) {
                WHITE
            } else {
                tone
            },
            WHITE,
        );
        c.fill(cap.part(5., 10., 26., 2.), 1., BG);
        c.hit(track, slider, format!("{name} gain · {text}"));
        if mid {
            let reset = r.part(5., r.h - 37., r.w - 10., 32.);
            if changed {
                c.action(
                    reset,
                    format!(
                        "op:restoregain:{}",
                        index.map_or("group".into(), |i| i.to_string())
                    ),
                    "rotate-ccw",
                    "Reset",
                    GOLD,
                );
            } else {
                centered(
                    c,
                    reset,
                    if index.is_none() { "Together" } else { "Base" },
                    12.,
                    MUTED,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, rect};

    #[test]
    fn perform_regions_tile_the_viewport_without_overlap() {
        for w in [1060., 1260., 1420., 1900., 2540., 3420., 3820.] {
            for h in [330., 570., 750., 829., 830., 930., 1290., 2010.] {
                let area = rect(10., 112., w, h);
                for count in [0, 3, 9, 15, 28, 100] {
                    let g = Layout::new(area, count);
                    let panels = [g.stage, g.transport, g.mixer, g.selection];
                    for (i, p) in panels.iter().enumerate() {
                        assert!(p.size().min_element() > 0.);
                        assert!((p.crop(area).size() - p.size()).abs().max_element() < 0.01);
                        for other in &panels[..i] {
                            assert_eq!(p.crop(*other).size().min_element(), 0.);
                        }
                    }
                    assert_eq!(g.stage.at(), area.at());
                    assert_eq!(g.transport.h, h);
                    assert!(g.transport.w <= 503.);
                    assert_eq!(g.mixer.y, g.transport.y);
                    assert!((g.mixer.end().x - area.end().x).abs() < 0.01);
                    assert!((g.selection.end().y - area.end().y).abs() < 0.01);
                }
            }
        }
    }
}
