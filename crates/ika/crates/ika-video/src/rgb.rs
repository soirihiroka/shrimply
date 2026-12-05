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
        if source.format() == Pixel::RGBA {
            pack_rgba(source, rotation)
        } else {
            pack_rgba(&self.convert(source)?, rotation)
        }
    }

    pub fn convert(&mut self, source: &Video) -> Result<Video, String> {
        let mut rgb = Video::empty();
        rgb.set_format(self.format);
        rgb.set_width(source.width());
        rgb.set_height(source.height());
        rgb.set_color_range(Range::JPEG);
        let result =
            unsafe { sys::sws_scale_frame(self.context, rgb.as_mut_ptr(), source.as_ptr()) };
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
    let length = width * height * 4;
    let stride = frame.stride(0);
    let rows = frame.data(0).chunks_exact(stride).take(height);
    let mut output = Vec::with_capacity(length);
    let rotation = rotation.rem_euclid(360);
    if rotation == 0 {
        for row in rows {
            output.extend_from_slice(&row[..width * 4]);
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
