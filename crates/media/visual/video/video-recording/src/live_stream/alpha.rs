use std::{collections::VecDeque, io::Write};

use ffmpeg_next::{format::Pixel, frame::Video};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use panko::Color;

use super::{
    STREAM_MAX_LONG_EDGE, STREAM_MAX_SHORT_EDGE,
    scaler::{FrameScaler, ScalerInput},
};

const MAX_PENDING_MASKS: usize = 64;

/// Match masks to frames even when a codec buffers or skips its input.
#[derive(Default)]
pub(super) struct PendingMasks(VecDeque<(i64, Vec<u8>)>);

impl PendingMasks {
    pub(super) fn insert(&mut self, pts: i64, mask: Vec<u8>) -> Result<(), String> {
        if !mask.is_empty() {
            if self.0.len() >= MAX_PENDING_MASKS {
                return Err("Too many live video frames awaiting an alpha mask match".into());
            }
            self.0.push_back((pts, mask));
        }
        Ok(())
    }

    pub(super) fn take(&mut self, pts: Option<i64>) -> Result<Vec<u8>, String> {
        if self.0.is_empty() {
            return Ok(Vec::new());
        }
        let pts = pts.ok_or("Live video frame is missing a timestamp for its alpha mask")?;
        while self.0.front().is_some_and(|(pending, _)| *pending <= pts) {
            let (pending, mask) = self.0.pop_front().expect("pending live alpha mask");
            if pending == pts {
                return Ok(mask);
            }
        }
        Ok(Vec::new())
    }
}

pub(super) struct Resizer {
    pub(super) input: (Pixel, u32, u32),
    scaler: FrameScaler,
    frame: Video,
}

impl Resizer {
    pub(super) fn new(input: (Pixel, u32, u32), output: (u32, u32)) -> Result<Self, String> {
        Ok(Self {
            input,
            scaler: FrameScaler::new()?,
            frame: Video::new(input.0, output.0, output.1),
        })
    }

    pub(super) fn resize(&mut self, source: ScalerInput<'_>) -> Result<&Video, String> {
        self.scaler.run(source, &mut self.frame)?;
        unpremultiply(&mut self.frame);
        Ok(&self.frame)
    }

    pub(super) fn halve<'a>(
        &mut self,
        mut rows: impl Iterator<Item = &'a [u8]>,
        premultiplied: bool,
    ) -> &Video {
        let width = self.frame.width() as usize * 4;
        let height = self.frame.height() as usize;
        let stride = self.frame.stride(0);
        let associated = |bytes: &[u8]| {
            let pixel: [u8; 4] = bytes.try_into().expect("packed RGBA pixel");
            if premultiplied {
                pixel
            } else {
                Color::from(pixel).premultiply().to_array()
            }
        };
        for dst in self.frame.data_mut(0).chunks_mut(stride).take(height) {
            let upper = rows.next().expect("validated upper source row");
            let lower = rows.next().expect("validated lower source row");
            for (dst, (upper, lower)) in dst[..width].as_chunks_mut::<4>().0.iter_mut().zip(
                upper
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .zip(lower.as_chunks::<8>().0),
            ) {
                let samples = [
                    associated(&upper[..4]),
                    associated(&upper[4..]),
                    associated(&lower[..4]),
                    associated(&lower[4..]),
                ];
                *dst = Color::average_packed(samples).unpremultiply().to_array();
            }
        }
        &self.frame
    }
}

pub(super) fn premultiply(frame: &mut Video) {
    map_pixels(frame, |pixel| {
        if pixel[3] != u8::MAX {
            *pixel = Color::from(*pixel).premultiply().to_array();
        }
    });
}

pub(super) fn unpremultiply(frame: &mut Video) {
    map_pixels(frame, |pixel| {
        if pixel[3] != u8::MAX {
            *pixel = Color::from(*pixel).unpremultiply().to_array();
        }
    });
}

fn map_pixels(frame: &mut Video, mut map: impl FnMut(&mut [u8; 4])) {
    let width = frame.width() as usize * 4;
    let height = frame.height() as usize;
    let stride = frame.stride(0);
    for row in frame.data_mut(0).chunks_mut(stride).take(height) {
        for pixel in row[..width].as_chunks_mut::<4>().0 {
            map(pixel);
        }
    }
}

pub(super) fn compress(frame: &Video) -> Result<Vec<u8>, String> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let plane: Vec<u8> = frame
        .data(0)
        .chunks(frame.stride(0))
        .take(height)
        .flat_map(|row| row[3..width * 4].iter().step_by(4).copied())
        .collect();
    compress_plane(&plane)
}

pub(super) fn compress_plane(plane: &[u8]) -> Result<Vec<u8>, String> {
    if plane.iter().all(|&alpha| alpha == u8::MAX) {
        return Ok(Vec::new());
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(plane)
        .map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())
}

pub(super) fn apply(mask: &[u8], width: u32, height: u32, rgba: &mut [u8]) -> Result<(), String> {
    if mask.is_empty() {
        return Ok(());
    }
    if width.max(height) > STREAM_MAX_LONG_EDGE || width.min(height) > STREAM_MAX_SHORT_EDGE {
        return Err("Live alpha dimensions exceed the stream size limit".into());
    }
    let pixels = width as usize * height as usize;
    // The extra byte distinguishes a complete mask from an oversized stream.
    let mut plane = vec![0; pixels + 1];
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(mask, &mut plane, FlushDecompress::Finish)
        .map_err(|error| error.to_string())?;
    if status != Status::StreamEnd
        || decoder.total_in() != mask.len() as u64
        || decoder.total_out() != pixels as u64
    {
        return Err("Invalid live alpha mask length".into());
    }
    for (pixel, &alpha) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&plane[..pixels]) {
        pixel[3] = alpha;
    }
    Ok(())
}
