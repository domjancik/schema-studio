//! Viewer-local state. Edits and saved sessions never own this data.
use crate::scenery::{LIMIT, Model};
use crate::*;
mod cube;
#[derive(Default)]
pub struct Scenery {
    pub(crate) fitted: Option<(P, Camera)>,
    pub model: Option<Model>,
    pub name: String,
    pub generation: u64,
    pub capture_floor: u64,
    pub hide_handles: bool,
    pub notice: String,
    pub until: f32,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<std::sync::mpsc::Receiver<Result<Option<(String, Model)>, String>>>,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    fn chooseScenery();
    fn cancelScenery();
    fn sceneFileName() -> String;
    fn takeSceneBytes() -> Vec<u8>;
}
#[cfg(target_os = "windows")]
pub(crate) fn dialog(filter: &str, title: &str) -> Result<Option<std::path::PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = [0u16; 32768];
    let filter: Vec<_> = filter.encode_utf16().collect();
    let title: Vec<_> = title.encode_utf16().collect();
    // The filter, title and output buffer live until the dialog returns.
    unsafe {
        let mut picker: OPENFILENAMEW = std::mem::zeroed();
        picker.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        picker.lpstrFile = path.as_mut_ptr();
        picker.nMaxFile = path.len() as u32;
        picker.lpstrFilter = filter.as_ptr();
        picker.lpstrTitle = title.as_ptr();
        picker.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut picker) == 0 {
            if CommDlgExtendedError() != 0 {
                return Err("Unable to open file picker".into());
            }
            return Ok(None);
        }
    }
    let n = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(Some(std::ffi::OsString::from_wide(&path[..n]).into()))
}
#[cfg(not(target_arch = "wasm32"))]
fn load(path: std::path::PathBuf) -> Result<Option<(String, Model)>, String> {
    use std::io::Read;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if !name.to_lowercase().ends_with(".glb") {
        return Err("Choose a self-contained .glb file".into());
    }
    let file = std::fs::File::open(path).map_err(|_| "Cannot open scenery")?;
    if file
        .metadata()
        .map_or(true, |m| !m.is_file() || m.len() > LIMIT as u64)
    {
        return Err("Choose a GLB up to 32 MB".into());
    }
    let mut bytes = vec![];
    file.take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read scenery")?;
    Ok(Some((name, Model::read(&bytes)?)))
}
impl Studio {
    #[cfg(target_arch = "wasm32")]
    pub fn scene_info(&self) -> Value {
        json!({"ortho":self.camera.ortho,"view":self.camera.view_name(),"name":self.scenery.name,"generation":self.scenery.generation,"triangles":self.scenery.model.as_ref().map_or(0,|m|m.indices.len()/3),"revision":self.rig.snapshot_revision,"evaluated_revision":self.rig.evaluated_revision,"target":self.camera.target,"pan":self.camera.pan,"fixtures":(0..self.visible_count().min(32)).map(|j|{let a=self.pose(j);json!({"id":self.doc.project.fixtures[j].id,"setup":self.position(j),"live":a.origin,"captured":a.light.is_some(),"pixels":(0..a.local.len().min(16)).map(|i|(a.point(i),a.color(i))).collect::<Vec<_>>()})}).collect::<Vec<_>>()})
    }
    pub fn floor_y(&self) -> f32 {
        self.doc
            .project
            .fixtures
            .iter()
            .map(|f| f.position[1] as f32)
            .fold(0., f32::min)
            - 0.025
    }
    // Fit again when the viewport changes shape, until a manual orbit, pan
    // or zoom takes ownership. A deliberate Fit opts back into resizing.
    pub(crate) fn stage_bounds(&mut self, bounds: Box2) {
        self.stage = bounds;
        let (size, fitted) = self.scenery.fitted.unwrap_or((P::ZERO, Camera::default()));
        if size != self.view() && self.camera == fitted && !self.trace_mode {
            self.fit_scene();
        }
    }
    pub fn fit_scene(&mut self) {
        let mut lo = V::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut add = |x: V| {
            lo = lo.min(x);
            hi = hi.max(x);
        };
        if let Some(m) = self.scenery.model.as_ref() {
            add(m.min);
            add(m.max);
        }
        for j in 0..self.visible_count() {
            let pose = self.pose(j);
            add(self.position(j));
            add(pose.origin);
            for i in 0..pose.local.len() {
                add(pose.point(i));
            }
        }
        if !lo.is_finite() {
            lo = v(-3., 0., -3.);
            hi = v(3., 2., 3.);
        }
        lo.y = lo.y.min(self.floor_y());
        self.camera.pan = P::ZERO;
        self.camera.target = (lo + hi) * 0.5;
        self.camera.depth = (hi - lo).length().max(4.) + 2.;
        let (right, up, dir) = self.camera.axes();
        let aspect = self.view().x / self.view().y;
        // Reserve room for the view bar and handles on the split phone stage.
        let margin = (1. - 108. / self.view().y).clamp(0.35, 1. / 1.22).recip();
        let mut distance = 1.5f32;
        for x in [lo.x, hi.x] {
            for y in [lo.y, hi.y] {
                for z in [lo.z, hi.z] {
                    let d = v(x, y, z) - self.camera.target;
                    let half = ((d.dot(right).abs() / aspect + 0.32) * 1.22)
                        .max((d.dot(up).abs() + 0.32) * margin);
                    distance = distance.max(
                        (if self.camera.ortho { 0. } else { d.dot(dir) })
                            + half / (0.79f32 * 0.5).tan(),
                    );
                }
            }
        }
        self.camera.distance = distance;
        self.scenery.fitted = Some((self.view(), self.camera));
        self.spp = 0;
    }
    fn scene_notice(&mut self, t: String) {
        self.scenery.notice = short(&t, 85);
        self.scenery.until = self.time + 5.;
        self.say(t);
    }
    pub fn accept_scenery(&mut self, result: Result<Option<(String, Model)>, String>) {
        match result {
            Ok(Some((name, m))) => {
                let count = m.indices.len() / 3;
                self.scenery.generation += 1;
                self.scenery.name = name;
                self.scenery.model = Some(m);
                self.trace_mode = false;
                self.fit_scene();
                self.scene_notice(format!(
                    "{}  ·  {count} triangles  ·  Viewer only",
                    self.scenery.name
                ));
            }
            Err(e) => self.scene_notice(format!("Scenery unchanged · {e}")),
            Ok(None) => {
                self.scenery.until = 0.;
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn request_scenery(&mut self, path: Option<std::path::PathBuf>) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.scenery.pending = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                #[cfg(target_os = "windows")]
                let path = match path {
                    Some(p) => Some(p),
                    None => dialog(
                        "GLB scenery (*.glb)\0*.glb\0\0",
                        "Load scenery · Viewer only\0",
                    )?,
                };
                if let Some(p) = path {
                    load(p)
                } else {
                    Ok(None)
                }
            })();
            let _ = tx.send(result);
        });
    }
    pub fn poll_scene(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.scenery.pending {
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Scenery load failed".into()),
            };
            self.scenery.pending = None;
            self.accept_scenery(r);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let name = sceneFileName();
            if name.is_empty() {
                return;
            }
            let bytes = takeSceneBytes();
            let r = if let Some(message) = name.strip_prefix("error:") {
                Err(message.into())
            } else if bytes.len() > LIMIT {
                Err("Scenery exceeds 32 MB".into())
            } else {
                Model::read(&bytes).map(|m| Some((name, m)))
            };
            self.accept_scenery(r);
        }
    }
    pub fn stage_action(&mut self, key: &str) {
        match key {
            "menu" => {
                let mut rows = vec![(
                    "scene:load".into(),
                    if self.scenery.model.is_some() {
                        "Replace scenery…".into()
                    } else {
                        "Load scenery (.glb)…".into()
                    },
                )];
                if self.scenery.model.is_some() {
                    rows.push(("scene:clear".into(), "Clear scenery".into()));
                }
                rows.extend(
                    [
                        ("scene:fit", "Fit scene"),
                        ("scene:views", "All camera views…"),
                        ("scene:iso", "Isometric"),
                        ("scene:front", "Front view"),
                        ("scene:plan", "Top view"),
                        ("scene:angle", "Perspective"),
                        (
                            "scene:handles",
                            if self.scenery.hide_handles {
                                "Show setup handles"
                            } else {
                                "Hide setup handles"
                            },
                        ),
                        (
                            "reference",
                            if self.trace_mode {
                                "Live preview"
                            } else {
                                "Light study · fixtures only"
                            },
                        ),
                    ]
                    .map(|(a, b)| (a.into(), b.into())),
                );
                self.menu(rows);
            }
            "load" => {
                #[cfg(target_arch = "wasm32")]
                chooseScenery();
                #[cfg(not(target_arch = "wasm32"))]
                self.request_scenery(None);
            }
            "clear" => {
                #[cfg(target_arch = "wasm32")]
                cancelScenery();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.scenery.pending = None;
                }
                self.scenery.model = None;
                self.scenery.name.clear();
                self.scenery.generation += 1;
                self.trace_mode = false;
                self.fit_scene();
                self.scene_notice("Scenery cleared · Project unchanged".into());
            }
            "handles" => self.scenery.hide_handles = !self.scenery.hide_handles,
            "fit" => self.fit_scene(),
            _ => self.change_view(key),
        }
    }
    pub fn scene_toolbar(&self, c: &mut Canvas, r: Box2) {
        self.view_controls(c, r);
        let w = if r.w > 340. { 89. } else { 32. };
        let b = r.part(r.w - w - 9., 8., w, 29.);
        c.action(
            b,
            "scene:menu",
            "box",
            "Scenery",
            if self.scenery.model.is_some() {
                MINT
            } else {
                WHITE
            },
        );
        if b.has(c.at) {
            c.port_hint = Some("Scenery  ·  GLB up to 32 MB  ·  Viewer only".into());
        }
        if self.scenery.until > self.time && r.h > 82. {
            let box2 = r.part(
                9.,
                r.h - if r.h < 260. { 29. } else { 55. },
                (r.w - 18.).min(510.),
                26.,
            );
            c.fill(box2, 6., BG);
            c.caption(
                box2.part(7., 0., box2.w - 14., 26.),
                &self.scenery.notice,
                12.,
                if self.scenery.notice.starts_with("Scenery unchanged") {
                    GOLD
                } else {
                    MINT
                },
            );
        }
    }
}
