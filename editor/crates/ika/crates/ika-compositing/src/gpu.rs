//! Texture compositor backed by the shared Slang color and blend functions.
use crate::wgpu_util::{
    Stage, bg_buf, bg_sampler, bg_tex, bind_group, buffer_init_bytes, dispatch_2d, wgsl_module,
};
use std::sync::Mutex;
use wgpu::BufferUsages;

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
use composite::*;

const BIND_CACHE_CAP: usize = 16;

fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    wgsl_module(device, "Ika texture compositing", WGSL)
}

fn uniform(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
    buffer_init_bytes(
        device,
        "Ika compositor parameters",
        bytes,
        BufferUsages::UNIFORM,
    )
}

fn cache_get_or_insert<K: PartialEq, V: Clone>(
    cache: &Mutex<Vec<(K, V)>>,
    key: K,
    build: impl FnOnce() -> V,
) -> V {
    let mut entries = cache.lock().expect("Ika compositor cache");
    if let Some(pos) = entries.iter().position(|(k, _)| *k == key) {
        let entry = entries.remove(pos);
        let value = entry.1.clone();
        entries.push(entry);
        return value;
    }
    let value = build();
    if entries.len() >= BIND_CACHE_CAP {
        entries.remove(0);
    }
    entries.push((key, value.clone()));
    value
}

pub struct Compositor {
    shader: wgpu::ShaderModule,
    straight_alpha: Stage<wgpu::RenderPipeline>,
    buffer_rgba: Stage<wgpu::RenderPipeline>,
    pack_rgba: Stage<wgpu::ComputePipeline>,
    mip_stages: Mutex<Vec<(wgpu::TextureFormat, Stage<wgpu::RenderPipeline>)>>,
    width_uniforms: Mutex<Vec<(u32, wgpu::Buffer)>>,
}

impl Compositor {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = shader(device);
        Self {
            straight_alpha: Stage::fullscreen(
                device,
                &shader,
                FULL_SCREEN_ENTRY,
                STRAIGHT_ALPHA_ENTRY,
                format,
                FOREGROUND_GROUP,
            ),
            buffer_rgba: Stage::fullscreen(
                device,
                &shader,
                FULL_SCREEN_ENTRY,
                BUFFER_RGBA_ENTRY,
                format,
                PACKED_RGBA_GROUP,
            ),
            pack_rgba: Stage::compute(device, &shader, PACK_STRAIGHT_RGBA_ENTRY, FOREGROUND_GROUP),
            shader,
            mip_stages: Mutex::new(Vec::new()),
            width_uniforms: Mutex::new(Vec::new()),
        }
    }

    pub fn straight_alpha(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
    ) {
        self.straight_alpha.draw(
            device,
            encoder,
            FOREGROUND_GROUP,
            &[bg_tex(FOREGROUND_BINDING, source)],
            target,
        );
    }

    pub fn unpack_rgba(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        width: u32,
        target: &wgpu::TextureView,
    ) {
        const _: () = assert!(PACKED_RGBA_GROUP == BUFFER_PARAMS_GROUP);
        let uniforms = cache_get_or_insert(&self.width_uniforms, width, || {
            uniform(device, BufferParameters::new(width).as_bytes())
        });
        self.buffer_rgba.draw(
            device,
            encoder,
            PACKED_RGBA_GROUP,
            &[
                bg_buf(PACKED_RGBA_BINDING, buffer),
                bg_buf(BUFFER_PARAMS_BINDING, &uniforms),
            ],
            target,
        );
    }

    pub fn pack_rgba(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        output: &wgpu::Buffer,
    ) {
        const _: () = assert!(FOREGROUND_GROUP == ALIGNED_OUTPUT_GROUP);
        let bindings = bind_group(
            device,
            "Ika straight RGBA output",
            &self.pack_rgba.layout,
            &[
                bg_tex(FOREGROUND_BINDING, source),
                bg_buf(ALIGNED_OUTPUT_BINDING, output),
            ],
        );
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pack_rgba.pipeline);
        pass.set_bind_group(FOREGROUND_GROUP, &bindings, &[]);
        let size = source.texture().size();
        dispatch_2d(
            &mut pass,
            [size.width, size.height],
            PACK_STRAIGHT_RGBA_WORKGROUP,
        );
    }

    pub fn generate_mips(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        sampler: &wgpu::Sampler,
        texture: &wgpu::Texture,
        levels: u32,
    ) {
        const _: () = assert!(FOREGROUND_GROUP == LINEAR_FILTER_GROUP);
        let format = texture.format();
        let mut stages = self.mip_stages.lock().expect("Ika mip stages");
        let stage = if let Some((_, stage)) = stages.iter().find(|(f, _)| *f == format) {
            stage
        } else {
            stages.push((
                format,
                Stage::fullscreen(
                    device,
                    &self.shader,
                    BLIT_VERTEX_ENTRY,
                    BLIT_LINEAR_ENTRY,
                    format,
                    FOREGROUND_GROUP,
                ),
            ));
            &stages.last().unwrap().1
        };
        for level in 1..levels {
            let src = crate::wgpu_util::mip_view(texture, level - 1);
            let dst = crate::wgpu_util::mip_view(texture, level);
            stage.draw(
                device,
                encoder,
                FOREGROUND_GROUP,
                &[
                    bg_tex(FOREGROUND_BINDING, &src),
                    bg_sampler(LINEAR_FILTER_BINDING, sampler),
                ],
                &dst,
            );
        }
    }
}

pub struct PixelPipeline {
    stage: Stage<wgpu::RenderPipeline>,
    uniforms: Mutex<Vec<(Vec<u8>, wgpu::Buffer)>>,
}

impl PixelPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            stage: Stage::fullscreen(
                device,
                &shader(device),
                FULL_SCREEN_ENTRY,
                APPLY_PIXEL_EFFECT_ENTRY,
                format,
                FOREGROUND_GROUP,
            ),
            uniforms: Mutex::new(Vec::new()),
        }
    }

    pub fn apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        effect: crate::PixelEffect,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
    ) {
        use crate::PixelEffect;

        const _: () = assert!(FOREGROUND_GROUP == PIXEL_PARAMS_GROUP);
        let mut values = [[0.; 4]; 3];
        let (mode, amount) = match effect {
            PixelEffect::ColorCorrection(v) => {
                values[0] = [v.exposure, v.gamma, v.temperature, v.tint];
                values[1] = [v.brightness, v.contrast, v.hue_turns, v.saturation];
                values[2][0] = v.value;
                (PixelEffectKind::ColorCorrection, 0.)
            }
            #[cfg(feature = "native")]
            PixelEffect::Transition(mask) => {
                values[0] = [
                    mask.visibility,
                    mask.angle_degrees,
                    mask.softness,
                    mask.grain_size as f32,
                ];
                values[1] = [
                    mask.center.x,
                    mask.center.y,
                    mask.line_variation,
                    u8::from(mask.normalized_center) as f32,
                ];
                values[2] = [
                    mask.grid_direction.x,
                    mask.grid_direction.y,
                    mask.grid_midpoint_radius,
                    mask.grid_shape as u32 as f32,
                ];
                (PixelEffectKind::Transition, mask.kind as u32 as f32)
            }
            PixelEffect::Mirror {
                horizontal,
                vertical,
            } => {
                values[0] = [
                    u8::from(horizontal) as f32,
                    u8::from(vertical) as f32,
                    0.,
                    0.,
                ];
                (PixelEffectKind::Mirror, 0.)
            }
            PixelEffect::ChromaKey {
                key,
                similarity,
                softness,
                spill,
            } => {
                values[0] = key.to_array();
                values[1] = [similarity, softness, spill, 0.];
                (PixelEffectKind::ChromaKey, 0.)
            }
            PixelEffect::LumaKey {
                threshold,
                softness,
                invert,
            } => {
                values[0] = [threshold, softness, u8::from(invert) as f32, 0.];
                (PixelEffectKind::LumaKey, 0.)
            }
            PixelEffect::Vignette {
                amount,
                midpoint,
                softness,
            } => {
                values[0] = [amount, midpoint, softness, 0.];
                (PixelEffectKind::Vignette, 0.)
            }
            PixelEffect::Mosaic([width, height]) => {
                values[0] = [width as f32, height as f32, 0., 0.];
                (PixelEffectKind::Mosaic, 0.)
            }
            PixelEffect::Invert { amount } => (PixelEffectKind::Invert, amount),
            PixelEffect::Posterize { levels } => (PixelEffectKind::Posterize, levels as f32),
            PixelEffect::Duotone { shadow, highlight } => {
                values[0] = shadow.to_array();
                values[1] = highlight.to_array();
                (PixelEffectKind::Duotone, 0.)
            }
            PixelEffect::Threshold { amount, low, high } => {
                values[0] = low.to_array();
                values[1] = high.to_array();
                (PixelEffectKind::Threshold, amount)
            }
            PixelEffect::ChannelMixer { red, green, blue } => {
                for i in 0..3 {
                    values[i] = [red[i], green[i], blue[i], 0.];
                }
                (PixelEffectKind::ChannelMixer, 0.)
            }
        };
        let encoded = PixelParameters::new(mode, amount, values);
        let bytes = encoded.as_bytes();
        let params = cache_get_or_insert(&self.uniforms, bytes.to_vec(), || uniform(device, bytes));
        self.stage.draw(
            device,
            encoder,
            FOREGROUND_GROUP,
            &[
                bg_tex(FOREGROUND_BINDING, source),
                bg_buf(PIXEL_PARAMS_BINDING, &params),
            ],
            target,
        );
    }
}
