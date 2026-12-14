// SPDX-License-Identifier: LGPL-3.0-or-later

use ffmpeg_next::{color::Range, format::Pixel, frame::Video, sys};
use std::{mem::MaybeUninit, sync::Arc};

/// Converts decoded, CPU-addressable planes to full-range RGB. Frame-based
/// swscale reads the matrix, range and chroma position from each input frame.
pub struct RgbFrameConverter {
    context: *mut sys::SwsContext,
    format: Pixel,
    scratch: Option<Video>,
}

impl RgbFrameConverter {
    pub fn new(format: Pixel) -> Result<Self, String> {
        let context = unsafe { sys::sws_alloc_context() };
        if context.is_null() {
            return Err("Allocate video color converter".into());
        }
        unsafe {
            sys::av_opt_set(
                context.cast(),
                c"sws_flags".as_ptr(),
                c"bilinear".as_ptr(),
                0,
            );
        }
        Ok(Self {
            context,
            format,
            scratch: None,
        })
    }

    pub fn rgba(&mut self, source: &Video, rotation: i32) -> Result<Vec<u8>, String> {
        let (length, premultiplied) = self.prepare_rgba(source)?;
        let mut pixels = Vec::with_capacity(length);
        self.pack_prepared_rgba(source, rotation, &mut pixels.spare_capacity_mut()[..length])?;
        // SAFETY: `pack_prepared_rgba` initializes all `length` bytes on `Ok(())`.
        unsafe { pixels.set_len(length) };
        if premultiplied {
            unpremultiply(&mut pixels);
        }
        Ok(pixels)
    }

    pub fn rgba_arc(&mut self, source: &Video, rotation: i32) -> Result<Arc<[u8]>, String> {
        let (length, premultiplied) = self.prepare_rgba(source)?;
        let mut uninit = Arc::<[u8]>::new_uninit_slice(length);
        let dst = Arc::get_mut(&mut uninit).expect("unique RGBA buffer");
        self.pack_prepared_rgba(source, rotation, dst)?;
        // SAFETY: `pack_prepared_rgba` initializes all `length` bytes on `Ok(())`.
        let mut pixels = unsafe { uninit.assume_init() };
        if premultiplied {
            unpremultiply(Arc::get_mut(&mut pixels).expect("unique RGBA buffer"));
        }
        Ok(pixels)
    }

    fn prepare_rgba(&mut self, source: &Video) -> Result<(usize, bool), String> {
        if self.format != Pixel::RGBA {
            return Err("RGBA packing requires an RGBA converter".into());
        }
        let width = source.width() as usize;
        let height = source.height() as usize;
        let length = width
            .checked_mul(4)
            .and_then(|row| row.checked_mul(height))
            .ok_or("RGBA frame size overflow")?;
        if source.format() != Pixel::RGBA {
            self.convert_into_scratch(source)?;
        }
        let premultiplied = unsafe { (*source.as_ptr()).alpha_mode }
            == sys::AVAlphaMode::AVALPHA_MODE_PREMULTIPLIED;
        Ok((length, premultiplied))
    }

    fn pack_prepared_rgba(
        &self,
        source: &Video,
        rotation: i32,
        output: &mut [MaybeUninit<u8>],
    ) -> Result<(), String> {
        let frame = if source.format() == Pixel::RGBA {
            source
        } else {
            self.scratch.as_ref().expect("converted RGBA frame")
        };
        pack_rgba_into(frame, rotation, output)
    }

    fn convert_into_scratch(&mut self, source: &Video) -> Result<(), String> {
        let reuse = self.scratch.as_ref().is_some_and(|frame| {
            frame.format() == self.format
                && frame.width() == source.width()
                && frame.height() == source.height()
        });
        if !reuse {
            let mut rgb = Video::empty();
            rgb.set_format(self.format);
            rgb.set_width(source.width());
            rgb.set_height(source.height());
            self.scratch = Some(rgb);
        }
        let rgb = self.scratch.as_mut().expect("RGBA scratch frame");
        if let Err(error) = scale_into(self.context, source, rgb) {
            self.scratch = None;
            return Err(error);
        }
        Ok(())
    }

    pub fn convert(&mut self, source: &Video) -> Result<Video, String> {
        let mut rgb = Video::empty();
        rgb.set_format(self.format);
        rgb.set_width(source.width());
        rgb.set_height(source.height());
        scale_into(self.context, source, &mut rgb)?;
        Ok(rgb)
    }
}

fn scale_into(context: *mut sys::SwsContext, source: &Video, rgb: &mut Video) -> Result<(), String> {
    rgb.set_color_range(Range::JPEG);
    let result = unsafe {
        (*rgb.as_mut_ptr()).flags = (*source.as_ptr()).flags
            & (sys::AV_FRAME_FLAG_INTERLACED | sys::AV_FRAME_FLAG_TOP_FIELD_FIRST);
        sys::sws_scale_frame(context, rgb.as_mut_ptr(), source.as_ptr())
    };
    if result < 0 {
        return Err(format!(
            "Convert decoded video to RGB: {}",
            ffmpeg_next::Error::from(result)
        ));
    }
    Ok(())
}

impl Drop for RgbFrameConverter {
    fn drop(&mut self) {
        unsafe { sys::sws_free_context(&mut self.context) };
    }
}

fn unpremultiply(pixels: &mut [u8]) {
    for [r, g, b, alpha] in pixels.as_chunks_mut::<4>().0 {
        if (1..255).contains(alpha) {
            let alpha = u16::from(*alpha);
            for channel in [r, g, b] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

fn pack_rgba_into(
    frame: &ffmpeg_next::frame::Video,
    rotation: i32,
    output: &mut [MaybeUninit<u8>],
) -> Result<(), String> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let row_bytes = width.checked_mul(4).ok_or("RGBA row size overflow")?;
    let length = row_bytes
        .checked_mul(height)
        .ok_or("RGBA frame size overflow")?;
    let raw = unsafe { &*frame.as_ptr() };
    let first_row = raw.data[0];
    let stride = raw.linesize[0] as isize;
    if first_row.is_null()
        || stride.unsigned_abs() < row_bytes
        || output.len() != length
        || !(0..height).all(|y| isize::try_from(y).ok().and_then(|y| y.checked_mul(stride)).is_some())
    {
        return Err("RGBA frame layout is invalid".into());
    }
    let out_ptr = output.as_mut_ptr().cast::<u8>();
    if rotation == 0 {
        for y in 0..height {
            let row = unsafe { first_row.offset(y as isize * stride) };
            unsafe {
                std::ptr::copy_nonoverlapping(row, out_ptr.add(y * row_bytes), row_bytes);
            }
        }
        return Ok(());
    }
    for y in 0..height {
        let row = unsafe { std::slice::from_raw_parts(first_row.offset(y as isize * stride), row_bytes) };
        for x in 0..width {
            let src = &row[x * 4..x * 4 + 4];
            let target = match rotation {
                90 => (x * height + (height - 1 - y)) * 4,
                180 => ((height - 1 - y) * width + (width - 1 - x)) * 4,
                270 => ((width - 1 - x) * height + y) * 4,
                _ => return Err("Unsupported video rotation".into()),
            };
            unsafe {
                std::ptr::copy_nonoverlapping(src.as_ptr(), out_ptr.add(target), 4);
            }
        }
    }
    Ok(())
}
