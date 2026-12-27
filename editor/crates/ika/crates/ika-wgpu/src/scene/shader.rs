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

struct ComputeTarget {
    pipeline: Arc<wgpu::ComputePipeline>,
    groups: [u32; 2],
    texture: wgpu::Texture,
    compute: wgpu::BindGroup,
    inputs: Option<wgpu::Buffer>,
}

pub(super) struct Target {
    compute: ComputeTarget,
    image: Arc<wgpu::BindGroup>,
    computed_inputs: std::sync::Mutex<Option<Vec<u8>>>,
}

fn check_compute_bounds(
    device: &wgpu::Device,
    size: [u32; 2],
    groups: [u32; 2],
) -> Result<(), String> {
    let max_groups = device.limits().max_compute_workgroups_per_dimension;
    if crate::check_dimensions(device, size).is_err()
        || groups
            .into_iter()
            .any(|count| count == 0 || count > max_groups)
    {
        return Err("shader texture dimensions exceed WebGPU limits".into());
    }
    Ok(())
}

fn shader_pipeline(
    device: &wgpu::Device,
    shaders: &mut Cache<[u8; 32], wgpu::ComputePipeline>,
    key: [u8; 32],
    wgsl: &str,
) -> Arc<wgpu::ComputePipeline> {
    gpu::cache_try_get_or_insert::<_, _, std::convert::Infallible>(shaders, key, || {
        let module = gpu::wgsl_module(device, "Ika pixel shader", wgsl);
        Ok((
            gpu::compute_pipeline(device, "Ika shader texture", None, &module, "main"),
            wgsl.len(),
        ))
    })
    .unwrap()
}

pub(super) fn compile_shader_pipeline(
    device: &wgpu::Device,
    wgsl: &str,
) -> Result<wgpu::ComputePipeline, String> {
    let module = gpu::validate_wgsl(wgsl, "pixel")?;
    if !module
        .entry_points
        .iter()
        .any(|ep| ep.stage == naga::ShaderStage::Compute && ep.name == "main")
    {
        return Err("pixel shader missing compute entry point `main`".into());
    }
    let module = gpu::wgsl_module(device, "Ika pixel shader", wgsl);
    Ok(gpu::compute_pipeline(
        device,
        "Ika shader texture",
        None,
        &module,
        "main",
    ))
}

pub(super) fn prepare_shader_pipeline(
    device: &wgpu::Device,
    shaders: &mut Cache<[u8; 32], wgpu::ComputePipeline>,
    key: [u8; 32],
    wgsl: &str,
) -> Result<bool, String> {
    if shaders.get(&key).is_some() {
        return Ok(false);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = compile_shader_pipeline(device, wgsl)?;
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(error) = pollster::block_on(errors.pop()) {
        return Err(format!("compile Ika pixel shader: {error}"));
    }
    shaders.insert(key, Arc::new(pipeline), wgsl.len());
    Ok(true)
}

fn compute_target(
    device: &wgpu::Device,
    pipeline: Arc<wgpu::ComputePipeline>,
    shader: Shader<'_>,
) -> Result<(ComputeTarget, wgpu::TextureView), String> {
    check_compute_bounds(device, shader.size, shader.groups)?;
    Ok(compute_target_unchecked(device, pipeline, shader))
}

fn compute_target_unchecked(
    device: &wgpu::Device,
    pipeline: Arc<wgpu::ComputePipeline>,
    Shader {
        size,
        groups,
        inputs,
        ..
    }: Shader<'_>,
) -> (ComputeTarget, wgpu::TextureView) {
    let (texture, view) = gpu::texture_view_2d(
        device,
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
            device,
            "Ika shader inputs",
            std::mem::size_of_val(inputs) as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        )
    });
    let bgl = pipeline.get_bind_group_layout(0);
    let image = gpu::bg_tex(0, &view);
    let input = inputs.as_ref().map(|buffer| gpu::bg_buf(1, buffer));
    let compute = match input {
        Some(input) => gpu::bind_group(device, "Ika shader bindings", &bgl, &[image, input]),
        None => gpu::bind_group(device, "Ika shader bindings", &bgl, &[image]),
    };
    (
        ComputeTarget {
            pipeline,
            groups,
            texture,
            compute,
            inputs,
        },
        view,
    )
}

fn encode_compute(
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    target: &ComputeTarget,
    inputs: &[f32],
) {
    if let Some(buffer) = &target.inputs {
        queue.write_buffer(buffer, 0, bytemuck::cast_slice(inputs));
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

pub(super) struct ShaderReadback<V> {
    pub(super) key: [u8; 32],
    pub(super) readback: RgbaReadback,
    pub(super) submission: Option<wgpu::SubmissionIndex>,
    pub(super) validation: V,
}

pub(super) fn submit_shader_readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    shaders: &mut Cache<[u8; 32], wgpu::ComputePipeline>,
    shader: Shader<'_>,
) -> Result<ShaderReadback<impl std::future::Future<Output = Option<wgpu::Error>> + use<>>, String>
{
    check_compute_bounds(device, shader.size, shader.groups)?;
    let key = digest_bytes(shader.wgsl.as_bytes());
    let Shader { wgsl, inputs, .. } = shader;
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = shader_pipeline(device, shaders, key, wgsl);
    let target = compute_target_unchecked(device, pipeline, shader).0;
    let mut encoder = device.create_command_encoder(&Default::default());
    encode_compute(queue, &mut encoder, &target, inputs);
    let readback = RgbaReadback::copy(device, &mut encoder, &target.texture)?;
    let submission = queue.submit([encoder.finish()]);
    let validation = errors.pop();
    Ok(ShaderReadback {
        key,
        readback,
        submission,
        validation,
    })
}

impl GpuRenderer {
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
            let pipeline = shader_pipeline(&self.device, &mut self.shaders, program, shader.wgsl);
            let (compute, view) = compute_target(&self.device, pipeline, shader)?;
            let target = Arc::new(Target {
                compute,
                image: Arc::new(self.bind_image(&self.sampler, &view)),
                computed_inputs: std::sync::Mutex::new(None),
            });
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
            encode_compute(&self.queue, encoder, &target.compute, inputs);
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
        let ShaderReadback {
            key,
            readback,
            submission,
            validation,
        } = submit_shader_readback(&self.device, &self.queue, &mut self.shaders, shader)?;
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
