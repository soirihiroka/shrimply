//! Cross-platform WebGPU surface configuration and presentation for Ika canvases.
use super::GpuRenderer;
use crate::canvas::Canvas;
use panko::Color;

pub struct SurfacePresenter {
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    configured: bool,
    snapshot: Option<(wgpu::Origin3d, wgpu::TextureView)>,
}

impl SurfacePresenter {
    pub fn new(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        preferred_formats: &[wgpu::TextureFormat],
        present_mode: wgpu::PresentMode,
    ) -> Result<Self, String> {
        Self::with_alpha_mode(surface, adapter, preferred_formats, present_mode, None)
    }

    pub fn with_alpha_mode(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        preferred_formats: &[wgpu::TextureFormat],
        present_mode: wgpu::PresentMode,
        alpha_mode: Option<wgpu::CompositeAlphaMode>,
    ) -> Result<Self, String> {
        let mut configuration = surface
            .get_default_config(adapter, 1, 1)
            .ok_or("WebGPU cannot present to this native surface")?;
        let capabilities = surface.get_capabilities(adapter);
        let format = preferred_formats
            .iter()
            .copied()
            .find(|format| capabilities.formats.contains(format))
            .ok_or("Native surface does not support a compatible Ika pixel format")?;
        configuration.format = format;
        configuration.usage |= capabilities.usages & wgpu::TextureUsages::COPY_SRC;
        if capabilities.present_modes.contains(&present_mode) {
            configuration.present_mode = present_mode;
        }
        if let Some(mode) = alpha_mode {
            if !capabilities.alpha_modes.contains(&mode) {
                return Err("Native surface does not support the requested Ika alpha mode".into());
            }
            configuration.alpha_mode = mode;
        }
        Ok(Self {
            surface,
            configuration,
            configured: false,
            snapshot: None,
        })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.configuration.format
    }

    /// Request a GPU-only crop of the next presented frame for another
    /// surface on this device. The caller can reuse the view across frames.
    pub fn snapshot_region(
        &mut self,
        device: &wgpu::Device,
        origin: [u32; 2],
        size: [u32; 2],
        cached: Option<&wgpu::TextureView>,
    ) -> Option<wgpu::TextureView> {
        if !self
            .configuration
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
            || size.contains(&0)
        {
            return None;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let view = cached
            .filter(|v| v.texture().size() == extent && v.texture().format() == self.format())
            .cloned()
            .unwrap_or_else(|| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("Ika surface crop"),
                        size: extent,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: self.format(),
                        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    })
                    .create_view(&Default::default())
            });
        self.snapshot = Some((
            wgpu::Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            view.clone(),
        ));
        Some(view)
    }

    pub fn invalidate(&mut self) {
        self.configured = false;
    }

    pub fn present_slices(
        &mut self,
        renderer: &mut GpuRenderer,
        size: [u32; 2],
        canvases: &[&Canvas],
        clear: Color,
    ) -> Result<bool, String> {
        self.present_slices_with(renderer, size, canvases, clear, || {})
    }

    fn present_slices_with(
        &mut self,
        renderer: &mut GpuRenderer,
        size: [u32; 2],
        canvases: &[&Canvas],
        clear: Color,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        let snapshot = self.snapshot.take();
        let [width, height] = size;
        if width == 0 || height == 0 {
            return Ok(false);
        }
        if !self.configured
            || [self.configuration.width, self.configuration.height] != [width, height]
        {
            self.configuration.width = width;
            self.configuration.height = height;
            self.surface
                .configure(renderer.device(), &self.configuration);
            self.configured = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let start = tracing::enabled!(tracing::Level::TRACE).then(std::time::Instant::now);
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.configured = false;
                texture
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.configured = false;
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("Ika surface texture failed validation".into());
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let acquired = start.map(|t| t.elapsed()).unwrap_or_default();
        let target = surface_texture.texture.create_view(&Default::default());
        Canvas::render_composite(size, canvases, renderer, &target, clear)?;
        if let Some((origin, view)) = snapshot {
            let extent = view.texture().size();
            if extent.width > width.saturating_sub(origin.x)
                || extent.height > height.saturating_sub(origin.y)
            {
                return Err("Ika surface crop exceeds target bounds".into());
            }
            let mut encoder = renderer
                .device()
                .create_command_encoder(&Default::default());
            let mut source = surface_texture.texture.as_image_copy();
            source.origin = origin;
            encoder.copy_texture_to_texture(source, view.texture().as_image_copy(), extent);
            renderer.queue().submit([encoder.finish()]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let submitted = start.map(|t| t.elapsed()).unwrap_or_default();
        before_present();
        renderer.queue().present(surface_texture);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(start) = start {
            // Host wall times, including any compositor backpressure. GPU
            // execution is asynchronous and is never waited on for tracing.
            tracing::trace!(
                acquire_us = acquired.as_micros() as u64,
                encode_submit_us = (submitted - acquired).as_micros() as u64,
                present_us = (start.elapsed() - submitted).as_micros() as u64,
                "Ika surface"
            );
        }
        Ok(true)
    }

    pub fn present(
        &mut self,
        renderer: &mut GpuRenderer,
        canvas: &Canvas,
        clear: Color,
    ) -> Result<bool, String> {
        self.present_slices(renderer, canvas.size(), &[canvas], clear)
    }

    /// Notify the window system only once the frame is ready to present.
    pub fn present_with(
        &mut self,
        renderer: &mut GpuRenderer,
        canvas: &Canvas,
        clear: Color,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        self.present_slices_with(renderer, canvas.size(), &[canvas], clear, before_present)
    }
}
