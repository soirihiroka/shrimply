use super::{Uint8Array, js_error};
use wgpu::{Buffer, ComputePipeline, Device, Queue, TextureView};

pub(super) struct Grain {
    pipeline: ComputePipeline,
    input: Buffer,
}

impl Grain {
    pub(super) fn decode(
        state: &mut Option<Self>,
        device: &Device,
        queue: &Queue,
        data: Uint8Array,
        [width, height]: [u32; 2],
    ) -> Result<TextureView, String> {
        let size = u64::from(data.length());
        let allocate = || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("AV1 I420 and grain"),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let grain = state.get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::include_wgsl!(
                "../../../../../../../vendor/libcodec/shrimply-decode/av1/src/grain.wgsl"
            ));
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("AV1 film grain"),
                layout: None,
                module: &module,
                entry_point: Some("grain_rgba"),
                compilation_options: Default::default(),
                cache: None,
            });
            Self {
                pipeline,
                input: allocate(),
            }
        });
        if grain.input.size() < size {
            grain.input = allocate();
        }
        // The worker transferred ownership of this buffer. Avoid copying it
        // into and back out of the player's WASM memory.
        queue
            .as_webgpu()
            .ok_or("Missing WebGPU queue")?
            .write_buffer_with_u32_and_u8_array(grain.input.as_webgpu().unwrap(), 0, &data)
            .map_err(js_error)?;
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("AV1 frame"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &grain.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: grain.input.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&grain.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(width.div_ceil(64), height.div_ceil(16), 1);
        }
        queue.submit([encoder.finish()]);
        Ok(view)
    }
}
