//! GPU RGB scopes for Ika color textures.

use crate::gpu;
use crate::shaders::waveform::{self as bindings, WaveformParameters};
use wgpu::{BufferUsages, ShaderStages, TextureUsages};

const _: () = assert!(
    bindings::IMAGE_GROUP == 0 && bindings::PLOT_GROUP == 0 && bindings::PARAMETERS_GROUP == 0
);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Waveform,
    Parade,
}

/// How the sampled RGB values should be interpreted. Use `Linear` for
/// linear-light values, including samples from an sRGB texture view.
#[derive(Clone, Copy, Debug, Default)]
pub enum Encoding {
    #[default]
    Display,
    Linear,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub mode: Mode,
    pub encoding: Encoding,
    pub premultiplied: bool,
}

pub struct Waveform {
    pipeline: Pipeline,
    #[cfg(target_arch = "wasm32")]
    external: std::cell::OnceCell<Pipeline>,
    options: wgpu::Buffer,
    empty: wgpu::TextureView,
    output: wgpu::TextureView,
}

struct Pipeline {
    compute: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

impl Waveform {
    pub const BACKGROUND: panko::Color = panko::Color::BLACK;

    const COLUMNS: u32 = 768;
    const LEVELS: u32 = 256;

    fn pipeline(device: &wgpu::Device, source: &'static str, input: wgpu::BindingType) -> Pipeline {
        let shader = gpu::wgsl_module(device, "Ika RGB waveform", source);
        let c = ShaderStages::COMPUTE;
        let layout = gpu::bind_group_layout(
            device,
            "Ika waveform bindings",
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
            ],
        );
        let pipeline_layout = gpu::pipeline_layout(device, "Ika waveform layout", &[Some(&layout)]);
        let compute = gpu::compute_pipeline(
            device,
            "Ika waveform density",
            Some(&pipeline_layout),
            &shader,
            bindings::WAVEFORM_ENTRY,
        );
        Pipeline { compute, layout }
    }

    pub fn new(device: &wgpu::Device) -> Self {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let pipeline = Self::pipeline(
            device,
            bindings::WGSL,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        );
        Self {
            pipeline,
            #[cfg(target_arch = "wasm32")]
            external: Default::default(),
            options: gpu::buffer(
                device,
                "Ika waveform options",
                std::mem::size_of::<WaveformParameters>() as u64,
                BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            ),
            empty: crate::texture_2d(
                device,
                "Empty waveform source",
                [1, 1],
                format,
                1,
                TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default()),
            output: crate::texture_2d(
                device,
                "Ika RGB waveform plot",
                [Self::COLUMNS, Self::LEVELS],
                format,
                1,
                TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default()),
        }
    }

    /// Analyze the first mip of a sampleable, single-sampled 2D color view
    /// with a floating-point sample type, including normalized color formats.
    /// The input and output must belong to the same device.
    pub fn update(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: Option<&wgpu::TextureView>,
        options: Options,
    ) -> Result<(), String> {
        self.dispatch(
            device,
            queue,
            &self.pipeline,
            wgpu::BindingResource::TextureView(input.unwrap_or(&self.empty)),
            options,
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub fn update_external(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &wgpu::ExternalTexture,
        mode: Mode,
    ) -> Result<(), String> {
        let pipeline = self.external.get_or_init(|| {
            Self::pipeline(
                device,
                include_str!(concat!(env!("OUT_DIR"), "/waveform_external.wgsl")),
                wgpu::BindingType::ExternalTexture,
            )
        });
        self.dispatch(
            device,
            queue,
            pipeline,
            wgpu::BindingResource::ExternalTexture(input),
            Options {
                mode,
                ..Default::default()
            },
        )
    }

    fn dispatch(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipeline: &Pipeline,
        resource: wgpu::BindingResource<'_>,
        options: Options,
    ) -> Result<(), String> {
        let flags = u32::from(options.mode == Mode::Parade)
            | (u32::from(matches!(options.encoding, Encoding::Linear)) << 1)
            | (u32::from(options.premultiplied) << 2);
        let bindings = gpu::bind_group(
            device,
            "Ika waveform input and output",
            &pipeline.layout,
            &[
                gpu::bg_entry(bindings::IMAGE_BINDING, resource),
                gpu::bg_tex(bindings::PLOT_BINDING, &self.output),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.options),
            ],
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu::dispatch_compute(
            &mut encoder,
            None,
            &pipeline.compute,
            &bindings,
            [Self::COLUMNS, 1, 1],
        );
        queue.write_buffer(&self.options, 0, WaveformParameters::new(flags).as_bytes());
        crate::submit(queue, encoder)?;
        Ok(())
    }

    /// Premultiplied traces and grid for compositing over the scope background.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.output
    }

    pub fn draw(&self, canvas: &crate::canvas::Canvas) {
        let [width, height] = canvas.size();
        canvas.image_view_premultiplied(
            ika_2d::rect([0.0, 0.0, width as f32, height as f32]),
            self.view(),
            1.0,
            crate::scene::ImageSampling::Linear,
        );
    }
}
