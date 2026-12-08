//! Texture compositor backed by the shared Slang color and blend functions.
use panko::LayerBlendMode;
use std::sync::{Arc, Mutex, Weak};
use wgpu::util::DeviceExt;

#[allow(dead_code)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
use bindings::*;

fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    const KERNELS: &str = include_str!(concat!(env!("OUT_DIR"), "/composite.wgsl"));
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ika texture compositing"),
        source: wgpu::ShaderSource::Wgsl(KERNELS.trim_end_matches('\0').into()),
    })
}

pub struct Compositor {
    straight_alpha: wgpu::RenderPipeline,
    straight_alpha_layout: wgpu::BindGroupLayout,
    #[cfg(target_os = "macos")]
    buffer_rgba: wgpu::RenderPipeline,
    #[cfg(target_os = "macos")]
    buffer_rgba_layout: wgpu::BindGroupLayout,
    #[cfg(target_os = "macos")]
    pack_rgba: wgpu::ComputePipeline,
    #[cfg(target_os = "macos")]
    pack_rgba_layout: wgpu::BindGroupLayout,
}

impl Compositor {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = shader(device);
        let straight_alpha = render_pipeline(device, &shader, format, STRAIGHT_ALPHA_ENTRY);
        let straight_alpha_layout = straight_alpha.get_bind_group_layout(FOREGROUND_GROUP);
        #[cfg(target_os = "macos")]
        let buffer_rgba = render_pipeline(device, &shader, format, BUFFER_RGBA_ENTRY);
        #[cfg(target_os = "macos")]
        let buffer_rgba_layout = buffer_rgba.get_bind_group_layout(PACKED_RGBA_GROUP);
        #[cfg(target_os = "macos")]
        let pack_rgba = compute(device, &shader, PACK_STRAIGHT_RGBA_ENTRY);
        #[cfg(target_os = "macos")]
        let pack_rgba_layout = pack_rgba.get_bind_group_layout(FOREGROUND_GROUP);
        Self {
            straight_alpha,
            straight_alpha_layout,
            #[cfg(target_os = "macos")]
            buffer_rgba,
            #[cfg(target_os = "macos")]
            buffer_rgba_layout,
            #[cfg(target_os = "macos")]
            pack_rgba,
            #[cfg(target_os = "macos")]
            pack_rgba_layout,
        }
    }

    pub fn straight_alpha(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
    ) {
        draw(
            device,
            encoder,
            &self.straight_alpha,
            &self.straight_alpha_layout,
            FOREGROUND_GROUP,
            &[wgpu::BindGroupEntry {
                binding: FOREGROUND_BINDING,
                resource: wgpu::BindingResource::TextureView(source),
            }],
            target,
        );
    }

    #[cfg(target_os = "macos")]
    pub fn unpack_rgba(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        buffer: &wgpu::Buffer,
        width: u32,
        target: &wgpu::TextureView,
    ) {
        const _: () = assert!(PACKED_RGBA_GROUP == BUFFER_PARAMS_GROUP);
        let mut parameters = [0; BUFFER_PARAMS_SIZE];
        put_word(&mut parameters, BUFFER_PARAMS_WIDTH_OFFSET, width);
        let uniforms = uniform(device, &parameters);
        draw(
            device,
            encoder,
            &self.buffer_rgba,
            &self.buffer_rgba_layout,
            PACKED_RGBA_GROUP,
            &[
                wgpu::BindGroupEntry {
                    binding: PACKED_RGBA_BINDING,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: BUFFER_PARAMS_BINDING,
                    resource: uniforms.as_entire_binding(),
                },
            ],
            target,
        );
    }

    #[cfg(target_os = "macos")]
    pub fn pack_rgba(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        output: &wgpu::Buffer,
    ) {
        const _: () = assert!(FOREGROUND_GROUP == ALIGNED_OUTPUT_GROUP);
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika straight RGBA output"),
            layout: &self.pack_rgba_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: FOREGROUND_BINDING,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: ALIGNED_OUTPUT_BINDING,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pack_rgba);
        pass.set_bind_group(FOREGROUND_GROUP, &bindings, &[]);
        let size = source.texture().size();
        dispatch(
            &mut pass,
            [size.width, size.height],
            PACK_STRAIGHT_RGBA_WORKGROUP,
        );
    }
}

fn render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    entry: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
    })
}

fn dispatch(
    pass: &mut wgpu::ComputePass<'_>,
    [width, height]: [u32; 2],
    [columns, rows, _]: [u32; 3],
) {
    pass.dispatch_workgroups(width.div_ceil(columns), height.div_ceil(rows), 1);
}

fn compute(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    entry: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: shader,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn put_word(parameters: &mut [u8], offset: usize, word: u32) {
    parameters[offset..][..size_of::<u32>()].copy_from_slice(&word.to_ne_bytes());
}

fn uniform(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Ika compositor parameters"),
        contents: bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

pub struct AlignedCompositor {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

pub struct AlignedLayer<'a> {
    pub source: &'a wgpu::Buffer,
    pub region: crate::Region,
    pub mode: LayerBlendMode,
    pub opacity: f32,
}

impl AlignedCompositor {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = shader(device);
        let pipeline = compute(device, &shader, COMPOSITE_ALIGNED_ENTRY);
        let layout = pipeline.get_bind_group_layout(PACKED_RGBA_GROUP);
        Self { pipeline, layout }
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
            let first = index == 0;
            let [left, top] = layer.region.origin;
            let [source_width, source_height] = layer.region.size;
            let parameters = &mut packed[index * stride..][..ALIGNED_LAYER_SIZE];
            for (offset, value) in [
                (ALIGNED_LAYER_WIDTH_OFFSET, width),
                (ALIGNED_LAYER_HEIGHT_OFFSET, height),
                (ALIGNED_LAYER_MODE_OFFSET, layer.mode as u32),
                (ALIGNED_LAYER_OPACITY_OFFSET, layer.opacity.to_bits()),
                (ALIGNED_LAYER_BACKGROUND_OFFSET, background),
                (ALIGNED_LAYER_FIRST_OFFSET, u32::from(first)),
                (ALIGNED_LAYER_LEFT_OFFSET, left),
                (ALIGNED_LAYER_TOP_OFFSET, top),
                (ALIGNED_LAYER_SOURCE_WIDTH_OFFSET, source_width),
                (ALIGNED_LAYER_SOURCE_HEIGHT_OFFSET, source_height),
            ] {
                put_word(parameters, offset, value);
            }
        }
        let params = uniform(device, &packed);
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        for (index, layer) in layers.iter().enumerate() {
            let first = index == 0;
            let resources = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ika aligned layer"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: PACKED_RGBA_BINDING,
                        resource: layer.source.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: ALIGNED_LAYER_BINDING,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &params,
                            offset: (index * stride) as u64,
                            size: std::num::NonZeroU64::new(ALIGNED_LAYER_SIZE as u64),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: ALIGNED_OUTPUT_BINDING,
                        resource: output.as_entire_binding(),
                    },
                ],
            });
            pass.set_bind_group(PACKED_RGBA_GROUP, &resources, &[]);
            // The first layer also initializes the uncovered output.
            let extent = if first { size } else { layer.region.size };
            dispatch(&mut pass, extent, COMPOSITE_ALIGNED_WORKGROUP);
        }
    }
}

fn draw(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    layout: &wgpu::BindGroupLayout,
    group: u32,
    resources: &[wgpu::BindGroupEntry<'_>],
    target: &wgpu::TextureView,
) {
    let input = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Ika compositor input"),
        layout,
        entries: resources,
    });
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
    pass.set_pipeline(pipeline);
    pass.set_bind_group(group, &input, &[]);
    pass.draw(0..3, 0..1);
}

pub struct PixelPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl PixelPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let pipeline = render_pipeline(
            device,
            &shader(device),
            format,
            APPLY_PIXEL_EFFECT_ENTRY,
        );
        let layout = pipeline.get_bind_group_layout(FOREGROUND_GROUP);
        Self { pipeline, layout }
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
        let mut params = [[0.; 4]; 3];
        let (mode, amount) = match effect {
            PixelEffect::ColorCorrection(value) => {
                params[0] = [value.exposure, value.gamma, value.temperature, value.tint];
                params[1] = [
                    value.brightness,
                    value.contrast,
                    value.hue_turns,
                    value.saturation,
                ];
                params[2][0] = value.value;
                (PIXEL_EFFECT_KIND_COLOR_CORRECTION, 0.)
            }
            PixelEffect::Invert { amount } => (PIXEL_EFFECT_KIND_INVERT, amount),
            PixelEffect::Posterize { levels } => (PIXEL_EFFECT_KIND_POSTERIZE, levels as f32),
            PixelEffect::Duotone { shadow, highlight } => {
                params[0] = shadow.to_array();
                params[1] = highlight.to_array();
                (PIXEL_EFFECT_KIND_DUOTONE, 0.)
            }
            PixelEffect::Threshold { amount, low, high } => {
                params[0] = low.to_array();
                params[1] = high.to_array();
                (PIXEL_EFFECT_KIND_THRESHOLD, amount)
            }
            PixelEffect::ChannelMixer { red, green, blue } => {
                for i in 0..3 {
                    params[i] = [red[i], green[i], blue[i], 0.];
                }
                (PIXEL_EFFECT_KIND_CHANNEL_MIXER, 0.)
            }
        };
        let mut parameters = [0; PIXEL_PARAMS_SIZE];
        put_word(&mut parameters, PIXEL_PARAMS_MODE_OFFSET, mode);
        put_word(
            &mut parameters,
            PIXEL_PARAMS_AMOUNT_OFFSET,
            amount.to_bits(),
        );
        const FLOATS_PER_ROW: usize = 4;
        let reflected_row_bytes = PIXEL_PARAMS_VALUES_SIZE / params.len();
        for (row, values) in params.into_iter().enumerate() {
            for (column, value) in values.into_iter().enumerate() {
                let offset = PIXEL_PARAMS_VALUES_OFFSET
                    + row * reflected_row_bytes
                    + column * size_of::<f32>();
                put_word(&mut parameters, offset, value.to_bits());
            }
        }
        const _: () = assert!(PIXEL_PARAMS_VALUES_SIZE >= 3 * FLOATS_PER_ROW * size_of::<f32>());
        let params = uniform(device, &parameters);
        draw(
            device,
            encoder,
            &self.pipeline,
            &self.layout,
            FOREGROUND_GROUP,
            &[
                wgpu::BindGroupEntry {
                    binding: FOREGROUND_BINDING,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: PIXEL_PARAMS_BINDING,
                    resource: params.as_entire_binding(),
                },
            ],
            target,
        );
    }
}

pub struct ColorGradingPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    empty_lut: wgpu::Buffer,
    cached_lut: Mutex<Option<(Weak<crate::CubeLut>, wgpu::Buffer)>>,
}

impl ColorGradingPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let pipeline = render_pipeline(
            device,
            &shader(device),
            format,
            APPLY_COLOR_GRADING_ENTRY,
        );
        let layout = pipeline.get_bind_group_layout(FOREGROUND_GROUP);
        let empty_words: [u8; 16] = [0.0_f32, 0.0, 0.0, 1.0]
            .map(f32::to_ne_bytes)
            .concat()
            .try_into()
            .expect("4 f32s are 16 bytes");
        let empty_lut = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Ika empty color grading LUT"),
            contents: &empty_words,
            usage: wgpu::BufferUsages::STORAGE,
        });
        Self {
            pipeline,
            layout,
            empty_lut,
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
        let mut parameters = [0; GRADING_PARAMS_SIZE];
        for (offset, value) in [
            (GRADING_PARAMS_EXPOSURE_OFFSET, spec.exposure.to_bits()),
            (
                GRADING_PARAMS_HIGHLIGHT_RECOVERY_OFFSET,
                spec.highlight_recovery.to_bits(),
            ),
            (GRADING_PARAMS_CONTRAST_OFFSET, spec.contrast.to_bits()),
            (GRADING_PARAMS_MIDPOINT_OFFSET, spec.midpoint.to_bits()),
            (GRADING_PARAMS_HIGHLIGHTS_OFFSET, spec.highlights.to_bits()),
            (GRADING_PARAMS_SHADOWS_OFFSET, spec.shadows.to_bits()),
            (GRADING_PARAMS_SATURATION_OFFSET, spec.saturation.to_bits()),
            (
                GRADING_PARAMS_LUT_INTENSITY_OFFSET,
                spec.lut_intensity.to_bits(),
            ),
            (GRADING_PARAMS_WB_R_OFFSET, wb[0].to_bits()),
            (GRADING_PARAMS_WB_G_OFFSET, wb[1].to_bits()),
            (GRADING_PARAMS_WB_B_OFFSET, wb[2].to_bits()),
            (
                GRADING_PARAMS_INPUT_TRANSFER_OFFSET,
                spec.input_transfer as u32,
            ),
            (
                GRADING_PARAMS_OUTPUT_TRANSFER_OFFSET,
                spec.output_transfer as u32,
            ),
            (GRADING_PARAMS_LUT_SIZE_OFFSET, lut_size),
            (GRADING_PARAMS_LUT_IS_3D_OFFSET, lut_is_3d),
            (GRADING_PARAMS_LUT_DOMAIN_MIN_R_OFFSET, dmin[0].to_bits()),
            (GRADING_PARAMS_LUT_DOMAIN_MIN_G_OFFSET, dmin[1].to_bits()),
            (GRADING_PARAMS_LUT_DOMAIN_MIN_B_OFFSET, dmin[2].to_bits()),
            (GRADING_PARAMS_LUT_DOMAIN_INV_R_OFFSET, dinv[0].to_bits()),
            (GRADING_PARAMS_LUT_DOMAIN_INV_G_OFFSET, dinv[1].to_bits()),
            (GRADING_PARAMS_LUT_DOMAIN_INV_B_OFFSET, dinv[2].to_bits()),
            (GRADING_PARAMS_HUE_SHIFT_OFFSET, spec.hue_shift.to_bits()),
            (GRADING_PARAMS_VIBRANCE_OFFSET, spec.vibrance.to_bits()),
            (GRADING_PARAMS_MIX_OFFSET, spec.mix.to_bits()),
            (GRADING_PARAMS_HUE_CENTER_OFFSET, spec.hue_center.to_bits()),
            (GRADING_PARAMS_HUE_RANGE_OFFSET, spec.hue_range.to_bits()),
            (GRADING_PARAMS_LUMA_MIN_OFFSET, spec.luma_min.to_bits()),
            (GRADING_PARAMS_LUMA_MAX_OFFSET, spec.luma_max.to_bits()),
            (GRADING_PARAMS_INPUT_GAMUT_OFFSET, spec.input_gamut as u32),
            (GRADING_PARAMS_OUTPUT_GAMUT_OFFSET, spec.output_gamut as u32),
            (
                GRADING_PARAMS_LUT_BEFORE_GRADE_OFFSET,
                u32::from(spec.lut_before_grade),
            ),
        ] {
            put_word(&mut parameters, offset, value);
        }
        for (offset, values) in [
            (GRADING_PARAMS_LIFT_OFFSET, spec.lift),
            (GRADING_PARAMS_GAMMA_OFFSET, spec.gamma),
            (GRADING_PARAMS_GAIN_OFFSET, spec.gain),
            (GRADING_PARAMS_OFFSET_OFFSET, spec.offset),
        ] {
            for (channel, value) in values.into_iter().enumerate() {
                put_word(
                    &mut parameters,
                    offset + channel * size_of::<f32>(),
                    value.to_bits(),
                );
            }
        }
        let params = uniform(device, &parameters);

        let lut_buffer = if let Some(lut) = &spec.lut {
            let mut cache = self.cached_lut.lock().expect("color grading LUT cache");
            if let Some((cached_key, buffer)) = cache.as_ref()
                && cached_key.upgrade().is_some_and(|cached| Arc::ptr_eq(&cached, lut))
            {
                buffer.clone()
            } else {
                let lut_words = lut.pack_rgba32f_bytes();
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Ika color grading LUT"),
                    contents: &lut_words,
                    usage: wgpu::BufferUsages::STORAGE,
                });
                *cache = Some((Arc::downgrade(lut), buffer.clone()));
                buffer
            }
        } else {
            self.empty_lut.clone()
        };

        draw(
            device,
            encoder,
            &self.pipeline,
            &self.layout,
            FOREGROUND_GROUP,
            &[
                wgpu::BindGroupEntry {
                    binding: FOREGROUND_BINDING,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: LUT_BUFFER_BINDING,
                    resource: lut_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: GRADING_PARAMS_BINDING,
                    resource: params.as_entire_binding(),
                },
            ],
            target,
        );
    }
}
