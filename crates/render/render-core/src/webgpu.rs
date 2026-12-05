//! Texture compositor backed by the shared Slang color and blend functions.
use crate::LayerBlendMode;
use wgpu::util::DeviceExt;

fn shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    const KERNELS: &str = include_str!(concat!(env!("OUT_DIR"), "/composite_webgpu.wgsl"));
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Shrimply texture compositing"),
        source: wgpu::ShaderSource::Wgsl(KERNELS.trim_end_matches('\0').into()),
    })
}

pub struct Compositor {
    straight_alpha: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
    buffer_rgba: wgpu::RenderPipeline,
}

pub struct Layer<'a> {
    pub foreground: &'a wgpu::TextureView,
    pub backdrop: &'a wgpu::TextureView,
    pub opacity: f32,
    pub mode: LayerBlendMode,
    pub noise_seed: u32,
    pub width: u32,
}

impl Compositor {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = shader(device);
        let pipeline = |entry| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("full_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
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
        };
        Self {
            straight_alpha: pipeline("straight_alpha"),
            blend: pipeline("composite_layer"),
            buffer_rgba: pipeline("buffer_rgba"),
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
            &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(source),
            }],
            target,
        );
    }

    pub fn blend_layer(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        layer: Layer<'_>,
        target: &wgpu::TextureView,
    ) {
        let words = [
            layer.opacity.to_bits(),
            layer.mode as u32,
            layer.noise_seed,
            layer.width,
        ];
        let uniforms = uniform(device, words);
        draw(
            device,
            encoder,
            &self.blend,
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(layer.foreground),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(layer.backdrop),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniforms.as_entire_binding(),
                },
            ],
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
        let uniforms = uniform(device, [width, 0, 0, 0]);
        draw(
            device,
            encoder,
            &self.buffer_rgba,
            &[
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: uniforms.as_entire_binding(),
                },
            ],
            target,
        );
    }
}

fn uniform<const N: usize>(device: &wgpu::Device, words: [u32; N]) -> wgpu::Buffer {
    let bytes = words.map(u32::to_ne_bytes);
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Shrimply compositor parameters"),
        contents: bytes.as_flattened(),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

pub struct AlignedCompositor(wgpu::ComputePipeline);

pub struct AlignedLayer<'a> {
    pub source: &'a wgpu::Buffer,
    pub pitch: u32,
    pub mode: LayerBlendMode,
    pub opacity: f32,
}

impl AlignedCompositor {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = shader(device);
        Self(
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Shrimply aligned compositor"),
                layout: None,
                module: &shader,
                entry_point: Some("composite_aligned"),
                compilation_options: Default::default(),
                cache: None,
            }),
        )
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
        let layout = self.0.get_bind_group_layout(0);
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.0);
        for (index, layer) in layers.into_iter().enumerate() {
            let params = uniform(
                device,
                [
                    width,
                    height,
                    layer.pitch,
                    layer.mode as u32,
                    layer.opacity.to_bits(),
                    background,
                    u32::from(index == 0),
                    0,
                ],
            );
            let resources = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Shrimply aligned layer"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: layer.source.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: output.as_entire_binding(),
                    },
                ],
            });
            pass.set_bind_group(0, &resources, &[]);
            const WORKGROUP_SIDE: u32 = 16;
            pass.dispatch_workgroups(
                width.div_ceil(WORKGROUP_SIDE),
                height.div_ceil(WORKGROUP_SIDE),
                1,
            );
        }
    }
}

fn draw(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    resources: &[wgpu::BindGroupEntry<'_>],
    target: &wgpu::TextureView,
) {
    let input = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Shrimply compositor input"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: resources,
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Shrimply texture compositor"),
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
    pass.set_bind_group(0, &input, &[]);
    pass.draw(0..3, 0..1);
}
