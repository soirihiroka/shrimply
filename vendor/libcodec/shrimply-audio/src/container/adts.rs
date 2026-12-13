// SPDX-License-Identifier: LGPL-3.0-or-later

//! Raw ADTS AAC-LC stream parser with exact O(log N) frame indexing.

use crate::container::{AudioStreamInfo, CodecConfig, CodecId, Error, Result, TrackIndex};
use crate::index::{PacketEntry, PacketIndex};
use crate::source::MediaSource;

pub const AAC_SAMPLE_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

#[derive(Clone, Copy, Debug)]
pub struct AdtsHeader {
    pub profile: u8,
    pub sample_rate_idx: u8,
    pub sample_rate: u32,
    pub channel_config: u8,
    pub channels: u16,
    pub header_len: usize,
    pub frame_len: usize,
    pub num_raw_blocks: u8,
}

#[inline]
pub fn parse_adts_header(h: &[u8]) -> Option<AdtsHeader> {
    if h.len() < 7 || h[0] != 0xFF || (h[1] & 0xF6) != 0xF0 {
        return None;
    }
    let protection_absent = (h[1] & 1) != 0;
    let profile = (h[2] >> 6) & 0x03;
    let sr_idx = (h[2] >> 2) & 0x0F;
    if sr_idx as usize >= AAC_SAMPLE_RATES.len() {
        return None;
    }
    let channel_config = ((h[2] & 1) << 2) | (h[3] >> 6);
    let channels = match channel_config {
        1..=6 => channel_config as u16,
        7 => 8,
        _ => return None,
    };
    let frame_len =
        (((h[3] & 0x03) as usize) << 11) | ((h[4] as usize) << 3) | ((h[5] >> 5) as usize);
    let header_len = if protection_absent { 7 } else { 9 };
    if frame_len <= header_len {
        return None;
    }
    let num_raw_blocks = (h[6] & 0x03) + 1;
    Some(AdtsHeader {
        profile,
        sample_rate_idx: sr_idx,
        sample_rate: AAC_SAMPLE_RATES[sr_idx as usize],
        channel_config,
        channels,
        header_len,
        frame_len,
        num_raw_blocks,
    })
}

pub fn looks_like_adts(head: &[u8]) -> bool {
    parse_adts_header(head).is_some()
}

pub fn parse(source: &mut MediaSource, start: u64) -> Result<TrackIndex> {
    let end = source.len();
    let mut entries = Vec::with_capacity(1024);
    let mut first_hdr: Option<AdtsHeader> = None;
    let mut sample_pos = 0u64;

    if let Some(bytes) = source.as_slice() {
        let mut p = start as usize;
        let limit = end as usize;
        while p + 7 <= limit {
            if let Some(h) = parse_adts_header(&bytes[p..limit])
                && p + h.frame_len <= limit
            {
                if h.num_raw_blocks != 1 {
                    return Err(Error::Unsupported(
                        "ADTS multi-block frames not supported".into(),
                    ));
                }
                if first_hdr.is_none() {
                    if h.profile != 1 {
                        return Err(Error::Unsupported(format!(
                            "ADTS profile {} (only AAC-LC profile 1 supported)",
                            h.profile
                        )));
                    }
                    first_hdr = Some(h);
                }
                entries.push(PacketEntry {
                    offset: p as u64,
                    len: h.frame_len as u32,
                    sample_start: sample_pos,
                    sample_count: 1024,
                });
                sample_pos += 1024;
                p += h.frame_len;
            } else {
                p += 1;
            }
        }
    } else {
        let mut pos = start;
        while pos + 7 <= end {
            let mut hbuf = [0u8; 7];
            source.read_exact_at(pos, &mut hbuf)?;
            if let Some(h) = parse_adts_header(&hbuf)
                && pos + h.frame_len as u64 <= end
            {
                if h.num_raw_blocks != 1 {
                    return Err(Error::Unsupported(
                        "ADTS multi-block frames not supported".into(),
                    ));
                }
                if first_hdr.is_none() {
                    if h.profile != 1 {
                        return Err(Error::Unsupported(format!(
                            "ADTS profile {} (only AAC-LC supported)",
                            h.profile
                        )));
                    }
                    first_hdr = Some(h);
                }
                entries.push(PacketEntry {
                    offset: pos,
                    len: h.frame_len as u32,
                    sample_start: sample_pos,
                    sample_count: 1024,
                });
                sample_pos += 1024;
                pos += h.frame_len as u64;
            } else {
                pos += 1;
            }
        }
    }

    let first = first_hdr.ok_or_else(|| Error::InvalidData("no ADTS frames found".into()))?;
    // Synthesize a 2-byte AudioSpecificConfig for the AAC-LC decoder.
    let asc0 = ((2u8) << 3) | (first.sample_rate_idx >> 1);
    let asc1 = ((first.sample_rate_idx & 1) << 7) | (first.channel_config << 3);

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::AacLc,
            sample_rate: first.sample_rate,
            channels: first.channels,
            total_samples: sample_pos,
        },
        config: CodecConfig::AacConfig {
            audio_specific_config: vec![asc0, asc1],
            is_adts: true,
        },
        index: PacketIndex::Packets {
            entries,
            side_data: Vec::new(),
            total_samples: sample_pos,
            encoder_delay: 0,
        },
    })
}
