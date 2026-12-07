// SPDX-License-Identifier: LGPL-3.0-or-later

use ffmpeg_next::{color::Range, format::Pixel, frame::Video, sys};

/// Converts decoded, CPU-addressable planes to full-range RGB. Frame-based
/// swscale reads the matrix, range and chroma position from each input frame.
pub struct RgbFrameConverter {
    context: *mut sys::SwsContext,
    format: Pixel,
}

impl RgbFrameConverter {
    pub fn new(format: Pixel) -> Result<Self, String> {
        let context = unsafe { sys::sws_alloc_context() };
        if context.is_null() {
            return Err("Allocate video color converter".into());
        }
        Ok(Self { context, format })
    }

    pub fn rgba(&mut self, source: &Video, rotation: i32) -> Result<Vec<u8>, String> {
        if self.format != Pixel::RGBA {
            return Err("RGBA packing requires an RGBA converter".into());
        }
        let mut pixels = if source.format() == Pixel::RGBA {
            pack_rgba(source, rotation)
        } else {
            pack_rgba(&self.convert(source)?, rotation)
        }?;
        if unsafe { (*source.as_ptr()).alpha_mode } == sys::AVAlphaMode::AVALPHA_MODE_PREMULTIPLIED
        {
            for [r, g, b, alpha] in pixels.as_chunks_mut::<4>().0 {
                if (1..255).contains(alpha) {
                    let alpha = u16::from(*alpha);
                    for channel in [r, g, b] {
                        *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
        }
        Ok(pixels)
    }

    pub fn convert(&mut self, source: &Video) -> Result<Video, String> {
        let mut rgb = Video::empty();
        rgb.set_format(self.format);
        rgb.set_width(source.width());
        rgb.set_height(source.height());
        rgb.set_color_range(Range::JPEG);
        let result = unsafe {
            (*rgb.as_mut_ptr()).flags = (*source.as_ptr()).flags
                & (sys::AV_FRAME_FLAG_INTERLACED | sys::AV_FRAME_FLAG_TOP_FIELD_FIRST);
            sys::sws_scale_frame(self.context, rgb.as_mut_ptr(), source.as_ptr())
        };
        if result < 0 {
            return Err(format!(
                "Convert decoded video to RGB: {}",
                ffmpeg_next::Error::from(result)
            ));
        }
        Ok(rgb)
    }
}

impl Drop for RgbFrameConverter {
    fn drop(&mut self) {
        unsafe { sys::sws_free_context(&mut self.context) };
    }
}

fn pack_rgba(frame: &ffmpeg_next::frame::Video, rotation: i32) -> Result<Vec<u8>, String> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let row_bytes = width.checked_mul(4).ok_or("RGBA row size overflow")?;
    let length = row_bytes
        .checked_mul(height)
        .ok_or("RGBA frame size overflow")?;
    let raw = unsafe { &*frame.as_ptr() };
    let first_row = raw.data[0];
    let stride = raw.linesize[0] as isize;
    if first_row.is_null() || stride.unsigned_abs() < row_bytes || length > isize::MAX as usize {
        return Err("Invalid decoded RGBA frame layout".into());
    }
    let last_row = isize::try_from(height.saturating_sub(1))
        .ok()
        .and_then(|last_row| stride.checked_mul(last_row))
        .ok_or("RGBA frame row offset overflow")?;
    if last_row.unsigned_abs() > isize::MAX as usize - row_bytes {
        return Err("RGBA frame plane is too large".into());
    }
    // FFmpeg can point the first logical row at the end of a bottom-up plane.
    let rows = (0..height).map(|row| unsafe {
        std::slice::from_raw_parts(first_row.offset(row as isize * stride), row_bytes)
    });
    let mut output = Vec::with_capacity(length);
    let rotation = rotation.rem_euclid(360);
    if rotation == 0 {
        if stride > 0 && stride as usize == row_bytes {
            output.extend_from_slice(unsafe { std::slice::from_raw_parts(first_row, length) });
        } else {
            for row in rows {
                output.extend_from_slice(row);
            }
        }
        return Ok(output);
    }
    output.resize(length, 0);
    for (y, row) in rows.enumerate() {
        for x in 0..width {
            let pixel = match rotation {
                90 => x * height + height - 1 - y,
                180 => (height - 1 - y) * width + width - 1 - x,
                270 => (width - 1 - x) * height + y,
                _ => return Err("video display rotation must be a right angle".into()),
            };
            output[pixel * 4..][..4].copy_from_slice(&row[x * 4..][..4]);
        }
    }
    Ok(output)
}
