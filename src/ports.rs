//! The owner presents a raised input. The output of the Block above it
//! has a matching recess. The engine can carry several channels in one
//! bank, so the authored channel is a placement hint, never a type veto.
use crate::{Arc, BTreeMap, Box2, Canvas, Node, P, Shape, p, rect, scenic};
use std::sync::OnceLock;
use vello::kurbo::BezPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Value,
    Colors,
    Position,
    Rotation,
    Bank,
    Scene,
}
use Channel::*;
impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Value => "Value",
            Colors => "Colors",
            Position => "Position",
            Rotation => "Rotation",
            Bank => "Bank",
            Scene => "Scene",
        }
    }
    // Used by the live attribute readout only. Connections encode type by shape.
    pub fn color(self) -> u32 {
        match self {
            Value => 0x94c6fa,
            Colors => 0xf4a4ce,
            Position => 0xffba76,
            Rotation => 0xc0abff,
            Bank => 0x94d1ad,
            Scene => 0xd5be8f,
        }
    }
    // Number of bumps, radius and half length of the flat crown.
    fn key(self) -> (usize, f32, f32) {
        match self {
            Value => (1, 12., 0.),
            Colors => (2, 9., 0.),
            Position => (1, 9., 10.),
            Rotation => (2, 7., 4.),
            Bank => (1, 12., 6.),
            Scene => (3, 6., 0.),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Ports {
    pub input: Option<Channel>,
    pub output: Channel,
}
impl Ports {
    fn contract(b: &scenic::Behavior) -> Self {
        let key = b.key;
        let desc = |k: &str| b.info.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let output = match desc("output") {
            "Value and Colors" | "Value, Colors" => Bank,
            s if s.starts_with("Value") || s == "Retained Value" => Value,
            s if s.starts_with("Colors") => Colors,
            s if s.starts_with("Position") => Position,
            "Rotation" => Rotation,
            "Shared state"
            | "Typed spatial source"
            | "Deferred scene action"
            | "Light field declaration" => Scene,
            _ => Bank,
        };
        let input = match desc("inputs") {
            s if s.starts_with("Value") || s == "Optional Value progress" => Some(Value),
            s if s.starts_with("Colors")
                || s == "Row-major Colors"
                || s == "Optional ordered palette Colors" =>
            {
                Some(Colors)
            }
            s if s.starts_with("Automatic Position") => Some(Position),
            "Ordered input banks" | "Any supported channels" => Some(Bank),
            _ if key.starts_with("Combine.Value.")
                || key.starts_with("Modify.Value.")
                || key.starts_with("Convert.Value.") =>
            {
                Some(Value)
            }
            _ if key.starts_with("Combine.Color.") || key.starts_with("Modify.Color.") => {
                Some(Colors)
            }
            _ if ["Modify.", "Combine.", "Filter.", "Pick.", "Transition."]
                .iter()
                .any(|s| key.starts_with(s)) =>
            {
                Some(Bank)
            }
            _ => None,
        };
        Self { input, output }
    }
    pub fn get(key: &str) -> Self {
        static TABLE: OnceLock<BTreeMap<&'static str, Ports>> = OnceLock::new();
        TABLE
            .get_or_init(|| {
                scenic::catalog()
                    .iter()
                    .map(|b| (b.key, Self::contract(b)))
                    .collect()
            })
            .get(key)
            .copied()
            .unwrap_or(Self {
                input: None,
                output: Bank,
            })
    }
    pub fn for_node(n: &Node) -> Self {
        if n.bypassed {
            Self {
                input: Some(Bank),
                output: Bank,
            }
        } else {
            Self::get(&n.behavior)
        }
    }
    pub fn accepts(self, output: Channel) -> bool {
        self.input
            .is_none_or(|want| want == Bank || output == Bank || want == output)
    }
    pub fn mate(self, output: Channel) -> Channel {
        if output == Bank {
            return Bank;
        }
        match self.input {
            None | Some(Bank) => output,
            Some(k) => k,
        }
    }
    pub fn warning(self, source: Self) -> Option<String> {
        if self.accepts(source.output) {
            None
        } else {
            Some(format!(
                "{} output  /  Expects {}",
                source.output.name(),
                self.input?.name()
            ))
        }
    }
}

#[derive(Clone, Copy)]
pub struct Joint {
    pub at: P,
    pub channel: Channel,
    pub scale: f32,
}
impl Joint {
    pub fn on(r: Box2, channel: Channel) -> Self {
        Self {
            at: p(r.center().x, r.end().y),
            channel,
            // A minimum-size socket would cut through the signal on a
            // phone or when fitting a large inline driver tree.
            scale: (r.h / 90.).clamp(0.25, 1.3).min(r.h / 42.).min(r.w / 68.),
        }
    }
    fn shape(self, extra: f32) -> (BezPath, f32) {
        let (count, radius, flat) = self.channel.key();
        let unit = self.scale;
        let radius = radius * unit;
        let flat = flat * unit;
        let step = 2. * (radius + flat) + 10. * unit;
        let half = (count - 1) as f32 * step * 0.5 + radius + flat + extra;
        let r = radius + extra;
        let h = r * 0.55228475;
        let xy = |x: f32, y: f32| ((self.at.x + x) as f64, (self.at.y + y) as f64);
        let mut path = BezPath::new();
        path.move_to(xy(-half, 0.));
        for i in 0..count {
            let x = -half + r + i as f32 * step;
            if i > 0 {
                path.line_to(xy(x - r, 0.))
            }
            path.curve_to(xy(x - r, -h), xy(x - h, -r), xy(x, -r));
            let x = x + 2. * flat;
            if flat > 0. {
                path.line_to(xy(x, -r))
            }
            path.curve_to(xy(x + h, -r), xy(x + r, -h), xy(x + r, 0.));
        }
        (path, half)
    }
    pub fn clip_face(self, c: &mut Canvas, r: Box2) {
        let (mut path, _) = self.shape(1.8 * self.scale);
        let xy = |x: f32, y: f32| (x as f64, y as f64);
        path.line_to(xy(r.end().x + 1., self.at.y));
        path.line_to(xy(r.end().x + 1., r.y - 1.));
        path.line_to(xy(r.x - 1., r.y - 1.));
        path.line_to(xy(r.x - 1., self.at.y));
        path.close_path();
        c.ops.push(Shape::Cut(Arc::new(path)));
    }
    fn stroke(self, c: &mut Canvas, extra: f32, width: f32, color: u32) {
        let (path, _) = self.shape(extra * self.scale);
        c.ops
            .push(Shape::Curve(Arc::new(path), color, width * self.scale));
    }
    // The recessed edge belongs to the upper Block. Its raised mate
    // belongs to the receiver below, even when drawn at the same point.
    pub fn rim(self, c: &mut Canvas, selection: Option<u32>) {
        self.stroke(c, 2.1, 4.2, 0x0b1019);
        if let Some(tone) = selection {
            self.highlight(c, tone);
        } else {
            self.stroke(c, 3.65, 1.25, 0x58667b);
        }
    }
    pub fn highlight(self, c: &mut Canvas, tone: u32) {
        self.stroke(c, 3.65, 2., tone);
    }
    pub fn stud_bounds(self) -> Box2 {
        let (count, radius, flat) = self.channel.key();
        let half = (count as f32 * (radius + flat + 5.) - 5.) * self.scale;
        let rise = radius * self.scale;
        rect(
            self.at.x - half,
            self.at.y - rise,
            2. * half,
            rise + 1.75 * self.scale,
        )
    }
    pub fn stud(self, c: &mut Canvas, base: f32, selection: Option<u32>) {
        let (mut path, half) = self.shape(-0.7 * self.scale);
        let y = base.max(self.at.y) + 1.75 * self.scale;
        path.line_to(((self.at.x + half) as f64, y as f64));
        path.line_to(((self.at.x - half) as f64, y as f64));
        path.close_path();
        let (fill, edge, width) = match selection {
            Some(tone) => (crate::panel_kit::blend(0x1b2632, tone, 23), tone, 2.),
            None => (0x303c50, 0x8898b0, 1.4),
        };
        c.ops.push(Shape::Curve(Arc::new(path), fill, 0.));
        self.stroke(c, -1.2, width, edge);
    }
    pub fn miniature(c: &mut Canvas, pos: P, channel: Channel) {
        Self {
            at: pos,
            channel,
            scale: 0.49,
        }
        .stroke(c, 0., 3.4, crate::DIM);
    }
    pub fn hover(self, c: &mut Canvas, text: String) {
        let half = 28. * self.scale;
        if rect(
            self.at.x - half - 4.,
            self.at.y - 17. * self.scale,
            half * 2. + 8.,
            22. * self.scale,
        )
        .has(c.at)
        {
            c.port_hint = Some(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resting_joints_share_one_finish_across_all_shapes() {
        let mut reference = None;
        let mut profiles = std::collections::BTreeSet::new();
        for channel in [Value, Colors, Position, Rotation, Bank, Scene] {
            let mut c = Canvas::default();
            let at = p(100., 100.);
            let joint = Joint {
                at,
                channel,
                scale: 1.,
            };
            joint.stud(&mut c, at.y, None);
            joint.rim(&mut c, None);
            Joint::miniature(&mut c, at, channel);
            let finish = c
                .ops
                .iter()
                .filter_map(|op| {
                    if let Shape::Curve(_, tone, _) = op {
                        Some(*tone)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(finish.len(), 5);
            assert_eq!(&finish, reference.get_or_insert_with(|| finish.clone()));
            profiles.insert(joint.shape(0.).0.to_svg());
            joint.highlight(&mut c, crate::MINT);
            assert!(matches!(
                c.ops.last(),
                Some(Shape::Curve(_, crate::MINT, _))
            ));
        }
        assert_eq!(profiles.len(), 6);
    }
    #[test]
    fn each_side_of_a_joint_follows_its_own_selection() {
        for channel in [Value, Colors, Position, Rotation, Bank, Scene] {
            let joint = Joint::on(rect(0., 0., 220., 90.), channel);
            for tone in [crate::MINT, crate::LILAC, crate::GOLD, crate::BLUE] {
                for (upper, lower) in [(Some(tone), None), (None, Some(tone))] {
                    let mut c = Canvas::default();
                    joint.stud(&mut c, joint.at.y, lower);
                    joint.rim(&mut c, upper);
                    let colors: Vec<_> = c
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            Shape::Curve(_, color, _) => Some(*color),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(colors[0] == 0x303c50, lower.is_none());
                    assert_eq!(colors[1], lower.unwrap_or(0x8898b0));
                    assert_eq!(colors[2], 0x0b1019);
                    assert_eq!(colors[3], upper.unwrap_or(0x58667b));
                }
            }
        }
    }
    #[test]
    fn catalog_distinguishes_sources_converters_and_bank_inputs() {
        let osc = Ports::get("Create.Value.LFO");
        let color = Ports::get("Create.Color");
        let convert = Ports::get("Convert.Value.ToColor");
        let dim = Ports::get("Modify.Color.Dim");
        let mix = Ports::get("Combine.Multiply");
        assert_eq!(osc.input, None);
        assert_eq!(osc.output, Value);
        assert_eq!(convert.input, Some(Value));
        assert_eq!(convert.output, Colors);
        assert!(dim.warning(osc).is_some());
        assert!(dim.warning(color).is_none());
        assert!(dim.warning(convert).is_none());
        assert_eq!(mix.mate(Value), Value);
        assert_eq!(mix.mate(Colors), Colors);
        assert!(dim.accepts(Bank));
        assert_eq!(dim.mate(Bank), Bank);
        assert_eq!(Ports::get("Spatial.Axis").input, None);
        assert_eq!(Ports::get("Create.Position").output, Position);
        assert!(Ports::get("Extension.Unknown").accepts(Colors));
    }
}
