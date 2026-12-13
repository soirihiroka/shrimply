//! Adapt Ebi recordings and texture programs to Ika's WebGPU renderer.

use crate::Recording;
use ebi_core::math::texture::shader::workgroups;
use ika::gpu::{canvas::Canvas, scene};

pub use ika::gpu::wgpu;

impl Recording {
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
            wgpu::Color::TRANSPARENT,
        )
    }
}

pub struct GpuRenderer(scene::GpuRenderer);

impl GpuRenderer {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self(scene::GpuRenderer::new(device, queue, format))
    }

    /// Compile the built-in materials that can appear in a scene before playback.
    pub fn prepare_material_pipelines(
        &mut self,
        animation: &ebi_core::Animation,
    ) -> Result<bool, String> {
        use ebi_core::Material;
        let roots = animation
            .layers
            .iter()
            .map(|layer| (&layer.element, layer.birth));
        let mut materials = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        animation.list_views.visit_reachable(roots, |reachable| {
            let element = reachable.element;
            if let Some(material) = element.layout.material.as_deref()
                && !matches!(material, Material::Shader { .. })
                && let Ok(Some(crate::draw::Surface::BuiltIn(material))) =
                    crate::draw::Surface::new(material, element, panko::Affine2::IDENTITY)
            {
                let blur = matches!(
                    material.backdrop,
                    Some(scene::Backdrop::Gaussian { sigma, .. }) if sigma > 0.
                );
                if seen.insert((material.wgsl, blur)) {
                    materials.push(material);
                }
            }
        });
        self.0.prepare_material_pipelines(materials)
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
        region: ika::gpu::scene::Region,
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
            wgpu::Color::TRANSPARENT,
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
}

fn texture_shader<'a>(wgsl: &'a str, size: [u32; 2], inputs: &'a [f32]) -> scene::Shader<'a> {
    scene::Shader {
        wgsl,
        inputs,
        size,
        groups: workgroups(size),
    }
}

mod readback;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use readback::read_frame;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bake_shader(
    wgsl: &str,
    size: [u32; 2],
    inputs: &[f32],
    _: &str,
) -> Result<Vec<u8>, String> {
    scene::bake_shader(texture_shader(wgsl, size, inputs))
}
