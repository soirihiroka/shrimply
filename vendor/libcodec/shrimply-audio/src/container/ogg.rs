// SPDX-License-Identifier: LGPL-3.0-or-later

//! Ogg container demuxer and exact packet/granule indexer (Vorbis, Opus, OggFLAC).

use crate::container::flac::parse_streaminfo_bytes;
use crate::container::{AudioStreamInfo, CodecConfig, CodecId, Error, Result, TrackIndex};
use crate::index::{PacketEntry, PacketIndex, SIDE_DATA_FLAG};
use crate::source::MediaSource;

/// Compute Opus packet duration in 48 kHz samples directly from its RFC 6716 TOC byte(s).
#[inline]
pub fn opus_packet_samples(packet: &[u8]) -> u32 {
    if packet.is_empty() {
        return 0;
    }
    let toc = packet[0];
    let config = toc >> 3;
    let frame_samples: u32 = match config {
        0 | 4 | 8 | 12 | 14 => 480, // 10 ms
        1 | 5 | 9 | 13 | 15 => 960, // 20 ms
        2 | 6 | 10 => 1920,         // 40 ms
        3 | 7 | 11 => 2880,         // 60 ms
        16 | 20 | 24 | 28 => 120,   // 2.5 ms
        17 | 21 | 25 | 29 => 240,   // 5 ms
        18 | 22 | 26 | 30 => 480,   // 10 ms
        19 | 23 | 27 | 31 => 960,   // 20 ms
        _ => 960,
    };
    let count: u32 = match toc & 0x03 {
        0 => 1,
        1 | 2 => 2,
        3 => {
            if packet.len() < 2 {
                1
            } else {
                u32::from(packet[1] & 0x3F)
            }
        }
        _ => 1,
    };
    frame_samples * count
}

struct OggPacketLoc {
    offset: u64,
    len: u32,
    granule: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OggKind {
    Vorbis,
    Opus,
    Flac,
}

pub fn parse(source: &mut MediaSource, track_index: usize) -> Result<TrackIndex> {
    let total_len = source.len();
    let mut pos = 0u64;

    // Step 1: scan BOS pages at start of stream to pick the `track_index`-th supported audio serial.
    let mut target_serial: Option<u32> = None;
    let mut target_kind: Option<OggKind> = None;
    let mut audio_tracks_seen = 0usize;

    let mut page_hdr = [0u8; 27];
    let mut lacing = [0u8; 255];

    while pos + 27 <= total_len {
        source.read_exact_at(pos, &mut page_hdr)?;
        if &page_hdr[0..4] != b"OggS" {
            return Err(Error::InvalidData("invalid OggS page capture".into()));
        }
        let header_type = page_hdr[5];
        let serial = u32::from_le_bytes(page_hdr[14..18].try_into().unwrap());
        let num_segments = page_hdr[26] as usize;
        if pos + 27 + num_segments as u64 > total_len {
            return Err(Error::InvalidData("truncated Ogg segment table".into()));
        }
        source.read_exact_at(pos + 27, &mut lacing[..num_segments])?;
        let body_len: u64 = lacing[..num_segments].iter().map(|&x| x as u64).sum();
        let body_start = pos + 27 + num_segments as u64;

        if (header_type & 0x02) != 0 {
            let probe_len = body_len.min(16) as usize;
            let mut probe = [0u8; 16];
            if probe_len > 0 {
                source.read_exact_at(body_start, &mut probe[..probe_len])?;
            }
            let kind = if probe_len >= 7 && &probe[0..7] == b"\x01vorbis" {
                Some(OggKind::Vorbis)
            } else if probe_len >= 8 && &probe[0..8] == b"OpusHead" {
                Some(OggKind::Opus)
            } else if probe_len >= 5 && &probe[0..5] == b"\x7fFLAC" {
                Some(OggKind::Flac)
            } else {
                None
            };
            if let Some(k) = kind {
                if audio_tracks_seen == track_index {
                    target_serial = Some(serial);
                    target_kind = Some(k);
                }
                audio_tracks_seen += 1;
            }
        } else {
            // BOS pages always appear first in an Ogg stream.
            break;
        }
        pos = body_start + body_len;
    }

    let serial = target_serial
        .ok_or_else(|| Error::Unsupported(format!("Ogg audio track {track_index} not found")))?;
    let kind = target_kind.unwrap();

    // Step 2: Single fast pass jumping page-to-page to collect header packets + audio packet locations.
    let mut header_packets: Vec<Vec<u8>> = Vec::new();
    let header_count = match kind {
        OggKind::Vorbis => 3,
        OggKind::Opus => 2,
        OggKind::Flac => 1, // First packet has STREAMINFO; metadata packets follow until audio frame
    };

    let mut side_data: Vec<u8> = Vec::new();
    let mut raw_packets: Vec<OggPacketLoc> = Vec::with_capacity(2048);
    let mut pending_buf: Vec<u8> = Vec::new();
    let mut in_continuation = false;
    let mut flac_headers_done = false;
    let mut last_granule: i64 = 0;

    let mut p = 0u64;
    while p + 27 <= total_len {
        source.read_exact_at(p, &mut page_hdr)?;
        if &page_hdr[0..4] != b"OggS" {
            // Attempt resync if trailing junk exists.
            break;
        }
        let page_serial = u32::from_le_bytes(page_hdr[14..18].try_into().unwrap());
        let granule = i64::from_le_bytes(page_hdr[6..14].try_into().unwrap());
        let num_segments = page_hdr[26] as usize;
        let seg_start = p + 27;
        let body_start = seg_start + num_segments as u64;
        if body_start > total_len {
            break;
        }
        source.read_exact_at(seg_start, &mut lacing[..num_segments])?;
        let body_len: u64 = lacing[..num_segments].iter().map(|&x| x as u64).sum();
        if body_start + body_len > total_len {
            break;
        }

        if page_serial == serial {
            if granule >= 0 {
                last_granule = granule;
            }
            let mut seg_cursor = body_start;
            let mut pkt_start = seg_cursor;
            let mut pkt_len = 0usize;
            let mut completed_in_page = 0usize;

            for &l in &lacing[..num_segments] {
                let len = l as usize;
                if in_continuation {
                    let old_len = pending_buf.len();
                    pending_buf.resize(old_len + len, 0);
                    if len > 0 {
                        source.read_exact_at(seg_cursor, &mut pending_buf[old_len..])?;
                    }
                    seg_cursor += len as u64;
                    if len < 255 {
                        // Completed multi-page packet.
                        in_continuation = false;
                        if kind == OggKind::Flac && !flac_headers_done {
                            if header_packets.is_empty() {
                                header_packets.push(std::mem::take(&mut pending_buf));
                            } else if pending_buf.first().is_some_and(|&b| (b & 0x80) != 0) {
                                flac_headers_done = true;
                                pending_buf.clear();
                            } else {
                                pending_buf.clear();
                            }
                        } else if header_packets.len() < header_count {
                            header_packets.push(std::mem::take(&mut pending_buf));
                        } else {
                            let side_off = side_data.len() as u64;
                            let plen = pending_buf.len() as u32;
                            side_data.extend_from_slice(&pending_buf);
                            pending_buf.clear();
                            raw_packets.push(OggPacketLoc {
                                offset: side_off | SIDE_DATA_FLAG,
                                len: plen,
                                granule: -1,
                            });
                            completed_in_page += 1;
                        }
                        pkt_start = seg_cursor;
                        pkt_len = 0;
                    }
                } else {
                    if pkt_len == 0 {
                        pkt_start = seg_cursor;
                    }
                    pkt_len += len;
                    seg_cursor += len as u64;
                    if len < 255 {
                        // Complete single-page packet (99.9% of audio packets -> zero-copy!).
                        if kind == OggKind::Flac && !flac_headers_done {
                            let mut h = vec![0u8; pkt_len];
                            if pkt_len > 0 {
                                source.read_exact_at(pkt_start, &mut h)?;
                            }
                            if header_packets.is_empty() {
                                header_packets.push(h);
                            } else if h.first().is_some_and(|&b| (b & 0x80) != 0) {
                                flac_headers_done = true;
                            }
                        } else if header_packets.len() < header_count {
                            let mut h = vec![0u8; pkt_len];
                            if pkt_len > 0 {
                                source.read_exact_at(pkt_start, &mut h)?;
                            }
                            header_packets.push(h);
                        } else if pkt_len > 0 {
                            raw_packets.push(OggPacketLoc {
                                offset: pkt_start,
                                len: pkt_len as u32,
                                granule: -1,
                            });
                            completed_in_page += 1;
                        }
                        pkt_start = seg_cursor;
                        pkt_len = 0;
                    }
                }
            }

            // If the last lacing value was 255, the packet continues onto the next page.
            if num_segments > 0 && lacing[num_segments - 1] == 255 && !in_continuation {
                pending_buf.resize(pkt_len, 0);
                if pkt_len > 0 {
                    source.read_exact_at(pkt_start, &mut pending_buf)?;
                }
                in_continuation = true;
            }

            // Attach page granule position to the last completed packet on this page.
            if completed_in_page > 0 && granule >= 0 && let Some(last) = raw_packets.last_mut() {
                last.granule = granule;
            }
        }

        p = body_start + body_len;
    }

    match kind {
        OggKind::Opus => build_opus_index(source, &header_packets, &raw_packets, &side_data, last_granule),
        OggKind::Vorbis => build_vorbis_index(source, &header_packets, &raw_packets, &side_data, last_granule),
        OggKind::Flac => build_ogg_flac_index(source, &header_packets, &raw_packets, &side_data),
    }
}

fn read_pkt<'a>(
    source: &'a mut MediaSource,
    side_data: &'a [u8],
    offset: u64,
    len: u32,
) -> Result<&'a [u8]> {
    if (offset & SIDE_DATA_FLAG) != 0 {
        let start = (offset & !SIDE_DATA_FLAG) as usize;
        Ok(&side_data[start..start + len as usize])
    } else {
        Ok(source.slice_at(offset, len as usize)?)
    }
}

fn build_opus_index(
    source: &mut MediaSource,
    headers: &[Vec<u8>],
    raw: &[OggPacketLoc],
    side_data: &[u8],
    last_granule: i64,
) -> Result<TrackIndex> {
    let head = headers
        .first()
        .ok_or_else(|| Error::InvalidData("Ogg Opus missing OpusHead".into()))?;
    if head.len() < 19 || &head[0..8] != b"OpusHead" {
        return Err(Error::InvalidData("invalid OpusHead".into()));
    }
    let channels = head[9];
    let pre_skip = u16::from_le_bytes([head[10], head[11]]);
    let input_sample_rate = u32::from_le_bytes(head[12..16].try_into().unwrap());
    let output_gain_db_q8 = i16::from_le_bytes([head[16], head[17]]);
    let mapping_family = head[18];
    let (stream_count, coupled_count, channel_mapping) = if mapping_family == 0 {
        if !(1..=2).contains(&channels) {
            return Err(Error::InvalidData("invalid Opus family 0 channels".into()));
        }
        (
            1u8,
            if channels == 2 { 1u8 } else { 0u8 },
            if channels == 2 { vec![0, 1] } else { vec![0] },
        )
    } else {
        if head.len() < 21 + channels as usize {
            return Err(Error::InvalidData("truncated Opus channel mapping".into()));
        }
        (
            head[19],
            head[20],
            head[21..21 + channels as usize].to_vec(),
        )
    };

    let mut entries = Vec::with_capacity(raw.len());
    let mut sample_pos = 0u64;
    for pkt in raw {
        let bytes = read_pkt(source, side_data, pkt.offset, pkt.len.min(2))?;
        let dur = opus_packet_samples(bytes);
        entries.push(PacketEntry {
            offset: pkt.offset,
            len: pkt.len,
            sample_start: sample_pos,
            sample_count: dur,
        });
        sample_pos += dur as u64;
    }

    let raw_end = if last_granule > 0 {
        (last_granule as u64).min(sample_pos)
    } else {
        sample_pos
    };
    let total_samples = raw_end.saturating_sub(pre_skip as u64);

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::Opus,
            sample_rate: 48_000,
            channels: channels as u16,
            total_samples,
        },
        config: CodecConfig::OpusHead {
            channels,
            pre_skip,
            input_sample_rate,
            output_gain_db_q8,
            mapping_family,
            stream_count,
            coupled_count,
            channel_mapping,
        },
        index: PacketIndex::Packets {
            entries,
            side_data: side_data.to_vec(),
            total_samples,
            encoder_delay: pre_skip as u32,
        },
    })
}

fn build_vorbis_index(
    source: &mut MediaSource,
    headers: &[Vec<u8>],
    raw: &[OggPacketLoc],
    side_data: &[u8],
    last_granule: i64,
) -> Result<TrackIndex> {
    if headers.len() < 3 {
        return Err(Error::InvalidData("Ogg Vorbis missing 3 header packets".into()));
    }
    let ident = &headers[0];
    let setup = &headers[2];
    if ident.len() < 30 || &ident[0..7] != b"\x01vorbis" {
        return Err(Error::InvalidData("invalid Vorbis identification header".into()));
    }
    let channels = ident[11] as u16;
    let sample_rate = u32::from_le_bytes(ident[12..16].try_into().unwrap());
    let bs_byte = ident[28];
    let blocksize_0 = 1u32 << (bs_byte & 0x0F);
    let blocksize_1 = 1u32 << (bs_byte >> 4);
    if channels == 0 || sample_rate == 0 || blocksize_0 < 64 || blocksize_1 > 8192 {
        return Err(Error::InvalidData("invalid Vorbis stream parameters".into()));
    }

    // Extract mode blockflags from setup header so we compute exact per-packet sample durations.
    let mode_blockflags = crate::codec::vorbis::extract_mode_blockflags(ident, setup)?;
    let mode_bits = if mode_blockflags.len() <= 1 {
        0u32
    } else {
        32 - ((mode_blockflags.len() - 1) as u32).leading_zeros()
    };
    let mode_mask = if mode_bits == 0 {
        0u32
    } else {
        (1u32 << mode_bits) - 1
    };

    let mut entries = Vec::with_capacity(raw.len());
    let mut prev_bs: Option<u32> = None;
    let mut sample_pos = 0u64;

    for pkt in raw {
        let head = read_pkt(source, side_data, pkt.offset, pkt.len.min(2))?;
        let first = head.first().copied().unwrap_or(1);
        let cur_bs = if (first & 1) == 0 {
            let mode_idx = (((first as u32) >> 1) & mode_mask) as usize;
            if mode_blockflags.get(mode_idx).copied().unwrap_or(false) {
                blocksize_1
            } else {
                blocksize_0
            }
        } else {
            blocksize_0
        };
        // Vorbis I spec: first audio packet outputs 0 samples (initializes overlap);
        // subsequent packets output `(prev_bs + cur_bs) / 4` samples.
        let samples = match prev_bs {
            None => 0,
            Some(prev) => (prev + cur_bs) / 4,
        };
        entries.push(PacketEntry {
            offset: pkt.offset,
            len: pkt.len,
            sample_start: sample_pos,
            sample_count: samples,
        });
        sample_pos += samples as u64;
        prev_bs = Some(cur_bs);
    }

    // Account for leading priming trim on the first page if granule < sum of samples on page 1.
    let mut encoder_delay = 0u32;
    if let Some((idx, loc)) = raw.iter().enumerate().find(|(_, p)| p.granule > 0) {
        let computed_end = entries[idx].sample_start + entries[idx].sample_count as u64;
        if computed_end > loc.granule as u64 {
            encoder_delay = (computed_end - loc.granule as u64) as u32;
        }
    }

    let raw_end = if last_granule > 0 {
        (last_granule as u64).saturating_add(encoder_delay as u64).min(sample_pos)
    } else {
        sample_pos
    };
    let total_samples = raw_end.saturating_sub(encoder_delay as u64);

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::Vorbis,
            sample_rate,
            channels,
            total_samples,
        },
        config: CodecConfig::VorbisHeaders {
            ident: ident.clone(),
            setup: setup.clone(),
        },
        index: PacketIndex::Packets {
            entries,
            side_data: side_data.to_vec(),
            total_samples,
            encoder_delay,
        },
    })
}

fn build_ogg_flac_index(
    source: &mut MediaSource,
    headers: &[Vec<u8>],
    raw: &[OggPacketLoc],
    side_data: &[u8],
) -> Result<TrackIndex> {
    let head = headers
        .first()
        .ok_or_else(|| Error::InvalidData("Ogg FLAC missing header".into()))?;
    // Ogg FLAC 1.0 mapping: 0x7F "FLAC" + 2 ver + 2 header_count + "fLaC" + 4 block_hdr + 34 STREAMINFO
    if head.len() < 51 || &head[0..5] != b"\x7fFLAC" || &head[9..13] != b"fLaC" {
        return Err(Error::InvalidData("invalid Ogg FLAC header".into()));
    }
    let si = parse_streaminfo_bytes(&head[17..51])?;
    let mut entries = Vec::with_capacity(raw.len());
    let mut sample_pos = 0u64;
    for pkt in raw {
        let hdr = read_pkt(source, side_data, pkt.offset, pkt.len.min(16))?;
        let bs = flac_frame_blocksize(hdr, si.min_block_size as u32);
        entries.push(PacketEntry {
            offset: pkt.offset,
            len: pkt.len,
            sample_start: sample_pos,
            sample_count: bs,
        });
        sample_pos += bs as u64;
    }
    let total_samples = if si.total_samples > 0 {
        si.total_samples
    } else {
        sample_pos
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
            side_data: side_data.to_vec(),
            total_samples,
            encoder_delay: 0,
        },
    })
}

fn flac_frame_blocksize(hdr: &[u8], fallback: u32) -> u32 {
    if hdr.len() < 6 {
        return fallback;
    }
    let bs_code = hdr[2] >> 4;
    let utf8_len = crate::container::flac::read_utf8_u64(&hdr[4..])
        .map_or(1, |(_, l)| l);
    let idx = 4 + utf8_len;
    match bs_code {
        1 => 192,
        2..=5 => 576u32 << (bs_code - 2),
        6 if idx < hdr.len() => hdr[idx] as u32 + 1,
        7 if idx + 1 < hdr.len() => u16::from_be_bytes([hdr[idx], hdr[idx + 1]]) as u32 + 1,
        8..=15 => 256u32 << (bs_code - 8),
        _ => fallback,
    }
}
