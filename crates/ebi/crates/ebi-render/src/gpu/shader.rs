use super::{readback, *};
use ebi_core::math::texture::shader::WORKGROUP;

impl GpuRenderer {
    pub(crate) async fn shader_rgba(
        &mut self,
        wgsl: &str,
        size: [u32; 2],
        inputs: &[f32],
    ) -> Result<Vec<u8>, String> {
        let limits = self.device.limits();
        let [width, height] = size;
        let [groups_x, groups_y] = size.map(|side| side.div_ceil(WORKGROUP));
        if size
            .iter()
            .any(|side| *side == 0 || *side > limits.max_texture_dimension_2d)
            || groups_x.max(groups_y) > limits.max_compute_workgroups_per_dimension
        {
            return Err("shader texture dimensions exceed WebGPU limits".into());
        }
        let key = ebi_core::digest(wgsl.as_bytes());
        let pipeline = if let Some(pipeline) = self.shaders.get(&key) {
            pipeline
        } else {
            let errors = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Ebi pixel shader"),
                    source: wgpu::ShaderSource::Wgsl(wgsl.into()),
                });
            let pipeline = self
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("Ebi shader texture"),
                    layout: None,
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    cache: None,
                });
            if let Some(error) = errors.pop().await {
                return Err(format!("compile Ebi WGSL: {error}"));
            }
            let pipeline = Arc::new(pipeline);
            self.shaders.insert(key, pipeline.clone(), wgsl.len());
            pipeline
        };

        let errors = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let target = texture(
            &self.device,
            [width, height],
            RGBA,
            1,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let view = target.create_view(&Default::default());
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }];
        let input_buffer;
        if !inputs.is_empty() {
            input_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Ebi shader inputs"),
                    contents: bytemuck::cast_slice(inputs),
                    usage: wgpu::BufferUsages::STORAGE,
                });
            entries.push(wgpu::BindGroupEntry {
                binding: 1,
                resource: input_buffer.as_entire_binding(),
            });
        }
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ebi shader bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(groups_x, groups_y, 1);
        }
        let (buffer, padded) = readback::copy_rgba(&self.device, &mut encoder, &target)?;
        let submission = self.queue.submit([encoder.finish()]);
        let validation = errors.pop();
        // Start mapping before awaiting the browser's validation result.
        #[cfg(not(target_arch = "wasm32"))]
        let mapped = readback::wait_rgba(&self.device, &buffer, submission);
        #[cfg(target_arch = "wasm32")]
        let _ = submission;
        #[cfg(target_arch = "wasm32")]
        let mapped = readback::await_rgba(&buffer).await;
        if let Some(error) = validation.await {
            return Err(format!("dispatch Ebi pixel shader: {error}"));
        }
        mapped?;
        readback::mapped_rgba(buffer, size[0], padded, true)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bake_shader(
    wgsl: &str,
    size: [u32; 2],
    inputs: &[f32],
    _: &str,
) -> Result<Vec<u8>, String> {
    pollster::block_on(readback::headless_renderer()?.shader_rgba(wgsl, size, inputs))
}
