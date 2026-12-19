//! Inspection annotations over the same snapshot as the rendered stage.
use super::*;
impl Studio {
    pub fn spatial_overlay(&self, c: &mut Canvas, r: Box2) {
        let (_, m) = self.camera.frame(self.view());
        let to = |x| project(m, x, self.view()).map(|v| v + r.at());
        let mut line = |a, b, tone| {
            if let (Some(a), Some(b)) = (to(a), to(b)) {
                c.line(a, b, 1.2, tone)
            }
        };
        for e in self.rig.emitters.iter().take(64) {
            let center = V::from_array(e.position.map(|v| v as f32));
            let dir = V::from_array(e.direction.map(|v| v as f32));
            let radius = e.range as f32;
            for i in 0..48 {
                let ring = |k: f32| {
                    let (s, c) = (k * std::f32::consts::TAU / 48.).sin_cos();
                    center + radius * v(s, 0., c)
                };
                line(ring(i as f32), ring((i + 1) as f32), 0x826849);
            }
            if e.kind > 0 {
                line(center, center + dir.normalize_or_zero() * radius, GOLD)
            }
        }
        for (dir, name, tone) in [(V::X, "X", ROSE), (V::Y, "Y", MINT), (V::Z, "Z", BLUE)] {
            if let (Some(a), Some(b)) = (to(V::ZERO), to(dir)) {
                c.line(a, b, 2., tone);
                c.text(b, name, 12., tone);
            }
        }
        for e in self.rig.emitters.iter().take(64) {
            if let Some(a) = to(V::from_array(e.position.map(|x| x as f32))) {
                c.dot(a, 5., GOLD);
                c.text(a + p(10., -16.), format!("{:.2} m", e.range), 12., GOLD);
            }
        }
        for j in 0..self.visible_count().min(512) {
            let pose = self.pose(j);
            let mut last = None;
            for i in (0..pose.local.len()).step_by(pose.local.len().div_ceil(96).max(1)) {
                if let Some(q) = to(pose.point(i)) {
                    if let Some(a) = last {
                        c.line(a, q, 1., BLUE)
                    }
                    c.dot(q, 2.5, BLUE);
                    last = Some(q)
                }
            }
        }
    }
    pub fn receiver_values(&self) -> Vec<String> {
        fn collect(n: &Node, layer: usize, rig: &Readout, values: &mut Vec<String>) {
            if n.behavior == "Light.Receiver" && !n.bypassed {
                let value = rig
                    .outputs
                    .get(&format!("{layer}/{}", n.id))
                    .and_then(|b| b.value);
                values.push(format!(
                    "L{} · Receiver #{}   {}",
                    layer + 1,
                    n.id,
                    value.map_or("—".into(), |x| format!("{x:.3}"))
                ));
            }
            for x in n.children.iter().chain(n.drivers.values()) {
                collect(x, layer, rig, values)
            }
        }
        let mut vals = vec![];
        if self.rig.source == self.doc.fixture {
            for (i, s) in self.doc.layers().iter().enumerate() {
                if let Some(s) = s {
                    collect(&s.root, i, &self.rig, &mut vals)
                }
            }
        }
        vals
    }
    pub fn fixture_peak(&self, j: usize) -> f32 {
        self.pose(j)
            .light
            .and_then(|l| l.rgb.iter().flatten().max())
            .copied()
            .unwrap_or(0) as f32
            / 255.
    }
}
