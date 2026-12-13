use crate::{
    Buffer, Renderer, Submission,
    device::{checked_pixel_bytes, checked_rgba_bytes, pod_bytes},
};
use shrimply_render_core::background_shader as bg;
use wgpu::util::DeviceExt;

impl Renderer {
    pub fn mesh_flow(
        &mut self,
        input: Buffer,
        width: u32,
        height: u32,
        grid_width: u32,
        grid_height: u32,
        offsets: &[[f32; 2]],
    ) -> Result<(Buffer, Submission), String> {
        if width < 2
            || height < 2
            || grid_width < 2
            || grid_height < 2
            || (grid_width as usize).checked_mul(grid_height as usize) != Some(offsets.len())
            || offsets.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("Invalid MeshFlow field".into());
        }
        if checked_rgba_bytes(width, height, "MeshFlow")? != input.len() {
            return Err("MeshFlow source dimensions do not match its storage".into());
        }
        let offsets = self.upload(pod_bytes(offsets))?;
        self.mesh_flow_buffer(
            input,
            (width, height),
            (grid_width, grid_height),
            offsets,
            1.0,
        )
    }

    pub fn mesh_flow_buffer(
        &mut self,
        input: Buffer,
        (width, height): (u32, u32),
        (grid_width, grid_height): (u32, u32),
        offsets: Buffer,
        scale: f32,
    ) -> Result<(Buffer, Submission), String> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("MeshFlow size overflow")?;
        if width < 2
            || height < 2
            || grid_width < 2
            || grid_height < 2
            || !scale.is_finite()
            || count.checked_mul(4) != Some(input.len())
            || checked_pixel_bytes(grid_width, grid_height, size_of::<[f32; 2]>(), "MeshFlow").ok()
                != Some(offsets.len())
        {
            return Err("Invalid GPU MeshFlow storage".into());
        }
        let output = self.allocate(input.len())?;
        let mut args = self.arguments("mesh_flow_warp")?;
        args.set_buffer("input", &input)?
            .set_buffer("offsets", &offsets)?
            .set_buffer("output", &output)?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_val("grid_width", grid_width)?
            .set_val("grid_height", grid_height)?
            .set_val("offset_scale", scale)?;
        let submission = self.dispatch(args, [count, 1, 1])?;
        Ok((output, submission))
    }

    pub fn background(
        &mut self,
        uniforms: &bg::BackgroundUniforms,
    ) -> Result<(Buffer, Submission), String> {
        let (w, h) = (uniforms.common.width, uniforms.common.height);
        let output = self.allocate(checked_rgba_bytes(w, h, "Background")?)?;
        let device = &self.device.device;
        let pipeline = self.background_pipeline.get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Ika background"),
                source: wgpu::ShaderSource::Wgsl(bg::WGSL.trim_end_matches('\0').into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("render_background"),
                layout: None,
                module: &module,
                entry_point: Some(bg::RENDER_BACKGROUND_ENTRY),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Background uniforms"),
            contents: uniforms.as_bytes(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Background bind group"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: bg::OUTPUT_PIXELS_BINDING,
                    resource: output.raw().as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: bg::UNIFORMS_BINDING,
                    resource: uniform_buf.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render background"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            let [wx, wy, _] = bg::RENDER_BACKGROUND_WORKGROUP;
            pass.dispatch_workgroups(w.div_ceil(wx), h.div_ceil(wy), 1);
        }
        let index = self.device.queue.submit(Some(encoder.finish()));
        Ok((output, Submission::from_index(self.device.clone(), index)))
    }
}
