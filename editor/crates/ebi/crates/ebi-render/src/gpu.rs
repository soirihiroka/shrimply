//! Adapt Ebi recordings and texture programs to Ika's WebGPU renderer.
use crate::Recording;
use ebi_core::math::texture::shader::workgroups;
use ika::gpu::{canvas::Canvas, scene};

#[cfg(not(target_arch = "wasm32"))]
mod shader_cache;

pub use ika::gpu::wgpu;

impl Recording {
    pub fn clear_color(&self) -> wgpu::Color {
        let [r, g, b, a] = self.clear;
        wgpu::Color {
            r: f64::from(r * a),
            g: f64::from(g * a),
            b: f64::from(b * a),
            a: f64::from(a),
        }
    }

    /// Submit to the host's existing Ika pipeline and resource caches.
    pub fn render_on(
        &self,
        gpu: &mut scene::GpuRenderer,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        gpu.render(
            [self.width, self.height],
            &self.commands,
            target,
            self.clear_color(),
        )
    }
}

pub struct GpuRenderer(scene::GpuRenderer);

impl GpuRenderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(scene::GpuRenderer::new(device, queue, format))
    }

    /// Compile built-in materials, custom material shaders, and live shader textures
    /// that can appear in a scene before playback.
    pub fn prepare_material_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
    ) -> Result<bool, String> {
        let roots = animation
            .layers
            .iter()
            .map(|layer| (&layer.element, layer.birth));
        let mut surfaces = Vec::new();
        let mut seen_materials: std::collections::HashSet<(&str, u8)> =
            std::collections::HashSet::new();
        let mut shaders: Vec<&str> = Vec::new();
        let mut seen_shaders = std::collections::HashSet::new();
        animation.list_views.visit_reachable(roots, |reachable| {
            let el = reachable.element;
            if let Some(mat) = el.layout.material.as_deref()
                && let Ok(Some(surface)) =
                    crate::draw::Surface::new(mat, el, panko::Affine2::IDENTITY)
            {
                let wgsl: &str = match (&surface, mat) {
                    (crate::draw::Surface::BuiltIn(m), _) => m.wgsl,
                    (
                        crate::draw::Surface::Shader { .. },
                        ebi_core::Material::Shader { source, .. },
                    ) => source.as_ref(),
                    _ => unreachable!(),
                };
                let backdrop = match surface.material().backdrop {
                    None => 0u8,
                    Some(scene::Backdrop::Raw) => 1,
                    Some(scene::Backdrop::Gaussian { sigma, .. }) if sigma > 0. => 2,
                    Some(scene::Backdrop::Gaussian { .. }) => 1,
                };
                if seen_materials.insert((wgsl, backdrop)) {
                    surfaces.push(surface);
                }
            }
            if let ebi_core::Geometry::Media { asset, .. } = el.geometry.as_ref() {
                let wgsl = match asset.source() {
                    ebi_core::media::Source::Kernel(kernel) => Some(kernel.wgsl.as_ref()),
                    ebi_core::media::Source::Shader(image) => Some(image.kernel.wgsl.as_ref()),
                    _ => None,
                };
                if let Some(wgsl) = wgsl
                    && seen_shaders.insert(wgsl)
                {
                    shaders.push(wgsl);
                }
            }
        });
        let compiled_materials = self
            .0
            .prepare_material_pipelines(surfaces.iter().map(crate::draw::Surface::material))?;
        let compiled_shaders = self.0.prepare_shader_pipelines(shaders)?;
        Ok(compiled_materials || compiled_shaders)
    }

    pub fn render(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        recording.render_on(&mut self.0, target)
    }

    pub fn render_canvas(
        &mut self,
        canvas: &Canvas,
        target: &wgpu::TextureView,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        canvas.render(&mut self.0, target, panko::Color::TRANSPARENT)
    }

    pub fn render_canvas_region(
        &mut self,
        canvas: &Canvas,
        target: &wgpu::TextureView,
        region: scene::Region,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        canvas.render_region(&mut self.0, target, region)
    }

    pub fn render_with_inputs(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        self.0.render_with_inputs(
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
            inputs,
        )
    }

    pub fn encode_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &Recording,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        self.0.encode_into(
            encoder,
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
        )
    }

    pub fn encode_canvas_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        canvas.encode_into(&mut self.0, encoder, target, panko::Color::TRANSPARENT)
    }

    pub fn encode_canvas_region_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        target: &wgpu::TextureView,
        region: scene::Region,
    ) -> Result<(), String> {
        canvas.encode_region_into(&mut self.0, encoder, target, region)
    }

    pub fn encode_with_inputs_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        recording: &Recording,
        target: &wgpu::TextureView,
        inputs: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<(), String> {
        self.0.encode_with_inputs_into(
            encoder,
            [recording.width, recording.height],
            &recording.commands,
            target,
            recording.clear_color(),
            inputs,
        )
    }

    /// Present an inspector's text layer using the shared portable font and Ika paths.
    pub fn render_inspector(
        &mut self,
        size: [u32; 2],
        runs: &[crate::inspector::TextRun],
        target: &wgpu::TextureView,
    ) -> Result<Vec<u32>, String> {
        let canvas = Canvas::new(size);
        let painted = crate::inspector::draw_text(&canvas, runs)?;
        canvas.render(&mut self.0, target, panko::Color::TRANSPARENT)?;
        Ok(painted)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn shader_rgba(
        &mut self,
        wgsl: &str,
        size: [u32; 2],
        inputs: &[f32],
    ) -> Result<Vec<u8>, String> {
        self.0.shader_rgba(texture_shader(wgsl, size, inputs)).await
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn read_rgba(&mut self, recording: &Recording) -> Result<Vec<u8>, String> {
        let (readback, _) = self.0.copy_frame(
            [recording.width, recording.height],
            &recording.commands,
            recording.clear_color(),
        )?;
        readback.ready().await?;
        readback.into_straight_pixels()
    }
}

fn texture_shader<'a>(wgsl: &'a str, size: [u32; 2], inputs: &'a [f32]) -> scene::Shader<'a> {
    scene::Shader {
        wgsl,
        inputs,
        size,
        groups: workgroups(size),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_frame(
    recording: &Recording,
    encode_png: bool,
    opaque: bool,
) -> Result<crate::Frame, String> {
    let started = crate::Instant::now();
    let [width, height] = [recording.width, recording.height];
    let clear = if recording.clear[3] >= 1.0 {
        recording.clear_color()
    } else if opaque {
        wgpu::Color::BLACK
    } else {
        recording.clear_color()
    };
    let readback = scene::copy_headless_frame([width, height], &recording.commands, clear)?;
    let rgba = if opaque {
        readback.into_pixels()?
    } else {
        readback.into_straight_pixels()?
    };
    let png = if encode_png {
        ika::image::encode_png(width, height, &rgba)?
    } else {
        Vec::new()
    };
    Ok(crate::Frame {
        width,
        height,
        rgba,
        png,
        render_micros: crate::elapsed_micros(started),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bake_shader(
    wgsl: &str,
    size: [u32; 2],
    inputs: &[f32],
    _: &str,
) -> Result<Vec<u8>, String> {
    let cache_key = shader_cache::key(wgsl, size, inputs);
    if let Some(pixels) = shader_cache::get(&cache_key, size) {
        return Ok(pixels);
    }
    let pixels = scene::bake_shader(texture_shader(wgsl, size, inputs))?;
    shader_cache::put(&cache_key, size, &pixels);
    ika::gpu::wgpu_util::flush_pipeline_cache_async();
    Ok(pixels)
}
