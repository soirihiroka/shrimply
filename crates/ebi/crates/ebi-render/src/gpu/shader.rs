use super::{readback, *};
use ebi_core::math::texture::shader::{Image, workgroups};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct TargetKey {
    program: String,
    size: [u32; 2],
    slot: usize,
}

pub(super) struct Target {
    pipeline: Arc<wgpu::ComputePipeline>,
    groups: [u32; 2],
    texture: wgpu::Texture,
    compute: wgpu::BindGroup,
    image: Arc<wgpu::BindGroup>,
    inputs: Option<wgpu::Buffer>,
}

impl GpuRenderer {
    fn shader_pipeline(&mut self, key: &String, wgsl: &str) -> Arc<wgpu::ComputePipeline> {
        if let Some(pipeline) = self.shaders.get(key) {
            return pipeline;
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Ebi pixel shader"),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            });
        let pipeline = Arc::new(self.device.create_compute_pipeline(
            &wgpu::ComputePipelineDescriptor {
                label: Some("Ebi shader texture"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            },
        ));
        self.shaders
            .insert(key.clone(), pipeline.clone(), wgsl.len());
        pipeline
    }

    fn shader_target(
        &self,
        pipeline: Arc<wgpu::ComputePipeline>,
        size: [u32; 2],
        inputs: &[f32],
    ) -> Result<Target, String> {
        let limits = self.device.limits();
        let groups = workgroups(size);
        if size
            .into_iter()
            .any(|side| side == 0 || side > limits.max_texture_dimension_2d)
            || groups
                .into_iter()
                .any(|count| count > limits.max_compute_workgroups_per_dimension)
        {
            return Err("shader texture dimensions exceed WebGPU limits".into());
        }
        let texture = texture(
            &self.device,
            size,
            RGBA,
            1,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let view = texture.create_view(&Default::default());
        let inputs = (!inputs.is_empty()).then(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Ebi shader inputs"),
                size: std::mem::size_of_val(inputs) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }];
        if let Some(buffer) = &inputs {
            entries.push(wgpu::BindGroupEntry {
                binding: 1,
                resource: buffer.as_entire_binding(),
            });
        }
        let compute = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ebi shader bindings"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let image = Arc::new(bind_image(
            &self.device,
            &self.image_layout,
            &self.sampler,
            &view,
        ));
        Ok(Target {
            pipeline,
            groups,
            texture,
            compute,
            image,
            inputs,
        })
    }

    fn encode_shader(&self, encoder: &mut wgpu::CommandEncoder, target: &Target, inputs: &[f32]) {
        if let Some(buffer) = &target.inputs {
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(inputs));
        }
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&target.pipeline);
        pass.set_bind_group(0, &target.compute, &[]);
        let [columns, rows] = target.groups;
        pass.dispatch_workgroups(columns, rows, 1);
    }

    pub(super) fn render_shader(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        image: &Image,
        slot: usize,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        let key = TargetKey {
            program: ebi_core::digest(image.kernel.wgsl.as_bytes()),
            size: image.size,
            slot,
        };
        let target = if let Some(target) = self.shader_targets.get(&key) {
            target
        } else {
            let pipeline = self.shader_pipeline(&key.program, &image.kernel.wgsl);
            let target =
                Arc::new(self.shader_target(pipeline, image.size, &image.kernel.inputs)?);
            let bytes = ebi_core::math::texture::texture_bytes(image.size[0], image.size[1])?;
            self.shader_targets.insert(
                key,
                target.clone(),
                bytes + std::mem::size_of_val(image.kernel.inputs.as_slice()),
            );
            target
        };
        self.encode_shader(encoder, &target, &image.kernel.inputs);
        Ok(target.image.clone())
    }

    pub(crate) async fn shader_rgba(
        &mut self,
        wgsl: &str,
        size: [u32; 2],
        inputs: &[f32],
    ) -> Result<Vec<u8>, String> {
        let key = ebi_core::digest(wgsl.as_bytes());
        let errors = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = self.shader_pipeline(&key, wgsl);
        let target = self.shader_target(pipeline, size, inputs)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.encode_shader(&mut encoder, &target, inputs);
        let (buffer, padded) = readback::copy_rgba(&self.device, &mut encoder, &target.texture)?;
        let submission = self.queue.submit([encoder.finish()]);
        let validation = errors.pop();
        #[cfg(not(target_arch = "wasm32"))]
        let mapped = readback::wait_rgba(&self.device, &buffer, submission);
        #[cfg(target_arch = "wasm32")]
        let _ = submission;
        #[cfg(target_arch = "wasm32")]
        let mapped = readback::await_rgba(&buffer).await;
        if let Some(error) = validation.await {
            self.shaders.remove(&key);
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
