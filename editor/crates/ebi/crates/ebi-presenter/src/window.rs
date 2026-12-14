use crate::Player;
use ika::{
    compositing::wgpu_util::texture_view_2d,
    draw,
    gpu::{
        canvas::{Canvas, ImageSampling},
        scene::{self, GpuRenderer, SurfacePresenter},
        wgpu,
    },
};
use panko::{Color, Vec2};
use std::{sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Fullscreen, Window, WindowId},
};

const WINDOW_SIZE: (i32, i32) = (960, 540);

struct Stage {
    window: Arc<Window>,
    surface: SurfacePresenter,
    gpu: GpuRenderer,
    slide: Option<wgpu::TextureView>,
}

impl Stage {
    fn open(events: &ActiveEventLoop, title: &str) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(WINDOW_SIZE.0, WINDOW_SIZE.1));
        let window = Arc::new(
            events
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let surface = SurfacePresenter::with_alpha_mode(
            surface,
            &adapter,
            &[
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Rgba8Unorm,
            ],
            wgpu::PresentMode::Fifo,
            None,
        )?;
        scene::set_shared_device(device.clone(), queue.clone());
        let gpu = GpuRenderer::new(device, queue, surface.format());
        Ok(Self {
            window,
            surface,
            gpu,
            slide: None,
        })
    }

    fn redraw(&mut self, player: &mut Player) -> Result<(), String> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if let Some(recording) = player.frame(Instant::now())? {
            let slide = self.slide.get_or_insert_with(|| {
                texture_view_2d(
                    self.gpu.device(),
                    "Ebi slide",
                    [recording.width, recording.height],
                    self.gpu.format(),
                    1,
                    wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                )
                .1
            });
            recording.render_on(&mut self.gpu, slide)?;
        }
        let slide = self.slide.as_ref().ok_or("Missing initial slide")?;
        let extent = slide.texture().size();
        let source = Vec2::new(extent.width as f32, extent.height as f32);
        let viewport = Vec2::new(size.width as f32, size.height as f32);
        let fitted = source * (viewport / source).min_element();
        let canvas = Canvas::new([size.width, size.height]);
        canvas.translate((viewport - fitted) * 0.5);
        canvas.image_view_premultiplied(
            draw::rect_size(fitted.to_array()),
            slide,
            1.,
            ImageSampling::Linear,
        );
        if !self
            .surface
            .present_with(&mut self.gpu, &canvas, Color::BLACK, || {
                self.window.pre_present_notify()
            })?
            || player.animating()
        {
            self.window.request_redraw();
        }
        Ok(())
    }
}

struct App<'a> {
    title: &'a str,
    player: Player,
    stage: Option<Stage>,
    modifiers: ModifiersState,
    result: Result<(), String>,
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.stage.is_some() {
            return;
        }
        match Stage::open(events, self.title) {
            Ok(stage) => {
                self.player.next(Instant::now());
                stage.window.request_redraw();
                self.stage = Some(stage);
            }
            Err(error) => {
                self.result = Err(error);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(stage) = &mut self.stage else {
            return;
        };
        let window = &stage.window;
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(_) | WindowEvent::Occluded(false) => window.request_redraw(),
            WindowEvent::RedrawRequested => {
                if let Err(error) = stage.redraw(&mut self.player) {
                    self.result = Err(error);
                    events.exit();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Released
                    && !self.modifiers.intersects(
                        ModifiersState::CONTROL | ModifiersState::ALT | ModifiersState::SUPER,
                    ) =>
            {
                match event.logical_key {
                    Key::Named(NamedKey::ArrowRight | NamedKey::PageDown | NamedKey::Space) => {
                        self.player.next(Instant::now())
                    }
                    Key::Named(NamedKey::ArrowLeft | NamedKey::PageUp) => self.player.previous(),
                    Key::Named(NamedKey::F11) => window.set_fullscreen(
                        window
                            .fullscreen()
                            .is_none()
                            .then_some(Fullscreen::Borderless(None)),
                    ),
                    Key::Named(NamedKey::Escape) => window.set_fullscreen(None),
                    _ => return,
                }
                window.request_redraw();
            }
            _ => {}
        }
    }
}

pub fn run(title: &str, player: Player) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    events.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        title,
        player,
        stage: None,
        modifiers: ModifiersState::empty(),
        result: Ok(()),
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.result
}
