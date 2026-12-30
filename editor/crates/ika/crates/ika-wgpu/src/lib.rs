//! WebGPU scene rendering and transfers for desktop and the browser.
#![recursion_limit = "256"]

#[cfg(feature = "scene")]
pub use ika_compositing::{memory, wgpu_util};
pub use wgpu;
#[cfg(feature = "scene")]
pub mod audio_scope;

#[cfg(feature = "scene")]
pub mod canvas;
#[cfg(feature = "scene")]
mod gpu;
#[cfg(feature = "scene")]
pub mod scene;
#[cfg(feature = "scene")]
#[allow(dead_code)]
mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}
#[cfg(all(feature = "scene", ika_optix))]
mod optix;
#[cfg(all(feature = "scene", not(target_arch = "wasm32")))]
pub mod raytrace;
#[cfg(feature = "scene")]
pub mod waveform;

// Browser WebGPU returns no submission index even when queue.submit succeeds.
#[cfg(feature = "scene")]
fn submit(
    queue: &wgpu::Queue,
    encoder: wgpu::CommandEncoder,
) -> Result<Option<wgpu::SubmissionIndex>, String> {
    let submission = queue.submit([encoder.finish()]);
    #[cfg(not(target_arch = "wasm32"))]
    if submission.is_none() {
        return Err("WebGPU submission failed".into());
    }
    Ok(submission)
}

#[cfg(any(feature = "scene", target_arch = "wasm32"))]
pub(crate) fn check_dimensions(device: &wgpu::Device, size: [u32; 2]) -> Result<(), String> {
    let max_texture = device.limits().max_texture_dimension_2d;
    if size.iter().any(|&side| side == 0 || side > max_texture) {
        return Err(format!(
            "WebGPU output dimensions must be between 1 and {max_texture}"
        ));
    }
    Ok(())
}

/// Allocate a single-layer 2D render or sampled texture.
pub fn texture_2d(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    texture_2d_with_mips(
        device,
        label,
        [width, height],
        1,
        sample_count,
        format,
        usage,
    )
}

pub fn texture_view_2d(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = texture_2d(device, label, size, format, sample_count, usage);
    let view = texture.create_view(&Default::default());
    (texture, view)
}

pub fn texture_2d_with_mips(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    mip_level_count: u32,
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&texture_descriptor_2d(
        label,
        [width, height],
        mip_level_count,
        sample_count,
        format,
        usage,
    ))
}

fn texture_descriptor_2d(
    label: &str,
    [width, height]: [u32; 2],
    mip_level_count: u32,
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'_> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        texture_binding_view_dimension: None,
        view_formats: &[],
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn map_buffer_sync(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    submission: Option<wgpu::SubmissionIndex>,
) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: None,
        })
        .map_err(|error| format!("wait for WebGPU readback: {error}"))?;
    receiver
        .recv()
        .map_err(|error| format!("receive WebGPU pixels: {error}"))?
        .map_err(|error| format!("map WebGPU pixels: {error}"))
}

#[cfg(target_arch = "wasm32")]
pub fn copy_external_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &wgpu::ExternalImageSource,
) -> Result<wgpu::Texture, String> {
    let size = [source.width(), source.height()];
    check_dimensions(device, size)?;
    let texture = texture_2d(
        device,
        "Ika browser video",
        size,
        wgpu::TextureFormat::Rgba8Unorm,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    update_external_rgba(queue, &texture, source);
    Ok(texture)
}

#[cfg(target_arch = "wasm32")]
/// Replace a same-sized RGBA texture created by [`copy_external_rgba`]
/// once all reads of the previous frame have been submitted.
pub fn update_external_rgba(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    source: &wgpu::ExternalImageSource,
) {
    queue.copy_external_image_to_texture(
        &wgpu::CopyExternalImageSourceInfo {
            source: source.clone(),
            origin: wgpu::Origin2d::ZERO,
            flip_y: false,
        },
        wgpu::CopyExternalImageDestInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
            color_space: wgpu::PredefinedColorSpace::Srgb,
            premultiplied_alpha: false,
        },
        texture.size(),
    );
}

/// A tightly packed RGBA8 result stored in a WebGPU row-aligned staging buffer.
pub struct RgbaReadback {
    buffer: wgpu::Buffer,
    row_bytes: usize,
    padded: usize,
}

impl RgbaReadback {
    pub fn copy(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> Result<Self, String> {
        Self::copy_rect(
            device,
            encoder,
            texture,
            [0; 2],
            [texture.width(), texture.height()],
        )
    }

    fn copy_rect(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        [x, y]: [u32; 2],
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        if texture.format() != wgpu::TextureFormat::Rgba8Unorm
            || texture.dimension() != wgpu::TextureDimension::D2
            || texture.depth_or_array_layers() != 1
            || texture.sample_count() != 1
            || !texture.usage().contains(wgpu::TextureUsages::COPY_SRC)
        {
            return Err("RGBA readback requires a single-sampled RGBA8Unorm 2D copy source".into());
        }
        let row_bytes = width
            .checked_mul(4)
            .ok_or("WebGPU readback row size overflow")?;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = row_bytes
            .div_ceil(align)
            .checked_mul(align)
            .ok_or("WebGPU readback row alignment overflow")?;
        let size = u64::from(padded) * u64::from(height);
        if size > device.limits().max_buffer_size || usize::try_from(size).is_err() {
            return Err("WebGPU readback exceeds the buffer limit".into());
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ika RGBA readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x, y, z: 0 },
                ..texture.as_image_copy()
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok(Self {
            buffer,
            row_bytes: row_bytes as usize,
            padded: padded as usize,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(
        &self,
        device: &wgpu::Device,
        submission: Option<wgpu::SubmissionIndex>,
    ) -> Result<(), String> {
        let submission = submission.ok_or("WebGPU readback submission failed")?;
        map_buffer_sync(device, &self.buffer, Some(submission))
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn ready(&self) -> Result<(), String> {
        let (sender, receiver) = futures_channel::oneshot::channel();
        self.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        receiver
            .await
            .map_err(|error| format!("receive WebGPU pixels: {error}"))?
            .map_err(|error| format!("map WebGPU pixels: {error}"))
    }

    pub fn into_pixels(self) -> Result<Vec<u8>, String> {
        let mapped = self
            .buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|error| format!("read WebGPU pixels: {error}"))?;
        let mut pixels = Vec::with_capacity(mapped.len() / self.padded * self.row_bytes);
        for row in mapped.chunks_exact(self.padded) {
            pixels.extend_from_slice(&row[..self.row_bytes]);
        }
        drop(mapped);
        self.buffer.unmap();
        Ok(pixels)
    }

    /// Read a premultiplied scene attachment as straight-alpha RGBA.
    pub fn into_straight_pixels(self) -> Result<Vec<u8>, String> {
        let mut pixels = self.into_pixels()?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = panko::Color::from(*pixel).unpremultiply().to_array();
        }
        Ok(pixels)
    }
}
