use std::collections::VecDeque;

use ffmpeg_next::frame::Video;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use panko::Color;
use rayon::prelude::*;

use super::{STREAM_MAX_LONG_EDGE, STREAM_MAX_SHORT_EDGE};
use crate::live_preview::BYTES_PER_PIXEL;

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
    let width = frame.width() as usize * BYTES_PER_PIXEL;
    let height = frame.height() as usize;
    let stride = frame.stride(0);
    frame
        .data_mut(0)
        .par_chunks_mut(stride)
        .take(height)
        .for_each(|row| {
            for pixel in row[..width].as_chunks_mut::<BYTES_PER_PIXEL>().0 {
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

pub(super) struct AlphaEncoder {
    compressor: Compress,
    scratch: Vec<u8>,
}

impl Default for AlphaEncoder {
    fn default() -> Self {
        Self {
            compressor: Compress::new(Compression::fast(), true),
            scratch: Vec::new(),
        }
    }
}

impl AlphaEncoder {
    pub(super) fn extract_rows<'a>(
        &mut self,
        rows: impl Iterator<Item = &'a [u8]>,
        pixels: usize,
    ) -> bool {
        self.scratch.clear();
        self.scratch.reserve(pixels);
        let mut any_transparent = false;
        for row in rows {
            for pixel in row.as_chunks::<BYTES_PER_PIXEL>().0 {
                let alpha = pixel[3];
                any_transparent |= alpha != u8::MAX;
                self.scratch.push(alpha);
            }
        }
        any_transparent
    }

    pub(super) fn compress_frame(&mut self, frame: &Video) -> Result<Vec<u8>, String> {
        let (w, h) = (frame.width() as usize, frame.height() as usize);
        let rows = frame
            .data(0)
            .chunks(frame.stride(0))
            .take(h)
            .map(|row| &row[..w * BYTES_PER_PIXEL]);
        if !self.extract_rows(rows, w * h) {
            return Ok(Vec::new());
        }
        self.compress_scratch()
    }

    pub(super) fn compress_scratch(&mut self) -> Result<Vec<u8>, String> {
        self.compressor.reset();
        let mut out = Vec::with_capacity((self.scratch.len() / 4).max(64));
        loop {
            let consumed = self.compressor.total_in() as usize;
            if self
                .compressor
                .compress_vec(&self.scratch[consumed..], &mut out, FlushCompress::Finish)
                .map_err(|e| e.to_string())?
                == Status::StreamEnd
            {
                return Ok(out);
            }
            out.reserve(out.capacity().max(64));
        }
    }
}

pub(super) struct AlphaDecoder {
    decompressor: Decompress,
    scratch: Vec<u8>,
}

impl Default for AlphaDecoder {
    fn default() -> Self {
        Self {
            decompressor: Decompress::new(true),
            scratch: Vec::new(),
        }
    }
}

impl AlphaDecoder {
    pub(super) fn apply(
        &mut self,
        mask: &[u8],
        width: u32,
        height: u32,
        rgba: &mut [u8],
    ) -> Result<(), String> {
        if mask.is_empty() {
            return Ok(());
        }
        if width.max(height) > STREAM_MAX_LONG_EDGE || width.min(height) > STREAM_MAX_SHORT_EDGE {
            return Err("Live alpha dimensions exceed the stream size limit".into());
        }
        let pixels = width as usize * height as usize;
        // The extra byte distinguishes a complete mask from an oversized stream.
        self.scratch.resize(pixels + 1, 0);
        self.decompressor.reset(true);
        let status = self
            .decompressor
            .decompress(mask, &mut self.scratch, FlushDecompress::Finish)
            .map_err(|error| error.to_string())?;
        if status != Status::StreamEnd
            || self.decompressor.total_in() != mask.len() as u64
            || self.decompressor.total_out() != pixels as u64
        {
            return Err("Invalid live alpha mask length".into());
        }
        for (pixel, &alpha) in rgba
            .as_chunks_mut::<BYTES_PER_PIXEL>()
            .0
            .iter_mut()
            .zip(&self.scratch[..pixels])
        {
            pixel[3] = alpha;
        }
        Ok(())
    }
}
