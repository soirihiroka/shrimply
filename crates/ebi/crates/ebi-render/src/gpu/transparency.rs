//! Weighted blended transparency for spatial layers. Its GPU accumulation is
//! order-independent and shares the opaque pass's depth attachment.
use super::{SAMPLES, texture};
use wgpu::*;

const ACCUMULATED: TextureFormat = TextureFormat::Rgba16Float;
const REVEALAGE: TextureFormat = TextureFormat::R8Unorm;

pub(super) fn targets() -> [Option<ColorTargetState>; 2] {
    let blend = |src_factor, dst_factor| BlendComponent {
        src_factor,
        dst_factor,
        operation: BlendOperation::Add,
    };
    let additive = blend(BlendFactor::One, BlendFactor::One);
    [
        Some(ColorTargetState {
            format: ACCUMULATED,
            blend: Some(BlendState {
                color: additive,
                alpha: additive,
            }),
            write_mask: ColorWrites::ALL,
        }),
        Some(ColorTargetState {
            format: REVEALAGE,
            blend: Some(BlendState {
                color: blend(BlendFactor::Zero, BlendFactor::OneMinusSrc),
                alpha: blend(BlendFactor::Zero, BlendFactor::OneMinusSrcAlpha),
            }),
            write_mask: ColorWrites::RED,
        }),
    ]
}

pub(super) struct Layer {
    msaa: [TextureView; 2],
    resolved: [TextureView; 2],
}

impl Layer {
    pub(super) fn new(device: &Device, size: [u32; 2]) -> Self {
        let formats = [ACCUMULATED, REVEALAGE];
        let create = |format, samples, usage| {
            texture(device, size, format, samples, usage).create_view(&Default::default())
        };
        Self {
            msaa: formats.map(|format| create(format, SAMPLES, TextureUsages::RENDER_ATTACHMENT)),
            resolved: formats.map(|format| {
                create(
                    format,
                    1,
                    TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                )
            }),
        }
    }

    pub(super) fn attachments(&self) -> [Option<RenderPassColorAttachment<'_>>; 2] {
        std::array::from_fn(|i| {
            Some(RenderPassColorAttachment {
                view: &self.msaa[i],
                depth_slice: None,
                resolve_target: Some(&self.resolved[i]),
                ops: Operations {
                    load: LoadOp::Clear([Color::TRANSPARENT, Color::WHITE][i]),
                    store: StoreOp::Discard,
                },
            })
        })
    }
}

pub(super) struct Composite {
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl Composite {
    pub(super) fn new(device: &Device, format: TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Ebi translucent layer layout"),
            entries: &[0, 1].map(|binding| BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }),
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Ebi translucent layer layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader =
            device.create_shader_module(wgpu::include_wgsl!("composite_transparency.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Ebi translucent layer composite"),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        Self { layout, pipeline }
    }

    pub(super) fn draw(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        layer: &Layer,
        msaa: &TextureView,
        target: &TextureView,
    ) {
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Ebi translucent layer textures"),
            layout: &self.layout,
            entries: &[0, 1].map(|i| BindGroupEntry {
                binding: i as u32,
                resource: BindingResource::TextureView(&layer.resolved[i]),
            }),
        });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Ebi translucent layer composite"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: msaa,
                depth_slice: None,
                resolve_target: Some(target),
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Discard,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}
