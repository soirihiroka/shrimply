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
use shrimply_resource_pipeline::fingerprint::digest;
use wgpu::util::DeviceExt;

mod blur;
mod glass;
mod hatches;
mod marble;
mod paper;
mod ripple;
pub use glass::Glass;
pub use hatches::Hatches;
pub use marble::Marble;
pub use paper::{Eggshell, Paper};
pub use ripple::Ripple;

const SHADER_LIMIT: usize = 64 * 1024;
const UNIFORM_BYTES: usize = std::mem::size_of::<Uniforms>();
const GLASS: &str = include_str!(concat!(env!("OUT_DIR"), "/material_glass.wgsl"));
pub(crate) const SHADOW: &str = include_str!(concat!(env!("OUT_DIR"), "/material_shadow.wgsl"));
const HATCHES: &str = include_str!(concat!(env!("OUT_DIR"), "/material_hatches.wgsl"));
const MARBLE: &str = include_str!(concat!(env!("OUT_DIR"), "/material_marble.wgsl"));
const PAPER: &str = include_str!(concat!(env!("OUT_DIR"), "/material_paper.wgsl"));
const EGGSHELL: &str = include_str!(concat!(env!("OUT_DIR"), "/material_eggshell.wgsl"));
const RIPPLE: &str = include_str!(concat!(env!("OUT_DIR"), "/material_ripple.wgsl"));
const LAYER: &str = include_str!(concat!(env!("OUT_DIR"), "/material_layer.wgsl"));
const SURFACE_ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/surface_adapter.wgsl"));
include!(concat!(env!("OUT_DIR"), "/surface_adapter_layout.rs"));

#[allow(dead_code)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/material_layer_bindings.rs"));
}
const MATERIAL_BINDINGS: [u32; 5] = [
    bindings::IMAGE_BINDING,
    bindings::IMAGE_SAMPLER_BINDING,
    bindings::SURFACE_BINDING,
    bindings::IKA_SURFACE_LAYER_BINDING,
    bindings::LAYER_VALUES_BINDING,
];

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniforms {
    inputs: [[f32; 4]; 6],
    bounds: [f32; 4],
    viewport: [f32; 4],
}

const _: () = {
    assert!(bindings::SURFACE_GROUP == 1);
    assert!(bindings::IMAGE_GROUP == bindings::SURFACE_GROUP);
    assert!(bindings::IMAGE_SAMPLER_GROUP == bindings::SURFACE_GROUP);
    assert!(bindings::IKA_SURFACE_LAYER_GROUP == bindings::SURFACE_GROUP);
    assert!(bindings::LAYER_VALUES_GROUP == bindings::SURFACE_GROUP);
    assert!(bindings::SURFACE_SIZE == UNIFORM_BYTES);
    assert!(bindings::SURFACE_PARAMETERS_OFFSET == std::mem::offset_of!(Uniforms, inputs));
    assert!(bindings::SURFACE_BOUNDS_OFFSET == std::mem::offset_of!(Uniforms, bounds));
    assert!(bindings::SURFACE_VIEWPORT_OFFSET == std::mem::offset_of!(Uniforms, viewport));
};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Output {
    Over,
    Replace,
    Add,
    DestinationOut,
    DestinationIn,
}

impl Output {
    fn for_surface(material: Material<'_>) -> Self {
        if material.backdrop.is_some() {
            Self::Replace
        } else {
            Self::Over
        }
    }

    fn pipeline_key(self, source: &str, layer: bool) -> (String, Self, bool) {
        (digest(source.as_bytes()), self, layer)
    }

    fn blend(self) -> Option<wgpu::BlendState> {
        match self {
            Self::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            Self::Replace => None,
            Self::Add | Self::DestinationOut | Self::DestinationIn => {
                use wgpu::BlendFactor::{One, OneMinusSrcAlpha, SrcAlpha, Zero};
                let (src_factor, dst_factor) = match self {
                    Self::Add => (One, One),
                    Self::DestinationOut => (Zero, OneMinusSrcAlpha),
                    Self::DestinationIn => (Zero, SrcAlpha),
                    _ => unreachable!(),
                };
                let component = wgpu::BlendComponent {
                    src_factor,
                    dst_factor,
                    operation: wgpu::BlendOperation::Add,
                };
                Some(wgpu::BlendState {
                    color: component,
                    alpha: component,
                })
            }
        }
    }
}

struct Program<'a> {
    source: &'a str,
    output: Output,
    inputs: [[f32; 4]; 6],
    blur_sigma: f32,
    layer: Option<wgpu::TextureView>,
    values: Option<wgpu::Buffer>,
}

pub(super) struct Prepared {
    pipeline: Arc<wgpu::RenderPipeline>,
    offset: u32,
    pub(super) backdrop: bool,
    blur: Option<blur::Area>,
    layer: Option<wgpu::TextureView>,
    values: Option<wgpu::Buffer>,
}

/// These two common programs can be compiled before the first modal.
/// Keep their handles out of the user material cache so drawing each card
/// does not hash WGSL or evict a user shader.
#[derive(Clone)]
struct Builtin {
    source: &'static str,
    pipeline: Arc<std::sync::OnceLock<Arc<wgpu::RenderPipeline>>>,
}

impl Builtin {
    fn new(source: &'static str) -> Self {
        Self {
            source,
            pipeline: Default::default(),
        }
    }

    fn get(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    ) -> &Arc<wgpu::RenderPipeline> {
        self.pipeline.get_or_init(|| {
            compile_pipeline(device, layout, format, self.source, Output::Over)
                .expect("built-in Ika surface shader")
        })
    }
}

impl GpuRenderer {
    /// Prepare compositing and shadow shaders on a worker. On-demand rendering
    /// and the worker share each pipeline, including during concurrent startup.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_layer_pipeline(&self) -> impl FnOnce() + Send + 'static + use<> {
        let device = self.device.clone();
        let format = self.format;
        let layout = self.materials.pipeline_layout.clone();
        let programs = [
            self.materials.overlay.clone(),
            self.materials.shadow.clone(),
        ];
        move || {
            for program in programs {
                program.get(&device, &layout, format);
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
) -> Result<Arc<wgpu::RenderPipeline>, String> {
    let builtin = matches!(
        source,
        GLASS | SHADOW | HATCHES | MARBLE | PAPER | EGGSHELL | RIPPLE | LAYER
    );
    let source = if builtin {
        std::borrow::Cow::Borrowed(source.trim_end_matches('\0'))
    } else {
        let source = format!("{SURFACE_ADAPTER}\n{source}");
        validate(&source)?;
        std::borrow::Cow::Owned(source)
    };

    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ika surface shader"),
        source: wgpu::ShaderSource::Wgsl(source),
    });
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: output.blend(),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    let entry = if output == Output::Replace {
        bindings::SURFACE_BACKDROP_ENTRY
    } else {
        bindings::SURFACE_OVERLAY_ENTRY
    };
    let pipeline = Arc::new(geometry_pipeline(
        device,
        layout,
        &module,
        (bindings::VERTEX_ENTRY, entry),
        Vertex::LAYOUT,
        None,
        &targets,
    ));
    Ok(pipeline)
}

pub(super) struct Renderer {
    bindings: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    fallback: wgpu::TextureView,
    empty_values: wgpu::Buffer,
    values: Cache<Arc<str>, wgpu::Buffer>,
    overlay: Builtin,
    shadow: Builtin,
    pipelines: Cache<(String, Output, bool), wgpu::RenderPipeline>,
    input_bytes: Vec<u8>,
    input_stride: usize,
    input_buffer: upload::Upload,
    common_binding: std::cell::OnceCell<Arc<wgpu::BindGroup>>,
    gaussian: std::cell::OnceCell<blur::Pass>,
    bound_inputs: Option<wgpu::Buffer>,
}

impl Renderer {
    pub(super) fn new(
        device: &wgpu::Device,
        scene: &wgpu::BindGroupLayout,
        fallback: wgpu::TextureView,
    ) -> Self {
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ika material bindings"),
            entries: &[
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_BYTES as u64),
                },
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(4),
                },
            ]
            .into_iter()
            .zip(MATERIAL_BINDINGS)
            .map(|(ty, binding)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty,
                count: None,
            })
            .collect::<Vec<_>>(),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ika material pipeline layout"),
            bind_group_layouts: &[Some(scene), Some(&bindings)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika backdrop sampler"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            bindings,
            pipeline_layout,
            sampler,
            fallback,
            empty_values: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Ika empty layer values"),
                size: 4,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
            values: Cache::new(2 * 1024 * 1024, 64),
            overlay: Builtin::new(LAYER),
            shadow: Builtin::new(SHADOW),
            pipelines: Cache::new(1024 * 1024, 32),
            input_bytes: Vec::new(),
            input_stride: UNIFORM_BYTES
                .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize),
            input_buffer: upload::Upload::default(),
            common_binding: std::cell::OnceCell::new(),
            gaussian: std::cell::OnceCell::new(),
            bound_inputs: None,
        }
    }

    pub(super) fn begin_frame(&mut self) {
        self.input_bytes.clear();
    }

    pub(super) fn needs_preparation(&mut self, material: Material<'_>) -> bool {
        if material.backdrop.is_none() && material.wgsl == SHADOW {
            return self.shadow.pipeline.get().is_none();
        }
        let key = Output::for_surface(material).pipeline_key(material.wgsl, false);
        self.pipelines.get(&key).is_none()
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
        geometry: &Geometry,
        region: Region,
    ) -> Result<Prepared, String> {
        let (blur_sigma, area) = match material.backdrop {
            Some(Backdrop::Gaussian {
                sigma,
                displacement,
            }) if sigma > 0. => {
                let sigma = sigma.clamp(0., 128.);
                (
                    sigma,
                    blur::Area::new(geometry, region, sigma, displacement),
                )
            }
            _ => (0., None),
        };
        let mut prepared = self.prepare_program(
            device,
            format,
            geometry.bounds,
            region.size,
            Program {
                source: material.wgsl,
                output: Output::for_surface(material),
                inputs: std::array::from_fn(|row| {
                    material.inputs.get(row).copied().unwrap_or_default()
                }),
                blur_sigma,
                layer: None,
                values: None,
            },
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
        layer: ([u32; 2], wgpu::TextureView),
    ) -> Result<Prepared, String> {
        let (source_origin, layer) = layer;
        let mut inputs = [[0.; 4]; 6];
        let mut buffer = None;
        let output = match effect {
            LayerEffect::Pixel(_) => unreachable!("pixel filters resolve with the Ika compositor"),
            LayerEffect::Blend(mode) | LayerEffect::BlendLinear(mode) => {
                let linear = matches!(effect, LayerEffect::BlendLinear(_));
                inputs[0] = [
                    1.,
                    opacity,
                    f32::from(*mode as u8),
                    f32::from(u8::from(linear)),
                ];
                Output::Replace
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
                inputs[0] = [12., opacity, mode, f32::from(u8::from(*linear))];
                Output::Replace
            }
            LayerEffect::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                inputs[0] = [2., opacity, 0., 0.];
                inputs[1] = [*hue_turns, *saturation, *value, 0.];
                Output::Over
            }
            LayerEffect::Outline {
                sigma,
                alpha_gain,
                color,
            } => {
                const MAX_OUTLINE_SIGMA: f32 = 4.;
                if *sigma > MAX_OUTLINE_SIGMA {
                    return Err("Ika outline blur exceeds its maximum radius".into());
                }
                inputs[0] = [3., opacity, *sigma, *alpha_gain];
                inputs[1] = color.to_array();
                Output::Over
            }
            LayerEffect::Blur { sigma, horizontal } => {
                let maximum = size[0].max(size[1]) as f32;
                inputs[0] = [
                    4.,
                    opacity,
                    sigma.clamp(0., maximum),
                    u8::from(*horizontal).into(),
                ];
                Output::Over
            }
            LayerEffect::Add => {
                inputs[0][1] = opacity;
                Output::Add
            }
            LayerEffect::DestinationOut => {
                inputs[0][1] = opacity;
                Output::DestinationOut
            }
            LayerEffect::Mask { luminance } => {
                inputs[0] = [8., opacity, f32::from(u8::from(*luminance)), 0.];
                Output::DestinationIn
            }
            LayerEffect::AlphaThreshold { lower, upper } => {
                inputs[0] = [5., opacity, *lower, *upper];
                Output::Over
            }
            LayerEffect::Displace {
                amplitude,
                frequency,
            } => {
                inputs[0] = [7., opacity, amplitude.x, amplitude.y];
                inputs[1] = [
                    frequency.x,
                    frequency.y,
                    source_origin[0] as f32,
                    source_origin[1] as f32,
                ];
                Output::Over
            }
            LayerEffect::ColorMatrix { rows, linear } => {
                inputs[0] = [9., opacity, f32::from(u8::from(*linear)), 0.];
                for (index, &[r, g, b, a, bias]) in rows.iter().enumerate() {
                    inputs[index + 1] = [r, g, b, a];
                    inputs[5][index] = bias;
                }
                Output::Over
            }
            LayerEffect::Offset(shift) => {
                inputs[0] = [10., opacity, shift.x, shift.y];
                Output::Over
            }
            LayerEffect::DirectionalBlur { sigma, linear } => {
                let radius = sigma.length();
                let direction = sigma.try_normalize().unwrap_or(panko::Vec2::X);
                inputs[0] = [
                    11.,
                    opacity,
                    radius.min(size[0].max(size[1]) as f32),
                    f32::from(u8::from(*linear)),
                ];
                inputs[1] = [direction.x, direction.y, 0., 0.];
                Output::Over
            }
            LayerEffect::DisplacementMap {
                axes: [x, y],
                channels,
                linear,
            } => {
                inputs[0] = [13., opacity, f32::from(channels[0]), f32::from(channels[1])];
                inputs[1] = [x.x, x.y, y.x, y.y];
                inputs[2][0] = f32::from(u8::from(*linear));
                Output::Replace
            }
            LayerEffect::ComponentTransfer {
                channels,
                values,
                linear,
            } => {
                inputs[0] = [15., opacity, f32::from(u8::from(*linear)), 0.];
                inputs[1..5].copy_from_slice(channels);
                buffer = self.layer_values(device, values)?;
                Output::Over
            }
            LayerEffect::Morphology {
                step,
                radius,
                erode,
            } => {
                inputs[0] = [14., opacity, step.x, step.y];
                inputs[1] = [*radius as f32, f32::from(u8::from(*erode)), 0., 0.];
                Output::Over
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
                let [a, b0, c, d] = to_local.matrix2.to_cols_array();
                let origin = to_local.transform_point2(panko::Vec2::from_array(
                    source_origin.map(|side| side as f32),
                ));
                inputs[0] = [16., opacity, mode, f32::from(u8::from(light.linear))];
                inputs[1] = [r, g, b, light.surface_scale];
                inputs[2] = [x, y, z, light.strength];
                inputs[3][3] = light.specular_exponent.unwrap_or(0.);
                inputs[4] = [a, b0, c, d];
                inputs[5][..2].copy_from_slice(&origin.to_array());
                Output::Over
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
                    let tile_size = panko::Vec2::new(tile.width(), tile.height());
                    let align = |frequency: f32, size: f32| {
                        let cycles = frequency * size;
                        let [low, high] = [cycles.floor(), cycles.ceil()];
                        if cycles == 0. {
                            0.
                        } else if cycles * cycles < low * high {
                            low / size
                        } else {
                            high / size
                        }
                    };
                    base = panko::Vec2::new(align(base.x, tile_size.x), align(base.y, tile_size.y));
                    let cells = (tile_size * base).round();
                    let end = (panko::Vec2::new(tile.min.x, tile.min.y) * base).floor() + cells;
                    inputs[3] = [cells.x, cells.y, end.x, end.y];
                }
                let origin = to_local.transform_point2(panko::Vec2::from_array(
                    source_origin.map(|side| side as f32),
                ));
                inputs[0] = [
                    17.,
                    opacity,
                    f32::from(u8::from(*fractal)),
                    f32::from(u8::from(*linear)),
                ];
                inputs[1] = [base.x, base.y, (*octaves).min(16) as f32, 0.];
                inputs[4] = to_local.matrix2.to_cols_array();
                inputs[5][..2].copy_from_slice(&origin.to_array());
                buffer = self.layer_values(device, lattice)?;
                Output::Over
            }
            LayerEffect::Normal => unreachable!("normal layers use the image pipeline"),
        };
        self.prepare_program(
            device,
            format,
            ika_2d::rect([0., 0., 1., 1.]),
            size,
            Program {
                source: LAYER,
                output,
                inputs,
                blur_sigma: 0.,
                layer: Some(layer),
                values: buffer,
            },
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
        if let Some(buffer) = self.values.get(&values.key) {
            return Ok(Some(buffer.as_ref().clone()));
        }
        let bytes = bytemuck::cast_slice(&values.samples);
        if bytes.len() > device.limits().max_storage_buffer_binding_size as usize {
            return Err("Ika layer data exceeds the WebGPU storage binding limit".into());
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Ika immutable layer values"),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        self.values.insert(
            Arc::clone(&values.key),
            Arc::new(buffer.clone()),
            bytes.len(),
        );
        Ok(Some(buffer))
    }

    fn prepare_program(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        bounds: ika_2d::Rect,
        size: [u32; 2],
        program: Program<'_>,
    ) -> Result<Prepared, String> {
        let Program {
            source,
            output,
            inputs,
            blur_sigma,
            layer,
            values,
        } = program;
        if source.len() > SHADER_LIMIT
            || !blur_sigma.is_finite()
            || inputs.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("surface shader source or inputs exceed their limits".into());
        }
        let backdrop = output == Output::Replace;
        let builtin = match (output, layer.is_some(), source) {
            (Output::Over, true, _) => Some(&self.overlay),
            (Output::Over, false, SHADOW) => Some(&self.shadow),
            _ => None,
        };
        let pipeline = if let Some(program) = builtin {
            program.get(device, &self.pipeline_layout, format).clone()
        } else {
            let key = output.pipeline_key(source, layer.is_some());
            match self.pipelines.get(&key) {
                Some(pipeline) => pipeline,
                None => {
                    let pipeline =
                        compile_pipeline(device, &self.pipeline_layout, format, source, output)?;
                    self.pipelines.insert(key, pipeline.clone(), source.len());
                    pipeline
                }
            }
        };
        let [width, height] = size.map(|value| value as f32);
        let uniforms = Uniforms {
            inputs,
            bounds: [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
            viewport: [
                width.recip(),
                height.recip(),
                f32::from(u8::from(backdrop)),
                blur_sigma,
            ],
        };
        let start = self.input_bytes.len();
        let offset =
            u32::try_from(start).map_err(|_| "Ika material offset exceeds WebGPU limits")?;
        if start as u64 + self.input_stride as u64 > device.limits().max_buffer_size {
            return Err("Ika material inputs exceed the WebGPU buffer limit".into());
        }
        self.input_bytes.resize(start + self.input_stride, 0);
        self.input_bytes[start..start + UNIFORM_BYTES]
            .copy_from_slice(bytemuck::bytes_of(&uniforms));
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
            Arc::new(
                self.create_binding(
                    device,
                    backdrop.unwrap_or(&self.fallback),
                    filtered
                        .or(material.layer.as_ref())
                        .unwrap_or(&self.fallback),
                    material.values.as_ref().unwrap_or(&self.empty_values),
                ),
            )
        };
        if backdrop.is_none() && filtered.is_none() && material.layer.is_none() {
            return Arc::clone(self.common_binding.get_or_init(create));
        }
        create()
    }

    fn create_binding(
        &self,
        device: &wgpu::Device,
        backdrop: &wgpu::TextureView,
        layer: &wgpu::TextureView,
        values: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika surface bind group"),
            layout: &self.bindings,
            entries: &[
                wgpu::BindingResource::TextureView(backdrop),
                wgpu::BindingResource::Sampler(&self.sampler),
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: self
                        .bound_inputs
                        .as_ref()
                        .expect("uploaded Ika material uniforms"),
                    offset: 0,
                    size: wgpu::BufferSize::new(UNIFORM_BYTES as u64),
                }),
                wgpu::BindingResource::TextureView(layer),
                values.as_entire_binding(),
            ]
            .into_iter()
            .zip(MATERIAL_BINDINGS)
            .map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource })
            .collect::<Vec<_>>(),
        })
    }
}

fn validate(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|error| format!("invalid surface shader: {}", error.emit_to_string(source)))?;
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
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION,
    )
    .validate(&module)
    .map_err(|error| format!("invalid surface shader: {}", error.emit_to_string(source)))?;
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
        msaa: &wgpu::TextureView,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let mut load = wgpu::LoadOp::Clear(clear);
        let mut start = 0;
        for (index, draw) in pass.draws.iter().enumerate() {
            if !draw.reads_backdrop() {
                continue;
            }
            let backdrop = gpu.scratch.target(
                &gpu.device,
                gpu.format,
                scratch::Kind::Backdrop,
                pass.size,
                level,
            );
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
                    let filtered = material.blur.as_ref().map(|area| {
                        let [horizontal, result] = [
                            scratch::Kind::BackdropHorizontal,
                            scratch::Kind::BackdropGaussian,
                        ]
                        .map(|kind| {
                            gpu.scratch
                                .target(&gpu.device, gpu.format, kind, pass.size, level)
                        });
                        let [from_backdrop, from_horizontal] = [&backdrop.view, &horizontal.view]
                            .map(|source| {
                                gpu.materials
                                    .bind(&gpu.device, Some(source), None, material)
                            });
                        let blur = gpu.materials.gaussian.get_or_init(|| {
                            blur::Pass::new(&gpu.device, gpu.format, &gpu.materials.bindings)
                        });
                        blur.encode(
                            encoder,
                            area,
                            [
                                (&horizontal.view, &from_backdrop),
                                (&result.view, &from_horizontal),
                            ],
                            material.offset,
                        );
                        result
                    });
                    let mut effect = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    self.draw_material(
                        &mut effect,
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
                    let size = self.passes[*pass].size;
                    let kind = if self.passes[*pass].draws.iter().any(Draw::reads_backdrop) {
                        scratch::Kind::Multisample
                    } else {
                        scratch::Kind::TransientMultisample
                    };
                    let multisample =
                        gpu.scratch
                            .target(&gpu.device, gpu.format, kind, size, level + 1);
                    let image =
                        bind_image(&gpu.device, &gpu.image_layout, &gpu.sampler, &backdrop.view);
                    let seed = Draw {
                        indices: seed.clone(),
                        kind: DrawKind::Geometry {
                            texture: Arc::new(image),
                            coverage: Coverage::Opaque,
                        },
                    };
                    self.render(
                        encoder,
                        *pass,
                        &multisample.view,
                        wgpu::Color::TRANSPARENT,
                        Some(seed),
                        level + 1,
                    );
                    let mut composite = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    let opacity = f64::from(*opacity);
                    self.buffers
                        .bind(&mut composite, gpu.backdrop_composite_pipeline());
                    composite.set_blend_constant(wgpu::Color {
                        r: opacity,
                        g: opacity,
                        b: opacity,
                        a: opacity,
                    });
                    composite.set_bind_group(geometry_bindings::IMAGE_GROUP, &**texture, &[]);
                    composite.draw_indexed(draw.indices.clone(), 0, 0..1);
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

    fn draw_segment(&self, pass: &mut wgpu::RenderPass<'_>, seed: Option<&Draw>, draws: &[Draw]) {
        let mut start = 0;
        let mut seed = seed;
        for (index, draw) in draws.iter().enumerate() {
            if let Some(material) = draw.material() {
                if start < index || seed.is_some() {
                    self.buffers.draw(
                        pass,
                        &self.renderer.pipeline,
                        seed.take().into_iter().chain(&draws[start..index]),
                        None,
                        false,
                    );
                }
                self.draw_material(pass, draw, material, None, None);
                start = index + 1;
            }
        }
        if start < draws.len() || seed.is_some() {
            self.buffers.draw(
                pass,
                &self.renderer.pipeline,
                seed.into_iter().chain(&draws[start..]),
                None,
                false,
            );
        }
    }

    fn draw_material(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        draw: &Draw,
        material: &Prepared,
        backdrop: Option<&wgpu::TextureView>,
        filtered: Option<&wgpu::TextureView>,
    ) {
        let gpu = self.renderer;
        let bindings = gpu
            .materials
            .bind(&gpu.device, backdrop, filtered, material);
        self.buffers.bind(pass, &material.pipeline);
        pass.set_bind_group(
            self::bindings::SURFACE_GROUP,
            &*bindings,
            &[material.offset],
        );
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }
}

fn begin<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    msaa: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Ika 2D layer"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: msaa,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations { load, store },
        })],
        ..Default::default()
    })
}
