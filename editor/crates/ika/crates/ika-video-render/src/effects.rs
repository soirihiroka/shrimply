use crate::{Buffer, Renderer, Submission};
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
            || offsets.iter().flatten().any(|value| !value.is_finite())
        {
            return Err("Invalid Vulkan MeshFlow field".into());
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("MeshFlow dimensions overflow")?;
        if input.len() != count.checked_mul(4).ok_or("MeshFlow size overflow")? {
            return Err("MeshFlow source dimensions do not match its storage".into());
        }
        let bytes = offsets
            .iter()
            .flat_map(|offset| offset.iter().flat_map(|value| value.to_ne_bytes()))
            .collect::<Vec<_>>();
        let offsets = self.upload(&bytes)?;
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
        size: (u32, u32),
        grid: (u32, u32),
        offsets: Buffer,
        scale: f32,
    ) -> Result<(Buffer, Submission), String> {
        let (width, height) = size;
        let (grid_width, grid_height) = grid;
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("MeshFlow size overflow")?;
        if width < 2
            || height < 2
            || grid_width < 2
            || grid_height < 2
            || !scale.is_finite()
            || count.checked_mul(4) != Some(input.len())
            || (grid_width as usize)
                .checked_mul(grid_height as usize)
                .and_then(|n| n.checked_mul(size_of::<[f32; 2]>()))
                != Some(offsets.len())
        {
            return Err("Invalid GPU MeshFlow storage".into());
        }
        let output = self.allocate(input.len())?;
        let mut arguments = self.arguments("mesh_flow_warp")?;
        arguments
            .set("input", &input.address().to_ne_bytes())?
            .set("offsets", &offsets.address().to_ne_bytes())?
            .set("output", &output.address().to_ne_bytes())?
            .set("width", &width.to_ne_bytes())?
            .set("height", &height.to_ne_bytes())?
            .set("grid_width", &grid_width.to_ne_bytes())?
            .set("grid_height", &grid_height.to_ne_bytes())?
            .set("offset_scale", &scale.to_ne_bytes())?;
        let submission = unsafe {
            self.dispatch(
                arguments,
                vec![input, offsets, output.clone()],
                [count, 1, 1],
            )
        }?;
        Ok((output, submission))
    }
    pub fn background(
        &mut self,
        uniforms: &shrimply_render_core::background_spirv::BackgroundUniforms,
    ) -> Result<(Buffer, Submission), String> {
        let width = uniforms.common.width as usize;
        let height = uniforms.common.height as usize;
        let length = width
            .checked_mul(height)
            .and_then(|count| count.checked_mul(4))
            .ok_or("Background dimensions overflow")?;
        let output = self.allocate(length)?;
        let mut arguments = self.arguments("render_background")?;
        arguments.set("output", &output.address().to_ne_bytes())?;
        shrimply_render_core::background_arguments(uniforms, |name, bytes| {
            arguments.set(name, bytes).map(|_| ())
        })?;
        let submission =
            unsafe { self.dispatch(arguments, vec![output.clone()], [width, height, 1]) }?;
        Ok((output, submission))
    }
}
