use crate::{Buffer, Frame, Renderer, Submission};
use objc2_metal::{MTLBuffer, MTLCommandBuffer, MTLCommandQueue};
use shrimply_gpu_metal::webgpu;
use shrimply_render_core::{
    Nv12LayerParams, aligned_rgba_region, webgpu::{AlignedCompositor, AlignedLayer},
};

pub(crate) struct Compositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    aligned: AlignedCompositor,
}

impl Renderer {
    pub(crate) fn composite_aligned(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        size: [u32; 2],
        background: u32,
    ) -> Result<Option<Frame>, String> {
        let layers = layers
            .iter()
            .filter(|(params, _)| params.opacity.clamp(0.0, 1.0) > 0.0);
        let mut planned = Vec::new();
        for (params, source) in layers {
            if params.motion_transform_offset != 0
                || params.rgba_pitch != params.source_width as usize * size_of::<u32>()
            {
                return Ok(None);
            }
            let Some(region) = aligned_rgba_region(params, size)
            else {
                return Ok(None);
            };
            let bytes = rgba_bytes(region.size)?;
            if (source.metal().length() as u64) < bytes {
                return Err("Invalid RGBA layer buffer for Metal composition".into());
            }
            planned.push((params, source, region, bytes));
        }
        if planned.is_empty() {
            return Ok(None);
        }
        let bytes = rgba_bytes(size)?;
        if self.compositor.is_none() {
            let (device, queue) = webgpu::for_queue(self.device(), self.queue())?;
            let aligned = AlignedCompositor::new(&device);
            self.compositor = Some(Compositor {
                device,
                queue,
                aligned,
            });
        }
        let compositor = self.compositor.as_ref().expect("Metal WebGPU compositor");
        let device = &compositor.device;
        if bytes > device.limits().max_storage_buffer_binding_size {
            return Ok(None);
        }
        let output = self
            .allocate(usize::try_from(bytes).map_err(|_| "Metal canvas exceeds address space")?)?;
        let usage = wgpu::BufferUsages::STORAGE;
        let target = webgpu::buffer(device, &output, bytes, usage)?;
        let sources = planned
            .into_iter()
            .map(|(params, source, region, bytes)| {
                webgpu::buffer(device, source, bytes, usage).map(|source| (params, source, region))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut encoder = device.create_command_encoder(&Default::default());
        compositor.aligned.render(
            device,
            &mut encoder,
            size,
            background,
            &target,
            sources.iter().map(|(params, source, region)| AlignedLayer {
                source,
                region: *region,
                mode: params.blend_mode,
                opacity: params.opacity,
            }),
        );
        compositor
            .queue
            .submit([encoder.finish()])
            .ok_or("submit Metal WebGPU composite")?;
        device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| format!("poll Metal WebGPU compositor: {error}"))?;
        // The native and WebGPU commands use the same Metal queue.
        let command = self
            .queue()
            .commandBuffer()
            .ok_or("track Metal WebGPU composite completion")?;
        command.commit();
        Ok(Some(Frame {
            submission: Submission::new(command, vec![output.clone()]),
            output,
        }))
    }
}

fn rgba_bytes([width, height]: [u32; 2]) -> Result<u64, String> {
    (u64::from(width) * u64::from(height))
        .checked_mul(4)
        .ok_or_else(|| "Metal canvas size overflow".into())
}
