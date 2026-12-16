use super::*;
use crate::gpu;
use shrimply_resource_pipeline::fingerprint::digest_bytes;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct TargetKey {
    program: [u8; 32],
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
    fn shader_pipeline(&mut self, key: [u8; 32], wgsl: &str) -> Arc<wgpu::ComputePipeline> {
        let device = &self.device;
        gpu::cache_try_get_or_insert::<_, _, std::convert::Infallible>(
            &mut self.shaders,
            key,
            || {
                let module = gpu::wgsl_module(device, "Ika pixel shader", wgsl);
                Ok((
                    gpu::compute_pipeline(device, "Ika shader texture", None, &module, "main"),
                    wgsl.len(),
                ))
            },
        )
        .unwrap()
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
        let max_groups = self.device.limits().max_compute_workgroups_per_dimension;
        if crate::check_dimensions(&self.device, size).is_err()
            || groups
                .into_iter()
                .any(|count| count == 0 || count > max_groups)
        {
            return Err("shader texture dimensions exceed WebGPU limits".into());
        }
        let (texture, view) = gpu::texture_view_2d(
            &self.device,
            "Ika shader output",
            size,
            RGBA,
            1,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let inputs = (!inputs.is_empty()).then(|| {
            gpu::buffer(
                &self.device,
                "Ika shader inputs",
                std::mem::size_of_val(inputs) as u64,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            )
        });
        let bgl = pipeline.get_bind_group_layout(0);
        let image = gpu::bg_tex(0, &view);
        let input = inputs.as_ref().map(|buffer| gpu::bg_buf(1, buffer));
        let compute = match input {
            Some(input) => {
                gpu::bind_group(&self.device, "Ika shader bindings", &bgl, &[image, input])
            }
            None => gpu::bind_group(&self.device, "Ika shader bindings", &bgl, &[image]),
        };
        Ok(Target {
            pipeline,
            groups,
            texture,
            compute,
            image: Arc::new(self.bind_image(&self.sampler, &view)),
            inputs,
            computed_inputs: std::sync::Mutex::new(None),
        })
    }

    fn encode_shader(&self, encoder: &mut wgpu::CommandEncoder, target: &Target, inputs: &[f32]) {
        if let Some(buffer) = &target.inputs {
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(inputs));
        }
        let [columns, rows] = target.groups;
        gpu::dispatch_compute(
            encoder,
            None,
            &target.pipeline,
            &target.compute,
            [columns, rows, 1],
        );
    }

    pub(super) fn render_shader(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        shader: Shader<'_>,
        slot: usize,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        #[cfg(ika_webgl)]
        if self.webgl.is_some() {
            let output = self.rasterize_pixel_shader(encoder, shader, slot)?;
            return Ok(output.image_bind(|| self.bind_image(&self.sampler, &output.view)));
        }
        let program = self.shader_digest(shader.wgsl);
        let key = TargetKey {
            program,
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
            let pipeline = self.shader_pipeline(program, shader.wgsl);
            let target = Arc::new(self.shader_target(pipeline, shader)?);
            let bytes = gpu::rgba_bytes(size).ok_or("shader texture size overflow")?;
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
        #[cfg(ika_webgl)]
        if self.webgl.is_some() {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let target = self.rasterize_pixel_shader(&mut encoder, shader, 0)?;
            let readback = RgbaReadback::copy(&self.device, &mut encoder, &target.texture)?;
            self.submit(encoder)?;
            readback.ready().await?;
            return readback.into_pixels();
        }
        let key = digest_bytes(shader.wgsl.as_bytes());
        let Shader { wgsl, inputs, .. } = shader;
        let errors = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = self.shader_pipeline(key, wgsl);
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
