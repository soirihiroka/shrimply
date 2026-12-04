use super::*;

pub(super) struct Area {
    scissor: [[u32; 4]; 2],
}

impl Area {
    pub(super) fn new(
        geometry: &Geometry,
        region: Region,
        sigma: f32,
        displacement: f32,
    ) -> Option<Self> {
        let bounds = geometry.bounds;
        let min = Vec2::new(bounds.min.x, bounds.min.y);
        let max = Vec2::new(bounds.max.x, bounds.max.y);
        let corners = [min, Vec2::new(max.x, min.y), Vec2::new(min.x, max.y), max];
        let origin = Vec2::from_array(region.origin.map(|value| value as f32));
        let size = Vec2::from_array(region.size.map(|value| value as f32));
        let points = corners.map(|point| geometry.transform.transform_point2(point) - origin);
        // Leave room for displaced, bilinearly sampled pixels and for the
        // vertical filter's reads from the intermediate attachment.
        let pad = Vec2::splat(displacement.max(0.) + 2.);
        let min = points.into_iter().reduce(Vec2::min)? - pad;
        let max = points.into_iter().reduce(Vec2::max)? + pad;
        let scissor = |pad: Vec2| {
            let min = (min - pad).floor().clamp(Vec2::ZERO, size);
            let max = (max + pad).ceil().clamp(Vec2::ZERO, size);
            [
                min.x as u32,
                min.y as u32,
                (max.x - min.x) as u32,
                (max.y - min.y) as u32,
            ]
        };
        let vertical = scissor(Vec2::ZERO);
        if vertical[2] == 0 || vertical[3] == 0 {
            return None;
        }
        let support = (3. * sigma).ceil();
        let horizontal = scissor(Vec2::new(0., support + (support / 24.).max(1.) + 1.));
        Some(Self {
            scissor: [horizontal, vertical],
        })
    }
}

pub(super) struct Pass(wgpu::RenderPipeline);

impl Pass {
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        bindings: &wgpu::BindGroupLayout,
    ) -> Self {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ika backdrop blur layout"),
            bind_group_layouts: &[Some(bindings)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ika separable Gaussian backdrop"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("gaussian.wgsl"),
                    "\n",
                    include_str!("blur.wgsl")
                )
                .into(),
            ),
        });
        Self(
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Ika Gaussian backdrop"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fragment"),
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
            }),
        )
    }

    pub(super) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        area: &Area,
        stages: [(&wgpu::TextureView, &wgpu::BindGroup); 2],
        offset: u32,
    ) {
        for (axis, ((target, bindings), [x, y, width, height])) in
            (0..2).zip(stages.into_iter().zip(area.scissor))
        {
            let mut pass = begin(
                encoder,
                target,
                None,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                wgpu::StoreOp::Store,
            );
            pass.set_pipeline(&self.0);
            pass.set_scissor_rect(x, y, width, height);
            pass.set_bind_group(0, bindings, &[offset]);
            pass.draw(0..3, axis..axis + 1);
        }
    }
}
