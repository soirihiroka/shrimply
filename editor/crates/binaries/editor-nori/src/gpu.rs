use ika::gpu::{
    canvas::Canvas,
    scene::{GpuRenderer, SurfacePresenter},
    wgpu,
};
#[cfg(not(target_arch = "wasm32"))]
use nori_winit::popup::{PopupLayout, PopupSpace, PopupWindow};
use panko::Color;
#[cfg(not(target_arch = "wasm32"))]
use {
    panko::{Affine2, Vec2},
    shrimply_components_nori::Rect,
    std::sync::Arc,
    winit::{event_loop::ActiveEventLoop, window::Window},
};

#[cfg(target_arch = "wasm32")]
pub(crate) static WEBGPU_ADAPTER: std::sync::OnceLock<Box<str>> = std::sync::OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
struct Popup {
    window: Arc<PopupWindow>,
    request: (PopupLayout, f32, Vec2),
    shrink: Option<f32>,
    presenter: SurfacePresenter,
    frame: Option<Canvas>,
    clear: Color,
    backdrop: Option<wgpu::TextureView>,
}

#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_preview_render_vulkan::worker::Frame as VideoFrame;

#[cfg(not(target_arch = "wasm32"))]
pub type VideoStream = Option<(u64, bool, wgpu::TextureView)>;

pub struct Gpu {
    instance: wgpu::Instance,
    surface_adapter: wgpu::Adapter,
    present_mode: wgpu::PresentMode,
    #[cfg(not(target_arch = "wasm32"))]
    popup: Option<Popup>,
    pub(super) presenter: Option<SurfacePresenter>,
    pub renderer: GpuRenderer,
    #[cfg(not(target_arch = "wasm32"))]
    pub adapter: wgpu::AdapterInfo,
    pub transparent_surface: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub backdrop: crate::window::wallpaper::Backdrop,
    #[cfg(not(target_arch = "wasm32"))]
    video_renderer: Option<ika_video_render::Renderer>,
    #[cfg(not(target_arch = "wasm32"))]
    video: VideoStream,
    vram_budget_gen: u64,
}

impl Gpu {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        // Wayland FIFO can stall the next drawable on an idle compositor.
        // Prefer the latest frame when supported. Winit still paces redraws.
        let present_mode = if window
            .window_handle()
            .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)))
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let surface = instance
            .create_surface(window)
            .map_err(|error| error.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| format!("No graphics adapter for the Nori window: {error}"))?;
        let (device, queue) = pollster::block_on(ika::gpu::wgpu_util::request_device(
            &adapter,
            &wgpu::DeviceDescriptor {
                label: Some("Nori editor"),
                required_features: ika::gpu::wgpu_util::pipeline_cache_features(&adapter),
                required_limits: adapter.limits(),
                ..Default::default()
            },
        ))?;
        ika::gpu::wgpu_util::register_adapter_memory_budget(&adapter);
        if let Ok(cache_dir) = shrimply_preferences_core::cache_directory() {
            ika::gpu::wgpu_util::init_pipeline_cache(
                &adapter,
                &device,
                &cache_dir.join("wgpu-pipelines"),
            );
        }
        Self::with_surface(surface, &instance, &adapter, device, queue, present_mode)
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn for_canvas(canvas: web_sys::HtmlCanvasElement) -> Result<Self, String> {
        use shrimply_preferences_core as preferences;
        let power_preference =
            match preferences::snapshot(&preferences::open_with_defaults()).webgpu_power {
                1 => wgpu::PowerPreference::None,
                2 => wgpu::PowerPreference::LowPower,
                _ => wgpu::PowerPreference::HighPerformance,
            };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Nori editor"),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        ika::gpu::wgpu_util::register_adapter_memory_budget(&adapter);
        if let Some(device) = device.as_webgpu()
            && let info = device.adapter_info()
            && !info.is_undefined()
            && !info.is_null()
        {
            let name = if info.description().is_empty() {
                format!("{} {}", info.vendor(), info.architecture())
            } else {
                info.description()
            };
            if !name.trim().is_empty() {
                let _ = WEBGPU_ADAPTER.set(name.trim().into());
            }
        }
        device.set_device_lost_callback(|reason, message| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                crate::startup_error(&format!(
                    "WebGPU connection lost. Reload Shrimply to reconnect. {message}"
                ));
            }
        });
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let gpu = Self::with_surface(
            surface,
            &instance,
            &adapter,
            device,
            queue,
            wgpu::PresentMode::Fifo,
        )?;
        if let Some(error) = validation.pop().await {
            return Err(error.to_string());
        }
        Ok(gpu)
    }

    fn with_surface(
        surface: wgpu::Surface<'static>,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        present_mode: wgpu::PresentMode,
    ) -> Result<Self, String> {
        let alpha_mode = if cfg!(target_os = "android") {
            None
        } else {
            let alpha_modes = surface.get_capabilities(adapter).alpha_modes;
            [
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::Inherit,
            ]
            .into_iter()
            .find(|mode| alpha_modes.contains(mode))
        };
        #[cfg(target_arch = "wasm32")]
        let formats = surface.get_capabilities(adapter).formats;
        #[cfg(not(target_arch = "wasm32"))]
        let formats = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ];
        let presenter = SurfacePresenter::with_alpha_mode(
            surface,
            adapter,
            &formats,
            present_mode,
            alpha_mode,
        )?
        .with_low_latency();
        #[cfg(not(target_arch = "wasm32"))]
        {
            ika::gpu::scene::set_shared_device(device.clone(), queue.clone());
            ika_video_render::device::set_shared_device(device.clone(), queue.clone());
        }
        Ok(Self {
            instance: instance.clone(),
            surface_adapter: adapter.clone(),
            present_mode,
            #[cfg(not(target_arch = "wasm32"))]
            popup: None,
            renderer: GpuRenderer::new(device, queue, presenter.format()),
            #[cfg(not(target_arch = "wasm32"))]
            adapter: adapter.get_info(),
            transparent_surface: alpha_mode.is_some(),
            #[cfg(not(target_arch = "wasm32"))]
            backdrop: Default::default(),
            presenter: Some(presenter),
            #[cfg(not(target_arch = "wasm32"))]
            video_renderer: None,
            #[cfg(not(target_arch = "wasm32"))]
            video: None,
            vram_budget_gen: ika::gpu::wgpu_util::gpu_cache_budget_generation(),
        })
    }

    #[cfg(target_os = "android")]
    pub fn suspend(&mut self) {
        self.presenter = None;
    }

    #[cfg(target_os = "android")]
    pub fn resume(&mut self, window: Arc<Window>) -> Result<(), String> {
        if self.presenter.is_none() {
            self.presenter = Some(self.presenter_for(window)?);
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn buffer_view(
        &mut self,
        buffer: &ika_video_render::Buffer,
        size: [u32; 2],
        mipmaps: bool,
    ) -> Result<wgpu::TextureView, String> {
        if let Some((prev_id, prev_mips, view)) = &self.video
            && *prev_id == buffer.id()
            && (!mipmaps || *prev_mips)
        {
            return Ok(view.clone());
        }
        unpack_buffer(&mut self.video_renderer, buffer, size, mipmaps)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn video_view(
        &mut self,
        frame: Option<&VideoFrame>,
        mipmaps: bool,
        stream: Option<&mut VideoStream>,
    ) -> Result<Option<wgpu::TextureView>, String> {
        let slot = stream.unwrap_or(&mut self.video);
        let Some(frame) = frame else {
            *slot = None;
            return Ok(None);
        };
        let id = frame.rendered.id();
        if let Some((prev_id, prev_mips, view)) = slot
            && *prev_id == id
            && *prev_mips == mipmaps
        {
            return Ok(Some(view.clone()));
        }
        let view = unpack_buffer(
            &mut self.video_renderer,
            &frame.rendered,
            [frame.width, frame.height],
            mipmaps,
        )?;
        *slot = Some((id, mipmaps, view.clone()));
        Ok(Some(view))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn popup_offset(&self, id: winit::window::WindowId) -> Option<Vec2> {
        let popup = self.popup.as_ref()?;
        (popup.window.native()?.id() == id).then_some(popup.window.placement.offset)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn popup_closed(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.window.closed())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn popup_has_focus(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.window.has_focus())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn popup_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        space: PopupSpace,
        layout: PopupLayout,
        shrink: f32,
        surface_color: Color,
        parent: Option<([u32; 2], f32)>,
    ) -> Result<nori_ui::dropdown::DropdownSurface<'_>, String> {
        let request = (layout, space.scale, space.available.min);
        if self.popup.as_ref().is_none_or(|p| p.request != request) {
            self.popup = None;
            let window = space.create(event_loop, layout)?;
            let alpha = space
                .composited
                .then_some(wgpu::CompositeAlphaMode::PreMultiplied);
            let presenter =
                self.create_presenter(window.clone(), wgpu::PresentMode::Fifo, alpha)?;
            self.popup = Some(Popup {
                window,
                presenter,
                request,
                shrink: None,
                frame: None,
                clear: Color::TRANSPARENT,
                backdrop: None,
            });
        }
        let popup = self.popup.as_mut().unwrap();
        if popup.shrink != Some(shrink) {
            #[cfg(target_os = "linux")]
            popup
                .window
                .shape(&space, layout, shrink, popup.shrink.is_none())?;
            if popup.shrink.is_none() {
                popup.window.show();
            }
            popup.shrink = Some(shrink);
        }
        let placement = popup.window.placement;
        popup.clear = if space.composited {
            Color::TRANSPARENT
        } else {
            surface_color
        };
        let canvas = popup
            .frame
            .insert(Canvas::new([placement.size.width, placement.size.height]));
        canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::splat(space.scale),
            0.,
            -placement.offset,
        ));
        let panel = popup.window.panel;
        let backdrop = parent.and_then(|([width, height], inset)| {
            let scale = space.scale;
            let origin = Vec2::splat(inset * scale);
            let limit = Vec2::new(width as f32, height as f32) - origin;
            // The shadow margin also supplies neighboring pixels to the glass
            // filter. Placement is already in the parent's physical coordinates.
            let size = Vec2::new(placement.size.width as f32, placement.size.height as f32);
            let start = (placement.offset + origin).max(origin).floor();
            let end = (placement.offset + size + origin).min(limit).ceil();
            if (end - start).min_element() <= 0. {
                return None;
            }
            popup.backdrop = self
                .presenter
                .as_mut()
                .expect("active surface")
                .snapshot_region(
                    self.renderer.device(),
                    [start.x as u32, start.y as u32],
                    [(end.x - start.x) as u32, (end.y - start.y) as u32],
                    popup.backdrop.as_ref(),
                );
            let bounds =
                Rect::from_min_size(start / scale - Vec2::splat(inset), (end - start) / scale);
            Some((popup.backdrop.as_ref()?, bounds))
        });
        Ok(nori_ui::dropdown::DropdownSurface {
            canvas,
            panel,
            backdrop,
        })
    }

    fn create_presenter(
        &self,
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        present_mode: wgpu::PresentMode,
        alpha_mode: Option<wgpu::CompositeAlphaMode>,
    ) -> Result<SurfacePresenter, String> {
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|e| e.to_string())?;
        SurfacePresenter::with_alpha_mode(
            surface,
            &self.surface_adapter,
            &[self.renderer.format()],
            present_mode,
            alpha_mode,
        )
        .map(SurfacePresenter::with_low_latency)
    }

    pub fn presenter_for(
        &self,
        window: impl Into<wgpu::SurfaceTarget<'static>>,
    ) -> Result<SurfacePresenter, String> {
        self.create_presenter(
            window,
            self.present_mode,
            self.transparent_surface
                .then_some(wgpu::CompositeAlphaMode::PreMultiplied),
        )
    }

    pub fn present(
        &mut self,
        canvas: &Canvas,
        clear: Color,
        before_present: impl FnOnce(),
        after_present: impl FnOnce(),
    ) -> Result<bool, String> {
        let vram_gen = ika::gpu::wgpu_util::gpu_cache_budget_generation();
        if self.vram_budget_gen != vram_gen {
            self.vram_budget_gen = vram_gen;
            if ika::gpu::wgpu_util::vram_pressure() == ika::gpu::wgpu_util::MemoryPressure::Critical
            {
                self.renderer.trim_critical();
            }
        }
        let Some(presenter) = &mut self.presenter else {
            return Ok(false);
        };
        let main = presenter.present_with(&mut self.renderer, canvas, clear, before_present)?;
        if main {
            after_present();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(popup) = &mut self.popup {
            if let Some(frame) = popup.frame.take() {
                if !main && popup.backdrop.is_some() {
                    return Ok(false);
                }
                let shown = popup.presenter.present_with(
                    &mut self.renderer,
                    &frame,
                    popup.clear,
                    || {
                        if let Some(native) = popup.window.native() {
                            native.pre_present_notify();
                        }
                    },
                )?;
                return Ok(main && shown);
            }
            self.popup = None;
        }
        Ok(main)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn unpack_buffer(
    slot: &mut Option<ika_video_render::Renderer>,
    buffer: &ika_video_render::Buffer,
    size: [u32; 2],
    mipmaps: bool,
) -> Result<wgpu::TextureView, String> {
    let renderer = match slot {
        Some(renderer) => renderer,
        None => slot.insert(ika_video_render::Renderer::new()?),
    };
    Ok(renderer.unpack_to_texture(buffer, size, mipmaps))
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Gpu {
    fn drop(&mut self) {
        ika::gpu::wgpu_util::flush_pipeline_cache();
    }
}
