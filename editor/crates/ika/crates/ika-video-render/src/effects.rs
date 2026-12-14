use crate::{
    Buffer, Renderer, Submission,
    device::{checked_pixel_bytes, checked_rgba_bytes, pod_bytes},
};
use ika_compositing::wgpu_util::{self, Stage};
use shrimply_render_core::background_shader as bg;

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
        if (grid_width as usize).checked_mul(grid_height as usize) != Some(offsets.len())
            || offsets.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("Invalid MeshFlow field".into());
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
        let (stage, uniform_buf) = self.background.get_or_insert_with(|| {
            let module = wgpu_util::wgsl_module(device, "Ika background", bg::WGSL);
            let stage = Stage::compute(device, &module, bg::RENDER_BACKGROUND_ENTRY, 0);
            let buf = wgpu_util::buffer(
                device,
                "Background uniforms",
                size_of::<bg::BackgroundUniforms>() as u64,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            (stage, buf)
        });
        self.device
            .queue
            .write_buffer(uniform_buf, 0, uniforms.as_bytes());
        let bind_group = wgpu_util::bind_group(
            device,
            "Background bind group",
            &stage.layout,
            &[
                wgpu_util::bg_buf(bg::OUTPUT_PIXELS_BINDING, output.raw()),
                wgpu_util::bg_buf(bg::UNIFORMS_BINDING, uniform_buf),
            ],
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render background"),
        });
        let [wx, wy, _] = bg::RENDER_BACKGROUND_WORKGROUP;
        wgpu_util::dispatch_compute(
            &mut encoder,
            None,
            &stage.pipeline,
            &bind_group,
            [w.div_ceil(wx), h.div_ceil(wy), 1],
        );
        let index = self.device.queue.submit(Some(encoder.finish()));
        Ok((output, Submission::from_index(self.device.clone(), index)))
    }
}
