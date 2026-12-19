use super::*;

impl Connection {
    pub(super) fn node_cues(&self) -> &[Value] {
        self.latest
            .as_ref()
            .and_then(|frame| frame.project.authoring.as_ref())
            .and_then(|a| a.show.as_ref())
            .and_then(|v| v.get("cues"))
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub(super) fn show_playback(&self, c: &mut Canvas, w: f32, row: &mut impl FnMut(f32) -> Box2) {
        let a = &self.archive;
        let s = &a.performance["show"];
        let cues = self.node_cues();
        c.section(
            row(29.),
            "cues",
            "Node cues",
            &format!("{} cues", cues.len()),
        );
        if cues.is_empty() {
            c.caption(row(24.), "No cues in this node project", 13., DIM);
            c.caption(row(24.), "Add Looks and commit to the node first", 12., DIM);
            return;
        }
        let current = s["current"].as_u64().map(|v| v as usize);
        let next = current.map_or(0, |i| i + 1);
        let held = s["held"] == true;
        for (label, index, tone) in [("Now", current, MINT), ("Next", Some(next), WHITE)] {
            let name = index
                .and_then(|i| cues.get(i))
                .and_then(|v| v["name"].as_str())
                .unwrap_or(if label == "Now" {
                    "Authored program"
                } else {
                    "End of show"
                });
            let q = row(25.);
            c.caption(q.part(0., 0., 47., 25.), label, 11., DIM);
            c.caption(q.part(48., 0., w - 48., 25.), name, 14., tone);
        }
        if let Some(error) = s["error"].as_str() {
            c.caption(row(24.), error, 12., ROSE);
        }
        if s["releasing"] == true {
            c.caption(row(24.), "Returning to authored program…", 12., MINT);
        }
        if current.is_some() {
            let p = s["progress"].as_f64().unwrap_or(1.);
            let q = row(15.);
            c.meter(q.part(0., 4., w, 4.), p as f32, MINT);
            if held {
                c.caption(row(23.), "Follow held", 12., GOLD);
            } else if let Some(t) = s["follow_in"].as_f64() {
                c.caption(row(23.), &format!("Follow in {t:.1} s"), 12., GOLD);
            }
        }
        if !a.armed {
            c.caption(row(28.), "Arm live to play cues on this node", 12., GOLD);
            return;
        }
        let q = row(42.);
        let step = (w + 6.) * 0.5;
        if current.is_some_and(|i| i > 0) {
            c.action(
                q.part(0., 0., step - 6., 36.),
                "node:vault:back",
                "undo-2",
                "Back",
                WHITE,
            );
        }
        if next < cues.len() {
            c.action(
                q.part(step, 0., step - 6., 36.),
                "node:vault:go",
                "play",
                "GO",
                MINT,
            );
        }
        if current.is_some() {
            let q = row(39.);
            c.action(
                q.part(0., 0., step - 6., 33.),
                "node:vault:hold",
                if held { "play" } else { "pause" },
                if held { "Resume" } else { "Hold follow" },
                GOLD,
            );
            c.action(
                q.part(step, 0., step - 6., 33.),
                "node:vault:release_show",
                "rotate-ccw",
                "Release show",
                WHITE,
            );
        }
        for (i, cue) in cues.iter().enumerate() {
            let name = cue["name"].as_str().unwrap_or("Untitled");
            c.btn(
                row(36.),
                format!("node:vault:jump:{i}"),
                &format!("{:02}   {name}", i + 1),
                current == Some(i),
            );
            row(4.);
        }
    }
}
