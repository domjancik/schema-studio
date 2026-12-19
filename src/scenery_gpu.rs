use crate::scenery::Model;
use crate::*;
use wgpu::{util::DeviceExt, *};

struct Uploaded {
    id: u64,
    vertices: Buffer,
    indices: Buffer,
    batches: Vec<(std::ops::Range<u32>, BindGroup, bool)>,
}
pub struct Props {
    solid: RenderPipeline,
    glass: RenderPipeline,
    camera: Buffer,
    cached: Option<Uploaded>,
}
impl Props {
    pub fn new(device: &Device, target: TextureFormat) -> Self {
        let shader = device.create_shader_module(include_wgsl!("scenery.wgsl"));
        let pipeline = |glass: bool| {
            device.create_render_pipeline(&RenderPipelineDescriptor{
            label:Some("Scenery"),layout:None,
            vertex:VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[VertexBufferLayout{
                array_stride:48,step_mode:VertexStepMode::Vertex,
                attributes:&vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4],
            }]},
            primitive:Default::default(),
            depth_stencil:Some(DepthStencilState{format:TextureFormat::Depth24Plus,depth_write_enabled:!glass,depth_compare:CompareFunction::LessEqual,stencil:Default::default(),bias:Default::default()}),
            multisample:MultisampleState{count:4,..Default::default()},
            fragment:Some(FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(ColorTargetState{format:target,blend:glass.then_some(BlendState::ALPHA_BLENDING),write_mask:ColorWrites::ALL})]}),
            multiview:None,cache:None,
        })
        };
        Self {
            solid: pipeline(false),
            glass: pipeline(true),
            camera: device.create_buffer(&BufferDescriptor {
                label: None,
                size: 80,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            cached: None,
        }
    }
    fn upload(&self, device: &Device, queue: &Queue, id: u64, m: &Model) -> Uploaded {
        let buf = |contents: &[u8], usage| {
            device.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let vertices = buf(bytemuck::cast_slice(&m.vertices), BufferUsages::VERTEX);
        let indices = buf(bytemuck::cast_slice(&m.indices), BufferUsages::INDEX);
        let texture = |width, height, data: &[u8]| {
            device
                .create_texture_with_data(
                    queue,
                    &TextureDescriptor {
                        label: None,
                        size: Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba8Unorm,
                        usage: TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    util::TextureDataOrder::LayerMajor,
                    data,
                )
                .create_view(&Default::default())
        };
        let white = texture(1, 1, &[255; 4]);
        let images = m
            .images
            .iter()
            .map(|x| texture(x.width(), x.height(), x.as_raw()))
            .collect::<Vec<_>>();
        let batches = m
            .parts
            .iter()
            .map(|p| {
                let material = buf(bytemuck::cast_slice(&p.factors), BufferUsages::UNIFORM);
                let wrap = |x| match x {
                    gltf::texture::WrappingMode::ClampToEdge => AddressMode::ClampToEdge,
                    gltf::texture::WrappingMode::MirroredRepeat => AddressMode::MirrorRepeat,
                    _ => AddressMode::Repeat,
                };
                let sampler = device.create_sampler(&SamplerDescriptor {
                    address_mode_u: wrap(p.wrap[0]),
                    address_mode_v: wrap(p.wrap[1]),
                    mag_filter: FilterMode::Linear,
                    min_filter: FilterMode::Linear,
                    ..Default::default()
                });
                let glass = p.factors[2][3] > 0.;
                let layout = if glass { &self.glass } else { &self.solid }.get_bind_group_layout(0);
                let mut entries = vec![
                    BindGroupEntry {
                        binding: 0,
                        resource: self.camera.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: material.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 2,
                        resource: BindingResource::Sampler(&sampler),
                    },
                ];
                for (i, index) in p.textures.iter().enumerate() {
                    entries.push(BindGroupEntry {
                        binding: 3 + i as u32,
                        resource: BindingResource::TextureView(
                            index.and_then(|j| images.get(j)).unwrap_or(&white),
                        ),
                    });
                }
                let bind = device.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &layout,
                    entries: &entries,
                });
                (p.range.clone(), bind, glass)
            })
            .collect();
        Uploaded {
            id,
            vertices,
            indices,
            batches,
        }
    }
    pub fn sync(&mut self, device: &Device, queue: &Queue, s: &Studio) {
        let Some(model) = &s.scenery.model else {
            self.cached = None;
            return;
        };
        let id = s.scenery.generation;
        if self.cached.as_ref().is_none_or(|m| m.id != id) {
            self.cached = None;
            self.cached = Some(self.upload(device, queue, id, model));
        }
        let (eye, m) = s.camera.frame(s.view());
        let mut camera = [[0.; 4]; 5];
        camera[..4].copy_from_slice(&m.to_cols_array_2d());
        camera[4] = if s.camera.ortho {
            s.camera.axes().2.extend(0.)
        } else {
            eye.extend(1.)
        }
        .to_array();
        queue.write_buffer(&self.camera, 0, bytemuck::cast_slice(&camera));
    }
    pub fn paint(&self, p: &mut RenderPass<'_>) {
        if let Some(m) = &self.cached {
            p.set_vertex_buffer(0, m.vertices.slice(..));
            p.set_index_buffer(m.indices.slice(..), IndexFormat::Uint32);
            for (range, bind, glass) in &m.batches {
                p.set_pipeline(if *glass { &self.glass } else { &self.solid });
                p.set_bind_group(0, bind, &[]);
                p.draw_indexed(range.clone(), 0, 0..1);
            }
        }
    }
}
