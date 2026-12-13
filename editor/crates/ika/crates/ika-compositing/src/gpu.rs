//! Texture compositor backed by the shared Slang color and blend functions.
use panko::LayerBlendMode;
use std::sync::{Arc, Mutex, Weak};
use wgpu::{BindGroupEntry, BindingResource, BufferUsages, util::DeviceExt};

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
use composite::*;

struct Stage<P> {
    pipeline: P,
    layout: wgpu::BindGroupLayout,
}

impl Stage<wgpu::RenderPipeline> {
    fn render(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        entry: &str,
        group: u32,
    ) -> Self {
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: None,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(FULL_SCREEN_ENTRY),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let layout = pipeline.get_bind_group_layout(group);
        Self { pipeline, layout }
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        group: u32,
        entries: &[BindGroupEntry<'_>],
        target: &wgpu::TextureView,
    ) {
        let input = bind_group(device, "Ika compositor input", &self.layout, entries);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Ika texture compositor"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(group, &input, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Stage<wgpu::ComputePipeline> {
    fn compute(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        entry: &str,
        group: u32,
    ) -> Self {
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: None,
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        });
        let layout = pipeline.get_bind_group_layout(group);
        Self { pipeline, layout }
    }
}

fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ika texture compositing"),
        source: wgpu::ShaderSource::Wgsl(WGSL.trim_end_matches('\0').into()),
    })
}

fn bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    entries: &[BindGroupEntry<'_>],
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries,
    })
}

fn view_entry(binding: u32, view: &wgpu::TextureView) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: BindingResource::TextureView(view),
    }
}

fn buf_entry(binding: u32, buffer: &wgpu::Buffer) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn init_buf(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

fn uniform(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
    init_buf(
        device,
        "Ika compositor parameters",
        bytes,
        BufferUsages::UNIFORM,
    )
}

fn dispatch(pass: &mut wgpu::ComputePass<'_>, [w, h]: [u32; 2], [cols, rows, _]: [u32; 3]) {
    pass.dispatch_workgroups(w.div_ceil(cols), h.div_ceil(rows), 1);
}

pub struct Compositor {
    straight_alpha: Stage<wgpu::RenderPipeline>,
    buffer_rgba: Stage<wgpu::RenderPipeline>,
    pack_rgba: Stage<wgpu::ComputePipeline>,
}

impl Compositor {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = shader(device);
        Self {
            straight_alpha: Stage::render(
                device,
                &shader,
                format,
                STRAIGHT_ALPHA_ENTRY,
                FOREGROUND_GROUP,
            ),
            buffer_rgba: Stage::render(
                device,
                &shader,
                format,
                BUFFER_RGBA_ENTRY,
                PACKED_RGBA_GROUP,
            ),
            pack_rgba: Stage::compute(device, &shader, PACK_STRAIGHT_RGBA_ENTRY, FOREGROUND_GROUP),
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
            &[view_entry(FOREGROUND_BINDING, source)],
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
        let uniforms = uniform(device, BufferParameters::new(width).as_bytes());
        self.buffer_rgba.draw(
            device,
            encoder,
            PACKED_RGBA_GROUP,
            &[
                buf_entry(PACKED_RGBA_BINDING, buffer),
                buf_entry(BUFFER_PARAMS_BINDING, &uniforms),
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
                view_entry(FOREGROUND_BINDING, source),
                buf_entry(ALIGNED_OUTPUT_BINDING, output),
            ],
        );
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pack_rgba.pipeline);
        pass.set_bind_group(FOREGROUND_GROUP, &bindings, &[]);
        let size = source.texture().size();
        dispatch(
            &mut pass,
            [size.width, size.height],
            PACK_STRAIGHT_RGBA_WORKGROUP,
        );
    }
}

pub struct AlignedCompositor(Stage<wgpu::ComputePipeline>);

pub struct AlignedLayer<'a> {
    pub source: &'a wgpu::Buffer,
    pub region: crate::Region,
    pub mode: LayerBlendMode,
    pub opacity: f32,
}

impl AlignedCompositor {
    pub fn new(device: &wgpu::Device) -> Self {
        Self(Stage::compute(
            device,
            &shader(device),
            COMPOSITE_ALIGNED_ENTRY,
            PACKED_RGBA_GROUP,
        ))
    }

    pub fn render<'a>(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        background: u32,
        output: &wgpu::Buffer,
        layers: impl IntoIterator<Item = AlignedLayer<'a>>,
    ) {
        let [width, height] = size;
        const _: () = assert!(PACKED_RGBA_GROUP == ALIGNED_LAYER_GROUP);
        const _: () = assert!(PACKED_RGBA_GROUP == ALIGNED_OUTPUT_GROUP);
        let layers: Vec<AlignedLayer<'a>> = layers.into_iter().collect();
        if layers.is_empty() {
            return;
        }
        let alignment = device.limits().min_uniform_buffer_offset_alignment.max(1) as usize;
        let stride = ALIGNED_LAYER_SIZE.div_ceil(alignment) * alignment;
        let mut packed = vec![0u8; stride * layers.len()];
        for (index, layer) in layers.iter().enumerate() {
            let [left, top] = layer.region.origin;
            let [sw, sh] = layer.region.size;
            let uniforms = composite::AlignedLayer::new(
                width,
                height,
                layer.mode as u32,
                layer.opacity,
                background,
                u32::from(index == 0),
                left,
                top,
                sw,
                sh,
            );
            packed[index * stride..][..ALIGNED_LAYER_SIZE].copy_from_slice(uniforms.as_bytes());
        }
        let params = uniform(device, &packed);
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.0.pipeline);
        for (index, layer) in layers.iter().enumerate() {
            let resources = bind_group(
                device,
                "Ika aligned layer",
                &self.0.layout,
                &[
                    buf_entry(PACKED_RGBA_BINDING, layer.source),
                    BindGroupEntry {
                        binding: ALIGNED_LAYER_BINDING,
                        resource: BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &params,
                            offset: (index * stride) as u64,
                            size: std::num::NonZeroU64::new(ALIGNED_LAYER_SIZE as u64),
                        }),
                    },
                    buf_entry(ALIGNED_OUTPUT_BINDING, output),
                ],
            );
            pass.set_bind_group(PACKED_RGBA_GROUP, &resources, &[]);
            // The first layer also initializes the uncovered output.
            let extent = if index == 0 { size } else { layer.region.size };
            dispatch(&mut pass, extent, COMPOSITE_ALIGNED_WORKGROUP);
        }
    }
}

pub struct PixelPipeline(Stage<wgpu::RenderPipeline>);

impl PixelPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self(Stage::render(
            device,
            &shader(device),
            format,
            APPLY_PIXEL_EFFECT_ENTRY,
            FOREGROUND_GROUP,
        ))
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
        let params = uniform(
            device,
            PixelParameters::new(mode, amount, values).as_bytes(),
        );
        self.0.draw(
            device,
            encoder,
            FOREGROUND_GROUP,
            &[
                view_entry(FOREGROUND_BINDING, source),
                buf_entry(PIXEL_PARAMS_BINDING, &params),
            ],
            target,
        );
    }
}

pub struct ColorGradingPipeline {
    stage: Stage<wgpu::RenderPipeline>,
    empty_lut: wgpu::Buffer,
    cached_lut: Mutex<Option<(Weak<crate::CubeLut>, wgpu::Buffer)>>,
}

impl ColorGradingPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let empty = [0.0_f32, 0.0, 0.0, 1.0].map(f32::to_ne_bytes);
        Self {
            stage: Stage::render(
                device,
                &shader(device),
                format,
                APPLY_COLOR_GRADING_ENTRY,
                FOREGROUND_GROUP,
            ),
            empty_lut: init_buf(
                device,
                "Ika empty color grading LUT",
                empty.as_flattened(),
                BufferUsages::STORAGE,
            ),
            cached_lut: Mutex::new(None),
        }
    }

    pub fn apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        spec: &crate::ColorGradingSpec,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
    ) {
        const _: () = assert!(
            FOREGROUND_GROUP == LUT_BUFFER_GROUP && FOREGROUND_GROUP == GRADING_PARAMS_GROUP
        );
        let wb = spec.wb_gains();
        let (lut_size, lut_is_3d, dmin, dinv) = spec.lut_layout();
        let mut settings = ColorGradingSettings::default();
        settings.exposure = spec.exposure;
        settings.highlight_recovery = spec.highlight_recovery;
        settings.contrast = spec.contrast;
        settings.midpoint = spec.midpoint;
        settings.highlights = spec.highlights;
        settings.shadows = spec.shadows;
        settings.saturation = spec.saturation;
        settings.lut_intensity = spec.lut_intensity;
        settings.wb_r = wb[0];
        settings.wb_g = wb[1];
        settings.wb_b = wb[2];
        settings.input_transfer = ColorGradingTransfer::from_raw(spec.input_transfer as u32);
        settings.output_transfer = ColorGradingTransfer::from_raw(spec.output_transfer as u32);
        settings.lut_size = lut_size;
        settings.lut_is_3d = lut_is_3d;
        settings.lut_domain_min_r = dmin[0];
        settings.lut_domain_min_g = dmin[1];
        settings.lut_domain_min_b = dmin[2];
        settings.lut_domain_inv_r = dinv[0];
        settings.lut_domain_inv_g = dinv[1];
        settings.lut_domain_inv_b = dinv[2];
        let v4 = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
        settings.lift = v4(spec.lift);
        settings.gamma = v4(spec.gamma);
        settings.gain = v4(spec.gain);
        settings.offset = v4(spec.offset);
        settings.hue_shift = spec.hue_shift;
        settings.vibrance = spec.vibrance;
        settings.mix = spec.mix;
        settings.hue_center = spec.hue_center;
        settings.hue_range = spec.hue_range;
        settings.luma_min = spec.luma_min;
        settings.luma_max = spec.luma_max;
        settings.input_gamut = ColorGradingGamut::from_raw(spec.input_gamut as u32);
        settings.output_gamut = ColorGradingGamut::from_raw(spec.output_gamut as u32);
        settings.lut_before_grade = u32::from(spec.lut_before_grade);
        let params = uniform(device, settings.as_bytes());
        let lut_buffer = match &spec.lut {
            Some(lut) => {
                let mut cache = self.cached_lut.lock().expect("color grading LUT cache");
                if let Some((cached_key, buffer)) = cache.as_ref()
                    && cached_key.upgrade().is_some_and(|c| Arc::ptr_eq(&c, lut))
                {
                    buffer.clone()
                } else {
                    let buffer = init_buf(
                        device,
                        "Ika color grading LUT",
                        &lut.pack_rgba32f_bytes(),
                        BufferUsages::STORAGE,
                    );
                    *cache = Some((Arc::downgrade(lut), buffer.clone()));
                    buffer
                }
            }
            None => self.empty_lut.clone(),
        };
        self.stage.draw(
            device,
            encoder,
            FOREGROUND_GROUP,
            &[
                view_entry(FOREGROUND_BINDING, source),
                buf_entry(LUT_BUFFER_BINDING, &lut_buffer),
                buf_entry(GRADING_PARAMS_BINDING, &params),
            ],
            target,
        );
    }
}
