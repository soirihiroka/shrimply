//! Composable WGSL surfaces for 2D geometry.
//!
//! Implement `fn material(input: SurfaceInput) -> vec4f` and return straight
//! RGBA. `input.uv` is normalized to the shape bounds, `input.local` and
//! `input.bounds` use its logical coordinates, and `input.pixel` uses the
//! current compositing layer's top-left pixel origin. `param(index)` reads
//! four input vectors. `backdrop(pixel)` samples the already-composited layer
//! as premultiplied RGBA. `frosted_backdrop(pixel)` applies an optional Gaussian
//! prefilter. Both return transparent if backdrop sampling is off.

use super::*;
use crate::gpu;
use crate::shaders::backdrop_blur as blur_bindings;
use crate::shaders::builtin_materials::{
    ALL as BUILTIN_SHADERS, EGGSHELL, GLASS, HATCHES, LAYER, MARBLE, PAPER, RIPPLE,
};
pub(crate) use crate::shaders::builtin_materials::{SHADOW, WAVEFORM};
use crate::shaders::material_layer::{self as bindings, SurfaceUniforms};
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use std::sync::OnceLock;
use wgpu::{BufferBindingType, ShaderStages};

mod presets;
pub use presets::{Eggshell, Glass, Hatches, Marble, Paper, Ripple};

const SHADER_LIMIT: usize = 64 * 1024;
const UNIFORM_BYTES: usize = std::mem::size_of::<SurfaceUniforms>();
const SURFACE_ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/surface_adapter.wgsl"));
include!(concat!(env!("OUT_DIR"), "/surface_adapter_layout.rs"));

const _: () = assert!(
    bindings::SURFACE_GROUP == 1
        && bindings::IMAGE_GROUP == 1
        && bindings::IMAGE_SAMPLER_GROUP == 1
        && bindings::IKA_SURFACE_LAYER_GROUP == 1
        && bindings::LAYER_VALUES_GROUP == 1
        && blur_bindings::SOURCE_GROUP == 0
        && blur_bindings::SOURCE_SAMPLER_GROUP == 0
        && blur_bindings::BLUR_INPUT_GROUP == 0
        && blur_bindings::SOURCE_BINDING == bindings::IMAGE_BINDING
        && blur_bindings::SOURCE_SAMPLER_BINDING == bindings::IMAGE_SAMPLER_BINDING
        && blur_bindings::BLUR_INPUT_BINDING == bindings::SURFACE_BINDING
        && std::mem::size_of::<blur_bindings::BlurUniforms>() == UNIFORM_BYTES
        && std::mem::offset_of!(blur_bindings::BlurUniforms, viewport)
            == std::mem::offset_of!(SurfaceUniforms, viewport)
);

struct BlurPlan {
    size: [u32; 2],
    scissors: [[u32; 4]; 2],
}

fn blur_plan(
    geometry: &Geometry,
    region: Region,
    sigma: f32,
    displacement: f32,
) -> Option<BlurPlan> {
    let origin = gpu::u32_vec2(region.origin);
    let size = gpu::u32_vec2(region.size);
    let points = gpu::transformed_corners(geometry.bounds, geometry.transform).map(|p| p - origin);
    let pad = Vec2::splat(displacement.max(0.) + 2.);
    let min = points.into_iter().reduce(Vec2::min)? - pad;
    let max = points.into_iter().reduce(Vec2::max)? + pad;
    // At sigma >= 4 full-res pixels, half-res has sigma >= 2 texels (alias-free
    // under Nyquist while cutting blur pixel count 4x and vertical taps 2x).
    let downsample = sigma >= 4. && region.size[0] >= 2 && region.size[1] >= 2;
    let blur_size = if downsample {
        [region.size[0].div_ceil(2), region.size[1].div_ceil(2)]
    } else {
        region.size
    };
    let blur_bounds = gpu::u32_vec2(blur_size);
    let scale = blur_bounds / size;
    let extra = if downsample { Vec2::ONE } else { Vec2::ZERO };
    let scissor = |pad: Vec2| {
        let lo = ((min - pad) * scale - extra)
            .floor()
            .clamp(Vec2::ZERO, blur_bounds);
        let hi = ((max + pad) * scale + extra)
            .ceil()
            .clamp(Vec2::ZERO, blur_bounds);
        [
            lo.x as u32,
            lo.y as u32,
            (hi.x - lo.x) as u32,
            (hi.y - lo.y) as u32,
        ]
    };
    let vertical = scissor(Vec2::ZERO);
    if vertical[2] == 0 || vertical[3] == 0 {
        return None;
    }
    let support = (3. * sigma).ceil();
    let horizontal = scissor(Vec2::new(0., support + (support / 24.).max(1.) + 1.));
    Some(BlurPlan {
        size: blur_size,
        scissors: [horizontal, vertical],
    })
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
#[repr(usize)]
enum Output {
    Over = 0,
    Replace = 1,
    Add = 2,
    DestinationOut = 3,
    DestinationIn = 4,
}

impl Output {
    const COUNT: usize = 5;

    fn for_surface(material: Material<'_>) -> Self {
        if material.backdrop.is_some() {
            Self::Replace
        } else {
            Self::Over
        }
    }

    fn blend(self) -> Option<wgpu::BlendState> {
        use wgpu::BlendFactor::{One, OneMinusSrcAlpha, SrcAlpha, Zero};
        match self {
            Self::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            Self::Replace => None,
            Self::Add => Some(gpu::uniform_blend(One, One)),
            Self::DestinationOut => Some(gpu::uniform_blend(Zero, OneMinusSrcAlpha)),
            Self::DestinationIn => Some(gpu::uniform_blend(Zero, SrcAlpha)),
        }
    }
}

type BuiltinTable = [OnceLock<Arc<wgpu::RenderPipeline>>; BUILTIN_SHADERS.len() * Output::COUNT];

fn builtin_index(source: &str) -> Option<usize> {
    BUILTIN_SHADERS.iter().rposition(|&b| {
        source.len() == b.len() && (std::ptr::eq(source.as_ptr(), b.as_ptr()) || source == b)
    })
}

fn builtin_slot(index: usize, output: Output) -> usize {
    index * Output::COUNT + output as usize
}

fn get_builtin<'a>(
    table: &'a BuiltinTable,
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    index: usize,
    output: Output,
) -> &'a Arc<wgpu::RenderPipeline> {
    table[builtin_slot(index, output)].get_or_init(|| {
        Arc::new(
            compile_pipeline(device, layout, format, BUILTIN_SHADERS[index], output, true)
                .expect("built-in Ika surface shader"),
        )
    })
}

pub(super) struct Prepared {
    pipeline: Arc<wgpu::RenderPipeline>,
    offset: u32,
    pub(super) backdrop: bool,
    blur: Option<BlurPlan>,
    layer: Option<wgpu::TextureView>,
    values: Option<wgpu::Buffer>,
}

impl GpuRenderer {
    /// Prepare compositing and shadow shaders on a worker. On-demand rendering
    /// and the worker share each pipeline, including during concurrent startup.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_layer_pipeline(&self) -> impl FnOnce() + Send + 'static + use<> {
        let device = self.device.clone();
        let format = self.format;
        let layout = self.materials.pipeline_layout.clone();
        let builtins = self.materials.builtins.clone();
        let indices = [
            builtin_index(LAYER).expect("layer shader"),
            builtin_index(SHADOW).expect("shadow shader"),
        ];
        move || {
            for index in indices {
                get_builtin(&builtins, &device, &layout, format, index, Output::Over);
            }
        }
    }
}

fn compile_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    source: &str,
    output: Output,
    builtin: bool,
) -> Result<wgpu::RenderPipeline, String> {
    let source = if builtin {
        std::borrow::Cow::Borrowed(source)
    } else {
        let source = format!("{SURFACE_ADAPTER}\n{source}");
        validate(&source)?;
        std::borrow::Cow::Owned(source)
    };
    let module = gpu::wgsl_module(device, "Ika surface shader", source);
    let entry = if output == Output::Replace {
        bindings::SURFACE_BACKDROP_ENTRY
    } else {
        bindings::SURFACE_OVERLAY_ENTRY
    };
    Ok(geometry_pipeline(
        device,
        layout,
        &module,
        (bindings::VERTEX_ENTRY, entry),
        Vertex::LAYOUT,
        None,
        &[Some(gpu::color_target(format, output.blend()))],
    ))
}

pub(super) struct Renderer {
    bindings: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    fallback: wgpu::TextureView,
    pub(super) empty_values: wgpu::Buffer,
    values: Cache<Arc<str>, wgpu::Buffer>,
    builtins: Arc<BuiltinTable>,
    pipelines: Cache<([u8; 32], Output), wgpu::RenderPipeline>,
    input_bytes: Vec<u8>,
    input_stride: usize,
    input_buffer: upload::Upload,
    common_binding: std::cell::OnceCell<Arc<wgpu::BindGroup>>,
    gaussian: std::cell::OnceCell<wgpu::RenderPipeline>,
    blit: std::cell::OnceCell<wgpu::RenderPipeline>,
    bound_inputs: Option<wgpu::Buffer>,
}

impl Renderer {
    pub(super) fn new(
        device: &wgpu::Device,
        scene: &wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
        fallback: wgpu::TextureView,
    ) -> Self {
        let f = ShaderStages::FRAGMENT;
        let entries = [
            gpu::bgl_texture(bindings::IMAGE_BINDING, f, true, false),
            gpu::bgl_sampler(bindings::IMAGE_SAMPLER_BINDING, f),
            gpu::bgl_buffer(
                bindings::SURFACE_BINDING,
                f,
                BufferBindingType::Uniform,
                true,
                Some(UNIFORM_BYTES as u64),
            ),
            gpu::bgl_texture(bindings::IKA_SURFACE_LAYER_BINDING, f, true, false),
            gpu::bgl_buffer(
                bindings::LAYER_VALUES_BINDING,
                f,
                BufferBindingType::Storage { read_only: true },
                false,
                Some(4),
            ),
        ];
        let bindings = gpu::bind_group_layout(device, "Ika material bindings", &entries);
        let pipeline_layout = gpu::pipeline_layout(
            device,
            "Ika material pipeline layout",
            &[Some(scene), Some(&bindings)],
        );
        Self {
            bindings,
            pipeline_layout,
            sampler,
            fallback,
            empty_values: gpu::buffer(
                device,
                "Ika empty layer values",
                4,
                wgpu::BufferUsages::STORAGE,
            ),
            values: Cache::new(16 * 1024 * 1024, 128),
            builtins: Arc::new(std::array::from_fn(|_| OnceLock::new())),
            pipelines: Cache::new(1024 * 1024, 32),
            input_bytes: Vec::new(),
            input_stride: UNIFORM_BYTES
                .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize),
            input_buffer: upload::Upload::default(),
            common_binding: Default::default(),
            gaussian: Default::default(),
            blit: Default::default(),
            bound_inputs: None,
        }
    }

    pub(super) fn begin_frame(&mut self) {
        self.input_bytes.clear();
    }

    pub(super) fn needs_preparation(&mut self, material: Material<'_>) -> bool {
        let output = Output::for_surface(material);
        let missing = match builtin_index(material.wgsl) {
            Some(index) => self.builtins[builtin_slot(index, output)].get().is_none(),
            None => self
                .pipelines
                .get(&(digest_bytes(material.wgsl.as_bytes()), output))
                .is_none(),
        };
        missing
            || matches!(material.backdrop, Some(Backdrop::Gaussian { sigma, .. }) if sigma > 0.)
                && self.gaussian.get().is_none()
    }

    pub(super) fn upload_inputs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), String> {
        if self.input_bytes.is_empty() {
            return Ok(());
        }
        let buffer = self.input_buffer.write(
            device,
            queue,
            "Ika surface inputs",
            &self.input_bytes,
            wgpu::BufferUsages::UNIFORM,
        )?;
        if self.bound_inputs.as_ref() != Some(&buffer) {
            self.common_binding.take();
            self.bound_inputs = Some(buffer);
        }
        Ok(())
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        material: Material<'_>,
        values: Option<&LayerValues>,
        geometry: &Geometry,
        region: Region,
    ) -> Result<Prepared, String> {
        let (blur_sigma, area) = match material.backdrop {
            Some(Backdrop::Gaussian {
                sigma,
                displacement,
            }) if sigma > 0. => {
                let sigma = sigma.clamp(0., 128.);
                (sigma, blur_plan(geometry, region, sigma, displacement))
            }
            _ => (0., None),
        };
        let values = values
            .map(|values| self.layer_values(device, values))
            .transpose()?
            .flatten();
        let mut prepared = self.prepare_program(
            device,
            format,
            geometry.bounds,
            region.size,
            material.wgsl,
            Output::for_surface(material),
            std::array::from_fn(|row| material.inputs.get(row).copied().unwrap_or_default()),
            blur_sigma,
            None,
            values,
        )?;
        prepared.blur = area;
        Ok(prepared)
    }

    pub(super) fn prepare_layer(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: [u32; 2],
        effect: &LayerEffect,
        opacity: f32,
        (source_origin, layer): ([u32; 2], wgpu::TextureView),
    ) -> Result<Prepared, String> {
        let mut inputs = [[0.; 4]; 6];
        let mut buffer = None;
        let origin_vec = gpu::u32_vec2(source_origin);
        let max_side = size[0].max(size[1]) as f32;
        let mut output = Output::Over;
        match effect {
            LayerEffect::Pixel(_) => unreachable!("pixel filters resolve with the Ika compositor"),
            LayerEffect::Normal => unreachable!("normal layers use the image pipeline"),
            LayerEffect::Blend(mode) | LayerEffect::BlendLinear(mode) => {
                inputs[0] = [
                    1.,
                    opacity,
                    f32::from(*mode as u8),
                    flag(matches!(effect, LayerEffect::BlendLinear(_))),
                ];
                output = Output::Replace;
            }
            LayerEffect::Composite { operation, linear } => {
                let mode = match operation {
                    Composite::Over => 0.,
                    Composite::In => 1.,
                    Composite::Out => 2.,
                    Composite::Atop => 3.,
                    Composite::Xor => 4.,
                    Composite::Arithmetic(coefficients) => {
                        inputs[1] = *coefficients;
                        5.
                    }
                };
                inputs[0] = [12., opacity, mode, flag(*linear)];
                output = Output::Replace;
            }
            LayerEffect::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                inputs[0] = [2., opacity, 0., 0.];
                inputs[1] = [*hue_turns, *saturation, *value, 0.];
            }
            LayerEffect::Outline {
                sigma,
                alpha_gain,
                color,
            } => {
                if *sigma > 4. {
                    return Err("Ika outline blur exceeds its maximum radius".into());
                }
                inputs[0] = [3., opacity, *sigma, *alpha_gain];
                inputs[1] = color.to_array();
            }
            LayerEffect::Blur { sigma, horizontal } => {
                inputs[0] = [4., opacity, sigma.clamp(0., max_side), flag(*horizontal)];
            }
            LayerEffect::Add => {
                inputs[0][1] = opacity;
                output = Output::Add;
            }
            LayerEffect::DestinationOut => {
                inputs[0][1] = opacity;
                output = Output::DestinationOut;
            }
            LayerEffect::Mask { luminance } => {
                inputs[0] = [8., opacity, flag(*luminance), 0.];
                output = Output::DestinationIn;
            }
            LayerEffect::AlphaThreshold { lower, upper } => {
                inputs[0] = [5., opacity, *lower, *upper];
            }
            LayerEffect::Displace {
                amplitude,
                frequency,
            } => {
                inputs[0] = [7., opacity, amplitude.x, amplitude.y];
                inputs[1] = [frequency.x, frequency.y, origin_vec.x, origin_vec.y];
            }
            LayerEffect::ColorMatrix { rows, linear } => {
                inputs[0] = [9., opacity, flag(*linear), 0.];
                for (index, &[r, g, b, a, bias]) in rows.iter().enumerate() {
                    inputs[index + 1] = [r, g, b, a];
                    inputs[5][index] = bias;
                }
            }
            LayerEffect::Offset(shift) => inputs[0] = [10., opacity, shift.x, shift.y],
            LayerEffect::DirectionalBlur { sigma, linear } => {
                let direction = sigma.try_normalize().unwrap_or(Vec2::X);
                inputs[0] = [11., opacity, sigma.length().min(max_side), flag(*linear)];
                inputs[1] = [direction.x, direction.y, 0., 0.];
            }
            LayerEffect::DisplacementMap {
                axes: [x, y],
                channels,
                linear,
            } => {
                inputs[0] = [13., opacity, f32::from(channels[0]), f32::from(channels[1])];
                inputs[1] = [x.x, x.y, y.x, y.y];
                inputs[2][0] = flag(*linear);
                output = Output::Replace;
            }
            LayerEffect::ComponentTransfer {
                channels,
                values,
                linear,
            } => {
                inputs[0] = [15., opacity, flag(*linear), 0.];
                inputs[1..5].copy_from_slice(channels);
                buffer = self.layer_values(device, values)?;
            }
            LayerEffect::Morphology {
                step,
                radius,
                erode,
            } => {
                inputs[0] = [14., opacity, step.x, step.y];
                inputs[1] = [*radius as f32, flag(*erode), 0., 0.];
            }
            LayerEffect::Lighting { light, to_local } => {
                let [r, g, b, _] = light.color.to_array();
                let (mode, position) = match light.source {
                    LightSource::Distant(direction) => (0., direction),
                    LightSource::Point(position) => (1., position),
                    LightSource::Spot {
                        position,
                        direction,
                        exponent,
                        cone_cosine,
                    } => {
                        inputs[3][..3].copy_from_slice(&direction.to_array());
                        inputs[5][2..].copy_from_slice(&[exponent, cone_cosine]);
                        (2., position)
                    }
                };
                let [x, y, z] = position.to_array();
                inputs[0] = [16., opacity, mode, flag(light.linear)];
                inputs[1] = [r, g, b, light.surface_scale];
                inputs[2] = [x, y, z, light.strength];
                inputs[3][3] = light.specular_exponent.unwrap_or(0.);
                set_local_transform(&mut inputs, *to_local, origin_vec);
            }
            LayerEffect::Turbulence {
                to_local,
                frequency,
                tile,
                octaves,
                fractal,
                linear,
                lattice,
            } => {
                let mut base = *frequency;
                if let Some(tile) = tile {
                    let tile_size = Vec2::new(tile.width(), tile.height());
                    let align = |f: f32, s: f32| {
                        let cycles = f * s;
                        let [low, high] = [cycles.floor(), cycles.ceil()];
                        if cycles == 0. {
                            0.
                        } else if cycles * cycles < low * high {
                            low / s
                        } else {
                            high / s
                        }
                    };
                    base = Vec2::new(align(base.x, tile_size.x), align(base.y, tile_size.y));
                    let cells = (tile_size * base).round();
                    let end = (Vec2::new(tile.min.x, tile.min.y) * base).floor() + cells;
                    inputs[3] = [cells.x, cells.y, end.x, end.y];
                }
                inputs[0] = [17., opacity, flag(*fractal), flag(*linear)];
                inputs[1] = [base.x, base.y, (*octaves).min(16) as f32, 0.];
                set_local_transform(&mut inputs, *to_local, origin_vec);
                buffer = self.layer_values(device, lattice)?;
            }
        }
        self.prepare_program(
            device,
            format,
            ika_2d::rect([0., 0., 1., 1.]),
            size,
            LAYER,
            output,
            inputs,
            0.,
            Some(layer),
            buffer,
        )
    }

    fn layer_values(
        &mut self,
        device: &wgpu::Device,
        values: &LayerValues,
    ) -> Result<Option<wgpu::Buffer>, String> {
        if values.samples.is_empty() {
            return Ok(None);
        }
        let buffer = gpu::cache_try_get_or_insert(
            &mut self.values,
            Arc::clone(&values.key),
            || -> Result<_, String> {
                let bytes = std::mem::size_of_val(&*values.samples);
                if bytes > device.limits().max_storage_buffer_binding_size as usize {
                    return Err("Ika layer data exceeds the WebGPU storage binding limit".into());
                }
                Ok((
                    gpu::buffer_init(
                        device,
                        "Ika immutable layer values",
                        &values.samples,
                        wgpu::BufferUsages::STORAGE,
                    ),
                    bytes,
                ))
            },
        )?;
        Ok(Some(buffer.as_ref().clone()))
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_program(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        bounds: ika_2d::Rect,
        size: [u32; 2],
        source: &str,
        output: Output,
        inputs: [[f32; 4]; 6],
        blur_sigma: f32,
        layer: Option<wgpu::TextureView>,
        values: Option<wgpu::Buffer>,
    ) -> Result<Prepared, String> {
        if source.len() > SHADER_LIMIT
            || !blur_sigma.is_finite()
            || inputs.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("surface shader source or inputs exceed their limits".into());
        }
        let backdrop = output == Output::Replace;
        let pipeline = if let Some(index) = builtin_index(source) {
            get_builtin(
                &self.builtins,
                device,
                &self.pipeline_layout,
                format,
                index,
                output,
            )
            .clone()
        } else {
            let key = (digest_bytes(source.as_bytes()), output);
            let layout = &self.pipeline_layout;
            gpu::cache_try_get_or_insert(&mut self.pipelines, key, || {
                compile_pipeline(device, layout, format, source, output, false)
                    .map(|p| (p, source.len()))
            })?
        };
        let [width, height] = size.map(|value| value as f32);
        let uniforms = SurfaceUniforms::new(
            inputs,
            [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
            [width.recip(), height.recip(), flag(backdrop), blur_sigma],
        );
        let start = self.input_bytes.len();
        let offset =
            u32::try_from(start).map_err(|_| "Ika material offset exceeds WebGPU limits")?;
        if start as u64 + self.input_stride as u64 > device.limits().max_buffer_size {
            return Err("Ika material inputs exceed the WebGPU buffer limit".into());
        }
        self.input_bytes.resize(start + self.input_stride, 0);
        self.input_bytes[start..start + UNIFORM_BYTES].copy_from_slice(uniforms.as_bytes());
        Ok(Prepared {
            pipeline,
            offset,
            backdrop,
            blur: None,
            layer,
            values,
        })
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        backdrop: Option<&wgpu::TextureView>,
        filtered: Option<&wgpu::TextureView>,
        material: &Prepared,
    ) -> Arc<wgpu::BindGroup> {
        let create = || {
            let entries = [
                gpu::bg_tex(bindings::IMAGE_BINDING, backdrop.unwrap_or(&self.fallback)),
                gpu::bg_sampler(bindings::IMAGE_SAMPLER_BINDING, &self.sampler),
                gpu::bg_entry(
                    bindings::SURFACE_BINDING,
                    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: self
                            .bound_inputs
                            .as_ref()
                            .expect("uploaded Ika material uniforms"),
                        offset: 0,
                        size: wgpu::BufferSize::new(UNIFORM_BYTES as u64),
                    }),
                ),
                gpu::bg_tex(
                    bindings::IKA_SURFACE_LAYER_BINDING,
                    filtered
                        .or(material.layer.as_ref())
                        .unwrap_or(&self.fallback),
                ),
                gpu::bg_buf(
                    bindings::LAYER_VALUES_BINDING,
                    material.values.as_ref().unwrap_or(&self.empty_values),
                ),
            ];
            Arc::new(gpu::bind_group(
                device,
                "Ika surface bind group",
                &self.bindings,
                &entries,
            ))
        };
        if backdrop.is_none()
            && filtered.is_none()
            && material.layer.is_none()
            && material.values.is_none()
        {
            return Arc::clone(self.common_binding.get_or_init(create));
        }
        create()
    }
}

fn validate(source: &str) -> Result<(), String> {
    let module = gpu::validate_wgsl(source, "surface")?;
    let resources = module
        .global_variables
        .iter()
        .filter(|(_, variable)| variable.binding.is_some())
        .count();
    if resources != SURFACE_ADAPTER_RESOURCES
        || module.entry_points.len() != SURFACE_ADAPTER_ENTRIES
    {
        return Err("a surface shader may only use Ika's inputs and entry points".into());
    }
    Ok(())
}

pub(super) struct FlatFrame<'a> {
    renderer: &'a GpuRenderer,
    buffers: &'a FrameBuffers<'a>,
    passes: &'a [Pass],
}

impl<'a> FlatFrame<'a> {
    pub(super) fn new(
        renderer: &'a GpuRenderer,
        buffers: &'a FrameBuffers<'a>,
        passes: &'a [Pass],
    ) -> Self {
        Self {
            renderer,
            buffers,
            passes,
        }
    }

    pub(super) fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        seed: Option<Draw>,
        level: usize,
    ) {
        if FLAT_SAMPLES == 1 {
            self.render_1x(encoder, index_pass, clear, seed, level);
        } else {
            self.render_msaa(encoder, index_pass, clear, seed, level);
        }
    }

    fn render_1x(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let Some(first_backdrop) = pass.draws.iter().position(Draw::reads_backdrop) else {
            // Render directly to the 1x target without any transient MSAA texture or resolve.
            let mut rp = begin(
                encoder,
                &pass.target,
                None,
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Store,
            );
            self.draw_segment(&mut rp, seed.as_ref(), &pass.draws);
            drop(rp);
            gpu.apply_filter(encoder, pass);
            return;
        };
        let mut slot = 0usize;
        let mut cur = gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level * 2);
        {
            let mut before = begin(
                encoder,
                &cur.view,
                None,
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Store,
            );
            self.draw_segment(
                &mut before,
                seed.take().as_ref(),
                &pass.draws[..first_backdrop],
            );
        }
        let mut index = first_backdrop;
        loop {
            let next_backdrop = pass.draws[index + 1..]
                .iter()
                .position(Draw::reads_backdrop)
                .map(|offset| index + 1 + offset);
            let segment_end = next_backdrop.unwrap_or(pass.draws.len());
            let draw = &pass.draws[index];
            let filtered = match &draw.kind {
                DrawKind::Material(material) => {
                    self.blur_backdrop(encoder, level, &cur.view, material)
                }
                DrawKind::BackdropLayer {
                    pass: child_pass,
                    seed: child_seed,
                    ..
                } => {
                    let child_seed = Draw {
                        indices: child_seed.clone(),
                        kind: DrawKind::Geometry {
                            texture: cur.image_bind(|| gpu.bind_image(&gpu.sampler, &cur.view)),
                            coverage: Coverage::Opaque,
                        },
                    };
                    self.render(
                        encoder,
                        *child_pass,
                        wgpu::Color::TRANSPARENT,
                        Some(child_seed),
                        level + 1,
                    );
                    None
                }
                #[cfg(target_arch = "wasm32")]
                DrawKind::External { .. } => unreachable!("videos do not read the backdrop"),
                DrawKind::Geometry { .. } | DrawKind::Stroke { .. } | DrawKind::Mesh(_) => {
                    unreachable!("only backdrop readers split the render pass")
                }
            };
            let next_target = next_backdrop.map(|_| {
                slot = 1 - slot;
                gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level * 2 + slot)
            });
            let dst = next_target.as_ref().map_or(&pass.target, |t| &t.view);
            {
                let mut rp = begin(
                    encoder,
                    dst,
                    None,
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    wgpu::StoreOp::Store,
                );
                self.blit_backdrop(&mut rp, &cur);
                let mut state = self.buffers.begin(&mut rp);
                match &draw.kind {
                    DrawKind::Material(material) => {
                        self.draw_material(
                            &mut rp,
                            &mut state,
                            draw,
                            material,
                            Some(&cur.view),
                            filtered.as_ref().map(|target| &target.view),
                        );
                    }
                    DrawKind::BackdropLayer {
                        texture, opacity, ..
                    } => {
                        self.draw_backdrop_composite(&mut rp, &mut state, draw, texture, *opacity);
                    }
                    _ => unreachable!("only backdrop readers split the render pass"),
                }
                self.draw_draws(&mut rp, &mut state, &pass.draws[index + 1..segment_end]);
            }
            match (next_backdrop, next_target) {
                (Some(next), Some(target)) => {
                    cur = target;
                    index = next;
                }
                _ => break,
            }
        }
        gpu.apply_filter(encoder, pass);
    }

    fn render_msaa(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let msaa_target = gpu.scratch_target(msaa_kind(&pass.draws), pass.size, level);
        let msaa = &msaa_target.view;
        let mut load = wgpu::LoadOp::Clear(clear);
        let mut start = 0;
        for (index, draw) in pass.draws.iter().enumerate() {
            if !draw.reads_backdrop() {
                continue;
            }
            let backdrop = gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level);
            {
                let mut before = begin(
                    encoder,
                    msaa,
                    Some(&backdrop.view),
                    load,
                    wgpu::StoreOp::Store,
                );
                self.draw_segment(&mut before, seed.take().as_ref(), &pass.draws[start..index]);
            }
            // A dependent layer reads a resolved snapshot, then blends its
            // complete result back into the preserved parent's samples.
            load = wgpu::LoadOp::Load;
            match &draw.kind {
                DrawKind::Material(material) => {
                    let filtered = self.blur_backdrop(encoder, level, &backdrop.view, material);
                    let mut effect = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    let mut state = self.buffers.begin(&mut effect);
                    self.draw_material(
                        &mut effect,
                        &mut state,
                        draw,
                        material,
                        Some(&backdrop.view),
                        filtered.as_ref().map(|target| &target.view),
                    );
                }
                DrawKind::BackdropLayer {
                    pass,
                    seed,
                    texture,
                    opacity,
                } => {
                    let seed = Draw {
                        indices: seed.clone(),
                        kind: DrawKind::Geometry {
                            texture: backdrop
                                .image_bind(|| gpu.bind_image(&gpu.sampler, &backdrop.view)),
                            coverage: Coverage::Opaque,
                        },
                    };
                    self.render(
                        encoder,
                        *pass,
                        wgpu::Color::TRANSPARENT,
                        Some(seed),
                        level + 1,
                    );
                    let mut composite = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    let mut state = self.buffers.begin(&mut composite);
                    self.draw_backdrop_composite(
                        &mut composite,
                        &mut state,
                        draw,
                        texture,
                        *opacity,
                    );
                }
                #[cfg(target_arch = "wasm32")]
                DrawKind::External { .. } => unreachable!("videos do not read the backdrop"),
                DrawKind::Geometry { .. } | DrawKind::Stroke { .. } | DrawKind::Mesh(_) => {
                    unreachable!("only backdrop readers split the render pass")
                }
            }
            start = index + 1;
        }
        let mut last = begin(
            encoder,
            msaa,
            Some(&pass.target),
            load,
            wgpu::StoreOp::Discard,
        );
        self.draw_segment(&mut last, seed.as_ref(), &pass.draws[start..]);
        drop(last);
        gpu.apply_filter(encoder, pass);
    }

    fn blur_backdrop(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        level: usize,
        backdrop: &wgpu::TextureView,
        material: &Prepared,
    ) -> Option<Arc<scratch::Target>> {
        let plan = material.blur.as_ref()?;
        let gpu = self.renderer;
        let [horizontal, result] = [
            scratch::Kind::BackdropHorizontal,
            scratch::Kind::BackdropGaussian,
        ]
        .map(|kind| gpu.scratch_target(kind, plan.size, level));
        let [from_backdrop, from_horizontal] = [backdrop, &horizontal.view].map(|source| {
            gpu.materials
                .bind(&gpu.device, Some(source), None, material)
        });
        let blur = gpu.materials.gaussian.get_or_init(|| {
            let layout = gpu::pipeline_layout(
                &gpu.device,
                "Ika backdrop blur layout",
                &[Some(&gpu.materials.bindings)],
            );
            let shader = gpu::wgsl_module(
                &gpu.device,
                "Ika separable Gaussian backdrop",
                blur_bindings::WGSL,
            );
            gpu::render_pipeline(
                &gpu.device,
                "Ika Gaussian backdrop",
                Some(&layout),
                &shader,
                (blur_bindings::VERTEX_ENTRY, blur_bindings::FRAGMENT_ENTRY),
                None,
                None,
                &[Some(gpu::color_target(gpu.format, None))],
                1,
            )
        });
        for (axis, ((target, bindings), [x, y, w, h])) in (0..2).zip(
            [
                (&horizontal.view, &from_backdrop),
                (&result.view, &from_horizontal),
            ]
            .into_iter()
            .zip(plan.scissors),
        ) {
            let mut p = begin(
                encoder,
                target,
                None,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                wgpu::StoreOp::Store,
            );
            p.set_pipeline(blur);
            p.set_scissor_rect(x, y, w, h);
            p.set_bind_group(
                blur_bindings::SOURCE_GROUP,
                bindings.as_ref(),
                &[material.offset],
            );
            p.draw(0..3, axis..axis + 1);
        }
        Some(result)
    }

    fn blit_backdrop(&self, pass: &mut wgpu::RenderPass<'_>, source: &scratch::Target) {
        const BLIT_WGSL: &str = "
            @group(0) @binding(0) var src: texture_2d<f32>;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                let x = f32((i << 1u) & 2u);
                let y = f32(i & 2u);
                return vec4f(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
            }
            @fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
                return textureLoad(src, vec2i(pos.xy), 0);
            }
        ";
        let gpu = self.renderer;
        let pipeline = gpu.materials.blit.get_or_init(|| {
            let layout = gpu::pipeline_layout(
                &gpu.device,
                "Ika backdrop copy layout",
                &[Some(&gpu.image_layout)],
            );
            let shader = gpu::wgsl_module(&gpu.device, "Ika backdrop copy", BLIT_WGSL);
            gpu::render_pipeline(
                &gpu.device,
                "Ika backdrop copy",
                Some(&layout),
                &shader,
                ("vs", "fs"),
                None,
                None,
                &[Some(gpu::color_target(gpu.format, None))],
                1,
            )
        });
        let bg = source.image_bind(|| gpu.bind_image(&gpu.sampler, &source.view));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bg.as_ref(), &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_backdrop_composite(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        draw: &Draw,
        texture: &Arc<wgpu::BindGroup>,
        opacity: f32,
    ) {
        let opacity = f64::from(opacity);
        state.set_pipeline(pass, self.renderer.backdrop_composite_pipeline());
        pass.set_blend_constant(wgpu::Color {
            r: opacity,
            g: opacity,
            b: opacity,
            a: opacity,
        });
        state.clear_group1();
        pass.set_bind_group(geometry_bindings::IMAGE_GROUP, &**texture, &[]);
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }

    fn draw_segment(&self, pass: &mut wgpu::RenderPass<'_>, seed: Option<&Draw>, draws: &[Draw]) {
        let mut state = self.buffers.begin(pass);
        if let Some(seed) = seed {
            self.draw_draws(pass, &mut state, std::slice::from_ref(seed));
        }
        self.draw_draws(pass, &mut state, draws);
    }

    fn draw_draws(&self, pass: &mut wgpu::RenderPass<'_>, state: &mut PassState, draws: &[Draw]) {
        for draw in draws {
            if let Some(material) = draw.material() {
                self.draw_material(pass, state, draw, material, None, None);
            } else {
                self.buffers
                    .draw_one(pass, state, &self.renderer.pipeline, draw, None, false);
            }
        }
    }

    fn draw_material(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        draw: &Draw,
        material: &Prepared,
        backdrop: Option<&wgpu::TextureView>,
        filtered: Option<&wgpu::TextureView>,
    ) {
        let gpu = self.renderer;
        let bindings = gpu
            .materials
            .bind(&gpu.device, backdrop, filtered, material);
        state.set_pipeline(pass, &material.pipeline);
        state.clear_group1();
        pass.set_bind_group(
            self::bindings::SURFACE_GROUP,
            &*bindings,
            &[material.offset],
        );
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }
}

fn set_local_transform(inputs: &mut [[f32; 4]; 6], to_local: Affine2, origin: Vec2) {
    inputs[4] = to_local.matrix2.to_cols_array();
    inputs[5][..2].copy_from_slice(&to_local.transform_point2(origin).to_array());
}

fn begin<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    msaa: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPass<'encoder> {
    let color = [Some(gpu::color_attachment(
        msaa,
        resolve_target,
        load,
        store,
    ))];
    gpu::render_pass(encoder, "Ika 2D layer", &color, None)
}
