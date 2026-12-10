use ika::gpu::{
    canvas::Canvas,
    scene::{GpuRenderer, SurfacePresenter, set_shared_device},
    wgpu,
};
use panko::Color;
use std::sync::Arc;
use winit::window::Window;

#[cfg(target_os = "macos")]
pub use shrimply_preview_render_metal::Frame as VideoFrame;
#[cfg(not(target_os = "macos"))]
pub use shrimply_preview_render_vulkan::worker::Frame as VideoFrame;

pub struct Gpu {
    presenter: SurfacePresenter,
    renderer: GpuRenderer,
    pub adapter: wgpu::AdapterInfo,
    pub transparent_surface: bool,
    #[cfg(not(target_os = "macos"))]
    video: Option<ika_video_render::preview::Composition>,
    #[cfg(target_os = "macos")]
    video: Option<(VideoFrame, wgpu::TextureView)>,
}

impl Gpu {
    pub fn new(window: Arc<Window>, editing: bool) -> Result<Self, String> {
        #[cfg(not(target_os = "macos"))]
        if editing {
            let video = ika_video_render::preview::Composition::new()?;
            let context = shrimply_gpu_vulkan::shared_context(video.device_uuid())?;
            let surface = context
                .instance
                .create_surface(window)
                .map_err(|error| error.to_string())?;
            let mut gpu = Self::with_surface(
                surface,
                &context.adapter,
                context.device.clone(),
                context.queue.clone(),
            )?;
            gpu.video = Some(video);
            return Ok(gpu);
        }

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "macos")]
        let adapter = if editing {
            shrimply_surface_metal::presentation_adapter(&instance, &surface)?
        } else {
            compatible_adapter(&instance, &surface)?
        };
        #[cfg(not(target_os = "macos"))]
        let adapter = compatible_adapter(&instance, &surface)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Nori editor"),
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        Self::with_surface(surface, &adapter, device, queue)
    }

    fn with_surface(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Result<Self, String> {
        let alpha_mode = if cfg!(target_os = "linux") {
            let alpha_modes = surface.get_capabilities(adapter).alpha_modes;
            [
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::Inherit,
            ]
            .into_iter()
            .find(|mode| alpha_modes.contains(mode))
        } else {
            None
        };
        let presenter = SurfacePresenter::with_alpha_mode(
            surface,
            adapter,
            &[
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Rgba8Unorm,
            ],
            wgpu::PresentMode::Mailbox,
            alpha_mode,
        )?;
        set_shared_device(device.clone(), queue.clone());
        Ok(Self {
            renderer: GpuRenderer::new(device, queue, presenter.format()),
            adapter: adapter.get_info(),
            transparent_surface: alpha_mode.is_some(),
            presenter,
            video: None,
        })
    }

    pub fn video_view(
        &mut self,
        frame: Option<&VideoFrame>,
        mipmaps: bool,
    ) -> Result<Option<wgpu::TextureView>, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let Some(video) = &mut self.video else {
                return Ok(None);
            };
            video
                .video_view(
                    frame.map(|frame| (&frame.rendered, [frame.width, frame.height])),
                    mipmaps,
                )
                .map(|view| view.cloned())
        }
        #[cfg(target_os = "macos")]
        {
            // Published Metal frames already have mipmaps.
            let _ = mipmaps;
            let Some(frame) = frame else {
                self.video = None;
                return Ok(None);
            };
            if let Some((previous, view)) = &self.video
                && std::ptr::eq(&**previous.texture(), &**frame.texture())
            {
                return Ok(Some(view.clone()));
            }
            // The preview worker publishes only completed, immutable Metal textures.
            let view = unsafe {
                shrimply_surface_metal::import_rgba_texture(
                    self.renderer.device(),
                    frame.texture(),
                )?
            };
            self.video = Some((frame.clone(), view.clone()));
            Ok(Some(view))
        }
    }

    pub fn present(
        &mut self,
        canvas: &Canvas,
        clear: Color,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        self.presenter
            .present_with(&mut self.renderer, canvas, clear, before_present)
    }
}

fn compatible_adapter(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
) -> Result<wgpu::Adapter, String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(surface),
        ..Default::default()
    }))
    .map_err(|error| format!("No graphics adapter for the Nori window: {error}"))?;
    Ok(adapter)
}
