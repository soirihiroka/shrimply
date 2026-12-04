use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::{Frame, Instant};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_frame(
    recording: &Recording,
    encode_png: bool,
    opaque: bool,
) -> Result<Frame, String> {
    let started = Instant::now();
    let mut gpu = scene::headless_renderer()?;
    let [width, height] = [recording.width, recording.height];
    let clear = if opaque {
        wgpu::Color::BLACK
    } else {
        wgpu::Color::TRANSPARENT
    };
    let (readback, submission) = gpu.copy_frame([width, height], &recording.commands, clear)?;
    readback.wait(gpu.device(), submission)?;
    drop(gpu);

    let rgba = if opaque {
        readback.into_pixels()?
    } else {
        readback.into_straight_pixels()?
    };
    let png = if encode_png {
        ika::image::encode_png(width, height, &rgba)?
    } else {
        Vec::new()
    };
    Ok(Frame {
        width,
        height,
        rgba,
        png,
        render_micros: started.elapsed().as_micros().try_into().unwrap_or(u64::MAX),
    })
}

#[cfg(target_arch = "wasm32")]
impl GpuRenderer {
    pub(crate) async fn read_rgba(&mut self, recording: &Recording) -> Result<Vec<u8>, String> {
        let (readback, _) = self.0.copy_frame(
            [recording.width, recording.height],
            &recording.commands,
            wgpu::Color::TRANSPARENT,
        )?;
        readback.ready().await?;
        readback.into_straight_pixels()
    }
}
