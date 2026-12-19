use crate::*;
use wgpu::*;
pub struct Reference {
    data: Vec<[f32; 4]>,
    key: Vec<f32>,
    pipe: ComputePipeline,
    bind: BindGroup,
    params: Buffer,
    pub view: TextureView,
}
impl Reference {
    pub fn new(d: &Device) -> Self {
        let module = d.create_shader_module(include_wgsl!("reference.wgsl"));
        let pipe = d.create_compute_pipeline(&ComputePipelineDescriptor {
            layout: None,
            module: &module,
            label: Some("Two bounce reference"),
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buf = |size, usage| {
            d.create_buffer(&BufferDescriptor {
                size,
                usage,
                mapped_at_creation: false,
                label: None,
            })
        };
        let params = buf(1104, BufferUsages::UNIFORM | BufferUsages::COPY_DST);
        let accum = buf(384 * 256 * 16, BufferUsages::STORAGE);
        let view = d
            .create_texture(&TextureDescriptor {
                label: None,
                size: Extent3d {
                    width: 384,
                    height: 256,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let bind = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: accum.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(&view),
                },
            ],
        });
        Self {
            data: vec![],
            key: vec![],
            pipe,
            bind,
            params,
            view,
        }
    }
    pub fn render(&mut self, s: &mut Studio, g: &Gpu) {
        let (eye, m) = s.camera.frame(s.view());
        let mut key = m.to_cols_array().to_vec();
        key.push(s.serial as f32);
        key.push(s.black as u8 as f32);
        key.push(s.rig.revision as f32);
        key.push(s.floor_y());
        if key != self.key || s.spp == 0 {
            self.key = key;
            s.spp = 0;
            self.data = m.inverse().to_cols_array_2d().to_vec();
            self.data.push(eye.extend(0.).to_array());
            self.data.extend((0..32).map(|j| {
                (if j < s.visible_count() {
                    s.world(j)
                } else {
                    V::splat(-10000.)
                })
                .extend(if s.camera.ortho { 0. } else { 1. })
                .to_array()
            }));
            self.data
                .extend((0..32).map(|j| s.rgb(j).extend(s.floor_y()).to_array()));
        }
        if s.spp >= 256 {
            return;
        }
        self.data[4][3] = s.spp as f32;
        g.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&self.data));
        let mut e = g.device.create_command_encoder(&Default::default());
        {
            let mut pass = e.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(48, 32, 1)
        }
        g.queue.submit([e.finish()]);
        s.spp += 1;
    }
}
