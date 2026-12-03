use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::{Frame, Instant};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, MutexGuard, OnceLock, mpsc};

#[cfg(not(target_arch = "wasm32"))]
fn headless() -> Result<GpuRenderer, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .map_err(|error| format!("request Ebi WebGPU adapter: {error}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("Ebi 2D device"),
        ..Default::default()
    }))
    .map_err(|error| format!("create Ebi WebGPU device: {error}"))?;
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = GpuRenderer::new(device, queue, RGBA);
    if let Some(error) = pollster::block_on(errors.pop()) {
        return Err(format!("create Ebi WebGPU pipeline: {error}"));
    }
    Ok(renderer)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn headless_renderer() -> Result<MutexGuard<'static, GpuRenderer>, String> {
    static GPU: OnceLock<Result<Mutex<GpuRenderer>, String>> = OnceLock::new();
    Ok(GPU
        .get_or_init(|| headless().map(Mutex::new))
        .as_ref()
        .map_err(Clone::clone)?
        .lock()
        .expect("Ebi GPU renderer lock"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_frame(
    recording: &Recording,
    encode_png: bool,
    opaque: bool,
) -> Result<Frame, String> {
    let started = Instant::now();
    let mut gpu = headless_renderer()?;
    let (buffer, padded, submission) = gpu.copy_frame(recording, opaque)?;
    let [width, height] = [recording.width, recording.height];
    wait_rgba(&gpu.device, &buffer, submission)?;
    drop(gpu);

    let rgba = mapped_rgba(buffer, width, padded, opaque)?;
    let mut png = Vec::new();
    if encode_png {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("encode Ebi PNG: {error}"))?;
        writer
            .write_image_data(&rgba)
            .map_err(|error| format!("encode Ebi PNG: {error}"))?;
    }
    Ok(Frame {
        width,
        height,
        rgba,
        png,
        render_micros: started.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn wait_rgba(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    submission: wgpu::SubmissionIndex,
) -> Result<(), String> {
    let (sender, receiver) = mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: None,
        })
        .map_err(|error| format!("wait for Ebi readback: {error}"))?;
    receiver
        .recv()
        .map_err(|error| format!("receive Ebi pixels: {error}"))?
        .map_err(|error| format!("map Ebi pixels: {error}"))
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn await_rgba(buffer: &wgpu::Buffer) -> Result<(), String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    receiver
        .await
        .map_err(|error| format!("receive Ebi pixels: {error}"))?
        .map_err(|error| format!("map Ebi pixels: {error}"))
}

impl GpuRenderer {
    fn copy_frame(
        &mut self,
        recording: &Recording,
        opaque: bool,
    ) -> Result<(wgpu::Buffer, u32, wgpu::SubmissionIndex), String> {
        if self.format != RGBA {
            return Err("RGBA readback requires an RGBA8 WebGPU renderer".into());
        }
        let size = [recording.width, recording.height];
        let max_texture = self.device.limits().max_texture_dimension_2d;
        if size
            .iter()
            .any(|&length| length == 0 || length > max_texture)
        {
            return Err(format!(
                "WebGPU output dimensions must be between 1 and {max_texture}"
            ));
        }
        let texture = texture(
            &self.device,
            size,
            RGBA,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let view = texture.create_view(&Default::default());
        self.render_clear(
            recording,
            &view,
            if opaque {
                wgpu::Color::BLACK
            } else {
                wgpu::Color::TRANSPARENT
            },
        )?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let (buffer, padded) = copy_rgba(&self.device, &mut encoder, &texture)?;
        let submission = self.queue.submit([encoder.finish()]);
        Ok((buffer, padded, submission))
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn read_rgba(&mut self, recording: &Recording) -> Result<Vec<u8>, String> {
        let (buffer, padded, _) = self.copy_frame(recording, false)?;
        await_rgba(&buffer).await?;
        mapped_rgba(buffer, recording.width, padded, false)
    }
}

pub(super) fn copy_rgba(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> Result<(wgpu::Buffer, u32), String> {
    let height = texture.height();
    let row_bytes = texture.width() * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = row_bytes.div_ceil(align) * align;
    let buffer_size = u64::from(padded) * u64::from(height);
    if buffer_size > device.limits().max_buffer_size {
        return Err("Ebi readback exceeds the WebGPU buffer limit".into());
    }
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Ebi frame readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        texture.size(),
    );
    Ok((buffer, padded))
}

pub(super) fn mapped_rgba(
    buffer: wgpu::Buffer,
    width: u32,
    padded: u32,
    straight: bool,
) -> Result<Vec<u8>, String> {
    let row_bytes = (width * 4) as usize;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|error| format!("read Ebi frame: {error}"))?;
    let mut rgba = Vec::with_capacity(mapped.len() / padded as usize * row_bytes);
    for row in mapped.chunks_exact(padded as usize) {
        rgba.extend_from_slice(&row[..row_bytes]);
    }
    drop(mapped);
    buffer.unmap();
    if !straight {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            if (1..255).contains(&alpha) {
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }
    Ok(rgba)
}
