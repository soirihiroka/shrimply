//! Render the shared Slang generators to straight-alpha WebGPU textures.
use ika::gpu::{self, wgpu};
use shrimply_render_core::{background_spirv::BackgroundUniforms, background_webgpu as shader};

const _: () = assert!(shader::PIXELS_GROUP == shader::UNIFORMS_GROUP);

struct Output {
    view: wgpu::TextureView,
    bindings: wgpu::BindGroup,
    parameters: Option<BackgroundUniforms>,
}

// Slots are discarded only after their last canvas has been submitted.
impl Drop for Output {
    fn drop(&mut self) {
        self.view.texture().destroy();
    }
}

pub struct Generator {
    pipeline: wgpu::ComputePipeline,
    buffer: wgpu::Buffer,
    outputs: Vec<Output>,
}

impl Generator {
    pub fn new(device: &wgpu::Device) -> Self {
        let label = Some("Shrimply background");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(shader::SOURCE.trim_end_matches('\0').into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label,
            layout: None,
            module: &module,
            entry_point: Some(shader::GENERATE_BACKGROUND_ENTRY),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size: shader::UNIFORMS_SIZE as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            buffer,
            outputs: Vec::new(),
        }
    }

    pub fn truncate(&mut self, count: usize) {
        self.outputs.truncate(count);
    }

    // Each active layer needs its own texture until the canvas is submitted.
    // Queue order allows one uniform buffer to serve all the dispatches.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        slot: usize,
        parameters: BackgroundUniforms,
    ) -> Result<&wgpu::TextureView, String> {
        let [width, height] = [parameters.common.width, parameters.common.height];
        if width.max(height) > device.limits().max_texture_dimension_2d || width.min(height) == 0 {
            return Err("Invalid GPU background size".into());
        }
        if self.outputs.get(slot).is_some_and(|output| {
            let texture = output.view.texture();
            texture.width() != width || texture.height() != height
        }) {
            self.outputs.truncate(slot);
        }
        if self.outputs.len() == slot {
            let view = gpu::texture_2d(
                device,
                "Shrimply background",
                [width, height],
                wgpu::TextureFormat::Rgba8Unorm,
                1,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            )
            .create_view(&Default::default());
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Shrimply background"),
                layout: &self.pipeline.get_bind_group_layout(shader::PIXELS_GROUP),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: shader::PIXELS_BINDING,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: shader::UNIFORMS_BINDING,
                        resource: self.buffer.as_entire_binding(),
                    },
                ],
            });
            self.outputs.push(Output {
                view,
                bindings,
                parameters: None,
            });
        }
        let output = &mut self.outputs[slot];
        if output.parameters != Some(parameters) {
            queue.write_buffer(&self.buffer, 0, &shader::pack(&parameters));
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(shader::PIXELS_GROUP, &output.bindings, &[]);
                let [x, y, _] = shader::GENERATE_BACKGROUND_WORKGROUP;
                pass.dispatch_workgroups(width.div_ceil(x), height.div_ceil(y), 1);
            }
            queue.submit([encoder.finish()]);
            output.parameters = Some(parameters);
        }
        Ok(&output.view)
    }
}
