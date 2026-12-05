// SPDX-License-Identifier: LGPL-3.0-or-later

const FRAME_HEADER: usize = 8;
const QUANT_MATRIX: usize = 64;
const MACROBLOCK: u32 = 16;

pub(crate) struct Picture {
    pub size: [u32; 2],
    pub padded: [u32; 2],
    pub chroma_width: u32,
    pub alpha: bool,
    pub slices: u32,
    pub parameters: Vec<u32>,
}

// A progressive packet contains one picture. Slice and plane headers are checked on the
// CPU so the GPU can start each entropy stream independently inside its validated range.
impl Picture {
    pub fn parse(packet: &[u8], depth: u32, size: [u32; 2]) -> Result<Self, &'static str> {
        let packet = packet
            .get(..be32(packet, 0)? as usize)
            .filter(|packet| packet.len() >= FRAME_HEADER && &packet[4..8] == b"icpf")
            .ok_or("Invalid ProRes frame container")?;
        let frame = &packet[FRAME_HEADER..];
        let header_size = usize::from(be16(frame, 0)?);
        let header = frame
            .get(..header_size)
            .filter(|header| header.len() >= 20)
            .ok_or("Invalid ProRes frame header")?;
        if be16(header, 2)? > 1 || header[12] & 12 != 0 {
            return Err("Unsupported ProRes frame version or interlaced picture");
        }
        if size != [be16(header, 8)?.into(), be16(header, 10)?.into()] || size.contains(&0) {
            return Err("ProRes frame dimensions changed");
        }
        let chroma_shift = match header[12] >> 6 {
            2 => 1,
            3 => 0,
            _ => return Err("Unsupported ProRes chroma format"),
        };
        let alpha_bits = match header[17] & 15 {
            0 => 0,
            1 => 8,
            2 => 16,
            _ => return Err("Unsupported ProRes alpha format"),
        };
        if !matches!(depth, 10 | 12) {
            return Err("Unsupported ProRes sample depth");
        }
        let macroblocks = size.map(|axis| axis.div_ceil(MACROBLOCK));
        let padded = macroblocks.map(|axis| axis * MACROBLOCK);
        let chroma_width = padded[0] >> chroma_shift;
        let picture = &frame[header_size..];
        let picture_header = usize::from(*picture.first().ok_or("Missing ProRes picture")? >> 3);
        let picture_size = be32(picture, 1)? as usize;
        let picture = picture
            .get(..picture_size)
            .filter(|picture| picture_header >= 8 && picture_header <= picture.len())
            .ok_or("Invalid ProRes picture header")?;
        let slice_width = match picture[7] {
            0x00 => 1,
            0x10 => 2,
            0x20 => 4,
            0x30 => 8,
            _ => return Err("Unsupported ProRes slice dimensions"),
        };
        let slices = macroblocks[1]
            * (macroblocks[0] / slice_width + (macroblocks[0] % slice_width).count_ones());
        let table_end = picture_header + slices as usize * 2;
        let lengths = picture
            .get(picture_header..table_end)
            .ok_or("Truncated ProRes slice table")?;

        // The shader reads the frame parameters, two quantization matrices and one
        // descriptor per slice from a single storage binding.
        let [kr, kb]: [f32; 2] = match header[16] {
            1 => [0.2126, 0.0722],
            5 | 6 | 2 => [0.299, 0.114],
            7 => [0.212, 0.087],
            9 => [0.2627, 0.0593],
            _ => return Err("Unsupported ProRes color matrix"),
        };
        let mut parameters = vec![
            size[0],
            size[1],
            padded[0],
            padded[1],
            chroma_width,
            chroma_shift,
            depth,
            alpha_bits,
            slices,
            kr.to_bits(),
            kb.to_bits(),
        ];
        let mut matrices = header
            .get(20..)
            .ok_or("Missing ProRes quantization matrices")?;
        let luma = if header[19] & 2 != 0 {
            let (matrix, rest) = matrices
                .split_at_checked(QUANT_MATRIX)
                .ok_or("Truncated ProRes luma matrix")?;
            matrices = rest;
            matrix
        } else {
            &[4; QUANT_MATRIX]
        };
        let chroma = if header[19] & 1 != 0 {
            matrices
                .get(..QUANT_MATRIX)
                .ok_or("Truncated ProRes chroma matrix")?
        } else {
            luma
        };
        parameters.extend(luma.iter().chain(chroma).copied().map(u32::from));

        let mut scales = Vec::with_capacity((macroblocks[0] * macroblocks[1]) as usize);
        let mut start = table_end;
        let mut lengths = lengths.chunks_exact(2);
        for row in 0..macroblocks[1] {
            let mut column = 0;
            while column < macroblocks[0] {
                let mut count = slice_width;
                while count > macroblocks[0] - column {
                    count >>= 1;
                }
                let length = u16::from_be_bytes(
                    lengths
                        .next()
                        .ok_or("Missing ProRes slice")?
                        .try_into()
                        .unwrap(),
                ) as usize;
                let end = start + length;
                let slice = picture
                    .get(start..end)
                    .filter(|slice| slice.len() >= 6)
                    .ok_or("Truncated ProRes slice")?;
                let header = usize::from(slice[0] >> 3);
                if header < 6 || header == 7 || header > length || alpha_bits != 0 && header < 8 {
                    return Err("Invalid ProRes slice header");
                }
                let luma = usize::from(be16(slice, 2)?);
                let cb = usize::from(be16(slice, 4)?);
                let available = length - header;
                let after_chroma = available
                    .checked_sub(luma + cb)
                    .ok_or("Truncated ProRes slice planes")?;
                let cr = if header >= 8 {
                    usize::from(be16(slice, 6)?)
                } else {
                    after_chroma
                };
                if cr > after_chroma {
                    return Err("Truncated ProRes chroma plane");
                }
                let q = u32::from(slice[1]).clamp(1, 224);
                let q = if q > 128 { (q - 96) * 4 } else { q };
                let payload = FRAME_HEADER + header_size + start + header;
                parameters.extend([
                    column,
                    row,
                    count,
                    payload as u32,
                    (payload + luma) as u32,
                    (payload + luma + cb) as u32,
                    (payload + luma + cb + cr) as u32,
                    (payload + available) as u32,
                ]);
                scales.extend(std::iter::repeat_n(q, count as usize));
                start = end;
                column += count;
            }
        }
        parameters.extend(scales);
        Ok(Self {
            size,
            padded,
            chroma_width,
            alpha: alpha_bits != 0,
            slices,
            parameters,
        })
    }
}

fn be16(bytes: &[u8], position: usize) -> Result<u16, &'static str> {
    bytes
        .get(position..position + 2)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u16::from_be_bytes)
        .ok_or("Truncated ProRes header")
}

fn be32(bytes: &[u8], position: usize) -> Result<u32, &'static str> {
    bytes
        .get(position..position + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u32::from_be_bytes)
        .ok_or("Truncated ProRes header")
}
