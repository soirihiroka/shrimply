//! Weighted blended transparency for spatial layers. Its GPU accumulation is
//! order-independent and shares the opaque pass's depth attachment.
use super::{
    SAMPLES,
    scratch::{Kind, Scratch, Target},
};
use crate::gpu;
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
    [
        Some(ColorTargetState {
            format: ACCUMULATED,
            blend: Some(gpu::uniform_blend(BlendFactor::One, BlendFactor::One)),
            write_mask: ColorWrites::ALL,
        }),
        Some(ColorTargetState {
            format: REVEALAGE,
            blend: Some(BlendState {
                color: gpu::blend_component(BlendFactor::Zero, BlendFactor::OneMinusSrc),
                alpha: gpu::blend_component(BlendFactor::Zero, BlendFactor::OneMinusSrcAlpha),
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
            Some(gpu::color_attachment(
                &self.msaa[i].view,
                None,
                LoadOp::Clear([Color::TRANSPARENT, Color::WHITE][i]),
                StoreOp::Store,
            ))
        })
    }
}

pub(super) struct Composite {
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl Composite {
    pub(super) fn new(device: &Device, format: TextureFormat) -> Self {
        let entries =
            BINDINGS.map(|b| gpu::bgl_texture(b, ShaderStages::FRAGMENT, false, true));
        let layout = gpu::bind_group_layout(device, "Ika translucent layer layout", &entries);
        let pipeline_layout =
            gpu::pipeline_layout(device, "Ika translucent layer layout", &[Some(&layout)]);
        let shader = gpu::wgsl_module(
            device,
            "Ika transparency",
            include_str!(concat!(env!("OUT_DIR"), "/transparency.wgsl")),
        );
        let targets = [Some(super::color_target(format))];
        let pipeline = gpu::RenderPipelineBuilder::new(
            "Ika translucent layer composite",
            &pipeline_layout,
            &shader,
            bindings::VERTEX_ENTRY,
            bindings::FRAGMENT_ENTRY,
            &targets,
        )
        .samples(SAMPLES)
        .build(device);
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
        let entries = std::array::from_fn::<_, 2, _>(|i| BindGroupEntry {
            binding: BINDINGS[i],
            resource: BindingResource::TextureView(&layer.msaa[i].view),
        });
        let bindings = gpu::bind_group(device, "Ika translucent layer textures", &self.layout, &entries);
        let color = [Some(gpu::color_attachment(
            msaa,
            Some(target),
            LoadOp::Load,
            StoreOp::Discard,
        ))];
        let mut pass = gpu::render_pass(encoder, "Ika translucent layer composite", &color, None);
        pass.set_pipeline(&self.pipeline);
        pass.set_scissor_rect(0, 0, width, height);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}
