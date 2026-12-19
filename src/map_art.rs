//! Project Map graphics. Only the encoded image and its registration are persistent.
//! The renderer keeps the most recently displayed bitmap and never opens a stored path.
use crate::*;
#[cfg(test)]
mod tests;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, ImageReader};
use schema_rs::map_images::{Graphic, MAX_ENCODED};
use std::{cell::RefCell, io::Cursor};
use vello::peniko::{Blob, ImageAlphaType, ImageBrush, ImageData};

const SOURCE_LIMIT: usize = 12 * 1024 * 1024;
const SIDE: u32 = 2048;
const PLANES: [&str; 3] = ["top", "front", "side"];
type Loaded = Result<Option<(String, Arc<str>)>, String>;
#[derive(Default)]
pub struct MapArt {
    cache: RefCell<Option<(Arc<str>, Result<(ImageBrush, P), String>)>>,
    pub moving: bool,
    pending: Option<(usize, u64)>,
    #[cfg(not(target_arch = "wasm32"))]
    rx: Option<std::sync::mpsc::Receiver<Loaded>>,
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    fn chooseMapImage();
    fn mapImageName() -> String;
    fn takeMapImage() -> Vec<u8>;
}

fn decode(bytes: &[u8], stored: bool) -> Result<DynamicImage, String> {
    if bytes.len() > SOURCE_LIMIT {
        return Err("Choose an image under 12 MiB".into());
    }
    let format = image::guess_format(bytes).map_err(|_| "Choose PNG or JPEG")?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err("Choose PNG or JPEG".into());
    }
    let (w, h) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|_| "Invalid image header")?;
    if w == 0
        || h == 0
        || w.max(h) > 8192
        || w as u64 * h as u64 > 16_777_216
        || (stored && w.max(h) > SIDE)
    {
        return Err("Image too large · max 16 megapixels, 8192 px per side".into());
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut bounds = image::Limits::default();
    bounds.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(bounds);
    reader
        .decode()
        .map_err(|_| "Cannot decode this image".into())
}

// Reserve room for all three planes and recovery copies in browser slots.
// Keep small originals byte-for-byte. Preserve transparency in larger artwork.
fn prepare(name: String, bytes: Vec<u8>) -> Loaded {
    let mut img = decode(&bytes, false)?;
    let mut side = img.width().max(img.height());
    let max = MAX_ENCODED / 4 * 3;
    if side <= SIDE && bytes.len() <= max {
        return Ok(Some((name, STANDARD.encode(bytes).into())));
    }
    side = side.min(SIDE);
    loop {
        if img.width().max(img.height()) > side {
            img = img.resize(side, side, image::imageops::FilterType::Triangle);
        }
        let mut out = Cursor::new(Vec::new());
        if img.color().has_alpha() {
            DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut out, ImageFormat::Png)
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
                .encode_image(&img.to_rgb8())
        }
        .map_err(|_| "Cannot prepare Map image")?;
        if out.get_ref().len() <= max {
            return Ok(Some((name, STANDARD.encode(out.into_inner()).into())));
        }
        if side < 240 {
            return Err("Cannot fit image into project".into());
        }
        side = side * 3 / 4;
    }
}
fn bitmap(data: &str) -> Result<(ImageBrush, P), String> {
    if data.len() > MAX_ENCODED {
        return Err("Map image exceeds storage limit".into());
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| "Invalid Map image data")?;
    let img = decode(&bytes, true)?.into_rgba8();
    let (width, height) = img.dimensions();
    Ok((
        ImageBrush::new(ImageData {
            data: Blob::new(Arc::new(img.into_raw())),
            width,
            height,
            format: vello::peniko::ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        }),
        p(width as f32, height as f32),
    ))
}
pub fn validate_data(data: &str) -> Result<(), String> {
    bitmap(data).map(|_| ())
}
pub fn check_images(project: &Project) -> Result<(), String> {
    schema_rs::map_images::validate(&project.map_images)?;
    for g in project.map_images.values() {
        bitmap(&g.data)?;
    }
    Ok(())
}

impl Studio {
    fn plane_image(&self) -> Option<&Graphic> {
        self.doc.project.map_images.get(PLANES[self.desk.plane])
    }
    fn load_map_art(&mut self) {
        self.map_art.pending = Some((self.desk.plane, self.serial));
        #[cfg(target_arch = "wasm32")]
        chooseMapImage();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.map_art.rx = Some(rx);
            std::thread::spawn(move || {
                #[cfg(target_os = "windows")]
                let result = (|| {
                    use std::io::Read;
                    let Some(path) = crate::stage::dialog(
                        "Map graphic (*.png, *.jpg, *.jpeg)\0*.png;*.jpg;*.jpeg\0\0",
                        "Load Map image · Embed in project\0",
                    )?
                    else {
                        return Ok(None);
                    };
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let mut bytes = Vec::new();
                    std::fs::File::open(&path)
                        .map_err(|_| "Cannot open image")?
                        .take(SOURCE_LIMIT as u64 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| "Cannot read image")?;
                    prepare(name, bytes)
                })();
                #[cfg(not(target_os = "windows"))]
                let result = Err("Use the web build to import a Map image on this platform".into());
                let _ = tx.send(result);
            });
        }
    }
    pub fn poll_map_art(&mut self) {
        if self.plane_image().is_none_or(|g| !g.visible) {
            self.map_art.cache.get_mut().take();
            self.map_art.moving = false;
        }
        let Some((plane, serial)) = self.map_art.pending else {
            return;
        };
        #[cfg(target_arch = "wasm32")]
        let result = {
            let name = mapImageName();
            if name.is_empty() {
                return;
            }
            let bytes = takeMapImage();
            if name == "cancel:" {
                Ok(None)
            } else if let Some(e) = name.strip_prefix("error:") {
                Err(e.into())
            } else {
                prepare(name, bytes)
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let result = {
            let Some(rx) = &self.map_art.rx else { return };
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Image import failed".into()),
            };
            self.map_art.rx = None;
            r
        };
        self.map_art.pending = None;
        if let Err(e) = self.apply_graphic(plane, serial, result) {
            self.say(e)
        }
    }
    fn apply_graphic(&mut self, plane: usize, serial: u64, result: Loaded) -> Result<(), String> {
        let Some((name, data)) = result? else {
            return Ok(());
        };
        if serial != self.serial || self.desk.locked {
            return Err("Project changed · reopen Map image".into());
        }
        let key = PLANES[plane];
        let mut g = self
            .doc
            .project
            .map_images
            .get(key)
            .cloned()
            .unwrap_or_else(|| Graphic {
                name: String::new(),
                data: "".into(),
                visible: true,
                width_m: 10.,
                center: [0., 0.],
                opacity: 0.55,
            });
        g.name = name;
        g.data = data;
        g.visible = true;
        self.edit("Map image embedded", |doc| {
            doc.project.map_images.insert(key.into(), g);
            Ok(())
        })
    }

    pub fn image_action(&mut self, op: &str) -> Result<(), String> {
        let plane = self.desk.plane;
        let key = PLANES[plane];
        if self.desk.locked {
            return Err("Unlock Perform to edit Map images".into());
        }
        self.map_art.moving = false;
        if op == "load" || op == "menu" && self.plane_image().is_none() {
            self.load_map_art();
            return Ok(());
        }
        if op == "done" {
            return Ok(());
        }
        let g = self.plane_image().ok_or("Load a Map image first")?;
        let (a, b, _) = self.map_axes();
        let axes = ["X", "Y", "Z"];
        match op {
            "menu" => {
                let mut rows = vec![
                    ("art:load".into(), format!("Replace · {}", g.name)),
                    (
                        "art:visibility".into(),
                        if g.visible {
                            "Hide image"
                        } else {
                            "Show image"
                        }
                        .into(),
                    ),
                ];
                if g.visible {
                    rows.push(("art:move".into(), "Drag to align".into()))
                }
                rows.extend([
                    ("art:width".into(), format!("Width   ·   {} m", g.width_m)),
                    (
                        "art:x".into(),
                        format!("Center {}   ·   {:.2} m", axes[a], g.center[0]),
                    ),
                    (
                        "art:y".into(),
                        format!("Center {}   ·   {:.2} m", axes[b], g.center[1]),
                    ),
                    (
                        "art:opacity".into(),
                        format!("Opacity   ·   {:.0}%", g.opacity * 100.),
                    ),
                    ("art:reset".into(), "Reset alignment".into()),
                    ("art:clear".into(), format!("Remove {} image", key)),
                ]);
                self.menu(rows);
                Ok(())
            }
            "move" => {
                self.map_art.moving = true;
                self.say("Drag image to align · Done to finish");
                Ok(())
            }
            "x" | "y" | "width" | "opacity" => {
                let (label, value) = match op {
                    "x" => (format!("Center {} · metres", axes[a]), g.center[0]),
                    "y" => (format!("Center {} · metres", axes[b]), g.center[1]),
                    "width" => ("Image width · metres".into(), g.width_m),
                    _ => ("Opacity · 0–100%".into(), g.opacity * 100.),
                };
                self.begin(&format!("mapart:{op}"), &label, value.to_string());
                Ok(())
            }
            "clear" => self.edit("Removed Map image", |d| {
                d.project.map_images.remove(key);
                Ok(())
            }),
            "visibility" | "reset" => self.edit("Updated Map image", |d| {
                let g = d.project.map_images.get_mut(key).unwrap();
                if op == "visibility" {
                    g.visible = !g.visible;
                } else {
                    g.width_m = 10.;
                    g.center = [0., 0.];
                }
                Ok(())
            }),
            _ => Err("Unknown Map image command".into()),
        }
    }
    pub fn art_value(&mut self, field: &str, v: Value) -> Result<(), String> {
        let x = v.as_f64().ok_or("Enter a number")?;
        let plane = PLANES[self.desk.plane];
        self.edit("Adjusted Map image", |d| {
            let g = d
                .project
                .map_images
                .get_mut(plane)
                .ok_or("Missing Map image")?;
            match field {
                "width" if (0.01..=100_000.).contains(&x) => g.width_m = x,
                "opacity" if (0.0..=100.).contains(&x) => g.opacity = x / 100.,
                "x" | "y" if x.abs() <= 100_000. => g.center[usize::from(field == "y")] = x,
                _ => return Err("Check width, position or opacity range".into()),
            }
            Ok(())
        })
    }
    pub fn move_image(&mut self, delta: P, width: f32) -> Result<(), String> {
        if self.desk.locked {
            return Err("Unlock Perform to change placement".into());
        }
        let plane = PLANES[self.desk.plane];
        let shift = delta / (self.map_scale * Self::map_unit(width));
        let sign = self.map_axes().2;
        self.edit("Aligned Map image", |d| {
            let g = d
                .project
                .map_images
                .get_mut(plane)
                .ok_or("Missing Map image")?;
            g.center[0] += shift.x as f64;
            g.center[1] += (shift.y * sign) as f64;
            Ok(())
        })
    }
    pub fn image_handle(&self, c: &mut Canvas, q: Box2) {
        let present = self.plane_image();
        let moving = present.is_some_and(|g| g.visible) && self.map_art.moving;
        let (k, label, icon) = if moving {
            ("art:done", "Done", "check")
        } else if let Some(g) = present {
            (
                "art:menu",
                "Image",
                if g.visible { "layers" } else { "eye-off" },
            )
        } else {
            ("art:menu", "Image", "layers")
        };
        c.action(
            q,
            k,
            icon,
            label,
            if present.is_some() { MINT } else { WHITE },
        );
        if q.has(c.at) {
            c.port_hint = Some(format!(
                "{} image · {}",
                PLANES[self.desk.plane],
                present.map_or("Load PNG or JPEG", |g| g.name.as_str())
            ))
        }
    }
    pub fn image_move_mode(&self) -> bool {
        self.map_art.moving && !self.desk.locked && self.plane_image().is_some_and(|g| g.visible)
    }
    pub fn paint_art(&self, c: &mut Canvas, view: Box2, origin: P, scale: f32) {
        let Some(g) = self.plane_image().filter(|g| g.visible) else {
            return;
        };
        let mut cache = self.map_art.cache.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|(raw, _)| !Arc::ptr_eq(raw, &g.data))
        {
            *cache = Some((g.data.clone(), bitmap(&g.data)));
        }
        let Some((_, Ok((brush, px)))) = cache.as_ref() else {
            c.caption(
                view.part(8., 42., view.w - 16., 24.),
                "Invalid Map image · replace or remove",
                12.,
                ROSE,
            );
            return;
        };
        let size = *px * (g.width_m as f32 * scale / px.x);
        let offset = p(g.center[0] as f32, g.center[1] as f32 * self.map_axes().2);
        let drag = self
            .drag
            .as_ref()
            .filter(|drag| drag.key == "artmove" && drag.moved)
            .map_or(P::ZERO, |d| {
                (self.at - d.start) / Self::map_unit(d.r.w) * Self::map_unit(view.w)
            });
        let start = origin + offset * scale + drag - size * 0.5;
        let r = rect(start.x, start.y, size.x, size.y);
        if r.crop(view).size().min_element() <= 0. {
            return;
        }
        c.ops.push(Shape::Fade(view, g.opacity as f32, P::ZERO));
        c.ops
            .push(Shape::Graphic(start, size.x / px.x, brush.clone()));
        c.ops.push(Shape::Pop);
        if self.image_move_mode() {
            let end = r.end();
            for (a, b) in [
                (start, p(end.x, start.y)),
                (start, p(start.x, end.y)),
                (end, p(end.x, start.y)),
                (end, p(start.x, end.y)),
            ] {
                c.line(a, b, 1.5, MINT);
            }
        }
    }
}
