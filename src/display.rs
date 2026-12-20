//! Layout uses logical units. Quality affects the backing textures only.
use crate::*;

const PERCENT: [u16; 12] = [40, 50, 60, 70, 80, 90, 100, 110, 125, 150, 175, 200];
const QUALITY: [&str; 3] = ["Automatic", "Full resolution", "Economy"];
const KEY: &str = "display-v1";

#[derive(Serialize)]
pub struct Display {
    pub percent: u16, // zero fits the desktop layout
    pub quality: usize,
    pub applied: f32,
    pub ink: f32,
    pub scene: f32,
    pub fps: f32,
    pub touch: bool,
    level: usize,
    #[serde(skip)]
    elapsed: f32,
    #[serde(skip)]
    frames: u32,
    #[serde(skip)]
    healthy: u32,
    #[serde(skip)]
    slow: u32,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            percent: 100,
            quality: 0,
            applied: 1.,
            ink: 1.,
            scene: 1.,
            fps: 0.,
            touch: false,
            level: 0,
            elapsed: 0.,
            frames: 0,
            healthy: 0,
            slow: 0,
        }
    }
}

impl Display {
    pub fn load() -> Self {
        let mut d = Self::default();
        if let Some((p, q)) =
            store(KEY, None).and_then(|v| serde_json::from_str::<(u16, usize)>(&v).ok())
        {
            if (p == 0 || PERCENT.contains(&p)) && q < QUALITY.len() {
                d.percent = p;
                d.quality = q;
            }
        }
        d
    }

    fn cadence(&mut self, dt: f32) {
        if !(0.0001..0.5).contains(&dt) {
            self.frames = 0;
            self.elapsed = 0.;
            self.healthy = 0;
            self.slow = 0;
            return;
        }
        self.elapsed += dt;
        self.frames += 1;
        if self.elapsed < 0.8 {
            return;
        }
        self.fps = self.frames as f32 / self.elapsed;
        self.frames = 0;
        self.elapsed = 0.;
        if self.quality != 0 {
            return;
        }
        // A single cold shader compilation or resize should not blur the UI.
        // Reduce the multisampled Stage first, then require two slow windows
        // for each UI reduction. Allow an immediate step for severe stalls.
        if self.fps < 43. {
            self.healthy = 0;
            self.slow += 1;
            if self.level == 0 || self.slow >= 2 || self.fps < 25. {
                self.level = (self.level + 1).min(3);
                self.slow = 0;
            }
        } else if self.fps > 55. {
            self.slow = 0;
            self.healthy += 1;
            if self.healthy >= 4 || (self.fps >= 75. && self.healthy >= 2) {
                self.level = self.level.saturating_sub(1);
                self.healthy = 0;
            }
        } else {
            self.healthy = 0;
            self.slow = 0;
        }
    }

    pub fn update(&mut self, phys: P, dpi: f32, dt: f32) -> f32 {
        self.cadence(dt);
        let logical = phys / dpi;
        let requested = if self.percent == 0 {
            (logical.x / 1100.).min(logical.y / 700.).min(1.)
        } else {
            self.percent as f32 / 100.
        };
        self.applied = requested.min(logical.x / 320.).min(logical.y / 268.);
        let level = match self.quality {
            1 => 0,
            2 => 3,
            _ => self.level,
        };
        // Desktop browsers can report touch support on ultrawide monitors.
        // Apply the phone pixel budget only under load or in Economy, never
        // as a ceiling on initial quality or recovery. Keep hit testing fixed.
        let cap = if self.touch && level >= 2 {
            let budget = (1.8 / dpi)
                .min((1_800_000. / (phys.x * phys.y)).sqrt())
                .min(1.);
            if level == 2 {
                (1. + budget) * 0.5
            } else {
                budget
            }
        } else {
            1.
        };
        self.ink = (cap * [1., 1., 0.84, 0.7][level]).max((0.8 / dpi).min(0.8));
        self.scene = (cap * [1., 0.75, 0.55, 0.4][level]).max(0.25);
        self.applied * dpi
    }
}

impl Studio {
    pub fn display_action(&mut self, action: &str) {
        let d = &mut self.display;
        match action {
            "" => {
                let mut menu = vec![
                    (
                        "display:scale".into(),
                        format!("UI scale   ·   {:.0}%", d.applied * 100.),
                    ),
                    ("display:0".into(), "Fit desktop".into()),
                    ("display:100".into(), "Reset to 100%".into()),
                ];
                for (i, label) in QUALITY.iter().enumerate() {
                    menu.push((format!("display:q{i}"), format!("Quality   ·   {label}")));
                }
                self.menu(menu);
                return;
            }
            "scale" => {
                self.menu(
                    PERCENT
                        .iter()
                        .map(|p| (format!("display:{p}"), format!("{p}%")))
                        .collect(),
                );
                return;
            }
            "up" | "down" => {
                let p = (d.applied * 100.).round() as u16;
                d.percent = if action == "up" {
                    PERCENT.into_iter().find(|v| *v > p).unwrap_or(200)
                } else {
                    PERCENT.into_iter().rev().find(|v| *v < p).unwrap_or(40)
                };
            }
            _ if action.starts_with('q') => {
                let Ok(q) = action[1..].parse::<usize>() else {
                    return;
                };
                if q >= QUALITY.len() {
                    return;
                }
                d.quality = q;
                d.level = 0;
                d.cadence(0.);
            }
            _ => {
                let Ok(p) = action.parse::<u16>() else { return };
                if p != 0 && !PERCENT.contains(&p) {
                    return;
                }
                d.percent = p;
            }
        }
        let value = serde_json::to_string(&(d.percent, d.quality)).unwrap();
        store(KEY, Some(&value));
        let saved = store(KEY, None).as_deref() == Some(&value);
        let label = if d.percent == 0 {
            "Fit desktop".to_string()
        } else {
            format!("UI scale {}%", d.percent)
        };
        let summary = format!("{label}  ·  {}", QUALITY[d.quality]);
        if saved {
            self.say(summary)
        } else {
            self.say("Display settings apply to this session only")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_changes_never_move_hits_and_recover_with_headroom() {
        let mut d = Display {
            touch: true,
            percent: 80,
            ..Default::default()
        };
        let phys = p(2500., 1800.);
        let scale = d.update(phys, 2.5, 0.);
        let start = d.ink;
        assert_eq!((start, d.scene), (1., 1.));
        for _ in 0..60 {
            assert_eq!(d.update(phys, 2.5, 0.06), scale);
        }
        assert!(d.ink < start && d.scene < d.ink);
        for _ in 0..750 {
            d.update(phys, 2.5, 1. / 60.);
        }
        assert_eq!(d.ink, start);
        d.quality = 1;
        assert_eq!(d.update(phys, 2.5, 0.), scale);
        assert_eq!(d.ink, 1.);
    }
    #[test]
    fn touch_capable_ultrawide_starts_and_returns_to_native_pixels() {
        let mut d = Display {
            touch: true,
            ..Default::default()
        };
        let size = p(3240., 1370.);
        for _ in 0..240 {
            assert_eq!(d.update(size, 1.25, 1. / 100.), 1.25);
            assert_eq!((d.ink, d.scene), (1., 1.));
        }
        d.update(size, 1.25, 0.);
        for _ in 0..60 {
            d.update(size, 1.25, 1. / 30.);
        }
        assert_eq!(d.ink, 1.);
        assert!(d.scene < 1.);
        for _ in 0..90 {
            d.update(size, 1.25, 1. / 30.);
        }
        assert!(d.ink < 1.);
        for _ in 0..640 {
            d.update(size, 1.25, 1. / 100.);
        }
        assert_eq!((d.ink, d.scene), (1., 1.));
    }
    #[test]
    fn explicit_quality_stays_fixed_regardless_of_frame_time() {
        for quality in [1, 2] {
            let mut d = Display {
                touch: true,
                quality,
                ..Default::default()
            };
            let size = p(1440., 3200.);
            d.update(size, 3., 0.);
            let initial = (d.ink, d.scene);
            if quality == 1 {
                assert_eq!(initial, (1., 1.));
            } else {
                assert!(d.ink < 0.5 && d.scene < d.ink);
            }
            for dt in [0.06, 0.01] {
                for _ in 0..600 {
                    d.update(size, 3., dt);
                    assert_eq!((d.ink, d.scene), initial);
                }
            }
        }
    }
    #[test]
    fn scale_respects_small_screens_and_fit_works_in_both_orientations() {
        for size in [p(390., 844.), p(844., 390.), p(1000., 720.)] {
            let mut d = Display::default();
            d.percent = 200;
            let scale = d.update(size * 3., 3., 0.);
            assert!((size * 3. / scale).cmpge(p(319.99, 267.99)).all());
            d.percent = 0;
            let scale = d.update(size * 3., 3., 0.);
            assert!(!crate::phone::compact(size * 3. / scale));
        }
    }
}
