//! Static, self-contained GLB. No file paths, URLs, cameras or light nodes
//! from a model are passed to the host or engine.
use crate::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gltf::{
    accessor::{DataType, Dimensions},
    buffer,
    mesh::{Mode, Semantic},
};
pub const LIMIT: usize = 32 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
pub struct Model {
    pub vertices: Vec<[f32; 12]>,
    pub indices: Vec<u32>,
    pub parts: Vec<Part>,
    pub images: Vec<image::RgbaImage>,
    pub min: V,
    pub max: V,
}
pub struct Part {
    pub range: std::ops::Range<u32>,
    pub factors: [[f32; 4]; 4],
    pub textures: [Option<usize>; 5],
    pub wrap: [gltf::texture::WrappingMode; 2],
}
fn embedded(uri: &str) -> Result<Vec<u8>> {
    let (kind, body) = uri
        .split_once(',')
        .ok_or("External resources are not allowed")?;
    if !kind.starts_with("data:") || !kind.ends_with(";base64") {
        return Err("Use embedded GLB resources".into());
    }
    STANDARD
        .decode(body)
        .map_err(|_| "Invalid embedded data".into())
}
impl Model {
    pub fn read(data: &[u8]) -> Result<Self> {
        if data.len() > LIMIT {
            return Err("Scenery exceeds 32 MB".into());
        }
        if data.len() < 20
            || !data.starts_with(b"glTF")
            || u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize != data.len()
        {
            return Err("Expected a complete GLB 2.0 file".into());
        }
        let mut file = gltf::Gltf::from_slice(data).map_err(|e| format!("Invalid GLB · {e}"))?;
        let doc = &file.document;
        let mut buffers = vec![];
        for b in doc.buffers() {
            let bytes = match b.source() {
                buffer::Source::Bin => file.blob.take().ok_or("Missing GLB binary chunk")?,
                buffer::Source::Uri(u) => embedded(u)?,
            };
            if bytes.len() < b.length() {
                return Err("Incomplete GLB buffer".into());
            }
            buffers.push(bytes);
        }
        for v in doc.views() {
            if v.offset()
                .checked_add(v.length())
                .is_none_or(|end| end > v.buffer().length())
            {
                return Err("Invalid buffer view".into());
            }
        }
        for a in doc.accessors() {
            let view = a.view().ok_or("Scenery needs dense mesh data")?;
            let step = view.stride().unwrap_or(a.size());
            if a.sparse().is_some()
                || a.count() == 0
                || step < a.size()
                || step > 252
                || step
                    .checked_mul(a.count() - 1)
                    .and_then(|n| n.checked_add(a.size()))
                    .and_then(|n| n.checked_add(a.offset()))
                    .is_none_or(|n| n > view.length())
            {
                return Err("Invalid or sparse GLB accessor".into());
            }
        }
        let mut scene = Self {
            vertices: vec![],
            indices: vec![],
            images: vec![],
            parts: vec![],
            min: V::splat(f32::INFINITY),
            max: V::splat(f32::NEG_INFINITY),
        };
        let mut texels = 0u64;
        for img in doc.images() {
            let raw;
            let bytes = match img.source() {
                gltf::image::Source::Uri { uri, .. } => {
                    raw = embedded(uri)?;
                    &raw[..]
                }
                gltf::image::Source::View { view, .. } => {
                    &buffers[view.buffer().index()][view.offset()..view.offset() + view.length()]
                }
            };
            let reader = || {
                image::ImageReader::new(std::io::Cursor::new(bytes))
                    .with_guessed_format()
                    .map_err(|_| "Invalid texture")
            };
            let (w, h) = reader()?
                .into_dimensions()
                .map_err(|_| "Expected PNG or JPEG texture")?;
            if w == 0 || h == 0 || w > 4096 || h > 4096 {
                return Err("Maximum texture size is 4096 × 4096".into());
            }
            texels += w as u64 * h as u64;
            if texels > 16_777_216 || scene.images.len() >= 256 {
                return Err("Scenery texture budget exceeded".into());
            }
            let mut reader = reader()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(128 << 20);
            limits.max_image_width = Some(w);
            limits.max_image_height = Some(h);
            reader.limits(limits);
            scene
                .images
                .push(reader.decode().map_err(|_| "Invalid texture")?.into_rgba8());
        }
        let root = doc
            .default_scene()
            .or_else(|| doc.scenes().next())
            .ok_or("Missing GLB scene")?;
        let mut todo = root
            .nodes()
            .map(|n| (n, Mat4::IDENTITY))
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        while let Some((node, parent)) = todo.pop() {
            if !seen.insert(node.index()) {
                return Err("Invalid scene hierarchy".into());
            }
            let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if !world.is_finite() {
                return Err("Invalid scene transform".into());
            }
            todo.extend(node.children().map(|n| (n, world)));
            let Some(mesh) = node.mesh() else { continue };
            for primitive in mesh.primitives() {
                scene.append(&buffers, world, primitive)?;
            }
        }
        if scene.indices.is_empty() {
            return Err("No triangles in scene".into());
        }
        scene.parts.sort_by_key(|p| (p.factors[2][3] > 0.) as u8);
        Ok(scene)
    }
    fn append(
        &mut self,
        buffers: &[Vec<u8>],
        matrix: Mat4,
        prim: gltf::Primitive<'_>,
    ) -> Result<()> {
        let mode = prim.mode();
        if !matches!(
            mode,
            Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
        ) {
            return Ok(());
        }
        let count = prim
            .get(&Semantic::Positions)
            .ok_or("Mesh is missing POSITION")?
            .count();
        let length = prim.indices().map_or(count, |a| a.count());
        if count < 3
            || length < 3
            || self.vertices.len() + count > 1_500_000
            || self.indices.len() + length * if mode == Mode::Triangles { 1 } else { 3 } > 4_500_000
            || self.parts.len() >= 4096
        {
            return Err("Invalid or overly complex scenery".into());
        }
        for (kind, a) in prim.attributes() {
            let valid = match kind {
                Semantic::Positions | Semantic::Normals => {
                    a.dimensions() == Dimensions::Vec3 && a.data_type() == DataType::F32
                }
                Semantic::TexCoords(_) => {
                    a.dimensions() == Dimensions::Vec2
                        && matches!(a.data_type(), DataType::F32 | DataType::U8 | DataType::U16)
                }
                Semantic::Colors(_) => {
                    matches!(a.dimensions(), Dimensions::Vec3 | Dimensions::Vec4)
                        && matches!(a.data_type(), DataType::F32 | DataType::U8 | DataType::U16)
                }
                _ => true,
            };
            if !valid || a.count() != count {
                return Err("Invalid mesh attribute".into());
            }
        }
        if prim.indices().is_some_and(|a| {
            a.dimensions() != Dimensions::Scalar
                || !matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32)
        }) {
            return Err("Invalid indices".into());
        }
        let reader = prim.reader(|b| Some(buffers[b.index()].as_slice()));
        let mat = prim.material();
        let pbr = mat.pbr_metallic_roughness();
        let base = pbr.base_color_texture();
        let trans = base.as_ref().and_then(|t| t.texture_transform());
        let uv_index = trans
            .as_ref()
            .and_then(|x| x.tex_coord())
            .unwrap_or_else(|| base.as_ref().map_or(0, |x| x.tex_coord()));
        let mut uv = reader.read_tex_coords(uv_index).map(|u| u.into_f32());
        let mut colors = reader.read_colors(0).map(|u| u.into_rgba_f32());
        let mut normals = reader.read_normals();
        let normal = matrix.inverse().transpose();
        let start = self.vertices.len() as u32;
        for pos in reader.read_positions().ok_or("Invalid position data")? {
            let a = matrix.transform_point3(V::from_array(pos));
            let n = normals
                .as_mut()
                .and_then(|v| v.next())
                .map_or(V::ZERO, |v| {
                    normal
                        .transform_vector3(V::from_array(v))
                        .normalize_or_zero()
                });
            let mut t = uv
                .as_mut()
                .and_then(|v| v.next())
                .map_or(P::ZERO, P::from_array);
            if let Some(x) = &trans {
                t = P::from_array(x.offset())
                    + P::from_angle(x.rotation()).rotate(t * P::from_array(x.scale()));
            }
            let [r, g, b, h] = colors.as_mut().and_then(|v| v.next()).unwrap_or([1.; 4]);
            let v = [a.x, a.y, a.z, n.x, n.y, n.z, t.x, t.y, r, g, b, h];
            if v.iter().any(|c| !c.is_finite() || c.abs() > 1e7) {
                return Err("Non-finite or out-of-range vertex".into());
            }
            self.min = self.min.min(a);
            self.max = self.max.max(a);
            self.vertices.push(v);
        }
        let indices = match reader.read_indices() {
            Some(i) => i.into_u32().collect::<Vec<_>>(),
            None => (0..count as u32).collect(),
        };
        if indices.iter().any(|i| *i >= count as u32) {
            return Err("Out-of-range triangle".into());
        }
        let first = self.indices.len() as u32;
        let flip = matrix.determinant() < 0.;
        for i in (2..indices.len()).step_by(if mode == Mode::Triangles { 3 } else { 1 }) {
            let a = if mode == Mode::TriangleFan { 0 } else { i - 2 };
            let mut t = [
                indices[a] + start,
                indices[i - 1] + start,
                indices[i] + start,
            ];
            if flip ^ (mode == Mode::TriangleStrip && i % 2 == 1) {
                t.swap(0, 1);
            }
            self.indices.extend(t);
        }
        let tex = |t: gltf::Texture<'_>| t.source().index();
        let textures = [
            base.as_ref().map(|t| tex(t.texture())),
            pbr.metallic_roughness_texture().map(|t| tex(t.texture())),
            mat.emissive_texture().map(|t| tex(t.texture())),
            mat.normal_texture().map(|t| tex(t.texture())),
            mat.occlusion_texture().map(|t| tex(t.texture())),
        ];
        let [r, g, b] = mat.emissive_factor();
        let factors = [
            pbr.base_color_factor(),
            [r, g, b, mat.unlit() as u8 as f32],
            [
                pbr.metallic_factor(),
                pbr.roughness_factor(),
                if mat.alpha_mode() == gltf::material::AlphaMode::Mask {
                    mat.alpha_cutoff().unwrap_or(0.5)
                } else {
                    -1.
                },
                (mat.alpha_mode() == gltf::material::AlphaMode::Blend) as u8 as f32,
            ],
            [
                mat.normal_texture().map_or(0., |n| n.scale()),
                mat.occlusion_texture().map_or(0., |n| n.strength()),
                mat.double_sided() as u8 as f32,
                0.,
            ],
        ];
        let wrap = base.map_or([gltf::texture::WrappingMode::Repeat; 2], |t| {
            [
                t.texture().sampler().wrap_s(),
                t.texture().sampler().wrap_t(),
            ]
        });
        self.parts.push(Part {
            range: first..self.indices.len() as u32,
            factors,
            textures,
            wrap,
        });
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenery_is_replaceable_and_not_an_edit() {
        let mut s = Studio::new();
        let p = s.doc.project.clone();
        s.stage = rect(0., 0., 800., 400.);
        for (name, bytes, count) in [
            (
                "Arcade",
                include_bytes!("../Examples/Arcade.glb").as_slice(),
                504,
            ),
            (
                "Steps",
                include_bytes!("../Examples/Steps.glb").as_slice(),
                192,
            ),
        ] {
            let m = Model::read(bytes).unwrap();
            assert_eq!(m.images.len(), 1);
            assert_eq!(m.indices.len(), count * 3);
            s.accept_scenery(Ok(Some((name.into(), m))));
            s.stage_action("plan");
            s.accept_scenery(Model::read(&bytes[..30]).map(|m| Some(("invalid".into(), m))));
            assert_eq!(s.scenery.name, name);
            assert_eq!(s.doc.project, p);
            assert!(s.undo.is_empty());
        }
        s.stage_action("clear");
        assert!(s.scenery.model.is_none());
        assert_eq!(s.serial, 0);
        assert_eq!(s.doc.project, p);
        assert!(s.undo.is_empty());
    }
}
