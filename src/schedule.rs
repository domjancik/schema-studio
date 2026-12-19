//! Daily dimming. The graph and start time use the schedule's local time.
//! Only authored changes go through edit/undo. Simulation belongs to the engine clock.
use crate::*;
use schema_rs::output_design::{DimmingTimeline, Point};

#[derive(Default)]
pub struct Schedule {
    selected: Option<u16>,
    start: Option<u16>,
    speed: Option<f64>,
}

fn hhmm(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn time(v: &Value) -> Result<u16, String> {
    let err = "Enter a time from 00:00 to 23:59";
    let (h, m) = v
        .as_str()
        .unwrap_or_default()
        .trim()
        .split_once(':')
        .ok_or(err)?;
    if !(1..=2).contains(&h.len())
        || m.len() != 2
        || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit())
    {
        return Err(err.into());
    }
    let h: u16 = h.parse().map_err(|_| err)?;
    let m: u16 = m.parse().map_err(|_| err)?;
    if h >= 24 || m >= 60 {
        return Err(err.into());
    }
    Ok(h * 60 + m)
}

fn offset(v: &Value) -> Result<i32, String> {
    let err = "Use signed HH:MM or minutes, within ±14 hours";
    let raw = v.as_str().unwrap_or_default().trim();
    let minutes = if raw.contains(':') {
        let absolute =
            time(&json!(raw.strip_prefix(['+', '-']).unwrap_or(raw))).map_err(|_| err)?;
        if raw.starts_with('-') {
            -(absolute as i64)
        } else {
            absolute as i64
        }
    } else {
        v.as_i64().or_else(|| raw.parse().ok()).ok_or(err)?
    };
    if !(-840..=840).contains(&minutes) {
        return Err(err.into());
    }
    Ok(minutes as i32)
}

fn utc(minute: u16, shift: i32) -> u32 {
    (minute as i32 - shift).rem_euclid(1440) as u32 * 60
}

// Authored levels should remain editable even with a zero master or disabled schedule.
fn curve(t: &DimmingTimeline) -> DimmingTimeline {
    let mut line = t.clone();
    line.master = 1.;
    line.enabled = true;
    line.points.sort_by_key(|p| p.minute);
    line
}

// Split the next nonempty interval, including the interval across midnight.
fn insertion(line: &DimmingTimeline, selected: usize) -> Result<Point, String> {
    let n = line.points.len();
    if n >= 96 {
        return Err("A schedule can contain up to 96 points".into());
    }
    for i in selected..selected + n {
        let a = line.points[i % n].minute;
        let b = line.points[(i + 1) % n].minute;
        let span = if b > a { b - a } else { 1440 + b - a };
        if span > 1 {
            let minute = (a + span / 2) % 1440;
            return Ok(Point {
                minute,
                level: line.level(utc(minute, line.utc_offset_minutes)),
            });
        }
    }
    Err("Missing schedule point".into())
}

impl Schedule {
    fn index(&self, line: &DimmingTimeline) -> usize {
        line.points
            .iter()
            .position(|p| Some(p.minute) == self.selected)
            .unwrap_or(0)
    }
    fn start(&self) -> u16 {
        self.start.unwrap_or(18 * 60)
    }
    fn speed(&self) -> f64 {
        self.speed.unwrap_or(60.)
    }
}

impl Studio {
    pub fn schedule_range(&self, k: &str) -> [f64; 2] {
        match k {
            "speed" => [0., 3600.],
            "offset" => [-840., 840.],
            _ => [0., 1.],
        }
    }

    pub fn schedule_read(&self, k: &str) -> Value {
        let t = &self.doc.project.dimming;
        match k {
            "time" | "level" => {
                let line = curve(t);
                let Some(p) = line.points.get(self.schedule.index(&line)) else {
                    return Value::Null;
                };
                if k == "time" {
                    json!(hhmm(p.minute))
                } else {
                    json!(p.level)
                }
            }
            "master" => json!(t.master),
            "enable" => json!(t.enabled),
            "offset" => json!(format!(
                "{}{}",
                if t.utc_offset_minutes < 0 { '-' } else { '+' },
                hhmm(t.utc_offset_minutes.unsigned_abs() as u16)
            )),
            "start" => json!(hhmm(self.schedule.start())),
            "speed" => json!(self.schedule.speed()),
            _ => Value::Null,
        }
    }

    pub fn schedule_write(&mut self, k: &str, v: Value) -> Result<(), String> {
        match k {
            "start" => self.schedule.start = Some(time(&v)?),
            "speed" => {
                let speed = v
                    .as_f64()
                    .filter(|s| (0.0..=3600.).contains(s))
                    .ok_or("Speed must be 0–3600×")?;
                if !self.preview {
                    self.schedule.speed = Some(speed);
                }
            }
            "offset" => {
                let minutes = offset(&v)?;
                self.edit("Schedule  ·  UTC offset", |d| {
                    d.project.dimming.utc_offset_minutes = minutes;
                    Ok(())
                })?;
            }
            "enable" => {
                let enabled = v.as_bool().ok_or("Expected an on or off state")?;
                self.edit(
                    if enabled {
                        "Schedule enabled"
                    } else {
                        "Schedule disabled"
                    },
                    |d| {
                        d.project.dimming.enabled = enabled;
                        Ok(())
                    },
                )?;
            }
            "level" | "time" => {
                let line = curve(&self.doc.project.dimming);
                let old = line
                    .points
                    .get(self.schedule.index(&line))
                    .ok_or("Select a point")?
                    .minute;
                let minute = if k == "time" { time(&v)? } else { old };
                if minute != old && line.points.iter().any(|p| p.minute == minute) {
                    return Err("A point already exists at that time".into());
                }
                self.edit(&format!("Schedule  ·  {}", hhmm(minute)), |d| {
                    let points = &mut d.project.dimming.points;
                    let p = points
                        .iter_mut()
                        .find(|p| p.minute == old)
                        .ok_or("Select a point")?;
                    if k == "level" {
                        p.level = v
                            .as_f64()
                            .filter(|x| (0.0..=1.).contains(x))
                            .ok_or("Enter a level from 0 to 1")?;
                    } else {
                        p.minute = minute;
                        points.sort_by_key(|p| p.minute);
                    }
                    Ok(())
                })?;
                if !self.preview {
                    self.schedule.selected = Some(minute);
                }
            }
            "master" => self.write("master", v)?,
            _ => return Err("Unknown schedule parameter".into()),
        }
        Ok(())
    }

    pub fn schedule_action(&mut self, k: &str) -> Result<(), String> {
        let line = curve(&self.doc.project.dimming);
        let i = self.schedule.index(&line);
        let n = line.points.len();
        if n == 0 {
            return Err("Missing schedule point".into());
        }
        match k {
            "enable" => self.schedule_write("enable", json!(!self.doc.project.dimming.enabled))?,
            "prev" => self.schedule.selected = Some(line.points[(i + n - 1) % n].minute),
            "next" => self.schedule.selected = Some(line.points[(i + 1) % n].minute),
            "add" => {
                let p = insertion(&line, i)?;
                let minute = p.minute;
                self.edit("Schedule  ·  Add point", |d| {
                    let points = &mut d.project.dimming.points;
                    points.push(p);
                    points.sort_by_key(|p| p.minute);
                    Ok(())
                })?;
                self.schedule.selected = Some(minute);
            }
            "remove" => {
                if n == 1 {
                    return Err("Keep at least one point".into());
                }
                self.edit("Schedule  ·  Remove point", |d| {
                    d.project
                        .dimming
                        .points
                        .retain(|p| p.minute != line.points[i].minute);
                    Ok(())
                })?;
                self.schedule.selected = Some(line.points[(i + 1) % n].minute);
            }
            "start" => self.begin(
                "day:start",
                "Simulation start (HH:MM)",
                hhmm(self.schedule.start()),
            ),
            "simulate" => self.signal(json!({
                "action":"simulate", "owner":"atelier",
                "seconds":utc(self.schedule.start(), line.utc_offset_minutes),
                "speed":self.schedule.speed()
            })),
            "renew" | "live" => self.signal(json!({"action":k,"owner":"atelier"})),
            _ => {
                let minute: u16 = k
                    .strip_prefix("pick:")
                    .and_then(|m| m.parse().ok())
                    .ok_or("Unknown point")?;
                if !line.points.iter().any(|p| p.minute == minute) {
                    return Err("Missing point".into());
                }
                self.schedule.selected = Some(minute);
            }
        }
        Ok(())
    }

    fn schedule_chart(&self, c: &mut Canvas, box_: Box2, line: &DimmingTimeline, selected: usize) {
        let enabled = self.doc.project.dimming.enabled;
        let status = &self.rig.day;
        let plot = box_.part(12., 11., box_.w - 24., box_.h - 34.);
        let pos = |minute: f32, level: f64| {
            plot.at() + p(plot.w * minute / 1440., plot.h * (1. - level as f32))
        };
        c.fill(box_, 6., BG);
        for i in 0..=4 {
            let x = pos(i as f32 * 360., 0.);
            c.line(x, x - p(0., plot.h), 1., EDGE);
            c.text(x + p(-7., 5.), format!("{:02}", i * 6), 11., DIM);
        }
        for level in [0., 0.5, 1.] {
            c.line(pos(0., level), pos(1440., level), 1., EDGE);
        }
        let midnight = line.level(utc(0, line.utc_offset_minutes));
        let mut path = vello::kurbo::BezPath::new();
        let xy = |point: P| (point.x as f64, point.y as f64);
        path.move_to(xy(pos(0., midnight)));
        for node in &line.points {
            path.line_to(xy(pos(node.minute as f32, node.level)));
        }
        path.line_to(xy(pos(1440., midnight)));
        let mut area = path.clone();
        area.line_to(xy(pos(1440., 0.)));
        area.line_to(xy(pos(0., 0.)));
        area.close_path();
        c.ops.push(Shape::Curve(
            Arc::new(area),
            if enabled { 0x163032 } else { BASE },
            0.,
        ));
        c.ops.push(Shape::Curve(
            Arc::new(path),
            if enabled { MINT } else { MUTED },
            2.,
        ));
        let local =
            (status.seconds as f32 / 60. + line.utc_offset_minutes as f32).rem_euclid(1440.);
        let tone = if status.simulating { GOLD } else { BLUE };
        c.line(pos(local, 0.), pos(local, 1.), 1.5, tone);
        if enabled {
            c.dot(pos(local, line.level(status.seconds)), 4., tone);
        }
        for (i, point) in line.points.iter().enumerate() {
            let center = pos(point.minute as f32, point.level);
            let hit = rect(center.x - 11., center.y - 11., 22., 22.);
            let hot = hit.has(c.at) && c.clips.last().is_none_or(|r| r.has(c.at));
            let label = format!("{}   ·   {:.1}%", hhmm(point.minute), point.level * 100.);
            if hot {
                c.port_hint = Some(label.clone());
            }
            c.dot(
                center,
                if i == selected || hot { 6. } else { 4. },
                if i == selected { MINT } else { WHITE },
            );
            c.dot(center, if i == selected || hot { 3.5 } else { 2. }, BG);
            c.hit(hit, format!("day:pick:{}", point.minute), label);
        }
    }

    pub fn schedule_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let mut y = 10. - offset;
        let w = r.w - 24.;
        macro_rules! row {
            ($h:expr) => {{
                let q = r.part(12., y, w, $h);
                y += $h;
                q
            }};
        }
        let t = &self.doc.project.dimming;
        let mut line = curve(t);
        let selected = self.schedule.index(&line);
        if let Some(drag) = self
            .drag
            .as_ref()
            .filter(|d| d.moved && d.key == "slider:day:level")
        {
            if let Some(point) = line.points.get_mut(selected) {
                point.level = drag.change;
            }
        }
        let Some(point) = line.points.get(selected) else {
            return y;
        };
        let status = &self.rig.day;
        let local = (status.seconds as i32 / 60 + t.utc_offset_minutes).rem_euclid(1440) as u16;
        let head = row!(36.);
        let button = if w >= 210. { 94. } else { 52. };
        c.action(
            head.part(0., 0., button, 30.),
            "day:enable",
            "power",
            match (w >= 210., t.enabled) {
                (true, true) => "Curve on",
                (true, false) => "Curve off",
                (false, true) => "On",
                (false, false) => "Off",
            },
            if t.enabled { MINT } else { WHITE },
        );
        let clock = if status.simulating { "Sim" } else { "Local" };
        let prefix = if w >= 240. {
            format!("{clock}   ")
        } else {
            String::new()
        };
        c.right(
            head.part(button + 4., 0., w - button - 4., 30.),
            &format!("{prefix}{}   {:.0}%", hhmm(local), status.level * 100.),
            12.,
            if status.simulating { GOLD } else { BLUE },
        );
        self.schedule_chart(c, row!(92.), &line, selected);
        y += 6.;

        let count = line.points.len();
        let heading = row!(34.);
        let actions = if w >= 318. { 84. } else { 30. };
        let begin = w - actions * 2. - 6.;
        let title = if w >= 195. {
            format!("Point {} / {count}", selected + 1)
        } else {
            format!("{} / {count}", selected + 1)
        };
        c.section(
            heading.part(0., 0., begin - 6., 28.),
            "circle-dot",
            &title,
            "",
        );
        for (i, (key, icon, text, tone, disabled)) in [
            ("day:add", "plus", "Add", MINT, count >= 96),
            ("day:remove", "minus", "Remove", ROSE, count <= 1),
        ]
        .into_iter()
        .enumerate()
        {
            let target = heading.part(begin + (actions + 6.) * i as f32, 0., actions, 28.);
            if disabled {
                c.icon(target.center() - P::splat(7.5), icon, 15., MUTED);
            } else {
                c.action(target, key, icon, text, tone);
            }
        }
        let q = row!(36.);
        let side = if w >= 292. { 86. } else { 30. };
        for (x, dir, key, text) in [
            (0., -1., "day:prev", "Previous"),
            (w - side, 1., "day:next", "Next"),
        ] {
            let target = q.part(x, 0., side, 30.);
            if side > 30. {
                c.action(target, key, "", text, WHITE);
            } else {
                let m = target.center();
                c.outline(target, 6., if target.has(c.at) { HOVER } else { BG }, EDGE);
                for h in [-5., 5.] {
                    c.line(m + p(-2.5 * dir, h), m + p(2.5 * dir, 0.), 1.5, DIM);
                }
                c.hit(target, key, text);
            }
        }
        c.action(
            q.part(side + 6., 0., w - 2. * side - 12., 30.),
            "field:day:time",
            "pencil",
            &hhmm(point.minute),
            BLUE,
        );
        let wide = w >= 312.;
        let cw = (w - 6.) * 0.5;
        let q = row!(56.);
        self.value_row(
            c,
            q.part(0., 0., if wide { cw } else { w }, 56.),
            "day:level",
            "Point level",
            json!(point.level),
        );
        let master = if wide {
            q.part(cw + 6., 0., cw, 56.)
        } else {
            row!(56.)
        };
        self.value_row(c, master, "day:master", "Master", json!(t.master));
        self.value_row(
            c,
            row!(34.),
            "day:offset",
            if wide {
                "UTC offset (HH:MM)"
            } else {
                "UTC offset"
            },
            self.schedule_read("offset"),
        );

        let info = if status.simulating {
            format!("{:.0}×   {:.0}s", status.speed, status.expires_in.ceil())
        } else {
            "15s".into()
        };
        c.section(
            row!(28.),
            "play",
            if w < 186. { "Clock" } else { "Simulation" },
            &info,
        );
        let q = row!(if wide { 34. } else { 52. });
        for (i, (label, key, text)) in [
            ("Start", "field:day:start", hhmm(self.schedule.start())),
            (
                "Speed ×",
                "field:day:speed",
                block::compact_number(self.schedule.speed()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let pair = q.part(i as f32 * (cw + 6.), 0., cw, q.h);
            let (title, field) = if wide {
                (
                    pair.part(0., 0., cw * 0.46 - 4., 27.),
                    pair.part(cw * 0.46, 0., cw * 0.54, 27.),
                )
            } else {
                (pair.part(0., 0., cw, 18.), pair.part(0., 19., cw, 27.))
            };
            c.caption(title, label, 12.7, WHITE);
            c.action(field, key, "", &text, BLUE);
            if let Some(hit) = c.hits.last_mut().filter(|h| h.key == key) {
                hit.label = format!("{label}  ·  {text}");
            }
        }
        let q = row!(36.);
        let n = if status.simulating { 3. } else { 2. };
        let step = (w + 6.) / n;
        c.action(
            q.part(0., 0., step - 6., 30.),
            "day:simulate",
            "play",
            "Simulate",
            if status.simulating { GOLD } else { MINT },
        );
        if status.simulating {
            c.action(
                q.part(step, 0., step - 6., 30.),
                "day:renew",
                "plus",
                "Renew",
                WHITE,
            );
        }
        c.action(
            q.part(w - step + 6., 0., step - 6., 30.),
            "day:live",
            "rotate-ccw",
            "Live",
            WHITE,
        );
        c.section(row!(28.), "code-xml", "Advanced", "JSON");
        let q = row!(36.);
        c.action(
            q.part(0., 0., cw, 30.),
            "field:schedule",
            "code-xml",
            "Schedule",
            WHITE,
        );
        c.action(
            q.part(cw + 6., 0., cw, 30.),
            "field:clock",
            "code-xml",
            "Clock",
            WHITE,
        );
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_split_preserves_the_overnight_shape() {
        let mut line = curve(&DimmingTimeline::default());
        line.utc_offset_minutes = 330;
        let point = insertion(&line, 1).unwrap();
        assert_eq!(point.minute, 120);
        assert_eq!(utc(point.minute, 330), 20 * 3600 + 30 * 60);
        let mut next = line.clone();
        next.points.push(point);
        for second in (0..86400).step_by(157) {
            assert!((next.level(second) - line.level(second)).abs() < 1e-10);
        }
        line.points.truncate(1);
        assert_eq!(insertion(&line, 0).unwrap().level, line.points[0].level);
        line.points = (0..96).map(|minute| Point { minute, level: 1. }).collect();
        assert!(insertion(&line, 0).is_err());
    }

    #[test]
    fn local_times_offsets_and_speeds_are_bounded() {
        assert_eq!(time(&json!("23:59")).unwrap(), 1439);
        for bad in ["24:00", "23:60", "-1:22", "7:0"] {
            assert!(time(&json!(bad)).is_err());
        }
        assert_eq!(offset(&json!("+05:45")).unwrap(), 345);
        assert_eq!(offset(&json!("-14:00")).unwrap(), -840);
        assert_eq!(offset(&json!(840)).unwrap(), 840);
        assert!(offset(&json!("+14:01")).is_err());
        let mut s = Studio::new();
        let old = s.doc.project.dimming.clone();
        s.schedule_write("start", json!("00:00")).unwrap();
        s.schedule_write("speed", json!(0)).unwrap();
        assert!(s.schedule_write("speed", json!(3601)).is_err());
        assert_eq!(s.schedule_read("speed"), json!(0.0));
        assert_eq!(s.doc.project.dimming, old);
        assert!(s.undo.is_empty());
    }

    #[test]
    fn point_edits_validate_and_undo_with_the_document() {
        let mut s = Studio::new();
        s.doc.project.dimming = DimmingTimeline::default();
        s.schedule_action("enable").unwrap();
        s.schedule_action("pick:1200").unwrap();
        s.schedule_action("add").unwrap();
        assert_eq!(s.schedule_read("time"), "02:00");
        assert!(s.schedule_write("time", json!("08:00")).is_err());
        assert!(s.schedule_write("level", json!(1.1)).is_err());
        assert_eq!(s.undo.len(), 2);
        s.schedule_write("time", json!("23:42")).unwrap();
        s.schedule_write("level", json!(0.43)).unwrap();
        let before = s.doc.project.dimming.clone();
        assert_eq!(before.points[2].level, 0.43);
        s.schedule_action("remove").unwrap();
        s.history_step(false);
        assert_eq!(s.doc.project.dimming, before);
        s.schedule_action("remove").unwrap();
        s.schedule_action("remove").unwrap();
        assert!(s.schedule_action("remove").is_err());
    }

    #[test]
    fn compact_schedule_targets_fit_and_scroll() {
        let s = Studio::new();
        for width in [168., 220., 310., 424., 450.] {
            let mut c = Canvas::default();
            let r = rect(50., 40., width, 800.);
            let end = s.schedule_panel(&mut c, r, 0.);
            assert_eq!(end - 90., s.schedule_panel(&mut Canvas::default(), r, 90.));
            if width >= 424. {
                assert!(
                    end + 8. <= 474.,
                    "Default floating panel should fit without scrolling"
                );
            }
            for key in [
                "day:enable",
                "day:add",
                "day:prev",
                "day:next",
                "field:day:time",
                "slider:day:level",
                "field:day:offset",
                "field:day:start",
                "field:day:speed",
                "day:simulate",
                "day:live",
                "field:clock",
                "field:schedule",
            ] {
                let target = c
                    .hits
                    .iter()
                    .find(|h| h.key == key)
                    .unwrap_or_else(|| panic!("Missing {key}"));
                assert!(target.r.x >= r.x && target.r.end().x <= r.end().x);
                if matches!(key, "day:simulate" | "day:live") {
                    assert!(target.r.end().y <= r.y + 474.);
                }
                assert_eq!(c.find(target.r.center()).unwrap().key, key);
            }
        }
    }
}
