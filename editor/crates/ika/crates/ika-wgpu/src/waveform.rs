//! GPU RGB scopes for Ika color textures.

use wgpu::{BufferUsages, TextureUsages};

#[allow(dead_code)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/waveform_bindings.rs"));
}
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
        let shader = crate::scene::slang_shader(device, "Ika RGB waveform", source);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ika waveform bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: bindings::IMAGE_BINDING,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: input,
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: bindings::PLOT_BINDING,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: bindings::PARAMETERS_BINDING,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ika waveform layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Ika waveform density"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some(bindings::WAVEFORM_ENTRY),
            compilation_options: Default::default(),
            cache: None,
        });
        Pipeline {
            compute: pipeline,
            layout,
        }
    }

    pub fn new(device: &wgpu::Device) -> Self {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let pipeline = Self::pipeline(
            device,
            include_str!(concat!(env!("OUT_DIR"), "/waveform.wgsl")),
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let options = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ika waveform options"),
            size: bindings::PARAMETERS_SIZE as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let empty = crate::texture_2d(
            device,
            "Empty waveform source",
            [1, 1],
            format,
            1,
            TextureUsages::TEXTURE_BINDING,
        );
        let output = crate::texture_2d(
            device,
            "Ika RGB waveform plot",
            [Self::COLUMNS, Self::LEVELS],
            format,
            1,
            TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        );
        Self {
            pipeline,
            #[cfg(target_arch = "wasm32")]
            external: Default::default(),
            options,
            empty: empty.create_view(&Default::default()),
            output: output.create_view(&Default::default()),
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
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika waveform input and output"),
            layout: &pipeline.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: bindings::IMAGE_BINDING,
                    resource,
                },
                wgpu::BindGroupEntry {
                    binding: bindings::PLOT_BINDING,
                    resource: wgpu::BindingResource::TextureView(&self.output),
                },
                wgpu::BindGroupEntry {
                    binding: bindings::PARAMETERS_BINDING,
                    resource: self.options.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline.compute);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(Self::COLUMNS, 1, 1);
        }
        queue.write_buffer(
            &self.options,
            bindings::PARAMETERS_FLAGS_OFFSET as u64,
            &flags.to_le_bytes(),
        );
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
