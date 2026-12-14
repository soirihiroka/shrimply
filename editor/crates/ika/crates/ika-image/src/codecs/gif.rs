//! GIF framing, exact frame delays, and disposal over a bounded RGBA canvas.
use super::{
    DecodeLimits,
    animation::{Animation, Decoder},
};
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
    compressed: Vec<u8>,
    indices: Vec<u8>,
    next: usize,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self
            .offset
            .checked_add(length)
            .ok_or("GIF length overflow")?;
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
            if length == 0 {
                return Ok(start..self.offset);
            }
            self.take(usize::from(length))?;
        }
    }

    fn palette(&mut self, flags: u8) -> Result<Option<Range<usize>>, String> {
        if flags & 0x80 == 0 {
            return Ok(None);
        }
        let start = self.offset;
        self.take(3 * (2usize << (flags & 7)))?;
        Ok(Some(start..self.offset))
    }
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

const SCREEN_END: usize = 13;

pub(super) fn screen(bytes: &[u8], limits: DecodeLimits) -> Result<([u32; 2], u8), String> {
    if !recognizes(bytes) {
        return Err("Invalid GIF source".into());
    }
    let screen = bytes.get(6..SCREEN_END).ok_or("Incomplete GIF header")?;
    let size = [u32::from(word(screen, 0)), u32::from(word(screen, 2))];
    // The canvas, frame indices, and output copy can coexist.
    limits.check_size(size, 16)?;
    Ok((size, screen[4]))
}

impl Gif {
    pub(super) fn open(bytes: &[u8]) -> Result<Animation, String> {
        let gif = Self::parse(bytes, DecodeLimits::default(), true)?;
        let delays = gif
            .frames
            .iter()
            .map(|frame| {
                let delay = frame.control.delay;
                let centiseconds = if delay < 2 { 10 } else { delay };
                Time::from_fraction(i64::from(centiseconds), 100)
            })
            .collect();
        Animation::new(Decoder::Gif(gif), delays)
    }

    pub(super) fn first_frame(bytes: &[u8], limits: DecodeLimits) -> Result<Raster, String> {
        Self::parse(bytes, limits, false)?.frame(0)
    }

    fn parse(bytes: &[u8], limits: DecodeLimits, animated: bool) -> Result<Self, String> {
        let (size, flags) = screen(bytes, limits)?;
        let mut input = Cursor {
            bytes,
            offset: SCREEN_END,
        };
        let global = input.palette(flags)?;
        let mut frames = Vec::new();
        let mut control = Control::default();
        loop {
            match input.byte()? {
                0x3b => break,
                0x21 => match input.byte()? {
                    0xf9 => {
                        if input.byte()? != 4 {
                            return Err("Invalid GIF frame control block".into());
                        }
                        let block = input.take(4)?;
                        if input.byte()? != 0 {
                            return Err("Invalid GIF frame control terminator".into());
                        }
                        control = Control {
                            disposal: (block[0] >> 2) & 7,
                            delay: word(block, 1),
                            transparent: (block[0] & 1 != 0).then_some(block[3]),
                        };
                    }
                    extension => {
                        input.sub_blocks()?;
                        if extension == 1 {
                            control = Control::default();
                        }
                    }
                },
                0x2c => {
                    let descriptor = input.take(9)?;
                    let origin = [
                        usize::from(word(descriptor, 0)),
                        usize::from(word(descriptor, 2)),
                    ];
                    let dimensions = [
                        usize::from(word(descriptor, 4)),
                        usize::from(word(descriptor, 6)),
                    ];
                    if (0..2).any(|axis| {
                        dimensions[axis] == 0
                            || origin[axis] + dimensions[axis] > size[axis] as usize
                    }) {
                        return Err("GIF frame dimensions are outside the canvas".into());
                    }
                    let palette = input
                        .palette(descriptor[8])?
                        .or_else(|| global.clone())
                        .ok_or("GIF frame has no color table")?;
                    let code_size = input.byte()?;
                    if !(2..=8).contains(&code_size) {
                        return Err("Invalid GIF LZW code size".into());
                    }
                    let frame = Frame {
                        origin,
                        size: dimensions,
                        palette,
                        image_data: input.sub_blocks()?,
                        code_size,
                        interlaced: descriptor[8] & 0x40 != 0,
                        control: std::mem::take(&mut control),
                    };
                    if animated || frames.is_empty() {
                        frames.push(frame);
                    }
                }
                _ => return Err("Invalid GIF block type".into()),
            }
        }
        if frames.is_empty() {
            return Err("GIF contains no frames".into());
        }
        Ok(Self {
            bytes: Arc::from(bytes),
            size,
            frames,
            canvas: Vec::new(),
            compressed: Vec::new(),
            indices: Vec::new(),
            next: 0,
        })
    }

    pub(super) fn dimensions(&self) -> [u32; 2] {
        self.size
    }

    pub(super) fn frame(&mut self, index: usize) -> Result<Raster, String> {
        if index >= self.frames.len() {
            return Err("GIF frame index is outside the animation".into());
        }
        let [width, height] = self.size.map(|side| side as usize);
        self.canvas.resize(width * height * 4, 0);
        if index < self.next {
            self.canvas.fill(0);
            self.next = 0;
        }
        while self.next <= index {
            let frame_index = self.next;
            let current = frame_index == index;
            self.decode_indices(frame_index)?;
            let frame = &self.frames[frame_index];
            let palette = &self.bytes[frame.palette.clone()];
            let entries = palette.len() / 3;
            if self.indices.iter().any(|&value| {
                usize::from(value) >= entries && frame.control.transparent != Some(value)
            }) {
                return Err("GIF color index is outside the palette".into());
            }
            self.next += 1;
            if frame.control.disposal == 3 {
                if current {
                    let mut pixels = self.canvas.clone();
                    frame.draw(&mut pixels, width, &self.indices, palette);
                    return Raster::from_rgba8(self.size, pixels);
                }
                continue;
            }
            frame.draw(&mut self.canvas, width, &self.indices, palette);
            let pixels = current.then(|| self.canvas.clone());
            if frame.control.disposal == 2 {
                let ([left, top], [w, h]) = (frame.origin, frame.size);
                for row in top..top + h {
                    let start = (row * width + left) * 4;
                    self.canvas[start..start + w * 4].fill(0);
                }
            }
            if let Some(pixels) = pixels {
                return Raster::from_rgba8(self.size, pixels);
            }
        }
        unreachable!("the requested GIF frame returns from its decoding iteration")
    }

    fn decode_indices(&mut self, frame_index: usize) -> Result<(), String> {
        let frame = &self.frames[frame_index];
        let [width, height] = frame.size;
        let mut input = Cursor {
            bytes: &self.bytes[frame.image_data.clone()],
            offset: 0,
        };
        self.compressed.clear();
        self.compressed.reserve(input.bytes.len());
        loop {
            let length = input.byte()?;
            if length == 0 {
                break;
            }
            self.compressed
                .extend_from_slice(input.take(usize::from(length))?);
        }
        let count = width * height;
        self.indices.resize(count + 1, 0);
        let mut decoder = Lzw::new(BitOrder::Lsb, frame.code_size);
        let (mut read, mut written) = (0, 0);
        loop {
            let result =
                decoder.decode_bytes(&self.compressed[read..], &mut self.indices[written..]);
            read += result.consumed_in;
            written += result.consumed_out;
            match result.status {
                Ok(LzwStatus::Done) if written == count => break,
                Ok(LzwStatus::Ok)
                    if written <= count
                        && (result.consumed_in != 0 || result.consumed_out != 0) => {}
                _ => return Err("GIF frame has incomplete or excess decoded pixels".into()),
            }
        }
        self.indices.truncate(count);
        Ok(())
    }
}

impl Frame {
    fn draw(&self, canvas: &mut [u8], width: usize, indices: &[u8], palette: &[u8]) {
        let [left, top] = self.origin;
        let [frame_width, height] = self.size;
        let mut source = indices.chunks_exact(frame_width);
        let mut draw_row = |row| {
            let start = ((top + row) * width + left) * 4;
            let target = &mut canvas[start..start + frame_width * 4];
            for (&index, pixel) in source
                .next()
                .expect("one source row per GIF row")
                .iter()
                .zip(target.as_chunks_mut::<4>().0)
            {
                if self.control.transparent == Some(index) {
                    continue;
                }
                let index = usize::from(index) * 3;
                let rgb = &palette[index..index + 3];
                *pixel = [rgb[0], rgb[1], rgb[2], 255];
            }
        };
        if self.interlaced {
            for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                for row in (start..height).step_by(step) {
                    draw_row(row);
                }
            }
        } else {
            for row in 0..height {
                draw_row(row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cropped_frames_restore_previous_and_background_across_seeks() {
        let mut gif = b"GIF89a\x02\x00\x01\x00\x81\x00\x00".to_vec();
        gif.extend_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
        for (x, pixels, disposal, delay) in [
            (0, &[1, 1][..], 1, 0),
            (0, &[2][..], 3, 5),
            (1, &[3][..], 2, 3),
            (0, &[0][..], 1, 4),
        ] {
            gif.extend_from_slice(&[0x21, 0xf9, 4, (disposal << 2) | 1, delay, 0, 0, 0]);
            gif.extend_from_slice(&[0x2c, x, 0, 0, 0, pixels.len() as u8, 0, 1, 0, 0]);
            let compressed = weezl::encode::Encoder::new(BitOrder::Lsb, 2)
                .encode(pixels)
                .unwrap();
            gif.extend_from_slice(&[2, compressed.len() as u8]);
            gif.extend_from_slice(&compressed);
            gif.push(0);
        }
        gif.push(0x3b);

        let mut decoded = Gif::open(&gif).unwrap();
        assert_eq!(decoded.duration, Time::from_fraction(22, 100));
        for (centiseconds, rgba) in [
            (16, [255, 0, 0, 255, 0, 0, 255, 255]),
            (19, [255, 0, 0, 255, 0, 0, 0, 0]),
            (11, [0, 255, 0, 255, 255, 0, 0, 255]),
            (0, [255, 0, 0, 255, 255, 0, 0, 255]),
        ] {
            let (_, raster) = decoded
                .frame_at(Time::from_fraction(centiseconds, 100))
                .unwrap();
            assert_eq!(raster.rgba8().unwrap().as_ref(), rgba);
        }
    }
}
