//! Relative encoder and logical traversal. No widget, renderer or engine dependencies.
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// A host maps its command IDs or controller bindings into these intents.
/// No assumptions about focus rectangles, devices, or document structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Parent,
    Child,
    Across(Direction),
    Source(Direction),
    Layer(Direction),
    Parameter(Direction),
    Adjust(Direction),
    Fine,
    Confirm,
    Cancel,
}
impl Intent {
    pub fn parse(action: &str) -> Option<Self> {
        use Direction::*;
        use Intent::*;
        Some(match action {
            "parent" => Parent,
            "child" => Child,
            "left" => Across(Previous),
            "right" => Across(Next),
            "prev-fixture" => Source(Previous),
            "next-fixture" => Source(Next),
            "prev-layer" => Layer(Previous),
            "next-layer" => Layer(Next),
            "prev" => Parameter(Previous),
            "next" => Parameter(Next),
            "minus" => Adjust(Previous),
            "plus" => Adjust(Next),
            "fine" => Fine,
            "exact" | "turn" => Confirm,
            "close" => Cancel,
            _ => return None,
        })
    }
}

/// For cycling properties, or stopping at an edge of an ordered list.
pub fn step(index: usize, count: usize, direction: Direction, wrap: bool) -> Option<usize> {
    if count < 2 || index >= count {
        return None;
    }
    match direction {
        Direction::Next if index + 1 < count => Some(index + 1),
        Direction::Previous if index > 0 => Some(index - 1),
        Direction::Next if wrap => Some(0),
        Direction::Previous if wrap => Some(count - 1),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub quantum: f64,
}
impl Scale {
    pub fn valid(self) -> bool {
        self.min.is_finite()
            && self.max.is_finite()
            && (self.max - self.min).is_finite()
            && self.max > self.min
            && self.quantum.is_finite()
            && self.quantum > 0.
    }
    fn snap(self, x: f64) -> f64 {
        if x <= self.min || x >= self.max {
            return x.clamp(self.min, self.max);
        }
        let divisions = self.quantum.recip();
        ((x * divisions).round() / divisions).clamp(self.min, self.max)
    }
    pub fn nudge(self, x: f64, dir: Direction, fine: bool) -> f64 {
        let step = if fine {
            self.quantum
        } else {
            (self.max - self.min) / 100.0
        }
        .max(self.quantum);
        self.snap(if dir == Direction::Next {
            x + step
        } else {
            x - step
        })
    }
}

#[derive(Clone, Copy, Debug)]
enum Stroke {
    Ring(Option<f64>),
    Swipe(f64),
}
#[derive(Clone, Copy, Debug)]
pub struct Encoder {
    scale: Scale,
    stroke: Stroke,
    raw: f64,
    value: f64,
    fine: bool,
}
impl Encoder {
    /// The entire exposed side of a thumbwheel scrubs horizontally, including
    /// its outer edges. The full scale spans two widths, just like a center swipe.
    pub fn begin_swipe(scale: Scale, value: f64, fine: bool, [x, y]: [f64; 2]) -> Option<Self> {
        if !scale.valid() || !value.is_finite() || !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some(Self {
            scale,
            stroke: Stroke::Swipe(x),
            raw: value,
            value,
            fine,
        })
    }
    /// For continuous tread motion even when the property has discrete stops.
    pub fn fraction(&self) -> f64 {
        ((self.raw - self.scale.min) / (self.scale.max - self.scale.min)).clamp(0., 1.)
    }
    /// Points are relative to the centre, in radii, with +y down. The centre
    /// starts a linear scrub, so a gesture cannot change type halfway through.
    pub fn begin(scale: Scale, value: f64, fine: bool, [x, y]: [f64; 2]) -> Option<Self> {
        if !scale.valid() || !value.is_finite() || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let stroke = if x.hypot(y) >= 0.53 {
            Stroke::Ring(Some(y.atan2(x)))
        } else {
            Stroke::Swipe(x)
        };
        Some(Self {
            scale,
            stroke,
            fine,
            raw: value,
            value,
        })
    }
    pub fn update(&mut self, [x, y]: [f64; 2]) -> f64 {
        let radius = x.hypot(y);
        if !radius.is_finite() {
            return self.value;
        }
        let turns = match &mut self.stroke {
            Stroke::Swipe(prev) => (x - std::mem::replace(prev, x)) / 4.,
            Stroke::Ring(prev) => {
                if radius < 0.28 {
                    *prev = None;
                    return self.value;
                }
                let angle = y.atan2(x);
                let Some(old) = prev.replace(angle) else {
                    return self.value;
                };
                ((angle - old + PI).rem_euclid(TAU) - PI) / TAU
            }
        };
        if turns.abs() < 1e-10 {
            return self.value;
        }
        let gain = if self.fine { 0.1 } else { 1.0 };
        // Reduce sensitivity progressively beyond the rim. No jump when
        // changing radius, no accumulated overshoot at either hard stop.
        let reach = if matches!(self.stroke, Stroke::Ring(_)) {
            radius.clamp(1., 4.).powi(2)
        } else {
            1.
        };
        self.raw = (self.raw + turns * gain * (self.scale.max - self.scale.min) / reach)
            .clamp(self.scale.min, self.scale.max);
        self.value = self.scale.snap(self.raw);
        self.value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const S: Scale = Scale {
        min: 0.,
        max: 1.,
        quantum: 0.001,
    };
    #[test]
    fn side_wheel_edges_match_center_and_ignore_vertical_drift() {
        for x in [-0.99, 0., 0.99] {
            for (fine, expected) in [(false, 0.75), (true, 0.525)] {
                let mut d = Encoder::begin_swipe(S, 0.5, fine, [x, -0.3]).unwrap();
                assert_eq!(d.update([x, 1.]), 0.5);
                assert_eq!(d.update([x + 1., 0.3]), expected);
                assert_eq!(d.update([x, 0.]), 0.5);
            }
        }
    }
    #[test]
    fn seam_center_and_precision() {
        let mut d = Encoder::begin(S, 0.5, false, [-1., 0.01]).unwrap();
        assert_eq!(d.update([-1., -0.01]), 0.503);
        assert_eq!(d.update([0., 0.]), 0.503);
        assert_eq!(d.update([1., 0.]), 0.503);
        for (fine, expected) in [(false, 0.75), (true, 0.525)] {
            let mut d = Encoder::begin(S, 0.5, fine, [0., -1.]).unwrap();
            assert_eq!(d.update([1., 0.]), expected);
            assert_eq!(d.update([1., 0.]), expected);
            assert_eq!(d.update([0., -1.]), 0.5);
        }
        let mut d = Encoder::begin(S, 0.5, false, [0., -1.]).unwrap();
        assert_eq!(d.update([2., 0.]), 0.563);
    }
    #[test]
    fn no_jump_and_immediate_reverse() {
        let mut d = Encoder::begin(S, 0.56789, false, [0., 0.]).unwrap();
        assert_eq!(d.update([0., 0.]), 0.56789);
        assert_eq!(d.update([3., 0.]), 1.);
        assert_eq!(d.update([2., 0.]), 0.75);
        assert_eq!(d.update([f64::NAN, 0.]), 0.75);
        assert!(Encoder::begin(Scale { max: 0., ..S }, 0., false, [0.; 2]).is_none());
        assert_eq!(step(0, 3, Direction::Previous, true), Some(2));
        assert_eq!(step(0, 3, Direction::Previous, false), None);
        assert_eq!(step(0, 0, Direction::Next, true), None);
    }
}
