use crate::{Buffer, Renderer, Submission, device::checked_pixel_bytes};

impl Renderer {
    pub fn denoise_atrous(
        &mut self,
        input: &Buffer,
        output: &Buffer,
        depth_normal: &Buffer,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<(), String> {
        let length = checked_pixel_bytes(size.0, size.1, size_of::<[f32; 4]>(), "Denoiser").ok();
        if size.0 == 0
            || size.1 == 0
            || length != Some(input.len())
            || length != Some(output.len())
            || length != Some(depth_normal.len())
            || input.address() == output.address()
            || depth_normal.address() == input.address()
            || depth_normal.address() == output.address()
        {
            return Err("Invalid GPU denoiser buffers".into());
        }
        let mut stages = Vec::with_capacity(3);
        for (pass, step) in [1_u32, 2, 4].into_iter().enumerate() {
            let (source, target) = if pass % 2 == 0 { (input, output) } else { (output, input) };
            let mut args = self.arguments("denoise_atrous")?;
            args.set_val("input", source.address())?
                .set_val("output", target.address())?
                .set_val("depth_normal", depth_normal.address())?
                .set_val("width", size.0)?
                .set_val("height", size.1)?
                .set_val("step", step)?;
            stages.push(args);
        }
        submissions.push(unsafe {
            self.dispatch_batch(
                &stages,
                vec![input.clone(), output.clone(), depth_normal.clone()],
                [size.0 as usize, size.1 as usize, 1],
            )
        }?);
        Ok(())
    }
}
