use std::{collections::VecDeque, io::Write};

use ffmpeg_next::frame::Video;
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use panko::Color;
use rayon::prelude::*;

use super::{STREAM_MAX_LONG_EDGE, STREAM_MAX_SHORT_EDGE};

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

pub(super) fn convert_alpha(frame: &mut Video, premultiply: bool) {
    let width = frame.width() as usize * 4;
    let height = frame.height() as usize;
    let stride = frame.stride(0);
    frame
        .data_mut(0)
        .par_chunks_mut(stride)
        .take(height)
        .for_each(|row| {
            for pixel in row[..width].as_chunks_mut::<4>().0 {
                if pixel[3] != u8::MAX {
                    let color = Color::from(*pixel);
                    *pixel = if premultiply {
                        color.premultiply()
                    } else {
                        color.unpremultiply()
                    }
                    .to_array();
                }
            }
        });
}

pub(super) fn compress(frame: &Video, scratch: &mut Vec<u8>) -> Result<Vec<u8>, String> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    scratch.clear();
    scratch.reserve(width * height);
    let mut any_transparent = false;
    for row in frame.data(0).chunks(frame.stride(0)).take(height) {
        for pixel in row[..width * 4].as_chunks::<4>().0 {
            let alpha = pixel[3];
            any_transparent |= alpha != u8::MAX;
            scratch.push(alpha);
        }
    }
    if !any_transparent {
        return Ok(Vec::new());
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(scratch)
        .map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())
}

pub(super) fn apply(
    mask: &[u8],
    width: u32,
    height: u32,
    rgba: &mut [u8],
    scratch: &mut Vec<u8>,
) -> Result<(), String> {
    if mask.is_empty() {
        return Ok(());
    }
    if width.max(height) > STREAM_MAX_LONG_EDGE || width.min(height) > STREAM_MAX_SHORT_EDGE {
        return Err("Live alpha dimensions exceed the stream size limit".into());
    }
    let pixels = width as usize * height as usize;
    // The extra byte distinguishes a complete mask from an oversized stream.
    scratch.resize(pixels + 1, 0);
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(mask, scratch, FlushDecompress::Finish)
        .map_err(|error| error.to_string())?;
    if status != Status::StreamEnd
        || decoder.total_in() != mask.len() as u64
        || decoder.total_out() != pixels as u64
    {
        return Err("Invalid live alpha mask length".into());
    }
    for (pixel, &alpha) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&scratch[..pixels])
    {
        pixel[3] = alpha;
    }
    Ok(())
}
