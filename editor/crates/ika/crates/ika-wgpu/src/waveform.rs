//! GPU video scopes (Waveform, RGB Parade, Vectorscope, Histogram, CIE Chromaticity) for Ika color textures.

use crate::gpu;
use crate::shaders::waveform::{self as bindings, WaveformParameters};
use wgpu::{BufferUsages, ShaderStages, TextureUsages};

const _: () = assert!(
    bindings::IMAGE_GROUP == 0
        && bindings::PLOT_GROUP == 0
        && bindings::PARAMETERS_GROUP == 0
        && bindings::BINS_GROUP == 0
);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Waveform,
    Parade,
    Vectorscope,
    Histogram,
    Cie,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub premultiplied: bool,
    pub size: [u32; 2],
    pub scale: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            premultiplied: false,
            size: [768, 256],
            scale: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VectorscopeTarget {
    pub label: &'static str,
    pub ndc: [f32; 2],
}

pub const VECTORSCOPE_BOX_HALF: f32 = 0.048;
pub const CIE_MIN: f32 = -0.04;
pub const CIE_SPAN: f32 = 0.92;

const VECTOR_RADIUS: f32 = 0.62;
const CIRCLE_EXTENT: f32 = 0.90;

const fn target_ndc(rgb: [f32; 3]) -> [f32; 2] {
    let y = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    let cb = (rgb[2] - y) / 1.8556;
    let cr = (rgb[0] - y) / 1.5748;
    let scale = 0.75 * CIRCLE_EXTENT / VECTOR_RADIUS;
    [cb * scale, cr * scale]
}

/// 75% Rec.709 primary and secondary target positions in vectorscope NDC space.
pub const VECTORSCOPE_TARGETS: [VectorscopeTarget; 6] = [
    VectorscopeTarget {
        label: "R",
        ndc: target_ndc([1.0, 0.0, 0.0]),
    },
    VectorscopeTarget {
        label: "Mg",
        ndc: target_ndc([1.0, 0.0, 1.0]),
    },
    VectorscopeTarget {
        label: "B",
        ndc: target_ndc([0.0, 0.0, 1.0]),
    },
    VectorscopeTarget {
        label: "Cy",
        ndc: target_ndc([0.0, 1.0, 1.0]),
    },
    VectorscopeTarget {
        label: "G",
        ndc: target_ndc([0.0, 1.0, 0.0]),
    },
    VectorscopeTarget {
        label: "Yl",
        ndc: target_ndc([1.0, 1.0, 0.0]),
    },
];

struct ImagePipelines {
    layout: wgpu::BindGroupLayout,
    waveform: wgpu::ComputePipeline,
    accumulate_histogram: wgpu::ComputePipeline,
    accumulate_chroma: wgpu::ComputePipeline,
}

impl ImagePipelines {
    fn new(device: &wgpu::Device, shader: &wgpu::ShaderModule, input: wgpu::BindingType) -> Self {
        let c = ShaderStages::COMPUTE;
        let layout = gpu::bind_group_layout(
            device,
            "Ika scope input bindings",
            &[
                gpu::bgl_entry(bindings::IMAGE_BINDING, c, input),
                gpu::bgl_entry(
                    bindings::PLOT_BINDING,
                    c,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                gpu::bgl_buffer(
                    bindings::PARAMETERS_BINDING,
                    c,
                    wgpu::BufferBindingType::Uniform,
                    false,
                    None,
                ),
                gpu::bgl_buffer(
                    bindings::BINS_BINDING,
                    c,
                    wgpu::BufferBindingType::Storage { read_only: false },
                    false,
                    None,
                ),
            ],
        );
        let pipeline_layout =
            gpu::pipeline_layout(device, "Ika scope input layout", &[Some(&layout)]);
        Self {
            waveform: gpu::compute_pipeline(
                device,
                "Ika waveform density",
                Some(&pipeline_layout),
                shader,
                bindings::WAVEFORM_ENTRY,
            ),
            accumulate_histogram: gpu::compute_pipeline(
                device,
                "Ika histogram accumulate",
                Some(&pipeline_layout),
                shader,
                bindings::ACCUMULATE_HISTOGRAM_ENTRY,
            ),
            accumulate_chroma: gpu::compute_pipeline(
                device,
                "Ika chroma accumulate",
                Some(&pipeline_layout),
                shader,
                bindings::ACCUMULATE_CHROMA_ENTRY,
            ),
            layout,
        }
    }
}

struct DrawStage {
    layout: wgpu::BindGroupLayout,
    histogram: wgpu::ComputePipeline,
    vectorscope: wgpu::ComputePipeline,
    cie: wgpu::ComputePipeline,
    options: wgpu::Buffer,
    bins: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl DrawStage {
    fn submit(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &ImagePipelines,
        bindings: &wgpu::BindGroup,
        [width, height]: [u32; 2],
        options: Options,
    ) -> Result<(), String> {
        let flags = u32::from(options.mode == Mode::Parade)
            | (u32::from(options.premultiplied) << 2)
            | (u32::from(options.mode == Mode::Cie) << 3);
        let scale = options.scale.max(1.0);
        queue.write_buffer(
            &self.options,
            0,
            WaveformParameters::new(flags, scale).as_bytes(),
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        match options.mode {
            Mode::Waveform | Mode::Parade => {
                gpu::dispatch_compute(
                    &mut encoder,
                    None,
                    &pipelines.waveform,
                    bindings,
                    [width, 1, 1],
                );
            }
            Mode::Histogram => {
                encoder.clear_buffer(&self.bins, 0, Some(Waveform::HISTOGRAM_BINS_BYTES));
                gpu::dispatch_compute(
                    &mut encoder,
                    None,
                    &pipelines.accumulate_histogram,
                    bindings,
                    [Waveform::ACCUM_GROUPS, Waveform::ACCUM_GROUPS, 1],
                );
                gpu::dispatch_compute(
                    &mut encoder,
                    None,
                    &self.histogram,
                    &self.bind_group,
                    [width, 1, 1],
                );
            }
            Mode::Vectorscope | Mode::Cie => {
                encoder.clear_buffer(&self.bins, 0, None);
                gpu::dispatch_compute(
                    &mut encoder,
                    None,
                    &pipelines.accumulate_chroma,
                    bindings,
                    [Waveform::ACCUM_GROUPS, Waveform::ACCUM_GROUPS, 1],
                );
                let draw_pipeline = if options.mode == Mode::Cie {
                    &self.cie
                } else {
                    &self.vectorscope
                };
                gpu::dispatch_compute(
                    &mut encoder,
                    None,
                    draw_pipeline,
                    &self.bind_group,
                    [width.div_ceil(16), height.div_ceil(16), 1],
                );
            }
        }
        crate::submit(queue, encoder)?;
        Ok(())
    }
}

pub struct Waveform {
    pipelines: ImagePipelines,
    #[cfg(target_arch = "wasm32")]
    external: Option<ImagePipelines>,
    draw: DrawStage,
    empty: wgpu::TextureView,
    empty_bg: wgpu::BindGroup,
    cached_bg: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    output: wgpu::TextureView,
    output_size: [u32; 2],
}

impl Waveform {
    pub const BACKGROUND: panko::Color = panko::Color::BLACK;

    const LEVELS: u32 = 256;
    const ACCUM_GROUPS: u32 = 32;
    const HISTOGRAM_BINS_BYTES: u64 = (Self::LEVELS as u64 * 3) * 4;
    const TOTAL_BINS_BYTES: u64 = (256 * 256 + 1) * 4;

    pub fn new(device: &wgpu::Device) -> Self {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let shader = gpu::wgsl_module(device, "Ika video scopes", bindings::WGSL);
        let pipelines = ImagePipelines::new(device, &shader, gpu::texture_binding(false, false));

        let c = ShaderStages::COMPUTE;
        let draw_layout = gpu::bind_group_layout(
            device,
            "Ika scope draw bindings",
            &[
                gpu::bgl_entry(
                    bindings::PLOT_BINDING,
                    c,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                gpu::bgl_buffer(
                    bindings::PARAMETERS_BINDING,
                    c,
                    wgpu::BufferBindingType::Uniform,
                    false,
                    None,
                ),
                gpu::bgl_buffer(
                    bindings::BINS_BINDING,
                    c,
                    wgpu::BufferBindingType::Storage { read_only: false },
                    false,
                    None,
                ),
            ],
        );
        let draw_pipeline_layout =
            gpu::pipeline_layout(device, "Ika scope draw layout", &[Some(&draw_layout)]);
        let draw_histogram = gpu::compute_pipeline(
            device,
            "Ika histogram draw",
            Some(&draw_pipeline_layout),
            &shader,
            bindings::DRAW_HISTOGRAM_ENTRY,
        );
        let draw_vectorscope = gpu::compute_pipeline(
            device,
            "Ika vectorscope draw",
            Some(&draw_pipeline_layout),
            &shader,
            bindings::DRAW_VECTORSCOPE_ENTRY,
        );
        let draw_cie = gpu::compute_pipeline(
            device,
            "Ika CIE chromaticity draw",
            Some(&draw_pipeline_layout),
            &shader,
            bindings::DRAW_CIE_ENTRY,
        );

        let options = gpu::buffer(
            device,
            "Ika scope options",
            std::mem::size_of::<WaveformParameters>() as u64,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let bins = gpu::buffer(
            device,
            "Ika scope bins",
            Self::TOTAL_BINS_BYTES,
            BufferUsages::STORAGE | BufferUsages::COPY_DST,
        );
        let (_, empty) = gpu::texture_view_2d(
            device,
            "Empty scope source",
            [1, 1],
            format,
            1,
            TextureUsages::TEXTURE_BINDING,
        );
        let output_size = [1, 1];
        let output = Self::create_output(device, output_size);
        let empty_bg = Self::input_bg(
            device,
            &pipelines.layout,
            wgpu::BindingResource::TextureView(&empty),
            &output,
            &options,
            &bins,
        );
        let bind_group = Self::create_draw_bg(device, &draw_layout, &output, &options, &bins);
        Self {
            pipelines,
            #[cfg(target_arch = "wasm32")]
            external: None,
            draw: DrawStage {
                layout: draw_layout,
                histogram: draw_histogram,
                vectorscope: draw_vectorscope,
                cie: draw_cie,
                options,
                bins,
                bind_group,
            },
            empty,
            empty_bg,
            cached_bg: None,
            output,
            output_size,
        }
    }

    fn create_output(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
        gpu::texture_view_2d(
            device,
            "Ika video scope plot",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        )
        .1
    }

    fn create_draw_bg(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        output: &wgpu::TextureView,
        options: &wgpu::Buffer,
        bins: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        gpu::bind_group(
            device,
            "Ika scope draw",
            layout,
            &[
                gpu::bg_tex(bindings::PLOT_BINDING, output),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, options),
                gpu::bg_buf(bindings::BINS_BINDING, bins),
            ],
        )
    }

    fn ensure_output(&mut self, device: &wgpu::Device, requested: [u32; 2]) -> [u32; 2] {
        let limits = device.limits();
        let max_dim = limits
            .max_texture_dimension_2d
            .min(limits.max_compute_workgroups_per_dimension);
        let size = requested.map(|side| side.clamp(1, max_dim));
        if self.output_size != size {
            self.output = Self::create_output(device, size);
            self.output_size = size;
            self.empty_bg = Self::input_bg(
                device,
                &self.pipelines.layout,
                wgpu::BindingResource::TextureView(&self.empty),
                &self.output,
                &self.draw.options,
                &self.draw.bins,
            );
            self.draw.bind_group = Self::create_draw_bg(
                device,
                &self.draw.layout,
                &self.output,
                &self.draw.options,
                &self.draw.bins,
            );
            self.cached_bg = None;
        }
        size
    }

    /// Analyze the first mip of a sampleable, single-sampled 2D color view
    /// with a floating-point sample type, including normalized color formats.
    /// The input and output must belong to the same device.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: Option<&wgpu::TextureView>,
        options: Options,
    ) -> Result<(), String> {
        let size = self.ensure_output(device, options.size);
        match input {
            Some(view) => {
                if self.cached_bg.as_ref().is_none_or(|(prev, _)| prev != view) {
                    let bg = Self::input_bg(
                        device,
                        &self.pipelines.layout,
                        wgpu::BindingResource::TextureView(view),
                        &self.output,
                        &self.draw.options,
                        &self.draw.bins,
                    );
                    self.cached_bg = Some((view.clone(), bg));
                }
                let bg = &self.cached_bg.as_ref().expect("cached scope bind group").1;
                self.draw
                    .submit(device, queue, &self.pipelines, bg, size, options)
            }
            None => {
                self.cached_bg = None;
                self.draw.submit(
                    device,
                    queue,
                    &self.pipelines,
                    &self.empty_bg,
                    size,
                    options,
                )
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn update_external(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &wgpu::ExternalTexture,
        options: Options,
    ) -> Result<(), String> {
        let size = self.ensure_output(device, options.size);
        let pipelines = self.external.get_or_insert_with(|| {
            let shader = gpu::wgsl_module(
                device,
                "Ika external video scopes",
                include_str!(concat!(env!("OUT_DIR"), "/waveform_external.wgsl")),
            );
            ImagePipelines::new(device, &shader, wgpu::BindingType::ExternalTexture)
        });
        let bindings = Self::input_bg(
            device,
            &pipelines.layout,
            wgpu::BindingResource::ExternalTexture(input),
            &self.output,
            &self.draw.options,
            &self.draw.bins,
        );
        self.draw
            .submit(device, queue, pipelines, &bindings, size, options)
    }

    fn input_bg(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        resource: wgpu::BindingResource<'_>,
        output: &wgpu::TextureView,
        options: &wgpu::Buffer,
        bins: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        gpu::bind_group(
            device,
            "Ika scope input and output",
            layout,
            &[
                gpu::bg_entry(bindings::IMAGE_BINDING, resource),
                gpu::bg_tex(bindings::PLOT_BINDING, output),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, options),
                gpu::bg_buf(bindings::BINS_BINDING, bins),
            ],
        )
    }

    /// Premultiplied traces and grid for compositing over the scope background.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.output
    }
}
