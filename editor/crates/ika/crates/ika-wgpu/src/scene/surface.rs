//! Cross-platform WebGPU surface configuration and presentation for Ika canvases.
use super::GpuRenderer;
use crate::canvas::Canvas;
use panko::Color;

pub struct SurfacePresenter {
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    configured: bool,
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
        })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.configuration.format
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
        let target = surface_texture.texture.create_view(&Default::default());
        Canvas::render_composite(size, canvases, renderer, &target, clear)?;
        before_present();
        renderer.queue().present(surface_texture);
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
