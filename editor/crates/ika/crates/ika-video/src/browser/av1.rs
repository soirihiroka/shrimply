use super::{Uint8Array, js_error};
use wgpu::{BindGroupLayout, Buffer, ComputePipeline, Device, Queue, TextureView};

pub(super) struct Grain {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
    input: Buffer,
}

impl Grain {
    pub(super) fn decode(
        state: &mut Option<Self>,
        device: &Device,
        queue: &Queue,
        data: Uint8Array,
        [width, height]: [u32; 2],
        recycled: Option<TextureView>,
    ) -> Result<TextureView, String> {
        let size = u64::from(data.length()).max(4);
        let allocate = |cap: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("AV1 I420 and grain"),
                size: cap,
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
            let layout = pipeline.get_bind_group_layout(0);
            Self {
                pipeline,
                layout,
                input: allocate(size.next_power_of_two()),
            }
        });
        if grain.input.size() < size {
            grain.input = allocate(size.next_power_of_two());
        }
        // The worker transferred ownership of this buffer. Avoid copying it
        // into and back out of the player's WASM memory.
        queue
            .as_webgpu()
            .ok_or("Missing WebGPU queue")?
            .write_buffer_with_u32_and_u8_array(grain.input.as_webgpu().unwrap(), 0, &data)
            .map_err(js_error)?;
        let view = recycled.unwrap_or_else(|| {
            ika_wgpu::texture_2d(
                device,
                "AV1 frame",
                [width, height],
                wgpu::TextureFormat::Rgba8Unorm,
                1,
                wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &grain.layout,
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
