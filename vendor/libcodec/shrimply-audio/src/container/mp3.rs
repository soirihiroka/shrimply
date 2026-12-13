// SPDX-License-Identifier: LGPL-3.0-or-later

//! Raw MP3 (MPEG-1/2/2.5 Layer III) container parser with Xing/Info/VBRI and exact frame indexing.

use crate::container::{AudioStreamInfo, CodecConfig, CodecId, Error, Result, TrackIndex};
use crate::index::{PacketEntry, PacketIndex};
use crate::source::MediaSource;

/// Decoded MPEG audio frame header fields needed for framing and Layer III decode.
#[derive(Clone, Copy, Debug)]
pub struct Mp3FrameHeader {
    /// 0 = MPEG-2.5, 2 = MPEG-2, 3 = MPEG-1
    pub version: u8,
    pub protection_absent: bool,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub sample_rate_idx: usize,
    pub padding: bool,
    /// 0 = Stereo, 1 = JointStereo, 2 = DualChannel, 3 = Mono
    pub mode: u8,
    pub mode_ext: u8,
    pub channels: u16,
    pub samples_per_frame: u32,
    pub frame_size: usize,
    pub side_info_len: usize,
}

const BITRATE_MPEG1_L3: [u32; 16] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
];
const BITRATE_MPEG2_L3: [u32; 16] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
];
const SAMPLE_RATES: [[u32; 3]; 4] = [
    [11_025, 12_000, 8_000],  // MPEG-2.5 (version == 0)
    [0, 0, 0],                // reserved
    [22_050, 24_000, 16_000], // MPEG-2 (version == 2)
    [44_100, 48_000, 32_000], // MPEG-1 (version == 3)
];

#[inline]
pub fn parse_mp3_header(hdr: [u8; 4]) -> Option<Mp3FrameHeader> {
    if hdr[0] != 0xFF || (hdr[1] & 0xE0) != 0xE0 {
        return None;
    }
    let version = (hdr[1] >> 3) & 0x03;
    let layer = (hdr[1] >> 1) & 0x03;
    if version == 1 || layer != 1 {
        // Layer III only (layer == 0b01).
        return None;
    }
    let protection_absent = (hdr[1] & 1) != 0;
    let br_idx = (hdr[2] >> 4) as usize;
    let sr_idx = ((hdr[2] >> 2) & 0x03) as usize;
    if br_idx == 0 || br_idx == 15 || sr_idx == 3 {
        return None;
    }
    let bitrate_kbps = if version == 3 {
        BITRATE_MPEG1_L3[br_idx]
    } else {
        BITRATE_MPEG2_L3[br_idx]
    };
    let sample_rate = SAMPLE_RATES[version as usize][sr_idx];
    let padding = ((hdr[2] >> 1) & 1) != 0;
    let mode = hdr[3] >> 6;
    let mode_ext = (hdr[3] >> 4) & 0x03;
    let channels = if mode == 3 { 1 } else { 2 };
    let samples_per_frame = if version == 3 { 1152 } else { 576 };
    let coeff = if version == 3 { 144_000 } else { 72_000 };
    let frame_size = ((coeff * bitrate_kbps) / sample_rate) as usize + usize::from(padding);
    let side_info_len = match (version == 3, channels == 1) {
        (true, true) => 17,
        (true, false) => 32,
        (false, true) => 9,
        (false, false) => 17,
    };
    if frame_size < 4 + side_info_len {
        return None;
    }
    Some(Mp3FrameHeader {
        version,
        protection_absent,
        bitrate_kbps,
        sample_rate,
        sample_rate_idx: sr_idx,
        padding,
        mode,
        mode_ext,
        channels,
        samples_per_frame,
        frame_size,
        side_info_len,
    })
}

pub fn looks_like_mp3_at(source: &mut MediaSource, offset: u64) -> Result<bool> {
    let total_len = source.len();
    let scan_len = (total_len.saturating_sub(offset)).min(4096) as usize;
    if scan_len < 4 {
        return Ok(false);
    }
    let buf = source.slice_at(offset, scan_len)?;
    for i in 0..scan_len.saturating_sub(4) {
        if buf[i] == 0xFF
            && (buf[i + 1] & 0xE0) == 0xE0
            && let Some(h) = parse_mp3_header([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]])
        {
            let next = i + h.frame_size;
            if next + 4 <= scan_len
                && parse_mp3_header([buf[next], buf[next + 1], buf[next + 2], buf[next + 3]])
                    .is_some()
            {
                return Ok(true);
            }
            if offset + next as u64 >= total_len {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Parse optional Xing/Info/LAME header inside the first MP3 frame.
/// Returns `Some((encoder_delay, end_padding))` when the frame is a metadata-only Xing/Info/VBRI frame.
fn parse_xing_or_vbri(frame: &[u8], hdr: &Mp3FrameHeader) -> Option<(u32, u32)> {
    let crc = if hdr.protection_absent { 0 } else { 2 };
    let xing_off = 4 + crc + hdr.side_info_len;
    if xing_off + 8 <= frame.len()
        && (&frame[xing_off..xing_off + 4] == b"Xing" || &frame[xing_off..xing_off + 4] == b"Info")
    {
        let flags = u32::from_be_bytes(frame[xing_off + 4..xing_off + 8].try_into().unwrap());
        let mut cursor = xing_off + 8;
        if (flags & 1) != 0 {
            cursor += 4; // frames
        }
        if (flags & 2) != 0 {
            cursor += 4; // bytes
        }
        if (flags & 4) != 0 {
            cursor += 100; // TOC
        }
        if (flags & 8) != 0 {
            cursor += 4; // quality
        }
        // LAME info tag begins at `cursor` if present: 9-byte encoder string, then delay/padding at +21..+24.
        let mut delay = 0u32;
        let mut padding = 0u32;
        if cursor + 24 <= frame.len()
            && matches!(
                &frame[cursor..cursor + 4],
                b"LAME" | b"Lavc" | b"Lavf" | b"GOGO"
            )
        {
            let b0 = frame[cursor + 21] as u32;
            let b1 = frame[cursor + 22] as u32;
            let b2 = frame[cursor + 23] as u32;
            delay = (b0 << 4) | (b1 >> 4);
            padding = ((b1 & 0x0F) << 8) | b2;
        }
        return Some((delay, padding));
    }

    // VBRI header sits at fixed offset 36 after frame start.
    if frame.len() >= 40 && &frame[36..40] == b"VBRI" {
        return Some((0, 0));
    }
    None
}

pub fn parse(source: &mut MediaSource, start: u64) -> Result<TrackIndex> {
    // Strip trailing ID3v1 tag (128 bytes starting with "TAG") if present.
    let mut end = source.len();
    if end >= start + 128 {
        let mut tag = [0u8; 3];
        source.read_exact_at(end - 128, &mut tag)?;
        if &tag == b"TAG" {
            end -= 128;
        }
    }

    // Find first valid MP3 frame sync (confirming with the following frame when available).
    let mut pos = start;
    let first_hdr = loop {
        if pos + 4 > end {
            return Err(Error::InvalidData("no MP3 frame sync found".into()));
        }
        let scan_len = (end - pos).min(8192) as usize;
        let buf = source.slice_at(pos, scan_len)?;
        let mut found = None;
        for i in 0..scan_len.saturating_sub(3) {
            if buf[i] == 0xFF
                && (buf[i + 1] & 0xE0) == 0xE0
                && let Some(h) = parse_mp3_header([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]])
            {
                let next = i + h.frame_size;
                let ok = if next + 4 <= scan_len {
                    parse_mp3_header([buf[next], buf[next + 1], buf[next + 2], buf[next + 3]])
                        .is_some()
                } else {
                    pos + next as u64 <= end
                };
                if ok {
                    found = Some((pos + i as u64, h));
                    break;
                }
            }
        }
        if let Some((fpos, h)) = found {
            pos = fpos;
            break h;
        }
        pos += scan_len.saturating_sub(3).max(1) as u64;
    };

    let mut entries =
        Vec::with_capacity(((end - pos) / first_hdr.frame_size.max(1) as u64) as usize + 4);
    let mut sample_rate = first_hdr.sample_rate;
    let mut channels = first_hdr.channels;
    let mut encoder_delay = 0u32;
    let mut end_padding = 0u32;
    let mut sample_pos = 0u64;
    let mut checked_xing = false;

    // Fast direct jump from frame header to next frame header.
    if let Some(bytes) = source.as_slice() {
        let mut p = pos as usize;
        let limit = end as usize;
        while p + 4 <= limit {
            if let Some(h) = parse_mp3_header([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]])
                && p + h.frame_size <= limit
            {
                if !checked_xing {
                    checked_xing = true;
                    if let Some((delay, pad)) = parse_xing_or_vbri(&bytes[p..p + h.frame_size], &h)
                    {
                        // Standard MP3 decoder delay (528 samples for Layer III synthesis filterbank + IMDCT)
                        // is added to LAME's reported encoder delay (matching FFmpeg's `av_packet_side_data` skip_samples).
                        if delay > 0 || pad > 0 {
                            encoder_delay = delay + 529;
                            end_padding = pad.saturating_sub(529);
                        }
                        p += h.frame_size;
                        continue;
                    }
                }
                if entries.is_empty() {
                    sample_rate = h.sample_rate;
                    channels = h.channels;
                }
                entries.push(PacketEntry {
                    offset: p as u64,
                    len: h.frame_size as u32,
                    sample_start: sample_pos,
                    sample_count: h.samples_per_frame,
                });
                sample_pos += h.samples_per_frame as u64;
                p += h.frame_size;
            } else {
                p += 1;
            }
        }
    } else {
        while pos + 4 <= end {
            let mut hbuf = [0u8; 4];
            source.read_exact_at(pos, &mut hbuf)?;
            if let Some(h) = parse_mp3_header(hbuf)
                && pos + h.frame_size as u64 <= end
            {
                if !checked_xing {
                    checked_xing = true;
                    let frame = source.slice_at(pos, h.frame_size)?;
                    if let Some((delay, pad)) = parse_xing_or_vbri(frame, &h) {
                        if delay > 0 || pad > 0 {
                            encoder_delay = delay + 529;
                            end_padding = pad.saturating_sub(529);
                        }
                        pos += h.frame_size as u64;
                        continue;
                    }
                }
                if entries.is_empty() {
                    sample_rate = h.sample_rate;
                    channels = h.channels;
                }
                entries.push(PacketEntry {
                    offset: pos,
                    len: h.frame_size as u32,
                    sample_start: sample_pos,
                    sample_count: h.samples_per_frame,
                });
                sample_pos += h.samples_per_frame as u64;
                pos += h.frame_size as u64;
            } else {
                pos += 1;
            }
        }
    }

    if entries.is_empty() {
        return Err(Error::InvalidData(
            "MP3 stream contains no audio frames".into(),
        ));
    }
    let total_samples = sample_pos
        .saturating_sub(encoder_delay as u64)
        .saturating_sub(end_padding as u64);

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::Mp3,
            sample_rate,
            channels,
            total_samples,
        },
        config: CodecConfig::None,
        index: PacketIndex::Packets {
            entries,
            side_data: Vec::new(),
            total_samples,
            encoder_delay,
        },
    })
}
