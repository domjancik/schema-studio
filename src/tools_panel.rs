//! Capture-only inputs. Drafts never write to the project or replay on restore.
use crate::*;

pub struct Tools {
    probe: Value,
    event: Value,
    mode: usize,
    last: String,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            probe: json!({"Universe":0,"Start":1,"Count":1,"Byte":255}),
            event: json!({"Index":0,"Value":0.5,"Name":"level","Address":"/level","Color":"#72dec2","Keys":"space","X":0.0,"Y":0.0,"Z":0.0}),
            mode: 0,
            last: String::new(),
        }
    }
}
fn cell(q: Box2, i: usize, n: usize) -> Box2 {
    let step = (q.w + 6.) / n as f32;
    q.part(i as f32 * step, 0., step - 6., q.h)
}
struct Rows {
    r: Box2,
    y: f32,
}
impl Rows {
    fn new(r: Box2, offset: f32) -> Self {
        Self {
            r: r.inset(12.),
            y: -offset,
        }
    }
    fn take(&mut self, h: f32) -> Box2 {
        let q = self.r.part(0., self.y, self.r.w, h);
        self.y += h + 6.;
        q
    }
}
fn number(v: &Value, bounds: [f64; 2]) -> Result<f64, String> {
    let [lo, hi] = bounds;
    v.as_f64()
        .filter(|x| (lo..=hi).contains(x))
        .ok_or_else(|| format!("Enter {lo} to {hi}"))
}
const MODES: [&str; 9] = [
    "Controller",
    "Pad",
    "Keys",
    "Value",
    "OSC",
    "Selection",
    "Color",
    "Primary",
    "Position",
];
impl Studio {
    pub fn probe_read(&self, k: &str) -> Value {
        self.tools.probe[k].clone()
    }
    pub fn probe_range(&self, k: &str) -> [f64; 2] {
        match k {
            "Universe" => [0., 32767.],
            "Start" => [1., 512.],
            "Count" => [1., 32.],
            _ => [0., 255.],
        }
    }
    pub fn probe_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        if self.tools.probe.get(k).is_none() {
            return Err("Unknown test field".into());
        }
        let n = number(&v, self.probe_range(k))?.round() as u64;
        self.tools.probe[k] = json!(n);
        Ok(())
    }
    fn probe_event(&self) -> Result<Value, String> {
        let values = &self.tools.probe;
        let first = values["Start"].as_u64().unwrap();
        let end = first + values["Count"].as_u64().unwrap();
        if end > 513 {
            return Err("Range extends past channel 512".into());
        }
        let channels = (first..end)
            .map(|a| (a.to_string(), values["Byte"].clone()))
            .collect::<BTreeMap<_, _>>();
        Ok(
            json!({"type":"channel_test","owner":"atelier","universe":values["Universe"],"channels":channels}),
        )
    }
    pub fn probe_action(&mut self, k: &str) -> Result<(), String> {
        let (action, arg) = k.split_once(':').unwrap_or((k, ""));
        let start = self.tools.probe["Start"].as_u64().unwrap();
        match action {
            "send" => {
                if self.output_state().busy() {return Err("Stop output before testing channels".into())}
                let value = self.probe_event()?;
                self.signal(value);
                self.say("Temporary channel test sent");
            }
            "next" => self.tools.probe["Start"] = json!((start + 16).min(512)),
            "prev" => self.tools.probe["Start"] = json!(start.saturating_sub(16).max(1)),
            "channel" | "byte" => self.probe_write(
                if action == "channel" { "Start" } else { "Byte" },
                json!(arg.parse::<u64>().map_err(|_| "Invalid preset")?),
            )?,
            "fixture" => {
                let f = &self.doc.project.fixtures
                    [self.doc.fixture_index().ok_or("Select a fixture")?];
                if !f.output.is_empty() {
                    return Err("Channel test targets the main output only".into());
                }
                self.tools.probe["Start"] = json!(f.address);
                self.tools.probe["Universe"] = json!(f.universe);
                self.tools.probe["Count"] = json!(1);
            }
            _ => return Err("Unknown test action".into()),
        }
        Ok(())
    }
    pub fn probe_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let mut rows = Rows::new(r, offset);
        let cfg = &self.tools.probe;
        let start = cfg["Start"].as_u64().unwrap() as usize;
        let count = cfg["Count"].as_u64().unwrap() as usize;
        let byte = cfg["Byte"].as_u64().unwrap() as usize;
        let universe = cfg["Universe"].as_u64().unwrap() as u16;
        let active = self.rig.test.as_ref();
        let first = (start - 1) / 16 * 16 + 1;
        let end = start + count - 1;
        let narrow = r.w < 300.;
        let head = rows.take(26.);
        let tone = if self.black {
            ROSE
        } else if active.is_some() {
            GOLD
        } else {
            MINT
        };
        let badge = if self.black {
            "Blackout".into()
        } else if let Some(t) = active {
            format!("U{} · Active", t.universe)
        } else {
            if self.output_state().busy() {"Test locked".into()} else {"Capture only".into()}
        };
        c.pill(head.part(head.w - 91., 0., 91., 24.), &badge, tone);
        c.caption(
            head.part(0., 0., head.w - 94., 26.),
            &format!("U{universe}   /   Main"),
            13.,
            WHITE,
        );
        let nav = rows.take(29.);
        c.action(nav.part(0., 0., 31., 29.), "probe:prev", "", "‹", WHITE);
        c.action(
            nav.part(nav.w - 31., 0., 31., 29.),
            "probe:next",
            "",
            "›",
            WHITE,
        );
        c.label(
            nav.part(34., 0., nav.w - 68., 29.),
            &format!("{first:03} – {:03}", first + 15),
            12.,
            DIM,
        );
        let grid = rows.take(if narrow { 112. } else { 66. });
        let cols = if narrow { 8 } else { 16 };
        let step = (grid.w + 3.) / cols as f32;
        let h = if narrow { 54. } else { 66. };
        for i in 0..16 {
            let a = first + i;
            let q = grid.part(
                (i % cols) as f32 * step,
                (i / cols) as f32 * (h + 4.),
                step - 3.,
                h,
            );
            let reading = self
                .rig
                .channels
                .get(a - 1)
                .filter(|_| self.rig.channel_universe == Some(universe));
            let marked = (start..=end).contains(&a);
            let overridden = active
                .is_some_and(|t| t.universe == universe && t.channels.contains_key(&(a as u16)));
            let color = if overridden { GOLD } else { BLUE };
            c.outline(
                q,
                4.,
                if q.has(c.at) { HOVER } else { BG },
                if marked { MINT } else { EDGE },
            );
            if let Some(v) = reading {
                let height = (q.h - 9.) * (*v as f32 / 255.) + 2.;
                c.fill(q.part(3., q.h - height - 3., q.w - 6., height), 1.5, color);
            }
            if marked {
                let y = (q.h - 9.) * (1. - byte as f32 / 255.) + 3.;
                c.fill(q.part(1., y, q.w - 2., 2.), 1., MINT);
            }
            let desc = format!(
                "CH {a}   ·   {}",
                reading.map_or_else(|| "No capture".into(), |v| v.to_string())
            );
            c.hit(q, format!("probe:channel:{a}"), &desc);
            if q.has(c.at) {
                c.port_hint = Some(desc);
            }
        }
        let info = rows.take(19.);
        c.caption(
            info,
            &format!("CH {start:03} – {end:03}"),
            12.,
            if end > 512 { ROSE } else { MINT },
        );
        c.readout(info, &format!("{byte}"), 13., BLUE, false);
        let buttons = rows.take(35.);
        if end <= 512 {
            c.action(
                cell(buttons, 0, 2),
                "probe:send",
                "play",
                if active.is_some() {
                    "Retest 5s"
                } else {
                    "Test 5s"
                },
                MINT,
            );
        } else {
            c.caption(cell(buttons, 0, 2), "Past 512", 12., ROSE);
        }
        c.action(
            cell(buttons, 1, 2),
            "release",
            "x",
            "Release",
            if active.is_some() { GOLD } else { WHITE },
        );
        let preset = rows.take(28.);
        for (i, k) in [0, 64, 128, 192, 255].iter().enumerate() {
            c.btn(
                cell(preset, i, 5),
                format!("probe:byte:{k}"),
                &k.to_string(),
                *k == byte,
            );
        }
        let mut field = |q, k: &str| self.value_row(c, q, &format!("probe:{k}"), k, cfg[k].clone());
        field(rows.take(50.), "Byte");
        let pair = rows.take(50.);
        field(cell(pair, 0, 2), "Start");
        field(cell(pair, 1, 2), "Count");
        field(rows.take(50.), "Universe");
        c.action(
            rows.take(30.),
            "probe:fixture",
            "lamp-ceiling",
            "Use fixture address",
            WHITE,
        );
        if let Some(t) = active {
            c.section(
                rows.take(23.),
                "activity",
                "Active test",
                &format!("U{}", t.universe),
            );
            for (a, b) in &t.channels {
                let q = rows.take(19.);
                c.caption(q, &format!("CH {a:03}"), 12., WHITE);
                c.readout(q, &b.to_string(), 12., GOLD, false);
                c.meter(q.part(68., 7., q.w - 103., 5.), *b as f32 / 255., GOLD);
            }
        }
        c.action(
            rows.take(30.),
            "field:lease",
            "code-xml",
            "Advanced JSON",
            DIM,
        );
        rows.y + 12.
    }
    pub fn event_read(&self, k: &str) -> Value {
        self.tools.event[k].clone()
    }
    pub fn event_range(&self, k: &str) -> [f64; 2] {
        match k {
            "Index" => [0., 65535.],
            "X" | "Y" | "Z" => [-12., 12.],
            _ => [0., 1.],
        }
    }
    pub fn event_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        let old = self.tools.event.get(k).ok_or("Unknown event field")?;
        if old.is_number() {
            let value = number(&v, self.event_range(k))?;
            self.tools.event[k] = if k == "Index" {
                json!(value.round() as u64)
            } else {
                json!(value)
            };
        } else {
            let text = v.as_str().ok_or("Enter text")?.trim();
            if k == "Color" {
                scenic::color(text)?;
            }
            self.tools.event[k] = json!(text);
        }
        Ok(())
    }
    fn event_payload(&self, release: bool) -> Result<Value, String> {
        let d = &self.tools.event;
        let index = &d["Index"];
        let v = &d["Value"];
        let color = || scenic::color(d["Color"].as_str().unwrap_or_default());
        let payload = match self.tools.mode {
            0 => json!({"type":"controller","index":index,"value":v}),
            1 => json!({"type":"pad","index":index,"pressed":!release}),
            2 => {
                let keys = if release {
                    vec![]
                } else {
                    d["Keys"]
                        .as_str()
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect()
                };
                json!({"type":"keyboard","keys":keys})
            }
            3 => json!({"type":"value","name":d["Name"],"value":v}),
            4 => json!({"type":"osc","address":d["Address"],"arguments":[v]}),
            5 => json!({"type":"selection","fixtures":if release{vec![]}else{self.targets()}}),
            6 => json!({"type":"color","slot":index,"color":color()?}),
            7 => json!({"type":"primary","color":color()?}),
            8 => {
                json!({"type":"position_takeover","name":d["Name"],"owner":"atelier","position":if release{Value::Null}else{json!([d["X"],d["Y"],d["Z"]])}})
            }
            _ => return Err("Choose a source".into()),
        };
        let mut event: schema_rs::inputs::Event =
            serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
        event.prepare()?;
        Ok(payload)
    }
    pub fn event_action(&mut self, k: &str) -> Result<(), String> {
        if let Some(x) = k.strip_prefix("mode:") {
            self.tools.mode = x
                .parse::<usize>()
                .ok()
                .filter(|&i| i < MODES.len())
                .ok_or("Unknown source")?;
        } else if let Some(x) = k.strip_prefix("color:") {
            self.event_write("Color", json!(format!("#{x}")))?;
        } else if let Some(x) = k.strip_prefix("value:") {
            self.event_write(
                "Value",
                json!(x.parse::<f64>().map_err(|_| "Enter a level")? / 100.),
            )?;
        } else if matches!(k, "send" | "release") {
            let event = self.event_payload(k == "release")?;
            if self.tools.mode == 0 && self.tools.event["Index"] == 0 {
                self.test_level =
                    Some((self.tools.event["Value"].as_f64().unwrap() * 100.).round() as u8);
            }
            self.tools.last = event.to_string();
            self.signal(event);
            self.say(format!("{} · local event sent", MODES[self.tools.mode]));
        } else {
            return Err("Unknown input action".into());
        }
        Ok(())
    }
    pub fn event_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let mut rows = Rows::new(r, offset);
        let mode = self.tools.mode;
        c.section(rows.take(24.), "paddles", "Local input", self.output_state().label());
        let cols = if r.w < 260. { 2 } else { 3 };
        for (i, modes) in MODES.chunks(cols).enumerate() {
            let q = rows.take(30.);
            for (j, label) in modes.iter().enumerate() {
                let index = i * cols + j;
                c.btn(
                    cell(q, j, cols),
                    format!("event:mode:{index}"),
                    label,
                    mode == index,
                );
            }
        }
        let icon = [
            "sliders-horizontal",
            "paddles",
            "commands",
            "activity",
            "audio-waveform",
            "lamp-ceiling",
            "palette",
            "palette",
            "axis-3d",
        ][mode];
        c.section(
            rows.take(26.),
            icon,
            MODES[mode],
            if mode == 8 { "2 s" } else { "" },
        );
        let fields: &[&str] = match mode {
            0 => &["Index", "Value"],
            1 => &["Index"],
            2 => &["Keys"],
            3 => &["Name", "Value"],
            4 => &["Address", "Value"],
            6 => &["Index", "Color"],
            7 => &["Color"],
            8 => &["Name", "X", "Y", "Z"],
            _ => &[],
        };
        for &k in fields {
            let v = self.event_read(k);
            self.value_row(
                c,
                rows.take(if v.is_number() { 50. } else { 29. }),
                &format!("event:{k}"),
                if mode == 6 && k == "Index" { "Slot" } else { k },
                v,
            );
        }
        if matches!(mode, 0 | 3 | 4) {
            let q = rows.take(30.);
            for (i, level) in [0, 25, 50, 75, 100].into_iter().enumerate() {
                c.btn(
                    cell(q, i, 5),
                    format!("event:value:{level}"),
                    &format!("{level}%"),
                    self.tools.event["Value"] == level as f64 / 100.,
                );
            }
        }
        if mode == 2 {
            c.caption(rows.take(23.), "Separate keys with spaces", 12., DIM);
        }
        if mode == 5 {
            let ids = self.targets();
            c.caption(
                rows.take(28.),
                &format!("{} selected   ·   {}", ids.len(), ids.join(", ")),
                13.,
                BLUE,
            );
        }
        if mode == 6 || mode == 7 {
            let q = rows.take(33.);
            for (i, col) in [
                0xff6259, 0xffb347, 0x72dec2, 0x57a9ff, 0x9454ff, 0xff60b8, 0xffffff,
            ]
            .into_iter()
            .enumerate()
            {
                let b = cell(q, i, 7);
                c.fill(b, 5., col);
                if self.tools.event["Color"] == format!("#{col:06x}") {
                    c.icon(b.center() - P::splat(7.), "check", 14., BG);
                }
                c.hit(
                    b,
                    format!("event:color:{col:06x}"),
                    format!("Color #{col:06x}"),
                );
            }
        }
        let q = rows.take(38.);
        let release = matches!(mode, 1 | 2 | 5 | 8);
        c.action(
            if release { cell(q, 0, 2) } else { q },
            "event:send",
            "play",
            if release { "Send" } else { "Send event" },
            MINT,
        );
        if release {
            c.action(cell(q, 1, 2), "event:release", "x", "Release", WHITE);
        }
        if !self.tools.last.is_empty() {
            c.section(rows.take(22.), "activity", "Last sent", "");
            let chars = self.tools.last.chars().collect::<Vec<_>>();
            for line in chars.chunks(((r.w - 26.) / 8.).max(1.) as usize).take(4) {
                c.caption(rows.take(15.), &line.iter().collect::<String>(), 11.5, BLUE);
            }
        }
        c.action(
            rows.take(30.),
            "field:input",
            "code-xml",
            "Advanced JSON",
            DIM,
        );
        rows.y + 12.
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channel_range_uses_real_capture_and_releases() {
        let mut s = Studio::new();
        s.probe_write("Start", json!(511)).unwrap();
        s.probe_write("Count", json!(3)).unwrap();
        assert!(s.probe_event().is_err());
        s.probe_write("Count", json!(2)).unwrap();
        s.probe_write("Byte", json!(127)).unwrap();
        let mut mixer = Mixer::new(seed());
        let active = mixer.frame(
            Some(Job {
                ops: vec![s.probe_event().unwrap()],
                ..Default::default()
            }),
            0.,
        );
        assert_eq!(&active.channels[510..], &[127, 127]);
        assert!(active.test.is_some());
        let release = json!({"type":"channel_test","universe":0,"owner":"atelier","channels":{}});
        assert!(
            mixer
                .frame(
                    Some(Job {
                        ops: vec![release],
                        ..Default::default()
                    }),
                    0.
                )
                .test
                .is_none()
        );
    }
    #[test]
    fn input_presets_match_engine_events() {
        let mut s = Studio::new();
        let mut mixer = Mixer::new(seed());
        for i in 0..MODES.len() {
            s.event_action(&format!("mode:{i}")).unwrap();
            let frame = mixer.frame(
                Some(Job {
                    ops: vec![s.event_payload(false).unwrap()],
                    ..Default::default()
                }),
                0.,
            );
            assert!(frame.message.is_empty(), "{}", frame.message);
        }
        assert!(s.undo.is_empty());
    }
}
