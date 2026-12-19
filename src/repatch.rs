//! Resolve a single fixture's footprint change without moving its neighbours.
use crate::*;
use schema_rs::model::Fixture;
#[cfg(test)]
use schema_rs::model::FixtureModel;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixel_review_keeps_its_anchor_across_clicks_keyboard_and_resize() {
        let mut s = Studio::new();
        let size = p(1440., 900.);
        s.frame(size);
        let original = s.doc.project.clone();
        s.action("led");
        s.action("pixel:form:Matrix");
        s.at = p(355., 818.);
        s.action("pixel:review");
        let pages = s.repatch.as_ref().unwrap().entries.len().div_ceil(5);
        assert!(pages > 1);
        let bounds = |s: &Studio| {
            ["repatch-body", "menu:repatch:page"].map(|key| {
                let r = s.canvas.hits.iter().find(|h| h.key == key).unwrap().r;
                (r.at(), r.end())
            })
        };
        s.frame(size);
        let start = bounds(&s);
        let button = (start[1].0 + start[1].1) * 0.5;
        for step in 1..=pages {
            s.down(button, false);
            s.up(button);
            s.frame(size);
            assert_eq!(s.repatch.as_ref().unwrap().page, step % pages);
            assert_eq!(bounds(&s), start);
        }
        s.at = p(8., 8.);
        s.key("enter", false);
        s.frame(size);
        assert_eq!(s.repatch.as_ref().unwrap().page, 1);
        assert_eq!(bounds(&s), start);
        let small = p(390., 540.);
        s.frame(small);
        for (a, b) in bounds(&s) {
            assert!(a.x >= 0. && a.y >= 0. && b.x <= small.x && b.y <= small.y);
        }
        s.frame(size);
        assert_eq!(bounds(&s), start);
        s.invoke("menu:repatch:cancel");
        assert_eq!(s.doc.project, original);
        s.at = p(1140., 65.);
        s.action("pixel:review");
        s.frame(size);
        assert_ne!(bounds(&s), start);
        assert_eq!(s.repatch.as_ref().unwrap().page, 0);
    }
    #[test]
    fn rgbw_asks_before_moving_and_is_a_single_undo() {
        let mut s = Studio::new();
        let before = s.doc.project.clone();
        let undo = s.undo.len();
        s.action("fixturemodel:rgbw");
        assert_eq!(s.doc.project, before);
        assert_eq!(s.undo.len(), undo);
        let r = s.repatch.as_ref().unwrap();
        assert_eq!(r.output, "Main");
        assert_eq!(r.occupied, "U0 · 004 occupied by Wash 02");
        assert_eq!(r.free, "U0 · 025–028");
        s.key("enter", false);
        assert_eq!(s.doc.project, before);
        assert!(s.popup.is_none());
        s.action("fixturemodel:rgbw");
        s.key("tab", false);
        s.key("enter", false);
        let mut after = before.clone();
        after.fixtures[0].model = FixtureModel::Rgbw;
        after.fixtures[0].address = 25;
        assert_eq!(s.doc.project, after);
        assert_eq!(s.undo.len(), undo + 1);
        s.history_step(false);
        assert_eq!(s.doc.project, before);
        s.history_step(true);
        assert_eq!(s.doc.project, after);
    }
    #[test]
    fn never_retarget_an_earlier_review_or_repatch_a_free_model() {
        let mut s = Studio::new();
        let before = s.doc.project.clone();
        s.action("fixturemodel:rgbw");
        s.doc.switch("fixture-2".into(), 0);
        assert!(s.resolve_patch("apply").is_err());
        assert_eq!(s.doc.project, before);
        s.cancel();
        s.action("fixturemodel:dimmer");
        assert!(s.popup.is_none());
        assert_eq!(s.doc.project.fixtures[1].address, 4);
        assert_eq!(s.doc.project.fixtures[1].model, FixtureModel::Dimmer);
    }
    #[test]
    fn split_patch_checks_the_next_universe_and_only_the_same_output() {
        let mut s = Studio::new();
        let p = &mut s.doc.project;
        p.output.channels_per_universe = 510;
        p.fixtures[0].address = 508;
        p.fixtures[1].universe = 1;
        p.fixtures[1].address = 1;
        s.action("fixturemodel:rgbw");
        let r = s.repatch.as_ref().unwrap();
        assert_eq!(r.occupied, "U1 · 001 occupied by Wash 02");
        assert_eq!(r.free, "U1 · 004–007");
        s.invoke("menu:repatch:cancel");
        let f = &mut s.doc.project.fixtures[0];
        f.output = map_add::NO_OUTPUT.into();
        f.address = 1;
        s.action("fixturemodel:rgbw");
        assert!(s.popup.is_none());
        assert_eq!(s.doc.project.fixtures[0].model, FixtureModel::Rgbw);
        assert_eq!(s.doc.project.fixtures[0].output, map_add::NO_OUTPUT);
    }
}

pub(crate) struct Review {
    // Paging rebuilds the popup after input has consumed it. Keep the opening point.
    anchor: P,
    serial: u64,
    fixture: String,
    draft: Box<Doc>,
    moves: Vec<(usize, u16, u16)>,
    entries: Vec<String>,
    page: usize,
    output: String,
    occupied: String,
    free: String,
    title: String,
    import: bool,
}
use crate::ui_core::Span;
fn label(s: Span, cap: usize) -> String {
    let a = s.start % cap + 1;
    let b = s.end() - 1;
    let u = s.start / cap;
    if s.len == 1 {
        format!("U{u} · {a:03}")
    } else if b / cap == u {
        format!("U{u} · {a:03}–{:03}", b % cap + 1)
    } else {
        format!("U{u} · {a:03} → U{} · {:03}", b / cap, b % cap + 1)
    }
}
pub(crate) fn occupied(p: &Project, f: &Fixture) -> String {
    if f.output == map_add::NO_OUTPUT {
        return "No output".into();
    }
    let Ok(cap) = schema_rs::output_patch::capacity(p, f) else {
        return "Invalid output".into();
    };
    let Ok(len) = p.footprint(f) else {
        return "Invalid model".into();
    };
    if len == 0 {
        return "No channels".into();
    }
    label(
        Span {
            start: f.universe as usize * cap + f.address as usize - 1,
            len,
        },
        cap,
    )
}
impl Studio {
    pub(crate) fn edit_patch(
        &mut self,
        title: &str,
        change: impl FnOnce(&mut Fixture),
    ) -> Result<(), String> {
        let mut draft = self.doc.clone();
        let i = draft.fixture_index().ok_or("Select a fixture")?;
        change(&mut draft.project.fixtures[i]);
        if !self.preview && self.review_patch(&draft, title, false)? {
            return Ok(());
        }
        self.commit(draft, title)
    }
    pub(crate) fn review_patch(
        &mut self,
        draft: &Doc,
        title: &str,
        import: bool,
    ) -> Result<bool, String> {
        let p = &draft.project;
        let old = &self.doc.project;
        let mut groups: BTreeMap<&str, Vec<(usize, Span, bool)>> = BTreeMap::new();
        for (i, f) in p.fixtures.iter().enumerate() {
            if f.output == map_add::NO_OUTPUT {
                continue;
            }
            let cap = schema_rs::output_patch::capacity(p, f)?;
            if !matches!(cap, 510 | 512)
                || f.address == 0
                || f.address as usize > cap
                || f.universe > 32767
            {
                return Err("Check universe and address".into());
            }
            let len = p.footprint(f)?;
            if len == 0 {
                continue;
            }
            let fixed = !import
                && old.fixtures.iter().find(|a| a.id == f.id).is_some_and(|a| {
                    a.output == f.output
                        && a.address == f.address
                        && a.universe == f.universe
                        && old.footprint(a) == Ok(len)
                });
            groups.entry(&f.output).or_default().push((
                i,
                Span {
                    start: f.universe as usize * cap + f.address as usize - 1,
                    len,
                },
                fixed,
            ));
        }
        let mut entries = vec![];
        let mut moves = vec![];
        let mut occupied = String::new();
        let mut output = String::new();
        let mut free = String::new();
        for (out, list) in groups {
            let cap = schema_rs::output_patch::capacity(p, &p.fixtures[list[0].0])?;
            let req: Vec<_> = list.iter().map(|&(_, s, fixed)| (s, fixed)).collect();
            let result =
                ui_core::distribute(&req, 32768 * cap).ok_or("No free channels for this change")?;
            for (&(idx, span, _), dest) in list.iter().zip(result) {
                if dest == span {
                    continue;
                }
                let f = &p.fixtures[idx];
                let name = map_add::output_name(out);
                output = name.into();
                free = label(dest, cap);
                entries.push(format!(
                    "{}   /   {}   /   {}",
                    f.name,
                    map_add::fixture_model(p, f),
                    name
                ));
                let existing = old.fixtures.iter().find(|a| a.id == f.id);
                if let Some(a) = existing {
                    let current = self::occupied(old, a);
                    entries.push(format!(
                        "Current   {}   {}",
                        map_add::fixture_model(old, a),
                        current
                    ));
                }
                entries.push(format!("Requested   {}", label(span, cap)));
                for &(j, other, _) in &list {
                    if idx != j
                        && let Some(hit) = span.overlap(other)
                    {
                        let msg = format!("{} occupied by {}", label(hit, cap), p.fixtures[j].name);
                        if occupied.is_empty() {
                            occupied = msg.clone();
                        }
                        entries.push(msg);
                    }
                }
                if span.end() > 32768 * cap {
                    entries.push("Beyond last universe".into())
                }
                entries.push(format!("Next free   {free}"));
                moves.push((
                    idx,
                    (dest.start / cap) as u16,
                    (dest.start % cap + 1) as u16,
                ));
            }
        }
        if moves.is_empty() {
            return Ok(false);
        }
        self.say(occupied.clone());
        self.repatch = Some(Review {
            anchor: self.at,
            serial: self.serial,
            fixture: self.doc.fixture.clone(),
            draft: Box::new(draft.clone()),
            moves,
            entries,
            page: 0,
            output,
            occupied,
            free,
            title: title.into(),
            import,
        });
        self.patch_menu();
        Ok(true)
    }
    fn patch_menu(&mut self) {
        let r = self.repatch.as_ref().unwrap();
        let mut rows = vec![
            ("repatch:cancel".into(), "Cancel".into()),
            (
                "repatch:apply".into(),
                if r.import {
                    "Import & repatch".into()
                } else if r.moves.len() > 1 {
                    format!("Move {} & apply", r.moves.len())
                } else {
                    "Move & apply".into()
                },
            ),
            (
                "repatch:off".into(),
                format!("No output · {}", r.moves.len()),
            ),
        ];
        if r.entries.len() > 5 {
            rows.push((
                "repatch:page".into(),
                format!("Details {}/{}  ›", r.page + 1, r.entries.len().div_ceil(5)),
            ))
        }
        self.popup = Some(Popup::new(r.anchor, rows));
        self.focus = "menu:repatch:cancel".into()
    }
    pub(crate) fn resolve_patch(&mut self, choice: &str) -> Result<(), String> {
        self.focus.clear();
        let mut r = self.repatch.take().ok_or("Reopen the fixture editor")?;
        if choice == "page" {
            r.page = (r.page + 1) % r.entries.len().div_ceil(5);
            self.repatch = Some(r);
            self.patch_menu();
            self.focus = "menu:repatch:page".into();
            return Ok(());
        }
        if !matches!(choice, "apply" | "off") {
            self.say("Patch unchanged");
            return Ok(());
        }
        if self.serial != r.serial || self.doc.fixture != r.fixture {
            return Err("Selection or patch changed · review again".into());
        }
        for &(idx, u, a) in &r.moves {
            let f = &mut r.draft.project.fixtures[idx];
            if choice == "off" {
                f.output = map_add::NO_OUTPUT.into();
                f.universe = 0;
                f.address = 1
            } else {
                f.universe = u;
                f.address = a
            }
        }
        if r.import {
            crate::bridge::bundled(r.draft.project.clone(), r.draft.extras.as_deref())?;
        }
        let desc = if choice == "off" {
            "No output".to_string()
        } else if r.moves.len() == 1 {
            format!("{} {}", r.output, r.free)
        } else {
            format!("{} moved", r.moves.len())
        };
        self.commit(*r.draft, &format!("{} · {desc}", r.title))
    }
    pub(crate) fn paint_repatch(&self, c: &mut Canvas, m: &Popup) {
        let Some(r) = &self.repatch else { return };
        let w = 420f32.min(self.size.x - 16.);
        let h = 302f32.min(self.size.y - 12.);
        let x = (m.pos.x - w * 0.5).min(self.size.x - w - 8.).max(8.);
        let y = if m.pos.y + 24. + h < self.size.y - 6. {
            m.pos.y + 24.
        } else {
            (m.pos.y - 24. - h).min(self.size.y - h - 6.).max(6.)
        };
        let q = rect(x, y, w, h);
        c.scope = self.active;
        c.fill(q.shift(p(0., 4.)).inset(-3.), 12., BG);
        c.outline(q, 11., BASE, panel_kit::blend(EDGE, GOLD, 55));
        c.hit(q, "repatch-body", "Channel conflict");
        c.icon(q.at() + p(15., 14.), "cable", 18., GOLD);
        c.caption(
            q.part(43., 7., w - 55., 30.),
            &format!("Channel conflict  /  {}", r.title),
            15.,
            GOLD,
        );
        let dy = (h - 157.) / 5.;
        for (i, line) in r.entries.iter().skip(5 * r.page).take(5).enumerate() {
            let a = q.part(14., 40. + dy * i as f32, w - 28., dy);
            let color = if line.starts_with("Next free") {
                MINT
            } else if line.contains("occupied by") || line == &r.occupied {
                GOLD
            } else {
                WHITE
            };
            if color != WHITE {
                c.fill(a.inset(1.), 4., panel_kit::blend(BASE, color, 10));
            }
            c.caption(a.inset(5.), line, 12.5, color);
        }
        c.caption(
            q.part(14., h - 116., w - 28., 22.),
            if r.import {
                "Replaces project · output disabled"
            } else {
                "Only conflicting fixtures move or disconnect."
            },
            11.5,
            DIM,
        );
        let half = (w - 36.) / 2.;
        for (i, (key, t)) in m.rows.iter().enumerate() {
            let a = q.part(
                14. + (i % 2) as f32 * (half + 8.),
                h - 50. - (i / 2) as f32 * 42.,
                half,
                36.,
            );
            c.action(
                a,
                format!("menu:{key}"),
                "",
                t,
                if i == 1 {
                    MINT
                } else if i == 2 {
                    GOLD
                } else {
                    WHITE
                },
            );
        }
    }
}
