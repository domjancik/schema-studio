use crate::*;
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(feature = "dev-reload", derive(Serialize, Deserialize))]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub ortho: bool,
    pub depth: f32,
    pub target: V,
    pub pan: P,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -0.28,
            pitch: 0.36,
            distance: 10.5,
            ortho: false,
            depth: 32.,
            target: v(0., 1., 0.),
            pan: P::ZERO,
        }
    }
}
impl Camera {
    // View basis stays well-defined at the exact poles.
    pub fn axes(self) -> (V, V, V) {
        let clean = |a: f32| if a.abs() < 1e-6 { 0. } else { a };
        let (s, c) = self.yaw.sin_cos();
        let (y, r) = self.pitch.sin_cos();
        let (s, c, y, r) = (clean(s), clean(c), clean(y), clean(r));
        (v(c, 0., -s), v(-s * y, r, -c * y), v(s * r, y, c * r))
    }
    pub fn center(self) -> V {
        let (right, up, _) = self.axes();
        self.target + right * self.pan.x + up * self.pan.y
    }
    pub fn frame(self, size: P) -> (V, Mat4) {
        let (_, up, dir) = self.axes();
        let eye = self.center() + self.distance * dir;
        let aspect = size.x / size.y;
        let projection = if self.ortho {
            // Match perspective at the pivot. Zooming must not clip deep rigs.
            let h = self.distance * (0.79f32 * 0.5).tan();
            let w = h * aspect;
            let z = self.depth.max(self.distance * 2.);
            Mat4::orthographic_rh(-w, w, -h, h, self.distance - z, self.distance + z)
        } else {
            Mat4::perspective_rh(
                0.79,
                aspect,
                (self.distance * 0.001).clamp(0.001, 0.2),
                (self.distance * 100.).max(200.),
            )
        };
        (eye, projection * Mat4::look_to_rh(eye, -dir, up))
    }
}
pub fn project(m: Mat4, x: V, size: P) -> Option<P> {
    let h = m * x.extend(1.);
    if h.w <= 0. || h.z < 0. || h.z > h.w {
        return None;
    }
    let u = h.truncate() / h.w;
    Some(size * p(0.5 + 0.5 * u.x, 0.5 - 0.5 * u.y))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_pan_tracks_screen_axes_in_top_front_and_perspective() {
        let size = p(850., 500.);
        for pitch in [0., 0.36, 1.568] {
            let mut cam = Camera {
                pitch,
                ..Default::default()
            };
            let delta = p(60., 32.);
            cam.pan = delta * p(-1., 1.) * (2. * (0.79_f32 * 0.5).tan() * cam.distance / size.y);
            let pixel = project(cam.frame(size).1, cam.target, size).unwrap();
            assert!(pixel.distance(size * 0.5 + delta) < 0.1);
        }
    }
}
