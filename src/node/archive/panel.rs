use super::*;
impl Studio {
    pub(in crate::node) fn archive_panel(
        &self,
        c: &mut Canvas,
        w: f32,
        row: &mut impl FnMut(f32) -> Box2,
    ) {
        let n = &self.node;
        let a = &n.archive;
        let pair = |q: Box2| {
            let h = (w - 6.) * 0.5;
            [q.part(0., 0., h, q.h - 4.), q.part(h + 6., 0., h, q.h - 4.)]
        };
        let note = |c: &mut Canvas, row: &mut dyn FnMut(f32) -> Box2, s: &str, color| {
            for line in ui_core::interaction::wrap(s, w - 5., |t| panel_kit::width(t, 12.)) {
                c.caption(row(20.), &line, 12., color)
            }
        };
        let performing = a.page == "perform";
        c.section(
            row(28.),
            if performing {
                "sliders-horizontal"
            } else {
                "bookmark"
            },
            if performing {
                "Node performance"
            } else {
                "Node snapshots"
            },
            &format!("Rev {}", a.revision.unwrap_or_default()),
        );
        if !a.message.is_empty() {
            note(c, row, &a.message, GOLD)
        }
        if !n.error.is_empty() {
            note(c, row, &n.error, GOLD)
        }
        if let Some(d) = &a.decision {
            note(c, row, &d.label, WHITE);
            if let Some(ids) = d.body["fixtures"].as_array() {
                for id in ids {
                    note(c, row, id.as_str().unwrap_or_default(), DIM)
                }
            }
            let [l, r] = pair(row(39.));
            c.action(l, "node:vault:close", "x", "Cancel", WHITE);
            c.action(r, "node:vault:confirm", "check", "Confirm", GOLD);
            return;
        }
        let Some(frame) = n.latest.as_ref() else {
            return;
        };
        let rev = frame.snapshot.revision;
        let current = if performing {
            &a.performance
        } else {
            &a.history
        };
        if current["revision"] != rev || !n.ready() {
            if matches!(n.pending, Some(Request::Manage(..))) || a.refresh {
                c.caption(row(28.), "Reading node…", 12., DIM)
            } else {
                c.action(
                    row(35.),
                    if performing {
                        "node:vault:perform"
                    } else {
                        "node:vault:history"
                    },
                    "rotate-ccw",
                    "Refresh",
                    MINT,
                )
            }
            return;
        }
        let can_write = n.writable();
        if performing {
            note(
                c,
                row,
                "Overrides hold after disconnect. Release returns to the running program.",
                if a.armed { GOLD } else { DIM },
            );
            let [l, r] = pair(row(39.));
            if can_write {
                c.action(
                    l,
                    "node:vault:arm",
                    "sliders-horizontal",
                    if a.armed { "Lock controls" } else { "Arm live" },
                    if a.armed { GOLD } else { MINT },
                )
            }
            c.action(r, "node:vault:perform", "rotate-ccw", "Refresh", WHITE);
            if a.performance["parameters"].is_array() {
                let q = row(35.);
                let show = a.performance["show"].is_object();
                let step = (w + 5.) / if show { 3. } else { 2. };
                for (i, (key, label, active)) in [
                    ("gains", "Gains", !a.cues && !a.parameters),
                    ("parameters", "Blocks", a.parameters),
                    ("cues", "Show", a.cues),
                ]
                .into_iter()
                .take(if show { 3 } else { 2 })
                .enumerate()
                {
                    c.btn(
                        q.part(i as f32 * step, 0., step - 5., 31.),
                        format!("node:vault:{key}"),
                        label,
                        active,
                    );
                }
            }
            if can_write {
                c.section(
                    row(26.),
                    "clock",
                    "Release time",
                    &if a.cues {
                        "Show".into()
                    } else if a.parameters {
                        "Parameter".into()
                    } else {
                        format!("{} selected", a.selected.len())
                    },
                );
                let q = row(34.);
                for (i, t) in [0, 1, 3].iter().enumerate() {
                    let width = (w - 10.) / 3.;
                    c.btn(
                        q.part(i as f32 * (width + 5.), 0., width, 30.),
                        format!("node:vault:duration:{t}"),
                        &format!("{t} s"),
                        a.duration == *t as f64,
                    )
                }
                if a.cues && a.performance["show"].is_object() {
                    n.show_playback(c, w, row);
                    return;
                }
                if a.parameters && a.performance["parameters"].is_array() {
                    self.live_parameters(c, w, row);
                    return;
                }
                if !a.selected.is_empty() {
                    let [l, r] = pair(row(38.));
                    c.action(l, "node:vault:release", "rotate-ccw", "Release", WHITE);
                    c.action(r, "node:vault:capture", "bookmark", "Capture", MINT);
                    c.action(
                        row(33.),
                        "node:vault:promote",
                        "check",
                        "Commit selected gains…",
                        GOLD,
                    );
                    row(5.);
                }
                if a.performance["gains"]
                    .as_object()
                    .is_some_and(|o| !o.is_empty())
                {
                    c.action(
                        row(31.),
                        "node:vault:all",
                        "rotate-ccw",
                        "Release all gains…",
                        WHITE,
                    );
                } else {
                    c.caption(row(31.), "Choose a gain to override it", 12., DIM)
                }
            }
            row(4.);
            for f in &frame.project.fixtures {
                let id = &f.id;
                let v = n.gain_value(id);
                let q = row(34.);
                let active = a.active(id);
                let status = if a.performance["gains"][id]["releasing"] == true {
                    "Releasing"
                } else if active {
                    "Held"
                } else {
                    "Program"
                };
                if active {
                    c.btn(
                        q.part(0., 0., w - 95., 30.),
                        format!("node:vault:select:{id}"),
                        &f.name,
                        a.selected.contains(id),
                    )
                } else {
                    c.caption(q.part(3., 0., w - 95., 30.), &f.name, 13., WHITE)
                }
                c.right(q, status, 12., if active { GOLD } else { DIM });
                if a.armed && can_write {
                    self.value_row(c, row(57.), &format!("nodegain:{id}"), "Gain", json!(v))
                } else if active {
                    let q = row(18.);
                    c.fill(q.part(0., 4., w, 4.), 2., EDGE);
                    c.fill(q.part(0., 4., (w - 58.) * v as f32, 4.), 2., MINT);
                    c.right(q, &format!("{:.0}%", v * 100.), 11., WHITE);
                }
            }
            return;
        }
        if a.startup["generation"].is_u64() {
            c.section(
                row(26.),
                "bookmark",
                "Protected startup",
                &format!("Gen {}", a.startup["generation"]),
            );
            note(
                c,
                row,
                a.startup["current"]["name"]
                    .as_str()
                    .unwrap_or("No startup snapshot pinned"),
                MINT,
            );
            if can_write && a.can_rollback() {
                let previous = a.startup["previous"]["name"]
                    .as_str()
                    .unwrap_or("no startup pin");
                c.action(
                    row(33.),
                    "node:vault:rollback",
                    "rotate-ccw",
                    &format!("Roll back to {previous}…"),
                    WHITE,
                );
                row(5.);
            }
        } else {
            c.caption(row(24.), "Startup selection unavailable", 12., DIM)
        }
        let [l, r] = pair(row(39.));
        if can_write {
            c.action(l, "node:vault:create", "plus", "Capture project", MINT)
        }
        c.action(r, "node:vault:history", "rotate-ccw", "Refresh", WHITE);
        note(
            c,
            row,
            "Capture uses the authored node project. To capture unsent edits, start a preview.",
            DIM,
        );
        if let Some(list) = a.history["checkpoints"].as_array() {
            c.section(
                row(28.),
                "bookmark",
                "Saved on node",
                &format!("{}", list.len()),
            );
            for (i, s) in list.iter().enumerate() {
                note(c, row, s["name"].as_str().unwrap_or("Unnamed"), WHITE);
                if !can_write {
                    continue;
                }
                let width = (w - 10.) / 3.;
                let q = row(39.);
                for (j, (key, label)) in [
                    ("restore", "Restore…"),
                    ("publish", "Startup…"),
                    ("remove", "Remove…"),
                ]
                .into_iter()
                .enumerate()
                {
                    if key == "publish" && !a.startup["generation"].is_u64() {
                        continue;
                    }
                    c.btn(
                        q.part(j as f32 * (width + 5.), 0., width, 33.),
                        format!("node:vault:{key}:{i}"),
                        label,
                        false,
                    );
                }
            }
        }
        if let Some(entries) = a.history["entries"].as_array() {
            c.section(
                row(28.),
                "undo-2",
                "Authored history",
                &entries.len().to_string(),
            );
            if can_write {
                let [l, r] = pair(row(38.));
                if entries.iter().any(|e| e["offset"] == -1) {
                    c.action(l, "node:vault:undo", "undo-2", "Undo on node…", GOLD)
                }
                if entries.iter().any(|e| e["offset"] == 1) {
                    c.action(r, "node:vault:redo", "redo-2", "Redo on node…", GOLD)
                }
            }
            for entry in entries.iter().rev() {
                let q = row(25.);
                let current = entry["current"] == true;
                c.caption(
                    q.part(0., 0., w - 60., 25.),
                    entry["label"].as_str().unwrap_or("Edit"),
                    12.,
                    if current { MINT } else { DIM },
                );
                if current {
                    c.right(q, "Now", 12., MINT)
                }
            }
        }
    }
}
