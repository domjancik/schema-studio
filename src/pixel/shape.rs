//! Sessions retain the last settings. The only geometry is the engine’s ordered
//! array of fixture-local metre coordinates.
use super::*;
use schema_rs::output_patch::capacity;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Form {
    Strip,
    Matrix,
    Ring,
    Arc,
    Frame,
    Helix,
}
use Form::*;

pub(super) const FORMS: [(Form, &str); 6] = [
    (Strip, "Strip"),
    (Matrix, "Matrix"),
    (Ring, "Ring"),
    (Arc, "Arc"),
    (Frame, "Frame"),
    (Helix, "Helix"),
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub(super) enum Anchor {
    First,
    Center,
    Extend,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
pub(crate) struct Recipe {
    pub(super) form: Form,
    pub(super) anchor: Anchor,
    pub count: usize,
    pub cols: usize,
    pub rows: usize,
    pub spacing: f64,
    pub radius: f64,
    #[serde(default)]
    pub angle: f64,
    pub sweep: f64,
    pub turns: f64,
    pub rise: f64,
    pub axis: usize,
    pub plane: usize,
    pub snake: bool,
    pub flip: bool,
}
impl Default for Recipe {
    fn default() -> Self {
        Self {
            form: Strip,
            anchor: Anchor::First,
            count: 8,
            cols: 8,
            rows: 4,
            spacing: 0.1,
            radius: 0.4,
            angle: 0.,
            sweep: 180.,
            turns: 2.,
            rise: 1.,
            axis: 0,
            plane: 0,
            snake: true,
            flip: false,
        }
    }
}

impl Recipe {
    pub(crate) fn valid_settings(&self) -> bool {
        (1..=MAX_PIXELS).contains(&self.count)
            && (2..=512).contains(&self.cols)
            && (2..=512).contains(&self.rows)
            && self.axis < 3
            && self.plane < 3
            && self.spacing.abs() <= 100000.
            && self.rise.abs() <= 100000.
            && self.angle.abs() <= 360.
            && self.radius > 0.
            && self.radius <= 100000.
            && self.sweep > 0.
            && self.sweep <= 359.99
            && self.turns > 0.
            && self.turns <= 128.
    }
    pub(super) fn anchor(&self) -> Anchor {
        if self.form != Strip && self.anchor == Anchor::Extend {
            Anchor::First
        } else {
            self.anchor
        }
    }
    pub fn len(&self) -> usize {
        match self.form {
            Matrix => self.cols * self.rows,
            Frame => 2 * (self.cols + self.rows) - 4,
            _ => self.count,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        match self.form {
            Strip | Matrix | Frame if self.spacing == 0. => Err("Choose a nonzero pitch".into()),
            Ring if self.count < 3 => Err("A ring needs at least 3 LEDs".into()),
            Arc | Helix if self.count < 2 => Err("Use at least 2 LEDs".into()),
            Helix if self.rise == 0. => Err("Choose a nonzero rise".into()),
            _ => Ok(()),
        }
    }
    // Generate just the requested point, including for the bounded preview.
    fn local(&self, i: usize) -> [f64; 3] {
        let mut v = [0.; 3];
        let d = if self.flip { -1. } else { 1. };
        let n = self.len();
        if self.form == Strip {
            v[self.axis] = (i as f64 - (n - 1) as f64 / 2.) * self.spacing * d;
            return v;
        }
        let (a, b, _) = PLANES[self.plane];
        if matches!(self.form, Matrix | Frame) {
            let (w, h) = (self.cols - 1, self.rows - 1);
            let (x, y) = if self.form == Matrix {
                let (row, col) = (i / self.cols, i % self.cols);
                (
                    if self.snake && row % 2 == 1 {
                        w - col
                    } else {
                        col
                    },
                    row,
                )
            } else if i < w {
                (i, 0)
            } else if i < w + h {
                (w, i - w)
            } else if i < 2 * w + h {
                (2 * w + h - i, h)
            } else {
                (0, n - i)
            };
            v[a] = (x as f64 - w as f64 / 2.) * self.spacing * d;
            v[b] = (h as f64 / 2. - y as f64) * self.spacing;
        } else {
            let fraction = i as f64 / (n - 1).max(1) as f64;
            let angle = match self.form {
                Ring => i as f64 / n as f64 * std::f64::consts::TAU,
                Arc => (fraction - 0.5) * self.sweep.to_radians(),
                _ => fraction * self.turns * std::f64::consts::TAU,
            };
            v[a] = self.radius * angle.sin() * d;
            v[b] = self.radius * angle.cos();
            if self.form == Helix {
                v[3 - a - b] = (fraction - 0.5) * self.rise;
            }
        }
        if self.angle != 0. {
            let (s, c) = self.angle.to_radians().sin_cos();
            (v[a], v[b]) = (v[a] * c + v[b] * s, v[b] * c - v[a] * s);
        }
        v
    }
    pub fn point(&self, f: &Fixture, i: usize) -> [f64; 3] {
        let old = &f.pixel_positions;
        let p = self.local(i);
        match self.anchor() {
            Anchor::Center => p,
            Anchor::First => {
                let start = old.first().copied().unwrap_or_default();
                let first = self.local(0);
                std::array::from_fn(|a| start[a] + (p[a] - first[a]))
            }
            Anchor::Extend => {
                let mut tail = old.last().copied().unwrap_or_default();
                let d = if self.flip { -1. } else { 1. };
                tail[self.axis] += d * self.spacing * (i + usize::from(!old.is_empty())) as f64;
                tail
            }
        }
    }
    pub fn prefix(&self, f: &Fixture) -> usize {
        if self.anchor() == Anchor::Extend {
            f.pixel_positions.len()
        } else {
            0
        }
    }
    pub fn positions(&self, f: &Fixture) -> Result<Vec<[f64; 3]>, String> {
        self.validate()?;
        if self.len() + self.prefix(f) > MAX_PIXELS {
            return Err("Pixel limit reached".into());
        }
        let mut result = f.pixel_positions[..self.prefix(f)].to_vec();
        result.extend((0..self.len()).map(|i| self.point(f, i)));
        Ok(result)
    }
}

// Addresses are zero-based only inside this planner. Keep the same output
// destination, respect its packing, and never move another fixture.
#[derive(Debug)]
pub(crate) struct Patch {
    unpatched: bool,
    pub start: usize,
    pub capacity: usize,
    pub channels: usize,
    pub conflict: Option<String>,
}
impl Patch {
    pub fn first(&self) -> (u16, u16) {
        (
            (self.start / self.capacity) as u16,
            (self.start % self.capacity + 1) as u16,
        )
    }
    pub fn label(&self) -> String {
        if self.unpatched {
            return "No output".into();
        }
        self.range(self.start, self.channels)
    }
    pub fn range(&self, start: usize, channels: usize) -> String {
        let u = start / self.capacity;
        let a = start % self.capacity + 1;
        let last = start + channels - 1;
        let end = last % self.capacity + 1;
        let to = last / self.capacity;
        if channels == 1 {
            format!("U{u} · {a:03}")
        } else if to == u {
            format!("U{u} · {a:03}–{end:03}")
        } else {
            format!("U{u} · {a:03} → U{to} · {end:03}")
        }
    }
}

pub(crate) fn plan(p: &Project, f: &Fixture, count: usize) -> Result<Patch, String> {
    if count == 0 || count > MAX_PIXELS {
        return Err("Pixel count outside engine limits".into());
    }
    let unpatched = f.output == crate::map_add::NO_OUTPUT;
    let cap = if unpatched { 512 } else { capacity(p, f)? };
    if f.address == 0 || f.address as usize > cap || f.universe > 32767 {
        return Err(format!("Check universe 0–32767 and address 1–{cap}"));
    }
    let address = |x: &Fixture| x.universe as usize * cap + x.address as usize - 1;
    let original = address(f);
    let stride = match &f.dmx_model {
        Some(k) => p.dmx_models.get(k).ok_or("Unknown model")?.slots.len(),
        None => f.model.channels(),
    };
    let channels = stride * count;
    if channels == 0 {
        return Err("Model has no channels".into());
    }
    let mut total = channels;
    let mut ranges = Vec::new();
    for other in &p.fixtures {
        if other.id == f.id {
            continue;
        }
        let used = p.footprint(other)?;
        total += used;
        if !unpatched && used > 0 && other.output == f.output {
            ranges.push((address(other), address(other) + used, other.name.as_str()));
        }
    }
    if total > 262144 {
        return Err("Project exceeds 262144 channels".into());
    }
    ranges.sort_unstable();
    let limit = 32768 * cap;
    let mut collisions = ranges
        .iter()
        .filter(|&&(lo, hi, _)| original < hi && original + channels > lo);
    let first = collisions.next();
    let conflict = first
        .map(|r| r.2.to_owned())
        .or_else(|| (original + channels > limit).then(|| "Universe limit".into()));
    use crate::ui_core::Span;
    let occupied: Vec<_> = ranges
        .iter()
        .map(|&(a, b, _)| Span {
            start: a,
            len: b - a,
        })
        .collect();
    let find = |start| {
        Span {
            start,
            len: channels,
        }
        .available(&occupied, limit, None)
        .map(|s| s.start)
    };
    let start = find(original)
        .or_else(|| find(0))
        .ok_or("No space on this output")?;
    Ok(Patch {
        unpatched,
        start,
        capacity: cap,
        channels,
        conflict,
    })
}
