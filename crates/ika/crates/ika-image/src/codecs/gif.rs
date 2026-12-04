//! GIF framing, exact frame delays, and disposal over a bounded RGBA canvas.
use super::animation::{Animation, Decoder};
use crate::Raster;
use panko_core::Time;
use std::{ops::Range, sync::Arc};
use weezl::{BitOrder, LzwStatus, decode::Decoder as Lzw};

pub(super) fn recognizes(bytes: &[u8]) -> bool {
    matches!(bytes.get(..6), Some(b"GIF87a" | b"GIF89a"))
}

#[derive(Default, Clone, Copy)]
struct Control {
    disposal: u8,
    delay: u16,
    transparent: Option<u8>,
}

struct Frame {
    origin: [usize; 2],
    size: [usize; 2],
    palette: Range<usize>,
    image_data: Range<usize>,
    code_size: u8,
    interlaced: bool,
    control: Control,
}

pub(super) struct Gif {
    bytes: Arc<[u8]>,
    size: [u32; 2],
    frames: Vec<Frame>,
    canvas: Vec<u8>,
    next: usize,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self.offset.checked_add(length).ok_or("GIF length overflow")?;
        let bytes = self.bytes.get(self.offset..end).ok_or("Incomplete GIF")?;
        self.offset = end;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn sub_blocks(&mut self) -> Result<Range<usize>, String> {
        let start = self.offset;
        loop {
            let length = self.byte()?;
            if length == 0 { return Ok(start..self.offset); }
            self.take(usize::from(length))?;
        }
    }

    fn palette(&mut self, flags: u8) -> Result<Option<Range<usize>>, String> {
        if flags & 0x80 == 0 { return Ok(None); }
        let start = self.offset;
        self.take(3 * (2usize << (flags & 7)))?;
        Ok(Some(start..self.offset))
    }
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

impl Gif {
    pub(super) fn open(bytes: &[u8]) -> Result<Animation, String> {
        let gif = Self::parse(bytes, super::MAX_PIXELS)?;
        let delays = gif.frames.iter().map(|frame| {
            let delay = frame.control.delay;
            let centiseconds = if delay < 2 { 10 } else { delay };
            Time::from_fraction(i64::from(centiseconds), 100)
        }).collect();
        Animation::new(Decoder::Gif(gif), delays)
    }

    pub(super) fn first_frame(bytes: &[u8], max_pixels: usize) -> Result<Raster, String> {
        Self::parse(bytes, max_pixels)?.frame(0)
    }

    fn parse(bytes: &[u8], max_pixels: usize) -> Result<Self, String> {
        if bytes.len() > super::MAX_SOURCE_BYTES || !recognizes(bytes) {
            return Err("Invalid or oversized GIF source".into());
        }
        let mut input = Cursor { bytes, offset: 6 };
        let screen = input.take(7)?;
        let size = [u32::from(word(screen, 0)), u32::from(word(screen, 2))];
        super::validate_size(size, max_pixels)?;
        let global = input.palette(screen[4])?;
        let mut frames = Vec::new();
        let mut control = Control::default();
        loop {
            match input.byte()? {
                0x3b => break,
                0x21 => match input.byte()? {
                    0xf9 => {
                        if input.byte()? != 4 { return Err("Invalid GIF frame control block".into()); }
                        let block = input.take(4)?;
                        if input.byte()? != 0 { return Err("Invalid GIF frame control terminator".into()); }
                        control = Control {
                            disposal: (block[0] >> 2) & 7,
                            delay: word(block, 1),
                            transparent: (block[0] & 1 != 0).then_some(block[3]),
                        };
                    }
                    extension => {
                        input.sub_blocks()?;
                        if extension == 1 { control = Control::default(); }
                    }
                },
                0x2c => {
                    let descriptor = input.take(9)?;
                    let origin = [usize::from(word(descriptor, 0)), usize::from(word(descriptor, 2))];
                    let dimensions = [usize::from(word(descriptor, 4)), usize::from(word(descriptor, 6))];
                    if (0..2).any(|axis| dimensions[axis] == 0 || origin[axis] + dimensions[axis] > size[axis] as usize) {
                        return Err("GIF frame dimensions are outside the canvas".into());
                    }
                    let palette = input.palette(descriptor[8])?.or_else(|| global.clone())
                        .ok_or("GIF frame has no color table")?;
                    let code_size = input.byte()?;
                    if !(2..=8).contains(&code_size) { return Err("Invalid GIF LZW code size".into()); }
                    frames.push(Frame {
                        origin,
                        size: dimensions,
                        palette,
                        image_data: input.sub_blocks()?,
                        code_size,
                        interlaced: descriptor[8] & 0x40 != 0,
                        control: std::mem::take(&mut control),
                    });
                }
                _ => return Err("Invalid GIF block type".into()),
            }
        }
        if frames.is_empty() { return Err("GIF contains no frames".into()); }
        Ok(Self {
            bytes: Arc::from(bytes),
            size,
            frames,
            canvas: vec![0; size[0] as usize * size[1] as usize * 4],
            next: 0,
        })
    }

    pub(super) fn dimensions(&self) -> [u32; 2] { self.size }

    pub(super) fn frame(&mut self, index: usize) -> Result<Raster, String> {
        if index >= self.frames.len() { return Err("GIF frame index is outside the animation".into()); }
        if index < self.next {
            self.canvas.fill(0);
            self.next = 0;
        }
        let width = self.size[0] as usize;
        while self.next <= index {
            let frame = &self.frames[self.next];
            let indices = self.indices(frame)?;
            let palette = &self.bytes[frame.palette.clone()];
            let current = self.next == index;
            if frame.control.disposal == 3 {
                if current {
                    let mut pixels = self.canvas.clone();
                    frame.draw(&mut pixels, width, &indices, palette)?;
                    self.next += 1;
                    return Raster::from_rgba8(self.size, pixels);
                }
            } else {
                frame.draw(&mut self.canvas, width, &indices, palette)?;
                let pixels = current.then(|| self.canvas.clone());
                if frame.control.disposal == 2 {
                    let [left, top] = frame.origin;
                    let [w, h] = frame.size;
                    for row in top..top + h {
                        let start = (row * width + left) * 4;
                        self.canvas[start..start + w * 4].fill(0);
                    }
                }
                if let Some(pixels) = pixels {
                    self.next += 1;
                    return Raster::from_rgba8(self.size, pixels);
                }
            }
            self.next += 1;
        }
        unreachable!("the requested GIF frame returns from its decoding iteration")
    }

    fn indices(&self, frame: &Frame) -> Result<Vec<u8>, String> {
        let [width, height] = frame.size;
        let mut input = Cursor { bytes: &self.bytes[frame.image_data.clone()], offset: 0 };
        let mut compressed = Vec::with_capacity(input.bytes.len());
        loop {
            let length = input.byte()?;
            if length == 0 { break; }
            compressed.extend_from_slice(input.take(usize::from(length))?);
        }
        let count = width * height;
        let mut indices = vec![0; count + 1];
        let result = Lzw::new(BitOrder::Lsb, frame.code_size).decode_bytes(&compressed, &mut indices);
        if !matches!(result.status, Ok(LzwStatus::Done)) || result.consumed_out != count {
            return Err("GIF frame has incomplete or excess decoded pixels".into());
        }
        indices.truncate(count);
        Ok(indices)
    }
}

impl Frame {
    fn draw(&self, canvas: &mut [u8], width: usize, indices: &[u8], palette: &[u8]) -> Result<(), String> {
        let [left, top] = self.origin;
        let [frame_width, height] = self.size;
        let mut source = indices.chunks_exact(frame_width);
        let mut draw_row = |row| -> Result<(), String> {
            let start = ((top + row) * width + left) * 4;
            let target = &mut canvas[start..start + frame_width * 4];
            for (&index, pixel) in source.next().expect("one source row per GIF row")
                .iter().zip(target.as_chunks_mut::<4>().0)
            {
                if self.control.transparent == Some(index) { continue; }
                let index = usize::from(index) * 3;
                let rgb = palette.get(index..index + 3).ok_or("GIF color index is outside the palette")?;
                *pixel = [rgb[0], rgb[1], rgb[2], 255];
            }
            Ok(())
        };
        if self.interlaced {
            for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                for row in (start..height).step_by(step) { draw_row(row)?; }
            }
        } else {
            for row in 0..height { draw_row(row)?; }
        }
        Ok(())
    }
}
