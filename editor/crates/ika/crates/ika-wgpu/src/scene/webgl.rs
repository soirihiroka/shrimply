//! Supply the same packed scene records to WebGL 2 via unsigned data textures.
use super::*;
use gpu::UploadBytes;

pub(super) const SHADER: &str = include_str!(concat!(env!("OUT_DIR"), "/webgl/geometry.wgsl"));
const TEXEL: usize = size_of::<[u32; 4]>();
const _: () = {
    assert!(size_of::<Paint>() == 11 * TEXEL);
    assert!(size_of::<Stop>() == 2 * TEXEL);
    assert!(size_of::<PackedClip>() == 3 * TEXEL);
};

#[derive(Default)]
pub(super) struct Tables {
    views: [Option<wgpu::TextureView>; 4],
    bindings: Option<wgpu::BindGroup>,
    padded: Vec<u8>,
    pixels: Option<Cache<[u8; 32], gpu::Stage<wgpu::RenderPipeline>>>,
    pub(super) translucent: std::cell::OnceCell<wgpu::RenderPipeline>,
}

impl Tables {
    pub(super) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        frame: &FrameData,
    ) -> Result<wgpu::BindGroup, String> {
        let limit = device.limits().max_texture_dimension_2d as usize;
        let tables = [
            UploadBytes::as_bytes(&frame.paints),
            UploadBytes::as_bytes(&frame.stops),
            UploadBytes::as_bytes(&frame.clips),
            UploadBytes::as_bytes(&frame.edges),
        ];
        for (slot, bytes) in self.views.iter_mut().zip(tables) {
            let texels = (bytes.len() / TEXEL).max(1);
            let width = texels.next_power_of_two().min(limit);
            let height = texels.div_ceil(width);
            if height > limit {
                return Err("Scene data exceeds the WebGL 2 texture limit".into());
            }
            let format = wgpu::TextureFormat::Rgba32Uint;
            let size = [width as u32, height as u32];
            if slot
                .as_ref()
                .is_none_or(|v| v.texture().width() != size[0] || v.texture().height() != size[1])
            {
                let (_, view) = gpu::texture_view_2d(
                    device,
                    "Ika scene table",
                    size,
                    format,
                    1,
                    wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                );
                *slot = Some(view);
                self.bindings = None;
            }
            if !bytes.is_empty() {
                let data = if bytes.len() == width * height * TEXEL {
                    bytes
                } else {
                    self.padded.clear();
                    self.padded.extend_from_slice(bytes);
                    self.padded.resize(width * height * TEXEL, 0);
                    &self.padded
                };
                write_image_pixels(queue, slot.as_ref().unwrap().texture(), size, data, format);
            }
        }
        Ok(self
            .bindings
            .get_or_insert_with(|| {
                let entries = std::array::from_fn::<_, 4, _>(|i| {
                    gpu::bg_tex(SCENE_BINDINGS[i], self.views[i].as_ref().unwrap())
                });
                gpu::bind_group(device, "Ika scene tables", layout, &entries)
            })
            .clone())
    }
}

impl GpuRenderer {
    // Ebi pixel functions have no shared memory or inter-pixel dependencies.
    // Rasterizing a full-screen triangle gives one invocation per output texel.
    pub(super) fn rasterize_pixel_shader(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        shader: Shader<'_>,
        slot: usize,
    ) -> Result<Arc<scratch::Target>, String> {
        use crate::shaders::pixel_webgl as pixel;
        const ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/pixel_adapter.wgsl"));
        crate::check_dimensions(&self.device, shader.size)?;
        let key = self.shader_digest(shader.wgsl);
        let gl = self.webgl.as_mut().expect("WebGL scene");
        let pipelines = gl
            .pixels
            .get_or_insert_with(|| Cache::new(4 * 1024 * 1024, 32));
        let stage = gpu::cache_try_get_or_insert(pipelines, key, || -> Result<_, String> {
            let source = format!("{ADAPTER}\n{}", shader.wgsl);
            gpu::validate_wgsl(&source, "pixel")?;
            let module = gpu::wgsl_module(&self.device, "Ika WebGL pixel shader", source);
            Ok((
                gpu::Stage::fullscreen(
                    &self.device,
                    &module,
                    pixel::VERTEX_ENTRY,
                    pixel::FRAGMENT_ENTRY,
                    RGBA,
                    pixel::PIXEL_INPUTS_GROUP,
                ),
                shader.wgsl.len(),
            ))
        })?;
        let [w, h] = shader.size;
        let mut inputs = pixel::PixelInputs {
            size: [w as f32, h as f32, 0., 0.],
            ..Default::default()
        };
        inputs
            .values
            .as_flattened_mut()
            .get_mut(..shader.inputs.len())
            .ok_or("Pixel shader inputs exceed the WebGL uniform limit")?
            .copy_from_slice(shader.inputs);
        let buffer = gpu::buffer_init_bytes(
            &self.device,
            "Ika pixel inputs",
            inputs.as_bytes(),
            BufferUsages::UNIFORM,
        );
        let target = self.scratch_target(scratch::Kind::PixelShader, shader.size, slot);
        stage.draw(
            &self.device,
            encoder,
            pixel::PIXEL_INPUTS_GROUP,
            &[gpu::bg_buf(pixel::PIXEL_INPUTS_BINDING, &buffer)],
            &target.view,
        );
        Ok(target)
    }
}
