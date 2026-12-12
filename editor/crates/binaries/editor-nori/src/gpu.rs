use ika::gpu::{
    canvas::Canvas,
    scene::{GpuRenderer, SurfacePresenter, set_shared_device},
    wgpu,
};
use nori_winit::popup::{PopupSpace, PopupWindow};
use panko::{Affine2, Color, Vec2};
use shrimply_components_nori::Rect;
use winit::event_loop::ActiveEventLoop;
struct Popup {
    window: Arc<PopupWindow>,
    request: (Rect, Rect, f32, Vec2, Option<Rect>, f32),
    presenter: SurfacePresenter,
    frame: Option<Canvas>,
    clear: Color,
}
use std::sync::Arc;
use winit::window::Window;

#[cfg(target_os = "macos")]
pub use shrimply_preview_render_metal::Frame as VideoFrame;
#[cfg(not(target_os = "macos"))]
pub use shrimply_preview_render_vulkan::worker::Frame as VideoFrame;

#[cfg(target_os = "macos")]
pub type VideoStream = Option<(VideoFrame, wgpu::TextureView)>;
#[cfg(not(target_os = "macos"))]
pub use ika_video_render::preview::VideoStream;

pub struct Gpu {
    instance: wgpu::Instance,
    surface_adapter: wgpu::Adapter,
    popup: Option<Popup>,
    presenter: SurfacePresenter,
    pub renderer: GpuRenderer,
    pub adapter: wgpu::AdapterInfo,
    pub transparent_surface: bool,
    pub backdrop: crate::window::wallpaper::Backdrop,
    #[cfg(not(target_os = "macos"))]
    pub video: Option<ika_video_render::preview::Composition>,
    #[cfg(target_os = "macos")]
    video: VideoStream,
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
                &context.instance,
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
        Self::with_surface(surface, &instance, &adapter, device, queue)
    }

    fn with_surface(
        surface: wgpu::Surface<'static>,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Result<Self, String> {
        let alpha_mode = {
            let alpha_modes = surface.get_capabilities(adapter).alpha_modes;
            [
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::Inherit,
            ]
            .into_iter()
            .find(|mode| alpha_modes.contains(mode))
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
            instance: instance.clone(),
            surface_adapter: adapter.clone(),
            popup: None,
            renderer: GpuRenderer::new(device, queue, presenter.format()),
            adapter: adapter.get_info(),
            transparent_surface: alpha_mode.is_some(),
            backdrop: Default::default(),
            presenter,
            video: None,
        })
    }

    pub fn video_view(
        &mut self,
        frame: Option<&VideoFrame>,
        mipmaps: bool,
        stream: Option<&mut VideoStream>,
    ) -> Result<Option<wgpu::TextureView>, String> {
        #[cfg(not(target_os = "macos"))]
        {
            let Some(video) = &mut self.video else {
                return Ok(None);
            };
            if let Some(stream) = stream {
                return frame
                    .map(|frame| {
                        video
                            .stream_view(
                                stream,
                                &frame.rendered,
                                [frame.width, frame.height],
                                mipmaps,
                            )
                            .cloned()
                    })
                    .transpose();
            }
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
            let slot = stream.unwrap_or(&mut self.video);
            let Some(frame) = frame else {
                *slot = None;
                return Ok(None);
            };
            if let Some((previous, view)) = slot.as_ref()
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
            *slot = Some((frame.clone(), view.clone()));
            Ok(Some(view))
        }
    }

    pub fn popup_offset(&self, id: winit::window::WindowId) -> Option<Vec2> {
        let popup = self.popup.as_ref()?;
        (popup.window.native()?.id() == id).then_some(popup.window.placement.offset)
    }

    pub fn popup_closed(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.window.closed())
    }

    pub fn popup_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        space: PopupSpace,
        panel: Rect,
        anchor: Rect,
        arrow: Option<Rect>,
        style: nori_ui::theme::DropdownStyle,
    ) -> Result<(&Canvas, Rect), String> {
        let request = (
            panel,
            anchor,
            space.scale,
            space.available.min,
            arrow,
            style.radius,
        );
        if self.popup.as_ref().is_none_or(|p| p.request != request) {
            self.popup = None;
            let window = space.create(event_loop, panel, anchor, arrow, style.radius)?;
            let surface = self
                .instance
                .create_surface(window.clone())
                .map_err(|e| e.to_string())?;
            let alpha = space
                .composited
                .then_some(wgpu::CompositeAlphaMode::PreMultiplied);
            let presenter = SurfacePresenter::with_alpha_mode(
                surface,
                &self.surface_adapter,
                &[self.presenter.format()],
                wgpu::PresentMode::Fifo,
                alpha,
            )?;
            if let Some(native) = window.native() {
                native.set_visible(true);
            }
            self.popup = Some(Popup {
                window,
                presenter,
                request,
                frame: None,
                clear: Color::TRANSPARENT,
            });
        }
        let popup = self.popup.as_mut().unwrap();
        let placement = popup.window.placement;
        popup.clear = if space.composited {
            Color::TRANSPARENT
        } else {
            style.surface
        };
        let canvas = popup
            .frame
            .insert(Canvas::new([placement.size.width, placement.size.height]));
        canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::splat(space.scale),
            0.,
            -placement.offset,
        ));
        Ok((canvas, popup.window.panel))
    }

    pub fn presenter_for(&self, window: Arc<Window>) -> Result<SurfacePresenter, String> {
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|e| e.to_string())?;
        SurfacePresenter::with_alpha_mode(
            surface,
            &self.surface_adapter,
            &[self.presenter.format()],
            wgpu::PresentMode::Mailbox,
            self.transparent_surface
                .then_some(wgpu::CompositeAlphaMode::PreMultiplied),
        )
    }

    pub fn present(
        &mut self,
        canvas: &Canvas,
        clear: Color,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        let main =
            self.presenter
                .present_with(&mut self.renderer, canvas, clear, before_present)?;
        if let Some(popup) = &mut self.popup {
            if let Some(frame) = popup.frame.take() {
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
