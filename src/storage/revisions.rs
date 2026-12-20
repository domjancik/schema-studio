//! Editor revision labels are content identifiers, not a count of engine ticks.
use super::*;
use std::cell::Cell;
#[derive(Default)]
pub struct Revisions {
    cache: Cell<Option<(u64, u64, u64)>>,
    pub slots: [String; 3],
    pub last_bundle: String,
    pub previous: [bool; 3],
    pub recovered: Option<(usize, u64)>,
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
fn codes(d: &Doc) -> (u64, u64) {
    let mut hash = Fingerprint(14695981039346656037);
    serde_json::to_writer(&mut hash, &(&d.project, &d.extras)).expect("serializable project");
    let scene = hash.0;
    serde_json::to_writer(&mut hash, &(&d.show, &d.led)).expect("serializable program");
    if let Some(groups)=d.palette(){
        serde_json::to_writer(&mut hash,groups).expect("serializable palette");
    }
    (scene, hash.0)
}
impl Studio {
    pub fn revisions(&self) -> (String, String) {
        let (scene, show) = match self.revisions.cache.get() {
            Some((serial, a, b)) if serial == self.serial => (a, b),
            _ => {
                let (a, b) = codes(&self.doc);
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
            .map_err(|e| format!("Slot saved · bundle failed · {e}"))?;
        self.say(format!(
            "Slot {} saved · bundle {}",
            self.slot_name, self.revisions.last_bundle
        ));
        Ok(())
    }
    pub fn save_status(&self) -> (String, bool) {
        let slot = self.slot_name;
        let code = &self.revisions.slots[slot - 1];
        if self.revisions.recovered == Some((slot, self.serial)) {
            (format!("Recovered previous save · Slot {slot}"), false)
        } else if code.is_empty() {
            (format!("Slot {slot} is empty"), false)
        } else if code == "Legacy" {
            (format!("Slot {slot} · Older save, no comparison"), false)
        } else if code == &self.revisions().1 {
            (format!("Matches Slot {slot}"), true)
        } else {
            (format!("Changes since Slot {slot}"), false)
        }
    }
    pub fn revision_rows(&self, c: &mut Canvas, r: Box2) {
        let (scene, show) = self.revisions();
        let slot = &self.revisions.slots[self.slot_name - 1];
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
                "Saved slot",
                if slot.is_empty() {
                    "—"
                } else {
                    slot.as_str()
                },
                if slot == &show { MINT } else { GOLD },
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
                ["Scene", "Show", "Slot", "Export"][i]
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
