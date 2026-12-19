//! Dedicated, opt-in capture trial. The marker is created in an empty disposable cwd.
use super::*;

impl Studio {
    pub(super) fn live_trial(&mut self, t: f32) {
        let steps = [
            (0.6, "start", "open blank blank patch tab:1 all"),
            (1.1, "patched", "color:ffb347 Intensity=0.6"),
            (
                1.5,
                "amber draft",
                "tab:3 Look=Amber Fade=1.6 Follow=0.6 capture",
            ),
            (1.9, "captured amber", "tab:2 color:57a9ff pulse"),
            (2.4, "blue draft", "tab:3 Look=Wave Follow=0 capture"),
            (2.8, "captured wave", "tab:1 release"),
            (
                3.1,
                "base",
                "expose tab:4 page:new page:look:0 page:look:1 page:gain page:flash page:speed page:spread page:macro:1 page:size:2 page:earlier:2 label page:edit",
            ),
            (3.7, "arranged", "save"),
            (4.1, "saved", "load"),
            (4.6, "reopened", "tab:4 page:open lock go"),
            (5.2, "amber", "go"),
            (5.8, "interrupt", ""),
            (7.1, "wave", "pad:4=0.5 pad:5=0.4"),
            (7.6, "effects", "flash"),
            (8.0, "hold", "lift"),
            (8.4, "lift", "page:clear tab:1 color:ff6259"),
            (8.9, "red", "macro"),
            (9.4, "macro", "black"),
            (9.9, "blackout", "black"),
            (10.4, "restored", "page:reset:6 tab:4 back"),
            (12.3, "back", ""),
            (13.4, "follow", "tab:1 cleartrim:Color"),
            (14.7, "released", "tab:4 pad:1=0.4"),
            (15.1, "gain", "jump:0"),
            (16.9, "gain held", "page:reset:1 jump:1"),
            (18.8, "jump wave", "tab:1 color:ff6259 tab:4 lock stopshow"),
            (
                19.8,
                "stopped",
                "tab:3 preset:2 include Look=Red Fade=0.3 capture",
            ),
            (20.4, "captured color", "save cleartrim:all"),
            (21.0, "cleared", "jump:1"),
            (23.0, "blue", "jump:2"),
            (23.8, "corrected", ""),
            (24.3, "motion", "load"),
            (24.9, "reopened color", "recover"),
            (25.6, "recovered", ""),
        ];
        let i = (self.phase + 1) as usize;
        let Some(&(at, step, commands)) = steps.get(i) else {
            return;
        };
        if t < at {
            return;
        }
        let snapshot = json!({"step":step,"seconds":t,"channels":self.rig.channels.get(..9),
           "progress":self.rig.fades,"show":self.rig.performance["show"],"live":self.rig.performance["live"],
           "gains":self.rig.performance["gains"],"notice":self.info,"error":self.rig.message,
           "enabled":self.doc.project.output.enabled,"serial":self.serial,"undo":self.undo.len(),
           "cues":self.doc.show.cues.len(),"pads":self.panel_page().map(|p|p.pads.len()),"locked":self.desk.locked});
        store(&format!("step-{i:02}"), Some(&snapshot.to_string()));
        self.phase = i as i32;
        // Return to the main frame path for trace finalization and auto-exit.
        if i + 1 == steps.len() {
            self.desk.open = false;
        }
        for cmd in commands.split_whitespace() {
            let result = match cmd {
                "save" | "load" | "black" => {
                    self.action(cmd);
                    Ok(())
                }
                "expose" => {
                    self.doc.selection = self.doc.root().unwrap().id;
                    self.expose_look("prop:Amount")
                }
                "label" => self.pad_write("label:1", json!("Front")),
                "macro" => self.write_look("play:1", json!(0.4)),
                "flash" => self.press_flash("3"),
                "lift" => {
                    self.release_flash();
                    Ok(())
                }
                _ if cmd.starts_with("page:") => self.page_action(&cmd[5..]),
                _ if cmd.contains('=') => {
                    let (k, x) = cmd.split_once('=').unwrap();
                    let v = x.parse::<f64>().map_or_else(|_| json!(x), |n| json!(n));
                    if let Some(j) = k.strip_prefix("pad:") {
                        self.pad_write(&format!("value:{j}"), v)
                    } else {
                        self.desk_write(k, v)
                    }
                }
                _ => self.desk_action(cmd),
            };
            if let Err(e) = result {
                store(&format!("error-{i:02}"), Some(&json!([cmd, e]).to_string()));
                break;
            }
        }
    }
}
