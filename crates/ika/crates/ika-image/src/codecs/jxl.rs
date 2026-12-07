//! JPEG XL codestreams and containers share the same color-managed Rust decoder.
use super::{
    COLOR_WORKING_BYTES_PER_PIXEL, DecodeLimits,
    animation::{Animation, Decoder},
};
use crate::{PixelData, Raster, RgbProfile};
use jxl_oxide::{
    AllocTracker, EnumColourEncoding, FrameBufferSample, ImageStream, InitializeResult, JxlImage,
    RenderingIntent, image::BitDepth,
};
use panko_core::Time;

pub(super) fn recognizes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\x0a") || bytes.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
}

pub(super) struct JpegXl(JxlImage);

impl JpegXl {
    pub(super) fn open(bytes: &[u8], limits: DecodeLimits) -> Result<Self, String> {
        let (mut decoder, remaining) = Self::header(bytes, limits)?;
        decoder.load(remaining)?;
        Ok(decoder)
    }

    pub(super) fn header(bytes: &[u8], limits: DecodeLimits) -> Result<(Self, &[u8]), String> {
        if bytes.len() > super::MAX_SOURCE_BYTES {
            return Err("JPEG XL exceeds the image source byte budget".into());
        }
        // Allow working planes for decoding and color conversion; cap retained animation
        // references as well as a single frame's dimensions.
        let budget = limits.max_pixels.min(super::MAX_PIXELS) * COLOR_WORKING_BYTES_PER_PIXEL;
        let tracker =
            AllocTracker::with_limit(budget.max(super::MAX_SOURCE_BYTES).min(limits.max_bytes));
        let builder = JxlImage::builder().alloc_tracker(tracker);
        #[cfg(target_arch = "wasm32")]
        let builder = builder.pool(jxl_oxide::JxlThreadPool::none());
        let mut state = builder.build_uninit();
        let mut offset = 0;
        // Stop after the header when probing a still image for animation.
        const HEADER_CHUNK: usize = 4096;
        for start in (0..bytes.len()).step_by(HEADER_CHUNK) {
            let end = (start + HEADER_CHUNK).min(bytes.len());
            offset += state
                .feed_bytes(&bytes[offset..end])
                .map_err(|e| format!("Open JPEG XL: {e}"))?;
            match state.try_init().map_err(|e| format!("Open JPEG XL: {e}"))? {
                InitializeResult::NeedMoreData(next) => state = next,
                InitializeResult::Initialized(mut image) => {
                    limits.check_size(
                        [image.width(), image.height()],
                        COLOR_WORKING_BYTES_PER_PIXEL,
                    )?;
                    // Moxcms converts embedded ICC profiles before quantization.
                    image.request_color_encoding(EnumColourEncoding::srgb(
                        RenderingIntent::Relative,
                    ));
                    return Ok((Self(image), &bytes[offset..]));
                }
            }
        }
        Err("Incomplete JPEG XL header".into())
    }

    fn load(&mut self, bytes: &[u8]) -> Result<(), String> {
        let consumed = self
            .0
            .feed_bytes(bytes)
            .map_err(|e| format!("Read JPEG XL: {e}"))?;
        self.0
            .finalize()
            .map_err(|e| format!("Finish JPEG XL: {e}"))?;
        if consumed != bytes.len()
            || !self.0.is_loading_done()
            || self.0.num_loaded_keyframes() == 0
        {
            return Err("Incomplete JPEG XL image".into());
        }
        Ok(())
    }

    pub(super) fn dimensions(&self) -> [u32; 2] {
        [self.0.width(), self.0.height()]
    }

    pub(super) fn probe_animation(bytes: &[u8]) -> Result<Option<Animation>, String> {
        let (mut image, remaining) = Self::header(bytes, DecodeLimits::default())?;
        let Some(timing) = &image.0.image_header().metadata.animation else {
            return Ok(None);
        };
        let (numerator, denominator) = (
            i64::from(timing.tps_numerator),
            i64::from(timing.tps_denominator),
        );
        image.load(remaining)?;
        let mut delays = Vec::with_capacity(image.0.num_loaded_keyframes());
        for index in 0..image.0.num_loaded_keyframes() {
            let frame = image
                .0
                .frame_header(index)
                .ok_or("Missing JPEG XL frame header")?;
            delays.push(Time::from_fraction(
                i64::from(frame.duration) * denominator,
                numerator,
            ));
        }
        Animation::new(Decoder::JpegXl(Box::new(image)), delays).map(Some)
    }

    pub(super) fn frame(&self, index: usize) -> Result<Raster, String> {
        let render = self
            .0
            .render_frame(index)
            .map_err(|e| format!("Decode JPEG XL frame {index}: {e}"))?;
        let mut stream = render.stream(); // Applies codestream orientation and frame blending.
        let [width, height] = self.dimensions();
        if (stream.width(), stream.height()) != (width, height) {
            return Err("JPEG XL frame dimensions differ from the canvas".into());
        }
        let metadata = &self.0.image_header().metadata;
        let alpha = metadata.ec_info.iter().find(|ec| ec.is_alpha());
        let premultiplied = alpha.and_then(|ec| ec.alpha_associated()).unwrap_or(false);
        let mut depths = std::iter::once(metadata.bit_depth).chain(alpha.map(|ec| ec.bit_depth));
        let pixels = if premultiplied
            || depths.clone().any(|depth| {
                matches!(depth, BitDepth::FloatSample { .. }) || depth.bits_per_sample() > 16
            }) {
            let mut pixels = read_pixels(&mut stream, 1.0f32)?;
            if premultiplied {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    if pixel[3] > 0. {
                        for channel in 0..3 {
                            pixel[channel] /= pixel[3];
                        }
                    } else {
                        pixel[..3].fill(0.);
                    }
                }
            }
            PixelData::Rgba32F(pixels.into())
        } else if depths.any(|depth| depth.bits_per_sample() > 8) {
            PixelData::Rgba16(read_pixels(&mut stream, u16::MAX)?.into())
        } else {
            PixelData::Rgba8(read_pixels(&mut stream, u8::MAX)?.into())
        };
        Raster::new([width, height], pixels, RgbProfile::Srgb)
    }
}

fn read_pixels<T: FrameBufferSample + Copy>(
    stream: &mut ImageStream<'_>,
    opaque: T,
) -> Result<Vec<T>, String> {
    let width = stream.width() as usize;
    let channels = stream.channels() as usize;
    if !matches!(channels, 3 | 4) {
        return Err("JPEG XL could not be converted to sRGB".into());
    }
    let mut pixels = vec![opaque; width * stream.height() as usize * 4];
    let mut rgb = if channels == 3 {
        vec![opaque; width * 3]
    } else {
        Vec::new()
    };
    for row in pixels.chunks_exact_mut(width * 4) {
        let samples = if channels == 3 {
            &mut rgb[..]
        } else {
            &mut *row
        };
        if stream.write_to_buffer(samples) != samples.len() {
            return Err("Incomplete JPEG XL frame pixels".into());
        }
        if channels == 3 {
            for (rgba, rgb) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(rgb.as_chunks::<3>().0.iter())
            {
                rgba.copy_from_slice(&[rgb[0], rgb[1], rgb[2], opaque]);
            }
        }
    }
    Ok(pixels)
}
