use super::*;
use shrimply_resource_pipeline::fingerprint::digest;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct TargetKey {
    program: String,
    size: [u32; 2],
    groups: [u32; 2],
    input_bytes: usize,
    slot: usize,
}

pub(super) struct Target {
    pipeline: Arc<wgpu::ComputePipeline>,
    groups: [u32; 2],
    texture: wgpu::Texture,
    compute: wgpu::BindGroup,
    image: Arc<wgpu::BindGroup>,
    inputs: Option<wgpu::Buffer>,
    computed_inputs: std::sync::Mutex<Option<Vec<u8>>>,
}

impl GpuRenderer {
    fn shader_pipeline(&mut self, key: &String, wgsl: &str) -> Arc<wgpu::ComputePipeline> {
        if let Some(pipeline) = self.shaders.get(key) {
            return pipeline;
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Ika pixel shader"),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            });
        let pipeline = Arc::new(self.device.create_compute_pipeline(
            &wgpu::ComputePipelineDescriptor {
                label: Some("Ika shader texture"),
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
        Shader {
            size,
            groups,
            inputs,
            ..
        }: Shader<'_>,
    ) -> Result<Target, String> {
        let limits = self.device.limits();
        if size
            .into_iter()
            .any(|side| side == 0 || side > limits.max_texture_dimension_2d)
            || groups
                .into_iter()
                .any(|count| count == 0 || count > limits.max_compute_workgroups_per_dimension)
        {
            return Err("shader texture dimensions exceed WebGPU limits".into());
        }
        let texture = texture_2d(
            &self.device,
            "Ika shader output",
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
                label: Some("Ika shader inputs"),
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
            label: Some("Ika shader bindings"),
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
            computed_inputs: std::sync::Mutex::new(None),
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
        shader: Shader<'_>,
        slot: usize,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        let key = TargetKey {
            program: digest(shader.wgsl.as_bytes()),
            size: shader.size,
            groups: shader.groups,
            input_bytes: std::mem::size_of_val(shader.inputs),
            slot,
        };
        let inputs = shader.inputs;
        let size = shader.size;
        let target = if let Some(target) = self.shader_targets.get(&key) {
            target
        } else {
            let pipeline = self.shader_pipeline(&key.program, shader.wgsl);
            let target = Arc::new(self.shader_target(pipeline, shader)?);
            let bytes = (size[0] as usize)
                .checked_mul(size[1] as usize)
                .and_then(|bytes| bytes.checked_mul(4))
                .ok_or("shader texture size overflow")?;
            self.shader_targets
                .insert(key, target.clone(), bytes + std::mem::size_of_val(inputs));
            target
        };
        let bytes = bytemuck::cast_slice(inputs);
        let mut computed = target
            .computed_inputs
            .lock()
            .expect("Ika shader target state");
        if computed.as_deref() != Some(bytes) {
            self.encode_shader(encoder, &target, inputs);
            let previous = computed.get_or_insert_with(Vec::new);
            previous.clear();
            previous.extend_from_slice(bytes);
        }
        Ok(target.image.clone())
    }

    pub async fn shader_rgba(&mut self, shader: Shader<'_>) -> Result<Vec<u8>, String> {
        let key = digest(shader.wgsl.as_bytes());
        let Shader { wgsl, inputs, .. } = shader;
        let errors = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = self.shader_pipeline(&key, wgsl);
        let target = self.shader_target(pipeline, shader)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.encode_shader(&mut encoder, &target, inputs);
        let readback = RgbaReadback::copy(&self.device, &mut encoder, &target.texture)?;
        let submission = self.queue.submit([encoder.finish()]);
        let validation = errors.pop();
        #[cfg(not(target_arch = "wasm32"))]
        let mapped = readback.wait(&self.device, submission);
        #[cfg(target_arch = "wasm32")]
        let _ = submission;
        #[cfg(target_arch = "wasm32")]
        let mapped = readback.ready().await;
        if let Some(error) = validation.await {
            self.shaders.remove(&key);
            return Err(format!("dispatch Ika pixel shader: {error}"));
        }
        mapped?;
        readback.into_pixels()
    }
}
