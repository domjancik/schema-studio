//! Stage data is decoded from the same post-patch capture the transport would use.
use crate::*;
use schema_rs::{
    model::{Fixture, FixtureModel, FixtureSnapshot, Snapshot},
    output_design::{ModelDefinition, Source},
    output_patch,
};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Light {
    pub id: String,
    pub position: V,
    pub turns: V,
    pub captured: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<u8>,
    pub rgb: Vec<[u8; 3]>,
    // Live input maps can override the authored map without changing the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<Vec<[f64; 3]>>,
}
fn decode(f: &Fixture, model: Option<&ModelDefinition>, bytes: &[u8]) -> [u8; 3] {
    let Some(model) = model else {
        return match f.model {
            FixtureModel::Dimmer => [bytes[0]; 3],
            FixtureModel::Rgb => [bytes[0], bytes[1], bytes[2]],
            FixtureModel::Rgbw => {
                [bytes[0], bytes[1], bytes[2]].map(|x| x.saturating_add(bytes[3]))
            }
        };
    };
    let mut rgb = [0u8; 3];
    let mut white = 0;
    let mut level = None;
    let mut color = false;
    for (slot, &value) in model.slots.iter().zip(bytes) {
        if slot.fine {
            continue;
        }
        match slot.source {
            Source::Red | Source::Green | Source::Blue => {
                color = true;
                let j = match slot.source {
                    Source::Red => 0,
                    Source::Green => 1,
                    _ => 2,
                };
                rgb[j] = rgb[j].max(value);
            }
            Source::White => {
                color = true;
                white = white.max(value);
            }
            Source::Value | Source::Lightness => level = Some(value),
            _ => {}
        }
    }
    // Color bytes already include the fixture and master gain.
    if color {
        rgb.map(|x| x.saturating_add(white))
    } else {
        [level.unwrap_or(0); 3]
    }
}
impl Light {
    pub fn read(
        project: &Project,
        s: &Snapshot,
        x: &FixtureSnapshot,
        authored: Option<&Fixture>,
    ) -> Self {
        let f = &x.fixture;
        let mut out = Self {
            id: f.id.clone(),
            position: V::from_array(x.result.position.unwrap_or(f.position).map(|a| a as f32)),
            turns: V::from_array(x.result.rotation.unwrap_or(f.rotation).map(|a| a as f32)),
            map: authored
                .filter(|a| a.pixel_positions != f.pixel_positions)
                .map(|_| f.pixel_positions.clone()),
            ..Default::default()
        };
        let Some(universes) = (if f.output.is_empty() {
            Some(&s.universes)
        } else {
            s.destination_universes.get(&f.output)
        }) else {
            return out;
        };
        let Ok(spans) = output_patch::spans(project, f) else {
            return out;
        };
        let model = f
            .dmx_model
            .as_ref()
            .and_then(|id| project.dmx_models.get(id));
        let stride = model.map_or(f.model.channels(), |m| m.slots.len());
        if stride == 0 || spans.is_empty() {
            return out;
        }
        let mut stream = vec![0; stride * f.pixel_positions.len()];
        for span in spans {
            let Some(src) = universes
                .get(&span.universe)
                .and_then(|u| u.get(span.start..span.start + span.length))
            else {
                return out;
            };
            stream[span.offset..span.offset + span.length].copy_from_slice(src);
        }
        out.captured = true;
        if s.blackout {
            stream.fill(0);
        }
        if f.model != FixtureModel::Rgb || model.is_some() {
            out.slots = stream.clone();
        }
        if !s.blackout {
            out.rgb = stream
                .chunks_exact(stride)
                .map(|pixel| decode(f, model, pixel))
                .collect();
        }
        out
    }
    pub fn color(&self, i: usize) -> V {
        self.rgb
            .get(i)
            .map_or(V::ZERO, |c| V::from_array(c.map(|x| x as f32 / 255.)))
    }
}
pub fn rotation(turns: V) -> glam::Quat {
    let t = turns * std::f32::consts::TAU;
    glam::Quat::from_rotation_z(t.z)
        * glam::Quat::from_rotation_y(t.y)
        * glam::Quat::from_rotation_x(t.x)
}
pub struct Pose<'a> {
    pub origin: V,
    pub rotated: glam::Quat,
    pub local: &'a [[f64; 3]],
    pub light: Option<&'a Light>,
}
impl Pose<'_> {
    pub fn point(&self, i: usize) -> V {
        let x = self.local.get(i).copied().unwrap_or_default();
        self.origin + self.rotated * V::from_array(x.map(|v| v as f32))
    }
    pub fn color(&self, i: usize) -> V {
        self.light.map_or(V::ZERO, |l| l.color(i))
    }
}
impl Studio {
    // Hold a complete frame during continuous edits, but never reuse captured
    // bytes across a different patch, model, pixel layout or restored session.
    pub fn check_capture_layout(&mut self, next: &Project) {
        let old = &self.doc.project;
        if old.output != next.output
            || old.dmx_models != next.dmx_models
            || old.fixtures.len() != next.fixtures.len()
            || old.fixtures.iter().zip(&next.fixtures).any(|(a, b)| {
                a.id != b.id
                    || a.output != b.output
                    || a.universe != b.universe
                    || a.address != b.address
                    || a.model != b.model
                    || a.dmx_model != b.dmx_model
                    || a.pixel_positions != b.pixel_positions
                    || a.pixel_reverse != b.pixel_reverse
            })
        {
            self.scenery.capture_floor = self.serial + 1;
            self.stop_output("Patch changed");
        }
    }
    pub fn pose(&self, j: usize) -> Pose<'_> {
        let f = &self.doc.project.fixtures[j];
        let sample = self
            .rig
            .lights
            .get(j)
            .filter(|l| l.id == f.id && self.rig.revision >= self.scenery.capture_floor);
        let origin = sample.map_or_else(|| self.position(j), |l| l.position);
        let turns = sample.map_or_else(|| V::from_array(f.rotation.map(|a| a as f32)), |l| l.turns);
        Pose {
            origin,
            rotated: rotation(turns),
            local: sample
                .and_then(|l| l.map.as_deref())
                .unwrap_or(&f.pixel_positions),
            light: sample.filter(|l| l.captured && !self.black),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use schema_rs::model::Bank;
    fn setup() -> (Project, FixtureSnapshot) {
        let mut project = seed();
        project.fixtures.truncate(1);
        project.content.retain(|id, _| id == "fixture-1");
        let fixture = project.fixtures[0].clone();
        (
            project,
            FixtureSnapshot {
                fixture,
                result: Bank::default(),
                layers: vec![],
                nodes: Default::default(),
            },
        )
    }
    #[test]
    fn routed_bytes_cross_universes_and_missing_capture_stays_dark() {
        let (mut p, mut x) = setup();
        x.fixture.output = "arch".into();
        x.fixture.model = FixtureModel::Rgbw;
        x.fixture.pixel_positions = vec![[0.; 3], [1., 0., 0.]];
        x.fixture.address = 509;
        x.fixture.universe = 3;
        p.output.destinations.insert(
            "arch".into(),
            schema_rs::output_patch::Destination {
                target: "127.0.0.1:6489".into(),
                channels_per_universe: 510,
            },
        );
        let mut s = Snapshot::default();
        s.universes.insert(3, vec![255; 512]);
        x.result.colors = Some(vec![[1.; 4]]);
        assert_eq!(Light::read(&p, &s, &x, None).color(0), V::ZERO);
        let mut u = vec![0; 512];
        u[508..510].copy_from_slice(&[20, 40]);
        s.destination_universes
            .entry("arch".into())
            .or_default()
            .insert(3, u);
        assert!(!Light::read(&p, &s, &x, None).captured);
        s.destination_universes
            .get_mut("arch")
            .unwrap()
            .insert(4, vec![60, 10, 0, 30, 50, 90]);
        assert_eq!(
            Light::read(&p, &s, &x, None).rgb,
            [[30, 50, 70], [90, 120, 140]]
        );
        s.blackout = true;
        assert_eq!(Light::read(&p, &s, &x, None).color(0), V::ZERO);
    }
    #[test]
    fn mapped_slots_and_dimmer_consume_only_captured_levels() {
        let (mut p, mut x) = setup();
        x.fixture.dmx_model = Some("brg".into());
        p.dmx_models.insert("brg".into(),serde_json::from_value(json!({"name":"BRG","slots":[
            {"name":"Blue","source":"blue"},{"name":"Red","source":"red"},{"name":"Red fine","source":"red","fine":true},{"name":"Green","source":"green"},{"name":"Program","source":"constant"}
        ]})).unwrap());
        let mut s = Snapshot::default();
        s.universes.insert(0, vec![30, 10, 254, 20, 255]);
        assert_eq!(Light::read(&p, &s, &x, None).rgb, [[10, 20, 30]]);
        x.fixture.dmx_model = None;
        x.fixture.model = FixtureModel::Dimmer;
        assert_eq!(Light::read(&p, &s, &x, None).rgb, [[30; 3]]);
        x.fixture.dmx_model = Some("uv-cob".into());
        assert_eq!(Light::read(&p, &s, &x, None).rgb, [[30; 3]]);
    }
    #[test]
    fn real_capture_master_test_override_and_blackout() {
        let (mut p, _) = setup();
        let mut color = scenic::new_node("Create.Color", 1).unwrap();
        color.properties.insert("Color".into(), json!("#ff8000"));
        p.content.get_mut("fixture-1").unwrap()[0]
            .as_mut()
            .unwrap()
            .root = color;
        p.fixtures[0].model = FixtureModel::Rgbw;
        p.fixtures[0].dimmer = 0.5;
        p.dimming.master = 0.5;
        let mut m = Mixer::new(p);
        assert_eq!(m.frame(None, 0.).lights[0].rgb, [[64, 32, 0]]);
        let s=m.frame(Some(Job{ops:vec![json!({"type":"channel_test","owner":"atelier","universe":0,"channels":{"1":17,"4":10}})],..Default::default()}),0.);
        assert_eq!(s.lights[0].rgb, [[27, 42, 10]]);
        let s = m.frame(
            Some(Job {
                black: true,
                ..Default::default()
            }),
            0.,
        );
        assert_eq!(s.lights[0].color(0), V::ZERO);
    }
    #[test]
    fn hold_last_capture_during_scrub_but_never_across_repatch() {
        let mut s = Studio::new();
        s.rig.lights = vec![Light {
            id: s.doc.project.fixtures[0].id.clone(),
            captured: true,
            rgb: vec![[255; 3]],
            ..Default::default()
        }];
        let mut p = s.doc.project.clone();
        p.fixtures[0].dimmer = 0.6;
        s.check_capture_layout(&p);
        s.serial += 1;
        assert_eq!(s.rgb(0), V::ONE);
        p.fixtures[0].address += 100;
        s.check_capture_layout(&p);
        s.serial += 1;
        assert_eq!(s.rgb(0), V::ZERO);
        s.rig.revision = s.serial;
        assert_eq!(s.rgb(0), V::ONE);
    }
    #[test]
    fn evaluated_translation_and_xyz_turns_leave_setup_unchanged() {
        let (p, mut x) = setup();
        let setup = x.fixture.position;
        x.result.position = Some([9., 3., -1.]);
        x.result.rotation = Some([0.25, 0.25, 0.25]);
        x.fixture.pixel_positions = vec![[1., 2., 3.]];
        let mut s = Studio::new();
        s.rig.lights = vec![Light::read(
            &p,
            &Snapshot::default(),
            &x,
            Some(&p.fixtures[0]),
        )];
        let world = s.pose(0).point(0);
        // X: (1,-3,2)   Y: (2,-3,-1)   Z: (3,2,-1)
        assert!(world.distance(v(12., 5., -2.)) < 0.0001);
        assert_eq!(s.doc.project.fixtures[0].position, setup);
        assert_eq!(s.rgb(0), V::ZERO);
        s.stage = rect(0., 0., 390., 490.);
        s.fit_scene();
        let m = s.camera.frame(s.view()).1;
        for point in [s.position(0), world] {
            assert!(s.stage.has(project(m, point, s.view()).unwrap()));
        }
    }
}
