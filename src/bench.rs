use crate::*;
#[cfg(not(target_arch="wasm32"))]
mod live;
impl Studio {
    pub fn scenario(&mut self) {
        let mode = self.mode.as_str();
        let count = match mode {
            "scale" | "scale100" => 1250,
            "live" | "interaction" => 500,
            "sparse" => 13,
            _ => 0,
        };
        if count == 0 {
            self.publish(false);
            return;
        }
        let d = &mut self.doc.project;
        let f = d.fixtures[0].clone();
        let stack = d.content[&f.id][0].clone().unwrap();
        d.content.clear();
        d.fixtures.clear();
        for j in 0..count.min(500) {
            let mut a = f.clone();
            a.id = format!("fixture-{}", j + 1);
            a.name = format!("Wash {:03}", j + 1);
            a.address = ((j % 160) * 3 + 1) as u16;
            a.universe = (j / 160) as u16;
            a.position = [
                ((j % 4) as f64 - 1.5) * 2.35,
                if j < 4 { 2.1 } else { 3.1 },
                if j < 4 { 1.65 } else { -1.65 },
            ];
            let mut layers = vec![None; 3];
            for l in 0..3 {
                if j + l * 500 >= count {
                    continue;
                }
                let mut t = stack.clone();
                let n = t.root.find_mut(4).unwrap();
                n.properties
                    .insert("Period".into(), json!(1.1 + (j + 500 * l) as f64 * 0.005));
                if mode == "sparse" && j != 0 {
                    n.bypassed = true
                }
                layers[l] = Some(t)
            }
            d.content.insert(a.id.clone(), layers);
            d.fixtures.push(a);
        }
        self.layout.items.insert(2, "Overview".into());
        if mode.starts_with("scale") {
            self.layout
                .add("Overview", rect(12., 70., self.size.x.min(1250.), 690.));
        }
        self.publish(true)
    }
    fn hit_pos(&self, key: &str) -> Option<P> {
        self.canvas
            .hits
            .iter()
            .find(|h| h.key == key)
            .map(|h| h.r.center())
    }
    pub fn replay(&mut self, t: f32) {
        #[cfg(not(target_arch="wasm32"))]
        if self.mode=="live-rehearsal" && setting("ATELIER_CAPTURE").as_deref()==Some("1")
            && std::path::Path::new("live-trial.marker").is_file(){
            self.live_trial(t);
            return
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.mode == "map-images"
            && setting("ATELIER_CAPTURE").as_deref() == Some("1")
            && std::path::Path::new("map-images-trial.marker").is_file()
        {
            let actions = [
                "import:bundle",
                "open:Map",
                "plane:1",
                "plane:2",
                "plane:0",
                "save",
                "art:clear",
                "load",
                "export:project",
                "finish",
            ];
            let i = (self.phase + 1) as usize;
            if i < actions.len() && t >= 0.8 + i as f32 * 0.55 {
                let action = actions[i];
                let before = json!({"action":action,"plane":self.desk.plane,
                    "stored":self.doc.project.map_images.len(),"enabled":self.doc.project.output.enabled,
                    "drawn":self.canvas.ops.iter().any(|op|matches!(op,Shape::Graphic(..))),
                    "error":self.rig.message,"notice":self.info});
                store(&format!("step-{i:02}"), Some(&before.to_string()));
                if action.starts_with("plane:") {
                    if let Some(at) = self.hit_pos(action) {
                        self.down(at, false);
                        self.up(at);
                    }
                } else if action != "finish" {
                    self.action(action)
                }
                self.phase = i as i32;
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.mode == "operator" && setting("ATELIER_CAPTURE").as_deref() == Some("1") {
            // Only the disposable harness creates this marker, never a normal show.
            if !std::path::Path::new("operator-trial.marker").is_file() {
                return;
            }
            let actions = [
                "op:open",
                "op:blank",
                "op:blank",
                "op:patch",
                "op:color:ff6259",
                "op:tab:3",
                "op:capture",
                "op:tab:2",
                "op:pulse",
                "op:tab:3",
                "op:capture",
                "op:tab:4",
                "op:go",
                "op:go",
                "black",
                "black",
                "",
                "",
                "",
                "op:tab:1",
                "op:color:ff60b8",
                "op:release",
                "op:tab:4",
                "save",
                "load",
                "op:lock",
                "op:lock",
                "op:graph",
            ];
            let n = (self.phase + 1) as usize;
            if n < actions.len() && t >= 1. + n as f32 * 0.49 {
                let key = actions[n];
                let point = self.hit_pos(key);
                let observation = json!({"step":n,"action":key,"visible":point.is_some()||key.is_empty(),"t":t,"before":self.info,"cues":self.doc.show.cues.len(),"current":self.doc.show.current,"fixtures":self.doc.project.fixtures.len(),"manual":self.doc.show.manual.len(),"lights":self.rig.samples,"fades":self.rig.fades,"muted":self.black,"error":self.rig.message});
                store(&format!("step-{n:02}"), Some(&observation.to_string()));
                if let Some(q) = point {
                    self.down(q, false);
                    self.up(q);
                    self.events += 1;
                }
                self.phase = n as i32;
            }
            return;
        }
        if t < 1. || !matches!(self.mode.as_str(), "interaction" | "soak" | "sparse") {
            return;
        }
        if self.mode == "soak" && t >= 610. {
            if self.phase != -2 {
                self.cancel();
                self.layout = Layout::default();
                self.phase = -2;
            }
            return;
        }
        let k = (t * 4.) as i32;
        if self.phase == k {
            return;
        }
        self.phase = k;
        self.events += 1;
        if self.mode == "sparse" {
            if let Some(q) = self.hit_pos("slider:prop:Minimum") {
                self.down(q, false);
                self.up(q + p(9. * if k % 2 == 0 { 1. } else { -1. }, 0.))
            }
            return;
        }
        match k % 20 {
            0 | 4 | 7 => {
                if let Some(q) = self.hit_pos("block:5") {
                    self.down(q, false)
                }
            }
            1 | 5 => {
                if let Some(q) = self
                    .slots
                    .iter()
                    .find(|q| q.slot.owner == 8 && q.slot.index == 0 && !q.slot.wrap)
                {
                    self.motion(q.zone.center())
                }
            }
            2 => self.up(self.at),
            3 => self.action("undo"),
            6 => self.cancel(),
            8 => self.up(p(5., 5.)),
            9 => {
                if let Some(q) = self.hit_pos("pane:5") {
                    self.down(q, false)
                }
            }
            10 => self.up(p(590., 221.)),
            11 => {
                if let Some(q) = self.hit_pos("pane:5") {
                    self.down(q, false)
                }
            }
            12 => self.up(self.stack_area.at() + p(2., 60.)),
            13 => self.action("zoom:in"),
            14 => self.action("fit"),
            15 => {
                self.layout = Layout::default();
                if self.mode == "interaction" {
                    self.layout.items.insert(2, "Overview".into());
                }
                self.action("block:3")
            }
            16 => {
                if let Some(q) = self.hit_pos("slider:prop:Minimum") {
                    self.down(q, false)
                }
            }
            17 => self.motion(self.at + p(16., 0.)),
            18 => self.up(self.at + p(20., 0.)),
            19 => self.action("undo"),
            _ => {}
        }
    }
}
