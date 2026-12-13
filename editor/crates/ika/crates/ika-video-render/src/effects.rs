use crate::{
    Buffer, Renderer, Submission,
    device::{checked_pixel_bytes, checked_rgba_bytes, pod_bytes},
};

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
            return Err("Invalid Vulkan MeshFlow field".into());
        }
        if checked_rgba_bytes(width, height, "MeshFlow")? != input.len() {
            return Err("MeshFlow source dimensions do not match its storage".into());
        }
        let offsets = self.upload(pod_bytes(offsets))?;
        self.mesh_flow_buffer(input, (width, height), (grid_width, grid_height), offsets, 1.0)
    }

    pub fn mesh_flow_buffer(
        &mut self,
        input: Buffer,
        (width, height): (u32, u32),
        (grid_width, grid_height): (u32, u32),
        offsets: Buffer,
        scale: f32,
    ) -> Result<(Buffer, Submission), String> {
        let count = (width as usize).checked_mul(height as usize).ok_or("MeshFlow size overflow")?;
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
        args.set_val("input", input.address())?
            .set_val("offsets", offsets.address())?
            .set_val("output", output.address())?
            .set_val("width", width)?
            .set_val("height", height)?
            .set_val("grid_width", grid_width)?
            .set_val("grid_height", grid_height)?
            .set_val("offset_scale", scale)?;
        let submission =
            unsafe { self.dispatch(args, vec![input, offsets, output.clone()], [count, 1, 1]) }?;
        Ok((output, submission))
    }

    pub fn background(
        &mut self,
        uniforms: &shrimply_render_core::background_spirv::BackgroundUniforms,
    ) -> Result<(Buffer, Submission), String> {
        let (w, h) = (uniforms.common.width, uniforms.common.height);
        let output = self.allocate(checked_rgba_bytes(w, h, "Background")?)?;
        let mut args = self.arguments("render_background")?;
        args.set_val("output", output.address())?;
        shrimply_render_core::background_arguments(uniforms, |name, bytes| {
            args.set(name, bytes).map(|_| ())
        })?;
        let submission =
            unsafe { self.dispatch(args, vec![output.clone()], [w as usize, h as usize, 1]) }?;
        Ok((output, submission))
    }
}
