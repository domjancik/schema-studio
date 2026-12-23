//! Editor revision labels are content identifiers, not a count of engine ticks.
use super::*;
use std::cell::Cell;
#[derive(Default)]
pub struct Revisions {
    cache: Cell<Option<(u64, u64, u64)>>,
    pub saved: String,
    pub last_bundle: String,
    pub previous: bool,
    pub recovered: Option<u64>,
    pub details: bool,
}
struct Fingerprint(u64);
impl std::io::Write for Fingerprint {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for byte in buf {
            self.0 = (self.0 ^ *byte as u64).wrapping_mul(1099511628211)
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn codes(d: &Doc, library: &[Stack]) -> (u64, u64) {
    let mut hash = Fingerprint(14695981039346656037);
    serde_json::to_writer(&mut hash, &(&d.project, &d.extras, library))
        .expect("serializable project");
    let scene = hash.0;
    serde_json::to_writer(&mut hash, &(&d.show, &d.led)).expect("serializable program");
    if let Some(groups) = d.palette() {
        serde_json::to_writer(&mut hash, groups).expect("serializable palette");
    }
    (scene, hash.0)
}
impl Studio {
    pub(crate) fn library_changed(&self) {
        self.revisions.cache.set(None);
    }
    pub fn revisions(&self) -> (String, String) {
        let (scene, show) = match self.revisions.cache.get() {
            Some((serial, a, b)) if serial == self.serial => (a, b),
            _ => {
                let (a, b) = codes(&self.doc, &self.library);
                self.revisions.cache.set(Some((self.serial, a, b)));
                (a, b)
            }
        };
        (
            format!("{:08X}", scene as u32),
            format!("{:08X}", show as u32),
        )
    }
    pub fn save_export(&mut self) -> Result<(), String> {
        // Capture one synchronous authored state. Never start export on a failed local save.
        self.save()?;
        self.export("bundle")
            .map_err(|e| format!("Project saved · bundle failed · {e}"))?;
        self.say(format!(
            "Project saved · bundle {}",
            self.revisions.last_bundle
        ));
        Ok(())
    }
    pub fn save_status(&self) -> (String, bool) {
        if self.revisions.recovered == Some(self.serial) {
            ("Recovered previous save".into(), false)
        } else if self.revisions.saved.is_empty() {
            ("Unsaved project".into(), false)
        } else if self.revisions.saved == self.revisions().1 {
            ("Project saved".into(), true)
        } else {
            ("Unsaved project changes".into(), false)
        }
    }
    pub fn revision_rows(&self, c: &mut Canvas, r: Box2) {
        let (scene, show) = self.revisions();
        let saved = &self.revisions.saved;
        let bundle = &self.revisions.last_bundle;
        let width = r.w;
        let (status, same) = self.save_status();
        let a = r.part(0., 0., width, 32.);
        c.row(
            a,
            "revisiondetails",
            self.revisions.details,
            "Toggle revision identifiers",
        );
        c.caption(
            a.part(8., 0., width - 38., 32.),
            &status,
            13.,
            if same { MINT } else { GOLD },
        );
        c.icon(
            a.at() + p(width - 24., 8.),
            if self.revisions.details {
                "chevron-up"
            } else {
                "chevron-down"
            },
            16.,
            DIM,
        );
        if !self.revisions.details {
            c.caption(
                r.part(0., 34., width, 24.),
                "Compares scene, show and LED shapes",
                12.,
                DIM,
            );
            let msg = if bundle.is_empty() {
                "No bundle export this session"
            } else if bundle != &scene {
                "Scene differs from last export"
            } else if cfg!(target_arch = "wasm32") {
                "Bundle download requested for this scene"
            } else {
                "Bundle written for this scene"
            };
            c.caption(
                r.part(0., 58., width, 24.),
                msg,
                12.,
                if bundle == &scene { MINT } else { DIM },
            );
            return;
        }

        for (i, (label, code, tone)) in [
            ("Working scene", scene.as_str(), WHITE),
            ("Scene + Show", show.as_str(), WHITE),
            (
                "Saved project",
                if saved.is_empty() {
                    "—"
                } else {
                    saved.as_str()
                },
                if saved == &show { MINT } else { GOLD },
            ),
            (
                if cfg!(target_arch = "wasm32") {
                    "Bundle requested"
                } else {
                    "Bundle written"
                },
                if bundle.is_empty() {
                    "—"
                } else {
                    bundle.as_str()
                },
                if bundle == &scene { MINT } else { GOLD },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let width = (width - 8.) * 0.5;
            let b = r.part(
                (i % 2) as f32 * (width + 8.),
                35. + (i / 2) as f32 * 25.,
                width,
                22.,
            );
            let label = if width < 215. {
                ["Scene", "Show", "Saved", "Export"][i]
            } else {
                label
            };
            c.caption(b.part(0., 0., (width - 80.).max(0.), 22.), label, 12., DIM);
            c.right(b, code, 12., tone);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_ignored_but_program_and_scene_edits_are_distinct() {
        let mut s = Studio::new();
        let a = s.revisions();
        s.doc.switch("fixture-2".into(), 1);
        s.publish(false);
        assert_eq!(a, s.revisions());
        s.desk_action("keep:0").unwrap();
        let b = s.revisions();
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
        s.action("undo");
        assert_eq!(a, s.revisions());
        s.action("new");
        let c = s.revisions();
        assert_ne!(a.0, c.0);
        assert_ne!(a.1, c.1);
    }
}
