// SPDX-License-Identifier: LGPL-3.0-or-later

//! Native FLAC container parser and fast exact frame indexer (0-preroll random seek).

use crate::container::{AudioStreamInfo, CodecConfig, CodecId, Error, Result, TrackIndex};
use crate::index::{PacketEntry, PacketIndex};
use crate::source::MediaSource;

/// CRC-8 table (`x^8 + x^2 + x + 1`, poly = 0x07) for FLAC frame header validation.
const CRC8_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u8;
        let mut bit = 0;
        while bit < 8 {
            crc = if (crc & 0x80) != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

#[inline(always)]
pub fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c = CRC8_TABLE[(c ^ b) as usize];
    }
    c
}

/// CRC-16 table (`x^16 + x^15 + x^2 + 1`, poly = 0x8005) for optional frame-end verification.
const CRC16_TABLE: [u16; 256] = {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            crc = if (crc & 0x8000) != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

#[inline]
pub fn crc16(data: &[u8]) -> u16 {
    let mut c = 0u16;
    for &b in data {
        c = (c << 8) ^ CRC16_TABLE[((c >> 8) as u8 ^ b) as usize];
    }
    c
}

/// Decode a FLAC UTF-8 coded integer (`1..=7` bytes). Returns `(value, bytes_consumed)`.
#[inline]
pub fn read_utf8_u64(data: &[u8]) -> Option<(u64, usize)> {
    let first = *data.first()?;
    if first < 0x80 {
        return Some((first as u64, 1));
    }
    let ones = (!first).leading_zeros() as usize;
    if !(2..=7).contains(&ones) || data.len() < ones {
        return None;
    }
    let mask = if ones == 7 {
        0
    } else {
        (1u8 << (7 - ones)) - 1
    };
    let mut val = (first & mask) as u64;
    for &b in &data[1..ones] {
        if (b & 0xC0) != 0x80 {
            return None;
        }
        val = (val << 6) | ((b & 0x3F) as u64);
    }
    Some((val, ones))
}

#[derive(Clone, Copy, Debug)]
pub struct FlacStreamInfo {
    pub min_block_size: u16,
    pub max_block_size: u16,
    pub min_frame_size: u32,
    pub max_frame_size: u32,
    pub sample_rate: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub total_samples: u64,
}

pub fn parse_streaminfo_bytes(b: &[u8]) -> Result<FlacStreamInfo> {
    if b.len() < 34 {
        return Err(Error::InvalidData("FLAC STREAMINFO too short".into()));
    }
    let min_block_size = u16::from_be_bytes([b[0], b[1]]);
    let max_block_size = u16::from_be_bytes([b[2], b[3]]);
    let min_frame_size = ((b[4] as u32) << 16) | ((b[5] as u32) << 8) | (b[6] as u32);
    let max_frame_size = ((b[7] as u32) << 16) | ((b[8] as u32) << 8) | (b[9] as u32);
    let packed = u64::from_be_bytes([b[10], b[11], b[12], b[13], b[14], b[15], b[16], b[17]]);
    let sample_rate = ((packed >> 44) & 0xF_FFFF) as u32;
    let channels = (((packed >> 41) & 0x7) as u8) + 1;
    let bits_per_sample = (((packed >> 36) & 0x1F) as u8) + 1;
    let total_samples = packed & 0xF_FFFF_FFFF;
    if sample_rate == 0 || min_block_size < 16 || max_block_size < min_block_size {
        return Err(Error::InvalidData("invalid FLAC STREAMINFO".into()));
    }
    Ok(FlacStreamInfo {
        min_block_size,
        max_block_size,
        min_frame_size,
        max_frame_size,
        sample_rate,
        channels,
        bits_per_sample,
        total_samples,
    })
}

pub fn parse(source: &mut MediaSource) -> Result<TrackIndex> {
    parse_at(source, 0)
}

pub fn parse_at(source: &mut MediaSource, start: u64) -> Result<TrackIndex> {
    let total_len = source.len();
    if start + 4 > total_len {
        return Err(Error::InvalidData("truncated FLAC".into()));
    }
    let mut magic = [0u8; 4];
    source.read_exact_at(start, &mut magic)?;
    if &magic != b"fLaC" {
        return Err(Error::InvalidData("missing fLaC magic".into()));
    }

    let mut pos = start + 4;
    let mut streaminfo: Option<FlacStreamInfo> = None;

    loop {
        if pos + 4 > total_len {
            return Err(Error::InvalidData("truncated FLAC metadata header".into()));
        }
        let mut bh = [0u8; 4];
        source.read_exact_at(pos, &mut bh)?;
        let is_last = (bh[0] & 0x80) != 0;
        let block_type = bh[0] & 0x7F;
        let block_len = ((bh[1] as u64) << 16) | ((bh[2] as u64) << 8) | (bh[3] as u64);
        pos += 4;
        if pos + block_len > total_len {
            return Err(Error::InvalidData("truncated FLAC metadata block".into()));
        }
        if block_type == 0 {
            let mut si = [0u8; 34];
            if block_len < 34 {
                return Err(Error::InvalidData("short STREAMINFO".into()));
            }
            source.read_exact_at(pos, &mut si)?;
            streaminfo = Some(parse_streaminfo_bytes(&si)?);
        }
        pos += block_len;
        if is_last {
            break;
        }
    }

    let si = streaminfo.ok_or_else(|| Error::InvalidData("FLAC missing STREAMINFO".into()))?;
    let frames_start = pos;
    // Fast header+CRC-8+sequence scan when `STREAMINFO.total_samples` is known;
    // verify CRC-16 upfront for streamed FLAC (`total_samples == 0`) or on sample-count mismatch.
    let initial_crc16 = si.total_samples == 0;
    let mut entries = index_flac_frames(source, frames_start, total_len, &si, initial_crc16)?;
    let mut indexed_samples = entries
        .last()
        .map_or(0, |e| e.sample_start + e.sample_count as u64);
    if !initial_crc16 && indexed_samples != si.total_samples {
        entries = index_flac_frames(source, frames_start, total_len, &si, true)?;
        indexed_samples = entries
            .last()
            .map_or(0, |e| e.sample_start + e.sample_count as u64);
    }
    let total_samples = if si.total_samples > 0 {
        si.total_samples
    } else {
        indexed_samples
    };

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::Flac,
            sample_rate: si.sample_rate,
            channels: si.channels as u16,
            total_samples,
        },
        config: CodecConfig::FlacStreamInfo {
            min_block_size: si.min_block_size,
            max_block_size: si.max_block_size,
            sample_rate: si.sample_rate,
            channels: si.channels,
            bits_per_sample: si.bits_per_sample,
        },
        index: PacketIndex::Packets {
            entries,
            side_data: Vec::new(),
            total_samples,
            encoder_delay: 0,
        },
    })
}

/// Candidate FLAC frame header parsed during fast scanning.
struct FrameHeaderProbe {
    variable_blocksize: bool,
    block_size: u32,
    frame_or_sample: u64,
}

#[inline]
fn probe_flac_header(buf: &[u8], si: &FlacStreamInfo) -> Option<FrameHeaderProbe> {
    if buf.len() < 6 {
        return None;
    }
    if buf[0] != 0xFF || (buf[1] & 0xFE) != 0xF8 {
        return None;
    }
    let variable_blocksize = (buf[1] & 1) != 0;
    let bs_code = buf[2] >> 4;
    let sr_code = buf[2] & 0x0F;
    let ch_code = buf[3] >> 4;
    let ss_code = (buf[3] >> 1) & 0x07;
    if (buf[3] & 1) != 0 || bs_code == 0 || sr_code == 15 || ss_code == 3 || ss_code == 7 {
        return None;
    }

    // Channel count must match STREAMINFO.
    let channels = match ch_code {
        0..=7 => ch_code + 1,
        8..=10 => 2,
        _ => return None,
    };
    if channels != si.channels {
        return None;
    }

    // Sample size must match STREAMINFO (or 0 = from STREAMINFO).
    let bps = match ss_code {
        0 => si.bits_per_sample,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        _ => return None,
    };
    if bps != si.bits_per_sample {
        return None;
    }

    let (frame_or_sample, utf8_len) = read_utf8_u64(&buf[4..])?;
    let mut idx = 4 + utf8_len;

    let block_size = match bs_code {
        1 => 192,
        2..=5 => 576u32 << (bs_code - 2),
        6 => {
            if idx >= buf.len() {
                return None;
            }
            let v = buf[idx] as u32 + 1;
            idx += 1;
            v
        }
        7 => {
            if idx + 1 >= buf.len() {
                return None;
            }
            let v = u16::from_be_bytes([buf[idx], buf[idx + 1]]) as u32 + 1;
            idx += 2;
            v
        }
        8..=15 => 256u32 << (bs_code - 8),
        _ => return None,
    };
    if block_size > si.max_block_size as u32 {
        return None;
    }

    let sample_rate = match sr_code {
        0 => si.sample_rate,
        1 => 88_200,
        2 => 176_400,
        3 => 192_000,
        4 => 8_000,
        5 => 16_000,
        6 => 22_050,
        7 => 24_000,
        8 => 32_000,
        9 => 44_100,
        10 => 48_000,
        11 => 96_000,
        12 => {
            if idx >= buf.len() {
                return None;
            }
            let v = (buf[idx] as u32) * 1000;
            idx += 1;
            v
        }
        13 => {
            if idx + 1 >= buf.len() {
                return None;
            }
            let v = u16::from_be_bytes([buf[idx], buf[idx + 1]]) as u32;
            idx += 2;
            v
        }
        14 => {
            if idx + 1 >= buf.len() {
                return None;
            }
            let v = (u16::from_be_bytes([buf[idx], buf[idx + 1]]) as u32) * 10;
            idx += 2;
            v
        }
        _ => return None,
    };
    if sample_rate != si.sample_rate {
        return None;
    }
    if idx >= buf.len() {
        return None;
    }
    if crc8(&buf[..idx]) != buf[idx] {
        return None;
    }
    Some(FrameHeaderProbe {
        variable_blocksize,
        block_size,
        frame_or_sample,
    })
}

fn index_flac_frames(
    source: &mut MediaSource,
    start: u64,
    end: u64,
    si: &FlacStreamInfo,
    verify_crc16: bool,
) -> Result<Vec<PacketEntry>> {
    let Some(bytes) = source.as_slice() else {
        return index_flac_frames_streamed(source, start, end, si, verify_crc16);
    };
    let data = &bytes[start as usize..end as usize];
    let mut entries = Vec::with_capacity(if si.total_samples > 0 && si.min_block_size > 0 {
        (si.total_samples / si.min_block_size as u64) as usize + 2
    } else {
        1024
    });

    let first = probe_flac_header(data, si)
        .ok_or_else(|| Error::InvalidData("FLAC missing initial frame sync".into()))?;
    let fixed_block = !first.variable_blocksize;
    let fixed_size = si.min_block_size as u64;
    let min_step = (si.min_frame_size as usize).max(12);

    entries.push(PacketEntry {
        offset: start,
        len: 0,
        sample_start: if fixed_block {
            first.frame_or_sample * fixed_size
        } else {
            first.frame_or_sample
        },
        sample_count: first.block_size,
    });

    let mut expected_frame_idx = first.frame_or_sample + 1;
    let mut expected_sample = entries[0].sample_start + first.block_size as u64;
    let mut prev_pos = 0usize;
    let mut i = min_step.min(data.len());

    while i + 6 <= data.len() {
        // Fast scan for 0xFF sync byte.
        let Some(rel) = data[i..].iter().position(|&b| b == 0xFF) else {
            break;
        };
        i += rel;
        if i + 6 > data.len() {
            break;
        }
        if (data[i + 1] & 0xFE) == 0xF8
            && let Some(hdr) = probe_flac_header(&data[i..data.len().min(i + 16)], si)
            && hdr.variable_blocksize == !fixed_block
        {
            let matches_seq = if fixed_block {
                hdr.frame_or_sample == expected_frame_idx
            } else {
                hdr.frame_or_sample == expected_sample
            };
            if matches_seq {
                let frame_slice = &data[prev_pos..i];
                let crc_ok = if frame_slice.len() < 8 {
                    false
                } else if !verify_crc16 {
                    true
                } else {
                    let stored_crc = u16::from_be_bytes([
                        frame_slice[frame_slice.len() - 2],
                        frame_slice[frame_slice.len() - 1],
                    ]);
                    crc16(&frame_slice[..frame_slice.len() - 2]) == stored_crc
                };
                if crc_ok {
                    entries.last_mut().unwrap().len = (i - prev_pos) as u32;
                    entries.push(PacketEntry {
                        offset: start + i as u64,
                        len: 0,
                        sample_start: expected_sample,
                        sample_count: hdr.block_size,
                    });
                    prev_pos = i;
                    expected_frame_idx += 1;
                    expected_sample += hdr.block_size as u64;
                    i += min_step;
                    continue;
                }
            }
        }
        i += 1;
    }

    if let Some(last) = entries.last_mut() {
        last.len = (data.len() - prev_pos) as u32;
    }
    Ok(entries)
}

/// Chunked fallback indexer for >32 MiB FLAC files.
fn index_flac_frames_streamed(
    source: &mut MediaSource,
    start: u64,
    end: u64,
    si: &FlacStreamInfo,
    verify_crc16: bool,
) -> Result<Vec<PacketEntry>> {
    const CHUNK: usize = 256 * 1024;
    let mut entries = Vec::new();
    let mut buf = vec![0u8; CHUNK + 32];
    let mut hdr_probe = [0u8; 16];
    let n = source.read_at(start, &mut hdr_probe)?;
    let first = probe_flac_header(&hdr_probe[..n], si)
        .ok_or_else(|| Error::InvalidData("FLAC missing initial frame sync".into()))?;
    let fixed_block = !first.variable_blocksize;
    let fixed_size = si.min_block_size as u64;
    let min_step = (si.min_frame_size as u64).max(12);

    entries.push(PacketEntry {
        offset: start,
        len: 0,
        sample_start: if fixed_block {
            first.frame_or_sample * fixed_size
        } else {
            first.frame_or_sample
        },
        sample_count: first.block_size,
    });
    let mut expected_frame_idx = first.frame_or_sample + 1;
    let mut expected_sample = entries[0].sample_start + first.block_size as u64;
    let mut prev_offset = start;
    let mut pos = (start + min_step).min(end);

    while pos + 6 <= end {
        let to_read = (end - pos).min(buf.len() as u64) as usize;
        source.read_exact_at(pos, &mut buf[..to_read])?;
        let at_eof = to_read < buf.len();
        let scan_end = if at_eof {
            to_read.saturating_sub(5)
        } else {
            to_read.saturating_sub(16).max(1)
        };
        let mut local = 0usize;
        while local < scan_end {
            let Some(rel) = buf[local..scan_end].iter().position(|&b| b == 0xFF) else {
                break;
            };
            local += rel;
            if local + 6 <= to_read
                && (buf[local + 1] & 0xFE) == 0xF8
                && let Some(hdr) = probe_flac_header(&buf[local..to_read.min(local + 16)], si)
                && hdr.variable_blocksize == !fixed_block
            {
                let matches_seq = if fixed_block {
                    hdr.frame_or_sample == expected_frame_idx
                } else {
                    hdr.frame_or_sample == expected_sample
                };
                if matches_seq {
                    let cand_offset = pos + local as u64;
                    let frame_len = (cand_offset - prev_offset) as usize;
                    let crc_ok = if frame_len < 8 {
                        false
                    } else if !verify_crc16 {
                        true
                    } else if prev_offset >= pos {
                        let p_local = (prev_offset - pos) as usize;
                        let frame_bytes = &buf[p_local..local];
                        let stored_crc = u16::from_be_bytes([
                            frame_bytes[frame_len - 2],
                            frame_bytes[frame_len - 1],
                        ]);
                        crc16(&frame_bytes[..frame_len - 2]) == stored_crc
                    } else {
                        let frame_bytes = source.slice_at(prev_offset, frame_len)?;
                        let stored_crc = u16::from_be_bytes([
                            frame_bytes[frame_len - 2],
                            frame_bytes[frame_len - 1],
                        ]);
                        crc16(&frame_bytes[..frame_len - 2]) == stored_crc
                    };
                    if crc_ok {
                        entries.last_mut().unwrap().len = frame_len as u32;
                        entries.push(PacketEntry {
                            offset: cand_offset,
                            len: 0,
                            sample_start: expected_sample,
                            sample_count: hdr.block_size,
                        });
                        prev_offset = cand_offset;
                        expected_frame_idx += 1;
                        expected_sample += hdr.block_size as u64;
                        local += min_step as usize;
                        continue;
                    }
                }
            }
            local += 1;
        }
        if at_eof {
            break;
        }
        pos += local.max(scan_end) as u64;
    }

    if let Some(last) = entries.last_mut() {
        last.len = (end - prev_offset) as u32;
    }
    Ok(entries)
}
