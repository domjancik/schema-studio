use crate::*;
use std::sync::Arc;
use wgpu::*;
use winit::{
    dpi::LogicalSize,
    event::*,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::Key,
    window::Window,
};
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    fn touchDisplay() -> bool;
    fn appleKeyboard() -> bool;
    pub(crate) fn installStudio();
    pub(crate) fn studioInstalled() -> bool;
}
pub(crate) fn apple_keyboard() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        static APPLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *APPLE.get_or_init(|| appleKeyboard())
    }
    #[cfg(not(target_arch = "wasm32"))]
    cfg!(target_os = "macos")
}

// Option may produce a dead key or a symbol instead of the shortcut letter.
// Only recover the physical key on the canvas. Text fields keep composed text.
fn option_key(code: winit::keyboard::PhysicalKey) -> Option<&'static str> {
    use winit::keyboard::{KeyCode, PhysicalKey};
    Some(match code {
        PhysicalKey::Code(KeyCode::KeyB) => "b",
        PhysicalKey::Code(KeyCode::KeyE) => "e",
        PhysicalKey::Code(KeyCode::KeyM) => "m",
        PhysicalKey::Code(KeyCode::KeyP) => "p",
        PhysicalKey::Code(KeyCode::Equal) => "=",
        PhysicalKey::Code(KeyCode::Minus) => "-",
        PhysicalKey::Code(KeyCode::Digit0) => "0",
        _ => return None,
    })
}
pub const FACE: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
pub fn logo() -> Vec<u8> {
    image::load_from_memory(include_bytes!("../assets/schema-logo-dark-512.png"))
        .unwrap()
        .to_rgba8()
        .into_raw()
}
pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    pub config: SurfaceConfiguration,
    pub scale: f32,
    pipe: RenderPipeline,
    sampler: Sampler,
    mirrors: Vec<(Box2, TextureView)>,
    pending: std::cell::RefCell<Option<CommandEncoder>>,
}
impl Gpu {
    fn new(device: Device, queue: Queue, config: SurfaceConfiguration) -> Self {
        let module = device.create_shader_module(include_wgsl!("copy.wgsl"));
        let pipe = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Composite"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            cache: None,
            multiview: None,
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device,
            queue,
            config,
            pipe,
            sampler,
            mirrors: Vec::new(),
            pending: Default::default(),
            scale: 1.,
        }
    }
    pub fn display(
        &self,
        view: &TextureView,
        src: Option<&TextureView>,
        at: P,
        size: P,
        clear: bool,
    ) {
        let make_bind = |t: &TextureView| {
            self.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.pipe.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(t),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let bind = src.map(make_bind);
        let extra: Vec<_> = if clear {
            self.mirrors
                .iter()
                .map(|(r, t)| (*r, make_bind(t)))
                .collect()
        } else {
            vec![]
        };
        let mut e = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = e.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: if clear {
                            LoadOp::Clear(Color {
                                r: 0.063,
                                g: 0.086,
                                b: 0.133,
                                a: 1.,
                            })
                        } else {
                            LoadOp::Load
                        },
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if let Some(b) = bind {
                pass.set_viewport(at.x, at.y, size.x, size.y, 0., 1.);
                pass.set_pipeline(&self.pipe);
                pass.set_bind_group(0, &b, &[]);
                pass.draw(0..3, 0..1);
                if clear {
                    for (r, texture) in &extra {
                        pass.set_bind_group(0, texture, &[]);
                        let a = (r.at() * self.scale).round();
                        let sz = (r.size() * self.scale)
                            .round()
                            .min(p(self.config.width as f32, self.config.height as f32) - a);
                        if sz.min_element() > 0. && a.min_element() >= 0. {
                            pass.set_viewport(a.x, a.y, sz.x, sz.y, 0., 1.);
                            pass.draw(0..3, 0..1)
                        }
                    }
                }
            }
        }
        if clear {
            self.pending.replace(Some(e));
        } else {
            let stage = self.pending.take().unwrap();
            self.queue.submit([stage.finish(), e.finish()]);
        }
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
#[allow(deprecated)]
pub async fn start() {
    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();
        if web_sys::window().is_none() {
            return;
        }
    }
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetMessageExtraInfo, MSG, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
            WM_RBUTTONUP,
        };
        use winit::platform::windows::EventLoopBuilderExtWindows;
        builder.with_msg_hook(|ptr| {
            // SAFETY: winit lends us the current MSG for the lifetime of this hook.
            // Windows marks mouse events synthesized from a touch with MI_WP_SIGNATURE
            // and bit 7. Ignore those duplicates while retaining real mouse and pen.
            let kind = unsafe { (*ptr.cast::<MSG>()).message };
            matches!(
                kind,
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            ) && (unsafe { GetMessageExtraInfo() } as u32 & 0xffffff80) == 0xff515780
        });
    }
    let ev = builder.build().unwrap();
    let attrs = Window::default_attributes()
        .with_visible(!cfg!(target_os = "windows"))
        .with_title("Schéma Studio")
        .with_inner_size(if setting("trial").is_some() {
            LogicalSize::new(1280., 800.)
        } else {
            LogicalSize::new(1440., 900.)
        })
        .with_min_inner_size(if cfg!(target_arch = "wasm32") {
            LogicalSize::new(1., 1.)
        } else {
            LogicalSize::new(320., 320.)
        })
        .with_window_icon(winit::window::Icon::from_rgba(logo(), 512, 512).ok());
    #[cfg(target_arch = "wasm32")]
    let attrs = {
        use wasm_bindgen::JsCast;
        use winit::platform::web::WindowAttributesExtWebSys;
        let w = web_sys::window().unwrap();
        let c = w
            .document()
            .unwrap()
            .get_element_by_id("studio")
            .unwrap()
            .dyn_into()
            .unwrap();
        attrs.with_canvas(Some(c)).with_inner_size(LogicalSize::new(
            w.inner_width().unwrap().as_f64().unwrap(),
            w.inner_height().unwrap().as_f64().unwrap(),
        ))
    };
    let win = Arc::new(ev.create_window(attrs).unwrap());
    win.set_ime_allowed(true);
    let mut options = InstanceDescriptor::from_env_or_default();
    #[cfg(target_os = "windows")]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        options.backends = Backends::DX12;
    }
    let inst = Instance::new(&options);
    let surface = inst.create_surface(win.clone()).unwrap();
    let adapter = inst
        .request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        adapter.limits().max_compute_workgroup_size_x >= 256,
        "This display needs WebGPU compute. The capture runtime can run independently."
    );
    let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
    let mut config = surface.get_default_config(&adapter, 1280, 800).unwrap();
    config.format = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| !f.is_srgb())
        .unwrap_or(config.format);
    config.present_mode = PresentMode::Fifo;
    #[cfg(not(target_arch = "wasm32"))]
    {
        if surface
            .get_capabilities(&adapter)
            .present_modes
            .contains(&PresentMode::Mailbox)
        {
            config.present_mode = PresentMode::Mailbox;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!(
        "{:?} {:?} {:?}",
        adapter.get_info(),
        config,
        device.limits()
    );
    let mut gpu = Gpu::new(device, queue, config);
    let mut ui = ink::Ui::new(&adapter, &gpu);
    let mut stage: Option<gpu::Stage> = None;
    let mut secondary: Vec<gpu::Stage> = vec![];
    #[cfg(feature = "dev-reload")]
    let mut reload = crate::dev_reload::Runtime::new();
    let mut s = Studio::new();
    #[cfg(feature = "dev-reload")]
    reload.restore(&mut s, &win);
    #[cfg(target_arch = "wasm32")]
    {
        s.display.touch = touchDisplay();
        // The desktop example demonstrates a nested driver. Start the phone
        // example at its fixture layer so Solid color is directly reachable.
        if s.display.touch && win.inner_size().width as f64 / win.scale_factor() < 850. {
            s.doc.switch(s.doc.fixture.clone(), 0);
            s.publish(false);
        }
    }
    let mut dirty = true;
    let mut reference: Option<reference::Reference> = None;
    let mut at = P::ZERO;
    let mut contacts = crate::touch::Contacts::default();
    // WebGPU submits asynchronously. Stop feeding stale frames into a busy
    // queue, while still allowing input events and the capture worker to run.
    #[cfg(target_arch = "wasm32")]
    let inflight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    #[cfg(target_os = "windows")]
    let mut access = access::Access::new(&win);
    #[cfg(target_os = "windows")]
    win.set_visible(true);
    let mut mods = winit::keyboard::ModifiersState::empty();
    win.request_redraw();
    #[cfg(target_arch = "wasm32")]
    let viewport = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .get_element_by_id("studio")
        .unwrap();
    let go = move |ev: Event<()>, el: &ActiveEventLoop| {
        if matches!(
            ev,
            Event::NewEvents(winit::event::StartCause::ResumeTimeReached { .. })
        ) {
            win.request_redraw()
        }
        let Event::WindowEvent { event, .. } = ev else {
            return;
        };
        if !matches!(
            &event,
            WindowEvent::RedrawRequested | WindowEvent::Occluded(_)
        ) && (s.paused || s.mode == "idle")
        {
            win.request_redraw()
        }
        match event {
            WindowEvent::CloseRequested => {
                s.stop_output("");
                el.exit()
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DroppedFile(path) => {
                s.request_scenery(Some(path));
                win.request_redraw();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                contacts.reset(&mut s);
                dirty = true;
                win.request_redraw()
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_arch = "wasm32")]
                if inflight.load(std::sync::atomic::Ordering::Relaxed) >= 2 {
                    win.request_redraw();
                    return;
                }
                // The browser can report a CSS-sized content box even on high-DPI
                // screens. Use the same device scale as winit's contact locations.
                #[cfg(target_arch = "wasm32")]
                let wh = {
                    let size = LogicalSize::new(
                        viewport.client_width().max(1) as f64,
                        viewport.client_height().max(1) as f64,
                    );
                    size.to_physical::<u32>(win.scale_factor())
                };
                #[cfg(not(target_arch = "wasm32"))]
                let wh = win.inner_size();
                if wh.width == 0 || wh.height == 0 {
                    return;
                }
                let phys = p(wh.width as f32, wh.height as f32);
                let previous = gpu.scale;
                let dt = if s.paused || dirty || s.mode == "idle" {
                    0.
                } else {
                    (now() - s.last) as f32
                };
                gpu.scale = s.display.update(phys, win.scale_factor() as f32, dt);
                if gpu.scale != previous {
                    at *= previous / gpu.scale;
                    s.at *= previous / gpu.scale;
                    contacts.reset(&mut s);
                }
                let size = phys / gpu.scale;
                if dirty || gpu.config.width != wh.width || gpu.config.height != wh.height {
                    gpu.config.width = wh.width;
                    gpu.config.height = wh.height;
                    surface.configure(&gpu.device, &gpu.config);
                    dirty = false
                }
                let was_animating =
                    s.quick.animating(s.time) || s.motions.values().any(|m| m.moving);
                if !contacts.scrolling() && !contacts.waiting_for_tab(&s)
                    && !was_animating
                    && !((crate::phone::compact(size) || s.display.touch && s.touch_input)
                        && (s.field.is_some()
                            || s.browser.editing
                            || s.selector.is_some()
                            || s.picker.is_some()
                            || s.palette.as_ref().is_some_and(|m| m.typing)))
                    && (s.mode == "idle"
                        || s.mode == "soak" && now() - s.start >= 610.
                        || s.paused
                            && s.toast <= 0.
                            && s.drag.is_none()
                            && !s.trace_mode
                            && !s.picker.as_ref().is_some_and(|m| m.opening(s.time)))
                {
                    el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                        web_time::Instant::now() + std::time::Duration::from_secs(1),
                    ))
                } else {
                    #[cfg(target_arch = "wasm32")]
                    win.request_redraw();
                    #[cfg(not(target_arch = "wasm32"))]
                    el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                        web_time::Instant::now() + std::time::Duration::from_micros(8200),
                    ));
                }
                let t0 = now();
                let frame = match surface.get_current_texture() {
                    Ok(f) => f,
                    Err(_) => {
                        dirty = true;
                        return;
                    }
                };
                let t1 = now();
                #[cfg(feature = "dev-reload")]
                if reload.before(&mut s, &win, contacts.active()) {
                    el.exit();
                    return;
                }
                contacts.animate(&mut s, now());
                s.frame(size);
                #[cfg(feature = "dev-reload")]
                reload.after(&mut s);
                // A newly started transition needs a second frame even while paused.
                if !was_animating
                    && (s.quick.animating(s.time) || s.motions.values().any(|m| m.moving))
                {
                    win.request_redraw();
                }
                #[cfg(target_os = "windows")]
                if s.tick % 8 == 1 {
                    access.update(&mut s, gpu.scale);
                }
                let t2 = now();
                gpu.mirrors.clear();
                let primary = (s.stage, s.camera);
                secondary.truncate(s.mirrors.len());
                for (i, (r, camera)) in s.mirrors.iter().copied().enumerate() {
                    let sz = (r.size() * gpu.scale * s.display.scene).round().max(P::ONE);
                    let extent = [sz.x as u32, sz.y as u32];
                    if secondary.len() == i {
                        secondary.push(gpu::Stage::new(
                            &gpu.device,
                            extent,
                            TextureFormat::Rgba8Unorm,
                        ))
                    }
                    let renderer = &mut secondary[i];
                    if renderer.size != extent {
                        renderer.resize(&gpu.device, extent)
                    }
                    s.stage = r;
                    s.camera = camera;
                    renderer.paint(&s, &gpu.device, &gpu.queue, None);
                    gpu.mirrors.push((r, renderer.view.clone()));
                }
                (s.stage, s.camera) = primary;
                let out = frame.texture.create_view(&Default::default());
                let px = (s.view() * gpu.scale).round();
                let pos = (s.stage.at() * gpu.scale).round();
                if s.stage.w < 1. || s.stage.h < 1. {
                    stage = None;
                    reference = None;
                    gpu.display(&out, None, P::ZERO, phys, true)
                } else if s.trace_mode {
                    stage = None;
                    let rt =
                        reference.get_or_insert_with(|| reference::Reference::new(&gpu.device));
                    rt.render(&mut s, &gpu);
                    gpu.display(&out, Some(&rt.view), pos, px.min(phys - pos), true)
                } else {
                    reference = None;
                    let render = (px * s.display.scene).round().max(P::ONE);
                    let extent = [render.x as u32, render.y as u32];
                    let st = stage.get_or_insert_with(|| {
                        gpu::Stage::new(&gpu.device, extent, TextureFormat::Rgba8Unorm)
                    });
                    if st.size != extent {
                        st.resize(&gpu.device, extent)
                    }
                    st.paint(&s, &gpu.device, &gpu.queue, None);
                    gpu.display(&out, Some(&st.view), pos, px.min(phys - pos), true)
                }
                let t3 = now();
                ui.draw(&gpu, &out, &mut s);
                #[cfg(target_arch = "wasm32")]
                {
                    use std::sync::atomic::Ordering;
                    let count = inflight.clone();
                    count.fetch_add(1, Ordering::Relaxed);
                    gpu.queue.on_submitted_work_done(move || {
                        count.fetch_sub(1, Ordering::Relaxed);
                    });
                }
                let t4 = now();
                win.pre_present_notify();
                frame.present();
                let t5 = now();
                if !s.mode.is_empty() && s.tick % 30 == 1 {
                    eprintln!(
                        "acquire/update/stage/UI/present ms {:.2?}",
                        [t1 - t0, t2 - t1, t3 - t2, t4 - t3, t5 - t4].map(|a| a * 1000.)
                    )
                }
            }
            WindowEvent::Touch(t) => {
                let q = p(t.location.x as f32, t.location.y as f32) / gpu.scale;
                contacts.contact(&mut s, t.id, t.phase, q, now());
            }
            WindowEvent::CursorMoved { position, .. } if !contacts.active() => {
                s.touch_input = false;
                at = p(position.x as f32, position.y as f32) / gpu.scale;
                s.motion(at)
            }
            WindowEvent::CursorLeft { .. } if !contacts.active() && s.drag.is_none() => {
                s.at = p(-100., -100.);
            }
            WindowEvent::Focused(false) => {
                #[cfg(target_arch = "wasm32")]
                if crate::bridge::editingPhone() {
                    return;
                }
                mods = winit::keyboard::ModifiersState::empty();
                s.multi = false;
                contacts.reset(&mut s);
                if s.active_text().is_some() {
                    s.abort_drag()
                } else {
                    s.cancel()
                }
            }
            WindowEvent::ModifiersChanged(a) => {
                mods = a.state();
                s.multi = mods.shift_key()
            }
            WindowEvent::MouseInput { state, button, .. } if !contacts.active() => {
                contacts.stop();
                s.touch_input = false;
                if state.is_pressed() {
                    s.down(at, button == MouseButton::Right)
                } else {
                    s.up(at)
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !contacts.active() => {
                contacts.stop();
                s.touch_input = false;
                let amount = match delta {
                    MouseScrollDelta::LineDelta(x, y) => p(x, y) * 38.,
                    MouseScrollDelta::PixelDelta(v) => p(v.x as f32, v.y as f32) / gpu.scale,
                };
                s.wheel(
                    at,
                    amount,
                    mods.control_key() || (apple_keyboard() && mods.super_key()),
                );
            }
            WindowEvent::PinchGesture { delta, .. } if !contacts.active() => {
                contacts.stop();
                s.pad_gesture(at, P::ZERO, 1. + delta as f32, 0.)
            }
            WindowEvent::PanGesture { delta, .. } if !contacts.active() => {
                contacts.stop();
                s.pad_gesture(at, p(delta.x, delta.y) / gpu.scale, 1., 0.)
            }
            WindowEvent::RotationGesture { delta, .. } if !contacts.active() => {
                contacts.stop();
                s.pad_gesture(at, P::ZERO, 1., -delta.to_radians())
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let k = match event.logical_key {
                    Key::Character(c) => c.to_string(),
                    Key::Named(n) => format!("{n:?}").to_lowercase(),
                    _ => String::new(),
                };
                let k = if mods.alt_key() && apple_keyboard() && (k.is_empty() || !k.is_ascii()) {
                    option_key(event.physical_key)
                        .filter(|_| s.active_text().is_none())
                        .unwrap_or(&k)
                } else {
                    &k
                };
                contacts.stop();
                if k == "escape" {
                    contacts.reset(&mut s)
                }
                s.key_event(
                    k,
                    mods.control_key() || mods.super_key(),
                    mods.shift_key(),
                    mods.alt_key(),
                    event.repeat,
                )
            }
            WindowEvent::Ime(Ime::Commit(t)) => s.commit_text(&t),
            _ => {}
        }
    };
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        ev.spawn(go)
    }
    #[cfg(not(target_arch = "wasm32"))]
    ev.run(go).unwrap();
}
