// SPDX-License-Identifier: LGPL-3.0-or-later

//! QuickTime `.braw` container index and per-frame metadata parsing.

use crate::lut::CubeLut;
use std::io::{Read, Seek, SeekFrom};

/// Byte location of a single demuxed video frame inside a `.braw` file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameLocation {
    pub offset: u64,
    pub size: u32,
}

/// Clip-level tone curve metadata embedded in a `.braw` container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToneCurveMetadata {
    pub contrast: f32,
    pub saturation: f32,
    pub midpoint: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub video_black_level: bool,
}

impl Default for ToneCurveMetadata {
    fn default() -> Self {
        Self {
            contrast: 1.0,
            saturation: 1.0,
            midpoint: 0.38356,
            highlights: 1.0,
            shadows: 1.0,
            video_black_level: false,
        }
    }
}

/// Clip-level metadata parsed from the QuickTime `moov/meta` box.
#[derive(Clone, Debug, Default)]
pub struct ClipMetadata {
    pub camera_type: Option<String>,
    pub viewing_gamma: Option<String>,
    pub viewing_gamut: Option<String>,
    pub viewing_bmdgen: Option<u32>,
    pub crop_origin: Option<[u32; 2]>,
    pub crop_size: Option<[u32; 2]>,
    pub white_balance_kelvin: Option<f32>,
    pub white_balance_tint: Option<f32>,
    pub iso: Option<u32>,
    pub exposure: Option<f32>,
    pub tone_curve: ToneCurveMetadata,
    pub post_3dlut_mode: Option<String>,
    pub embedded_lut: Option<CubeLut>,
}

impl ClipMetadata {
    /// Whether the clip requests its embedded LUT during RAW development.
    pub fn apply_embedded_lut(&self) -> bool {
        !self
            .post_3dlut_mode
            .as_deref()
            .is_some_and(|mode| mode.eq_ignore_ascii_case("disabled"))
    }
}

/// Per-frame metadata parsed from an optional leading `bmdf` atom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameMetadata {
    pub white_balance_kelvin: Option<f32>,
    pub white_balance_tint: Option<f32>,
    pub iso: Option<u32>,
    pub exposure: Option<f32>,
}

/// Indexed video track inside a `.braw` container.
#[derive(Clone, Debug)]
pub struct ClipIndex {
    pub width: u32,
    pub height: u32,
    pub fourcc: [u8; 4],
    pub timescale: u32,
    pub frame_duration_ticks: u32,
    pub duration_ticks: u64,
    pub frames: Vec<FrameLocation>,
    pub metadata: ClipMetadata,
}

impl ClipIndex {
    /// Parse the video sample table and metadata from any seekable `.braw` stream.
    pub fn parse<R: Read + Seek>(reader: &mut R) -> Result<Self, &'static str> {
        let total_len = reader
            .seek(SeekFrom::End(0))
            .map_err(|_| "Failed to seek BRAW stream")?;
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|_| "Failed to rewind BRAW stream")?;

        let mut pos = 0;
        while pos + 8 <= total_len {
            reader
                .seek(SeekFrom::Start(pos))
                .map_err(|_| "Failed to seek atom")?;
            let mut hdr = [0; 16];
            let len = (total_len - pos).min(16) as usize;
            reader
                .read_exact(&mut hdr[..len])
                .map_err(|_| "Truncated atom header")?;
            let (moov, range) = Self::atom(pos, total_len, &hdr[..len])?;
            if moov {
                let mut buf = vec![0; (range.end - range.start) as usize];
                reader
                    .seek(SeekFrom::Start(range.start))
                    .map_err(|_| "Failed to seek moov box")?;
                reader
                    .read_exact(&mut buf)
                    .map_err(|_| "Failed to read moov box")?;
                return parse_moov(&buf);
            }
            pos = range.end;
        }
        Err("Missing moov box in BRAW container")
    }

    /// Walk top-level QuickTime atoms without fetching the video payload.
    pub fn atom(
        pos: u64,
        total_len: u64,
        header: &[u8],
    ) -> Result<(bool, std::ops::Range<u64>), &'static str> {
        let hdr = header.first_chunk::<8>().ok_or("Truncated atom header")?;
        let (size, offset) = match u32::from_be_bytes(hdr[..4].try_into().unwrap()) {
            0 => (total_len.saturating_sub(pos), 8),
            1 => (
                u64::from_be_bytes(
                    *header[8..]
                        .first_chunk::<8>()
                        .ok_or("Truncated extended atom size")?,
                ),
                16,
            ),
            n => (u64::from(n), 8),
        };
        if size < offset || size > total_len.saturating_sub(pos) {
            return Err("Invalid QuickTime atom size");
        }
        let moov = &hdr[4..] == b"moov";
        if moov && size - offset > 64 * 1024 * 1024 {
            return Err("moov box exceeds 64 MiB limit");
        }
        Ok((moov, pos + offset..pos + size))
    }

    /// Return the rational frame rate as `(numerator, denominator)`.
    pub fn frame_rate(&self) -> (u32, u32) {
        let num = self.timescale.max(1);
        let den = self.frame_duration_ticks.max(1);
        let g = gcd(num, den);
        (num / g, den / g)
    }

    /// Read the raw packet bytes for frame `index`.
    pub fn read_frame<R: Read + Seek>(
        &self,
        reader: &mut R,
        index: usize,
        out: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        let loc = *self.frames.get(index).ok_or("Frame index out of range")?;
        reader
            .seek(SeekFrom::Start(loc.offset))
            .map_err(|_| "Failed to seek to BRAW frame")?;
        out.resize(loc.size as usize, 0);
        reader
            .read_exact(out)
            .map_err(|_| "Failed to read BRAW frame bytes")
    }
}

/// Check if a QuickTime sample entry fourcc identifies a Blackmagic RAW stream.
pub fn is_braw_fourcc(tag: [u8; 4]) -> bool {
    tag[0] == b'b'
        && tag[1] == b'r'
        && tag[2].is_ascii_alphanumeric()
        && tag[3].is_ascii_alphanumeric()
}

/// Strip an optional leading `bmdf` metadata atom from a frame packet and return
/// `(FrameMetadata, braw_payload)` where `braw_payload` starts with `b"braw"`.
pub fn split_frame_packet(packet: &[u8]) -> Result<(FrameMetadata, &[u8]), &'static str> {
    let mut meta = FrameMetadata::default();
    let mut rest = packet;

    while rest.len() >= 8 {
        if rest.starts_with(b"braw") {
            return Ok((meta, rest));
        }
        let atom_size = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        let tag = &rest[4..8];
        if atom_size < 8 || atom_size > rest.len() {
            break;
        }
        if tag == b"bmdf" {
            parse_bmdf(&rest[8..atom_size], &mut meta);
        }
        rest = &rest[atom_size..];
    }

    if let Some(pos) = packet.windows(4).position(|w| w == b"braw") {
        return Ok((meta, &packet[pos..]));
    }
    Err("Missing BRAW frame magic")
}

fn parse_bmdf(data: &[u8], meta: &mut FrameMetadata) {
    let mut pos = 0;
    while pos + 8 <= data.len() {
        let size =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let tag = &data[pos + 4..pos + 8];
        if size < 8 || pos + size > data.len() {
            break;
        }
        let payload = &data[pos + 8..pos + size];
        match tag {
            b"wkel" if payload.len() >= 4 => {
                let kelvin = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                if (1500..=50000).contains(&kelvin) {
                    meta.white_balance_kelvin = Some(kelvin as f32);
                }
            }
            b"wtin" if payload.len() >= 2 => {
                let tint = i16::from_be_bytes([payload[0], payload[1]]);
                if (-150..=150).contains(&tint) {
                    meta.white_balance_tint = Some(f32::from(tint));
                }
            }
            b"isoe" => {
                let iso = match *payload {
                    [hi, lo] => u32::from(u16::from_be_bytes([hi, lo])),
                    [a, b, c, d] => u32::from_be_bytes([a, b, c, d]),
                    _ => 0,
                };
                if iso > 0 {
                    meta.iso = Some(iso);
                }
            }
            b"expo" if payload.len() >= 4 => {
                let val = f32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                if val.is_finite() && (-12.0..=12.0).contains(&val) {
                    meta.exposure = Some(val);
                }
            }
            _ => {}
        }
        pos += size;
    }
}

struct AtomIter<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> AtomIter<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
}

impl<'a> Iterator for AtomIter<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos + 8 > self.data.len() {
            return None;
        }
        let raw_size = u32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        let tag = [
            self.data[self.pos + 4],
            self.data[self.pos + 5],
            self.data[self.pos + 6],
            self.data[self.pos + 7],
        ];
        let (size, hdr) = match raw_size {
            0 => (self.data.len() - self.pos, 8),
            1 => {
                if self.pos + 16 > self.data.len() {
                    return None;
                }
                let ext = u64::from_be_bytes([
                    self.data[self.pos + 8],
                    self.data[self.pos + 9],
                    self.data[self.pos + 10],
                    self.data[self.pos + 11],
                    self.data[self.pos + 12],
                    self.data[self.pos + 13],
                    self.data[self.pos + 14],
                    self.data[self.pos + 15],
                ]);
                (usize::try_from(ext).ok()?, 16)
            }
            n => (n as usize, 8),
        };
        if size < hdr || self.pos + size > self.data.len() {
            return None;
        }
        let payload = &self.data[self.pos + hdr..self.pos + size];
        self.pos += size;
        Some((tag, payload))
    }
}

fn parse_moov(moov: &[u8]) -> Result<ClipIndex, &'static str> {
    let mut video_track = None;
    let mut metadata = ClipMetadata::default();

    for (tag, payload) in AtomIter::new(moov) {
        match &tag {
            b"trak" if video_track.is_none() => {
                if let Some(track) = parse_video_trak(payload)? {
                    video_track = Some(track);
                }
            }
            b"meta" => {
                parse_meta_box(payload, &mut metadata);
            }
            _ => {}
        }
    }

    let mut index = video_track.ok_or("No Blackmagic RAW video track found in container")?;
    index.metadata = metadata;
    Ok(index)
}

fn parse_video_trak(trak: &[u8]) -> Result<Option<ClipIndex>, &'static str> {
    let Some((_, mdia)) = AtomIter::new(trak).find(|(t, _)| t == b"mdia") else {
        return Ok(None);
    };

    let mut timescale = 0_u32;
    let mut duration_ticks = 0_u64;
    let mut is_video = false;
    let mut minf = None;

    for (tag, payload) in AtomIter::new(mdia) {
        match &tag {
            b"mdhd" if payload.len() >= 24 => {
                let version = payload[0];
                if version == 0 {
                    timescale =
                        u32::from_be_bytes([payload[12], payload[13], payload[14], payload[15]]);
                    duration_ticks = u64::from(u32::from_be_bytes([
                        payload[16],
                        payload[17],
                        payload[18],
                        payload[19],
                    ]));
                } else if version == 1 && payload.len() >= 32 {
                    timescale =
                        u32::from_be_bytes([payload[20], payload[21], payload[22], payload[23]]);
                    duration_ticks = u64::from_be_bytes([
                        payload[24],
                        payload[25],
                        payload[26],
                        payload[27],
                        payload[28],
                        payload[29],
                        payload[30],
                        payload[31],
                    ]);
                }
            }
            b"hdlr" if payload.len() >= 12 => {
                is_video = &payload[8..12] == b"vide";
            }
            b"minf" => minf = Some(payload),
            _ => {}
        }
    }

    if !is_video {
        return Ok(None);
    }
    let Some(minf) = minf else {
        return Ok(None);
    };
    let Some((_, stbl)) = AtomIter::new(minf).find(|(t, _)| t == b"stbl") else {
        return Ok(None);
    };

    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut fourcc = [0_u8; 4];
    let mut sample_sizes = Vec::new();
    let mut chunk_offsets = Vec::new();
    let mut stsc: Vec<(u32, u32)> = Vec::new();
    let mut frame_duration_ticks = 0_u32;
    let mut stts_total_ticks = 0_u64;

    for (tag, payload) in AtomIter::new(stbl) {
        match &tag {
            b"stsd" if payload.len() >= 48 => {
                let entry_count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                if entry_count >= 1 {
                    fourcc = [payload[12], payload[13], payload[14], payload[15]];
                    width = u32::from(u16::from_be_bytes([payload[40], payload[41]]));
                    height = u32::from(u16::from_be_bytes([payload[42], payload[43]]));
                }
            }
            b"stsz" if payload.len() >= 12 => {
                let uniform = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                let count =
                    u32::from_be_bytes([payload[8], payload[9], payload[10], payload[11]]) as usize;
                if uniform != 0 {
                    sample_sizes = vec![uniform; count];
                } else {
                    if payload.len() < 12 + count * 4 {
                        return Err("Truncated stsz table");
                    }
                    sample_sizes = (0..count)
                        .map(|i| {
                            let o = 12 + i * 4;
                            u32::from_be_bytes([
                                payload[o],
                                payload[o + 1],
                                payload[o + 2],
                                payload[o + 3],
                            ])
                        })
                        .collect();
                }
            }
            b"stco" if payload.len() >= 8 => {
                let count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                if payload.len() < 8 + count * 4 {
                    return Err("Truncated stco table");
                }
                chunk_offsets = (0..count)
                    .map(|i| {
                        let o = 8 + i * 4;
                        u64::from(u32::from_be_bytes([
                            payload[o],
                            payload[o + 1],
                            payload[o + 2],
                            payload[o + 3],
                        ]))
                    })
                    .collect();
            }
            b"co64" if payload.len() >= 8 => {
                let count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                if payload.len() < 8 + count * 8 {
                    return Err("Truncated co64 table");
                }
                chunk_offsets = (0..count)
                    .map(|i| {
                        let o = 8 + i * 8;
                        u64::from_be_bytes([
                            payload[o],
                            payload[o + 1],
                            payload[o + 2],
                            payload[o + 3],
                            payload[o + 4],
                            payload[o + 5],
                            payload[o + 6],
                            payload[o + 7],
                        ])
                    })
                    .collect();
            }
            b"stsc" if payload.len() >= 8 => {
                let count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                if payload.len() < 8 + count * 12 {
                    return Err("Truncated stsc table");
                }
                for i in 0..count {
                    let o = 8 + i * 12;
                    let first_chunk = u32::from_be_bytes([
                        payload[o],
                        payload[o + 1],
                        payload[o + 2],
                        payload[o + 3],
                    ]);
                    let samples_per_chunk = u32::from_be_bytes([
                        payload[o + 4],
                        payload[o + 5],
                        payload[o + 6],
                        payload[o + 7],
                    ]);
                    stsc.push((first_chunk, samples_per_chunk));
                }
            }
            b"stts" if payload.len() >= 8 => {
                let count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                for i in 0..count {
                    let o = 8 + i * 8;
                    if o + 8 > payload.len() {
                        break;
                    }
                    let sample_count = u32::from_be_bytes([
                        payload[o],
                        payload[o + 1],
                        payload[o + 2],
                        payload[o + 3],
                    ]);
                    let delta = u32::from_be_bytes([
                        payload[o + 4],
                        payload[o + 5],
                        payload[o + 6],
                        payload[o + 7],
                    ]);
                    if frame_duration_ticks == 0 && delta > 0 {
                        frame_duration_ticks = delta;
                    }
                    stts_total_ticks =
                        stts_total_ticks.saturating_add(u64::from(sample_count) * u64::from(delta));
                }
            }
            _ => {}
        }
    }

    if !is_braw_fourcc(fourcc) {
        return Ok(None);
    }
    if width == 0 || height == 0 || sample_sizes.is_empty() || chunk_offsets.is_empty() {
        return Err("Incomplete BRAW sample table");
    }

    let mut frames = Vec::with_capacity(sample_sizes.len());
    let mut sample_idx = 0_usize;
    let total_chunks = chunk_offsets.len();

    if stsc.is_empty() {
        for (&offset, &size) in chunk_offsets.iter().zip(&sample_sizes) {
            frames.push(FrameLocation { offset, size });
        }
    } else {
        for (entry_idx, &(first_chunk, samples_per_chunk)) in stsc.iter().enumerate() {
            let end_chunk = stsc
                .get(entry_idx + 1)
                .map(|&(next_first, _)| next_first.saturating_sub(1) as usize)
                .unwrap_or(total_chunks)
                .min(total_chunks);
            let start_chunk = (first_chunk.saturating_sub(1) as usize).min(end_chunk);
            for chunk_offset in &chunk_offsets[start_chunk..end_chunk] {
                let mut offset = *chunk_offset;
                for _ in 0..samples_per_chunk {
                    if sample_idx >= sample_sizes.len() {
                        break;
                    }
                    let size = sample_sizes[sample_idx];
                    frames.push(FrameLocation { offset, size });
                    offset = offset.saturating_add(u64::from(size));
                    sample_idx += 1;
                }
            }
        }
    }

    if frames.is_empty() {
        return Err("BRAW container contains no video frames");
    }
    if duration_ticks == 0 {
        duration_ticks = stts_total_ticks;
    }

    Ok(Some(ClipIndex {
        width,
        height,
        fourcc,
        timescale: timescale.max(1),
        frame_duration_ticks: frame_duration_ticks.max(1),
        duration_ticks,
        frames,
        metadata: ClipMetadata::default(),
    }))
}

fn parse_meta_box(meta: &[u8], out: &mut ClipMetadata) {
    // QuickTime `meta` boxes have no version/flags header when children start directly
    // with `hdlr`/`keys`/`ilst`, whereas ISO BMFF `meta` boxes start with 4 zero bytes.
    let body = if meta.len() >= 12 && (&meta[4..8] == b"hdlr" || &meta[4..8] == b"keys") {
        meta
    } else if meta.len() >= 16 && (&meta[8..12] == b"hdlr" || &meta[8..12] == b"keys") {
        &meta[4..]
    } else {
        return;
    };

    let mut keys = Vec::new();
    let mut ilst = None;
    for (tag, payload) in AtomIter::new(body) {
        match &tag {
            b"keys" if payload.len() >= 8 => {
                let count =
                    u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                let mut p = 8;
                for _ in 0..count {
                    if p + 8 > payload.len() {
                        break;
                    }
                    let ksz = u32::from_be_bytes([
                        payload[p],
                        payload[p + 1],
                        payload[p + 2],
                        payload[p + 3],
                    ]) as usize;
                    if ksz < 8 || p + ksz > payload.len() {
                        break;
                    }
                    let name = String::from_utf8_lossy(&payload[p + 8..p + ksz]).into_owned();
                    keys.push(name);
                    p += ksz;
                }
            }
            b"ilst" => ilst = Some(payload),
            _ => {}
        }
    }

    let Some(ilst) = ilst else {
        return;
    };
    let mut raw_lut_size: Option<u32> = None;
    let mut raw_lut_title: Option<String> = None;
    let mut raw_lut_data: Option<&[u8]> = None;
    let mut text_lut: Option<CubeLut> = None;

    for (tag, payload) in AtomIter::new(ilst) {
        let index = u32::from_be_bytes(tag);
        let Some(key) = index.checked_sub(1).and_then(|i| keys.get(i as usize)) else {
            continue;
        };
        let Some((_, data_atom)) = AtomIter::new(payload).find(|(t, _)| t == b"data") else {
            continue;
        };
        if data_atom.len() < 8 {
            continue;
        }
        let dtype = u32::from_be_bytes([data_atom[0], data_atom[1], data_atom[2], data_atom[3]]);
        let val = &data_atom[8..];
        match key.as_str() {
            "camera_type" => out.camera_type = decode_meta_string(dtype, val),
            "viewing_gamma" => out.viewing_gamma = decode_meta_string(dtype, val),
            "viewing_gamut" => out.viewing_gamut = decode_meta_string(dtype, val),
            "viewing_bmdgen" => out.viewing_bmdgen = decode_meta_u32(dtype, val),
            "crop_origin" => out.crop_origin = decode_meta_u32_pair(dtype, val),
            "crop_size" => out.crop_size = decode_meta_u32_pair(dtype, val),
            "white_balance_kelvin" => out.white_balance_kelvin = decode_meta_f32(dtype, val),
            "white_balance_tint" => out.white_balance_tint = decode_meta_f32(dtype, val),
            "iso" => out.iso = decode_meta_u32(dtype, val),
            "exposure" => out.exposure = decode_meta_f32(dtype, val),
            "tone_curve_contrast" => {
                if let Some(v) = decode_meta_f32(dtype, val) {
                    out.tone_curve.contrast = v;
                }
            }
            "tone_curve_saturation" => {
                if let Some(v) = decode_meta_f32(dtype, val) {
                    out.tone_curve.saturation = v;
                }
            }
            "tone_curve_midpoint" => {
                if let Some(v) = decode_meta_f32(dtype, val) {
                    out.tone_curve.midpoint = v;
                }
            }
            "tone_curve_highlights" => {
                if let Some(v) = decode_meta_f32(dtype, val) {
                    out.tone_curve.highlights = v;
                }
            }
            "tone_curve_shadows" => {
                if let Some(v) = decode_meta_f32(dtype, val) {
                    out.tone_curve.shadows = v;
                }
            }
            "tone_curve_video_black_level" => {
                if let Some(v) = decode_meta_u32(dtype, val) {
                    out.tone_curve.video_black_level = v != 0;
                }
            }
            "post_3dlut_mode" => out.post_3dlut_mode = decode_meta_string(dtype, val),
            "post_3dlut_embedded_size" => raw_lut_size = decode_meta_u32(dtype, val),
            "post_3dlut_embedded_name" => {
                if let Some(name) = decode_meta_string(dtype, val) {
                    raw_lut_title = Some(name);
                }
            }
            "post_3dlut_embedded_title" if raw_lut_title.is_none() => {
                raw_lut_title = decode_meta_string(dtype, val);
            }
            "post_3dlut_embedded_data" if dtype == 22 || dtype == 0 => {
                raw_lut_data = Some(val);
            }
            "post_3dlut_embedded" => {
                if let Some(text) = decode_meta_string(dtype, val)
                    && let Ok(lut) = CubeLut::parse(&text)
                {
                    text_lut = Some(lut);
                }
            }
            _ => {}
        }
    }

    out.embedded_lut = raw_lut_size
        .zip(raw_lut_data)
        .and_then(|(size, raw)| CubeLut::from_b_fastest_f32(size, raw_lut_title, raw).ok())
        .or(text_lut);
}

fn decode_meta_u32_pair(dtype: u32, val: &[u8]) -> Option<[u32; 2]> {
    if (dtype == 71 || dtype == 23) && val.len() == 8 {
        let a = f32::from_be_bytes([val[0], val[1], val[2], val[3]]);
        let b = f32::from_be_bytes([val[4], val[5], val[6], val[7]]);
        if a.is_finite() && b.is_finite() && a >= 0.0 && b >= 0.0 {
            return Some([a.round() as u32, b.round() as u32]);
        }
    }
    None
}

fn decode_meta_string(dtype: u32, val: &[u8]) -> Option<String> {
    if dtype == 1 || dtype == 0 {
        let s = String::from_utf8_lossy(val)
            .trim_end_matches('\0')
            .to_owned();
        (!s.is_empty()).then_some(s)
    } else {
        None
    }
}

fn decode_meta_u32(dtype: u32, val: &[u8]) -> Option<u32> {
    match (dtype, val.len()) {
        (21 | 22 | 65 | 66 | 67 | 75 | 76 | 77, 1) => Some(u32::from(val[0])),
        (21 | 22 | 65 | 66 | 67 | 75 | 76 | 77, 2) => {
            Some(u32::from(u16::from_be_bytes([val[0], val[1]])))
        }
        (21 | 22 | 65 | 66 | 67 | 75 | 76 | 77, 4) => {
            Some(u32::from_be_bytes([val[0], val[1], val[2], val[3]]))
        }
        (1, _) => std::str::from_utf8(val).ok()?.trim().parse().ok(),
        _ => None,
    }
}

fn decode_meta_f32(dtype: u32, val: &[u8]) -> Option<f32> {
    let v = match (dtype, val.len()) {
        (23, 4) => f32::from_be_bytes([val[0], val[1], val[2], val[3]]),
        (24, 8) => f64::from_be_bytes([
            val[0], val[1], val[2], val[3], val[4], val[5], val[6], val[7],
        ]) as f32,
        (21, 2) => f32::from(i16::from_be_bytes([val[0], val[1]])),
        (21, 4) => i32::from_be_bytes([val[0], val[1], val[2], val[3]]) as f32,
        (22, 2) => f32::from(u16::from_be_bytes([val[0], val[1]])),
        (22, 4) => u32::from_be_bytes([val[0], val[1], val[2], val[3]]) as f32,
        (1, _) => std::str::from_utf8(val).ok()?.trim().parse().ok()?,
        _ => return None,
    };
    v.is_finite().then_some(v)
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}
