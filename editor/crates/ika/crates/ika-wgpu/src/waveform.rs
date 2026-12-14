//! GPU RGB scopes for Ika color textures.

use crate::gpu::{self, Stage};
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

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub mode: Mode,
    pub premultiplied: bool,
}

pub struct Waveform {
    pipeline: Stage<wgpu::ComputePipeline>,
    #[cfg(target_arch = "wasm32")]
    external: std::cell::OnceCell<Stage<wgpu::ComputePipeline>>,
    options: wgpu::Buffer,
    empty_bg: wgpu::BindGroup,
    cached_bg: std::sync::Mutex<Option<(wgpu::TextureView, wgpu::BindGroup)>>,
    output: wgpu::TextureView,
}

impl Waveform {
    pub const BACKGROUND: panko::Color = panko::Color::BLACK;

    const COLUMNS: u32 = 768;
    const LEVELS: u32 = 256;

    fn pipeline(
        device: &wgpu::Device,
        source: &'static str,
        input: wgpu::BindingType,
    ) -> Stage<wgpu::ComputePipeline> {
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
        let pipeline = gpu::compute_pipeline(
            device,
            "Ika waveform density",
            Some(&pipeline_layout),
            &shader,
            bindings::WAVEFORM_ENTRY,
        );
        Stage { pipeline, layout }
    }

    pub fn new(device: &wgpu::Device) -> Self {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let pipeline = Self::pipeline(device, bindings::WGSL, gpu::texture_binding(false, false));
        let options = gpu::buffer(
            device,
            "Ika waveform options",
            std::mem::size_of::<WaveformParameters>() as u64,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let (_, empty) = gpu::texture_view_2d(
            device,
            "Empty waveform source",
            [1, 1],
            format,
            1,
            TextureUsages::TEXTURE_BINDING,
        );
        let (_, output) = gpu::texture_view_2d(
            device,
            "Ika RGB waveform plot",
            [Self::COLUMNS, Self::LEVELS],
            format,
            1,
            TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        );
        let empty_bg = gpu::bind_group(
            device,
            "Ika empty waveform input",
            &pipeline.layout,
            &[
                gpu::bg_tex(bindings::IMAGE_BINDING, &empty),
                gpu::bg_tex(bindings::PLOT_BINDING, &output),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, &options),
            ],
        );
        Self {
            pipeline,
            #[cfg(target_arch = "wasm32")]
            external: Default::default(),
            options,
            empty_bg,
            cached_bg: std::sync::Mutex::new(None),
            output,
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
        match input {
            Some(view) => {
                let mut cached = self.cached_bg.lock().expect("Ika waveform binding");
                if cached.as_ref().is_none_or(|(prev, _)| prev != view) {
                    let bg = self.create_bg(
                        device,
                        &self.pipeline,
                        wgpu::BindingResource::TextureView(view),
                    );
                    *cached = Some((view.clone(), bg));
                }
                let bg = &cached.as_ref().expect("cached waveform bind group").1;
                self.submit_bg(device, queue, &self.pipeline.pipeline, bg, options)
            }
            None => {
                *self.cached_bg.lock().expect("Ika waveform binding") = None;
                self.submit_bg(
                    device,
                    queue,
                    &self.pipeline.pipeline,
                    &self.empty_bg,
                    options,
                )
            }
        }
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
        let bindings = self.create_bg(
            device,
            pipeline,
            wgpu::BindingResource::ExternalTexture(input),
        );
        self.submit_bg(
            device,
            queue,
            &pipeline.pipeline,
            &bindings,
            Options {
                mode,
                ..Default::default()
            },
        )
    }

    fn create_bg(
        &self,
        device: &wgpu::Device,
        stage: &Stage<wgpu::ComputePipeline>,
        resource: wgpu::BindingResource<'_>,
    ) -> wgpu::BindGroup {
        gpu::bind_group(
            device,
            "Ika waveform input and output",
            &stage.layout,
            &[
                gpu::bg_entry(bindings::IMAGE_BINDING, resource),
                gpu::bg_tex(bindings::PLOT_BINDING, &self.output),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.options),
            ],
        )
    }

    fn submit_bg(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipeline: &wgpu::ComputePipeline,
        bindings: &wgpu::BindGroup,
        options: Options,
    ) -> Result<(), String> {
        let flags =
            u32::from(options.mode == Mode::Parade) | (u32::from(options.premultiplied) << 2);
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu::dispatch_compute(
            &mut encoder,
            None,
            pipeline,
            bindings,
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
}
