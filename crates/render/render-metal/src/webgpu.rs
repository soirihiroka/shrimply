use crate::{Buffer, Frame, Renderer, Submission};
use objc2_metal::{MTLBuffer, MTLCommandBuffer, MTLCommandQueue};
use shrimply_gpu_metal::webgpu;
use shrimply_render_core::{
    LayerKind, Nv12LayerParams, VideoSampleMethod,
    math::aligned_rgba_layer,
    webgpu::{AlignedCompositor, AlignedLayer},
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
        let [width, height] = size;
        let layers = layers
            .iter()
            .filter(|(params, _)| params.opacity.clamp(0.0, 1.0) > 0.0);
        if width == 0
            || height == 0
            || layers.clone().next().is_none()
            || !layers.clone().all(|(params, _)| {
                let mut params = *params;
                if matches!(
                    params.sample_method,
                    VideoSampleMethod::Bilinear | VideoSampleMethod::Bicubic
                ) {
                    params.sample_method = VideoSampleMethod::Nearest;
                }
                params.kind == LayerKind::Rgba
                    && params.motion_transform_offset == 0
                    && aligned_rgba_layer(&params, width, height)
            })
        {
            return Ok(None);
        }
        let bytes = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or("Metal canvas size overflow")?;
        if layers
            .clone()
            .any(|(_, buffer)| (buffer.metal().length() as u64) < bytes)
        {
            return Err("Invalid RGBA layer buffer for Metal composition".into());
        }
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
        let sources = layers
            .map(|(params, source)| {
                webgpu::buffer(device, source, bytes, usage).map(|source| (*params, source))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut encoder = device.create_command_encoder(&Default::default());
        compositor.aligned.render(
            device,
            &mut encoder,
            size,
            background,
            &target,
            sources.iter().map(|(params, source)| AlignedLayer {
                source,
                pitch: width,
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
