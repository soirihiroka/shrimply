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

#[cfg(target_os = "macos")]
pub use shrimply_preview_render_metal::Frame as VideoFrame;
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub use shrimply_preview_render_vulkan::worker::Frame as VideoFrame;

#[cfg(target_os = "macos")]
pub type VideoStream = Option<(VideoFrame, wgpu::TextureView)>;
#[cfg(any(target_os = "linux", windows))]
pub use ika_video_render::preview::VideoStream;

#[cfg(target_os = "android")]
pub type VideoStream = Option<(ika_video_render::Buffer, wgpu::TextureView)>;

pub struct Gpu {
    instance: wgpu::Instance,
    surface_adapter: wgpu::Adapter,
    #[cfg(not(target_arch = "wasm32"))]
    popup: Option<Popup>,
    presenter: Option<SurfacePresenter>,
    pub renderer: GpuRenderer,
    #[cfg(not(target_arch = "wasm32"))]
    pub adapter: wgpu::AdapterInfo,
    pub transparent_surface: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub backdrop: crate::window::wallpaper::Backdrop,
    #[cfg(any(target_os = "linux", windows))]
    pub video: Option<ika_video_render::preview::Composition>,
    #[cfg(any(target_os = "macos", target_os = "android"))]
    video: VideoStream,
}

impl Gpu {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(window: Arc<Window>, editing: bool) -> Result<Self, String> {
        #[cfg(target_os = "android")]
        let _ = editing;
        #[cfg(any(target_os = "linux", windows))]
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

    #[cfg(target_arch = "wasm32")]
    pub async fn for_canvas(canvas: web_sys::HtmlCanvasElement) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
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
        Self::with_surface(surface, &instance, &adapter, device, queue)
    }

    fn with_surface(
        surface: wgpu::Surface<'static>,
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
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
            wgpu::PresentMode::Mailbox,
            alpha_mode,
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        ika::gpu::scene::set_shared_device(device.clone(), queue.clone());
        Ok(Self {
            instance: instance.clone(),
            surface_adapter: adapter.clone(),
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
            video: None,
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
    pub fn video_view(
        &mut self,
        frame: Option<&VideoFrame>,
        mipmaps: bool,
        stream: Option<&mut VideoStream>,
    ) -> Result<Option<wgpu::TextureView>, String> {
        #[cfg(any(target_os = "linux", windows))]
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
        #[cfg(target_os = "android")]
        {
            let _ = mipmaps;
            let slot = stream.unwrap_or(&mut self.video);
            let Some(frame) = frame else {
                *slot = None;
                return Ok(None);
            };
            if let Some((buffer, view)) = slot.as_ref()
                && buffer.address() == frame.rendered.address()
            {
                return Ok(Some(view.clone()));
            }
            let view =
                android_texture(&self.renderer, &frame.rendered, [frame.width, frame.height])?;
            *slot = Some((frame.rendered.clone(), view.clone()));
            Ok(Some(view))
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
                &[self.renderer.format()],
                wgpu::PresentMode::Fifo,
                alpha,
            )?;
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
            if popup.shrink.is_none()
                && let Some(native) = popup.window.native()
            {
                native.set_visible(true);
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
            // Clip in physical pixels. Round-tripping a fractional scale
            // through logical window size can add a pixel to a ceil().
            let scale = space.scale;
            let origin = Vec2::splat(inset * scale);
            let limit = Vec2::new(width as f32, height as f32) - origin;
            let start = (panel.min * scale + origin).max(origin).floor();
            let end = (panel.max * scale + origin).min(limit).ceil();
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

    pub fn presenter_for(
        &self,
        window: impl Into<wgpu::SurfaceTarget<'static>>,
    ) -> Result<SurfacePresenter, String> {
        let surface = self
            .instance
            .create_surface(window)
            .map_err(|e| e.to_string())?;
        SurfacePresenter::with_alpha_mode(
            surface,
            &self.surface_adapter,
            &[self.renderer.format()],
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
        let Some(presenter) = &mut self.presenter else {
            return Ok(false);
        };
        let main = presenter.present_with(&mut self.renderer, canvas, clear, before_present)?;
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

#[cfg(target_os = "android")]
pub fn android_texture(
    renderer: &GpuRenderer,
    buffer: &ika_video_render::Buffer,
    [width, height]: [u32; 2],
) -> Result<wgpu::TextureView, String> {
    use wgpu::util::DeviceExt;
    let pixels = buffer.readback()?;
    let texture = renderer.device().create_texture_with_data(
        renderer.queue(),
        &wgpu::TextureDescriptor {
            label: Some("Android preview"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &pixels,
    );
    Ok(texture.create_view(&Default::default()))
}
