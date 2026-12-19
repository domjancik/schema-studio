//! Runtime controls never enter the authored edit or preview pipeline.
use super::*;

impl Studio {
    pub(crate) fn performing(&self) -> bool {
        self.desk.open && self.desk.tab == 4
    }
    pub(crate) fn playing_index(&self) -> Option<usize> {
        self.rig.performance["show"]["current"]
            .as_u64()
            .map(|i| i as usize)
    }
    pub(crate) fn live_gain(&self, id: &str) -> Option<f64> {
        self.rig.performance["gains"][id]["gain"].as_f64()
    }
    pub(super) fn gain_display(&self, id: &str, authored: f64) -> Value {
        json!(if self.live_mode() {
            self.live_gain(id).unwrap_or(1.)
        } else {
            authored
        })
    }
    // Reopening even the same graph is a session boundary. A zero-diff
    // project publication alone cannot tell the engine to release live trims.
    pub(crate) fn reset_local_performance(&mut self) {
        self.desk.play_requested = false;
        self.desk.surface = Default::default();
        self.send_performance(vec![
            json!({"action":"trim"}),
            json!({"action":"release_show","duration":0.}),
            json!({"action":"release","duration":0.}),
        ]);
    }
    pub(crate) fn send_performance(&mut self, performance: Vec<Value>) {
        self.link.send(Job {
            ack: self.synced,
            performance,
            watch: self.doc.watch(),
            views: self.view_sources(),
            paused: self.paused,
            black: self.black,
            debug: self.debug,
            serial: self.serial,
            ..Default::default()
        });
    }
    pub(super) fn release_gains(&mut self, ids: Vec<String>) -> Result<(), String> {
        if !ids.is_empty() {
            self.send_performance(vec![
                json!({"action":"release","fixtures":ids,"duration":0.}),
            ]);
        }
        Ok(())
    }
    pub(super) fn play_cue(&mut self, key: &str, i: usize) -> Result<(), String> {
        let show = &self.rig.performance["show"];
        let command = match key {
            "stopshow" => json!({"action":"release_show","duration":0.5}),
            "hold" => json!({"action":"hold","held":show["held"]!=true}),
            "jump" if i < self.doc.show.cues.len() => {
                json!({"action":"jump","expected_revision":0,"index":i})
            }
            "go" | "back" if !self.doc.show.cues.is_empty() => {
                json!({"action":key,"expected_revision":0})
            }
            _ => return Err("Choose a saved cue".into()),
        };
        self.desk.preview_cue = None;
        if key != "hold" {
            self.desk.play_requested = key != "stopshow";
        }
        self.desk.sample = None;
        self.send_performance(vec![command]);
        Ok(())
    }
}
