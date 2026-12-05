//! Weighted blended transparency for spatial layers. Its GPU accumulation is
//! order-independent and shares the opaque pass's depth attachment.
use super::{
    SAMPLES,
    scratch::{Kind, Scratch, Target},
};
use std::sync::Arc;
use wgpu::*;

#[allow(dead_code)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/transparency_bindings.rs"));
}
const BINDINGS: [u32; 2] = [bindings::ACCUMULATED_BINDING, bindings::REVEALAGE_BINDING];
const _: () = assert!(bindings::ACCUMULATED_GROUP == 0 && bindings::REVEALAGE_GROUP == 0);

pub(super) const ACCUMULATED: TextureFormat = TextureFormat::Rgba16Float;
pub(super) const REVEALAGE: TextureFormat = TextureFormat::R16Float;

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
    msaa: [Arc<Target>; 2],
}

impl Layer {
    pub(super) fn new(
        scratch: &Scratch,
        device: &Device,
        format: TextureFormat,
        size: [u32; 2],
    ) -> Self {
        Self {
            msaa: [Kind::Accumulated, Kind::Revealage]
                .map(|kind| scratch.target(device, format, kind, size, 0)),
        }
    }

    pub(super) fn attachments(&self) -> [Option<RenderPassColorAttachment<'_>>; 2] {
        std::array::from_fn(|i| {
            Some(RenderPassColorAttachment {
                view: &self.msaa[i].view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear([Color::TRANSPARENT, Color::WHITE][i]),
                    store: StoreOp::Store,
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
            label: Some("Ika translucent layer layout"),
            entries: &BINDINGS.map(|binding| BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: true,
                },
                count: None,
            }),
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Ika translucent layer layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = super::slang_shader(
            device,
            "Ika transparency",
            include_str!(concat!(env!("OUT_DIR"), "/transparency.wgsl")),
        );
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Ika translucent layer composite"),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some(bindings::VERTEX_ENTRY),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some(bindings::FRAGMENT_ENTRY),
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
        [width, height]: [u32; 2],
    ) {
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Ika translucent layer textures"),
            layout: &self.layout,
            entries: &std::array::from_fn::<_, 2, _>(|i| BindGroupEntry {
                binding: BINDINGS[i],
                resource: BindingResource::TextureView(&layer.msaa[i].view),
            }),
        });
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Ika translucent layer composite"),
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
        pass.set_scissor_rect(0, 0, width, height);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}
