// SPDX-License-Identifier: LGPL-3.0-or-later

//! ISO BMFF (MP4 / M4A / MOV) audio track parser and O(log N) sample-accurate packet indexer.
//!
//! Reads only the `moov` box (never scanning `mdat`), supporting multi-GB video files cleanly.

use crate::container::adts::AAC_SAMPLE_RATES;
use crate::container::flac::parse_streaminfo_bytes;
use crate::container::{
    AudioStreamInfo, CodecConfig, CodecId, Error, PcmFormat, Result, TrackIndex,
};
use crate::index::{PacketEntry, PacketIndex};
use crate::source::MediaSource;

fn be_u16(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
fn be_u32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}
fn be_u64(b: &[u8]) -> u64 {
    u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}
fn be_i64(b: &[u8]) -> i64 {
    i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

struct BoxIter<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BoxIter<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
}

impl<'a> Iterator for BoxIter<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos + 8 > self.data.len() {
            return None;
        }
        let size32 = be_u32(&self.data[self.pos..self.pos + 4]) as usize;
        let kind: [u8; 4] = self.data[self.pos + 4..self.pos + 8].try_into().ok()?;
        let (hdr_len, total_size) = if size32 == 1 {
            if self.pos + 16 > self.data.len() {
                return None;
            }
            (16, be_u64(&self.data[self.pos + 8..self.pos + 16]) as usize)
        } else if size32 == 0 {
            (8, self.data.len() - self.pos)
        } else {
            (8, size32)
        };
        let end = self.pos.checked_add(total_size)?;
        if total_size < hdr_len || end > self.data.len() {
            return None;
        }
        let body = &self.data[self.pos + hdr_len..end];
        self.pos = end;
        Some((kind, body))
    }
}

pub fn parse(source: &mut MediaSource, track_index: usize) -> Result<TrackIndex> {
    let total_len = source.len();
    let mut pos = 0u64;
    let mut moov_bytes: Option<Vec<u8>> = None;

    while pos + 8 <= total_len {
        let mut hdr = [0u8; 16];
        let avail = (total_len - pos).min(16) as usize;
        source.read_exact_at(pos, &mut hdr[..avail])?;
        let size32 = be_u32(&hdr[0..4]) as u64;
        let kind = &hdr[4..8];
        let (hdr_len, box_size) = if size32 == 1 {
            if avail < 16 {
                break;
            }
            (16u64, be_u64(&hdr[8..16]))
        } else if size32 == 0 {
            (8u64, total_len - pos)
        } else {
            (8u64, size32)
        };
        let Some(box_end) = pos.checked_add(box_size) else {
            break;
        };
        if box_size < hdr_len || box_end > total_len {
            break;
        }
        if kind == b"moov" {
            let body_len = (box_size - hdr_len) as usize;
            let mut buf = vec![0u8; body_len];
            source.read_exact_at(pos + hdr_len, &mut buf)?;
            moov_bytes = Some(buf);
            break;
        }
        pos += box_size;
    }

    let moov = moov_bytes.ok_or_else(|| Error::InvalidData("MP4 missing moov box".into()))?;
    let mut movie_timescale = 1000u32;
    for (kind, body) in BoxIter::new(&moov) {
        if kind == *b"mvhd" && body.len() >= 16 {
            let version = body[0];
            movie_timescale = if version == 1 && body.len() >= 24 {
                be_u32(&body[20..24])
            } else {
                be_u32(&body[12..16])
            };
        }
    }

    let mut audio_seen = 0usize;
    for (kind, body) in BoxIter::new(&moov) {
        if kind != *b"trak" {
            continue;
        }
        if let Some(track) = parse_audio_trak(body, movie_timescale)? {
            if audio_seen == track_index {
                return Ok(track);
            }
            audio_seen += 1;
        }
    }

    Err(Error::Unsupported(format!(
        "MP4 audio track {track_index} not found"
    )))
}

struct EditInfo {
    media_time: i64,
    segment_duration: u64,
}

fn parse_audio_trak(trak: &[u8], movie_timescale: u32) -> Result<Option<TrackIndex>> {
    let mut mdia = None;
    let mut edit: Option<EditInfo> = None;

    for (kind, body) in BoxIter::new(trak) {
        if kind == *b"mdia" {
            mdia = Some(body);
        } else if kind == *b"edts" {
            for (ek, eb) in BoxIter::new(body) {
                if ek == *b"elst" && eb.len() >= 8 {
                    let ver = eb[0];
                    let count = be_u32(&eb[4..8]) as usize;
                    let mut cur = 8usize;
                    for _ in 0..count {
                        let (seg_dur, media_time) = if ver == 1 {
                            if cur + 20 > eb.len() {
                                break;
                            }
                            let d = be_u64(&eb[cur..cur + 8]);
                            let t = be_i64(&eb[cur + 8..cur + 16]);
                            cur += 20;
                            (d, t)
                        } else {
                            if cur + 12 > eb.len() {
                                break;
                            }
                            let d = be_u32(&eb[cur..cur + 4]) as u64;
                            let t = be_u32(&eb[cur + 4..cur + 8]) as i32 as i64;
                            cur += 12;
                            (d, t)
                        };
                        if media_time >= 0 {
                            edit = Some(EditInfo {
                                media_time,
                                segment_duration: seg_dur,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }

    let Some(mdia) = mdia else {
        return Ok(None);
    };

    let mut is_audio = false;
    let mut timescale = 0u32;
    let mut minf = None;
    for (kind, body) in BoxIter::new(mdia) {
        match &kind {
            b"hdlr" if body.len() >= 12 => {
                is_audio = &body[8..12] == b"soun";
            }
            b"mdhd" if body.len() >= 16 => {
                let ver = body[0];
                timescale = if ver == 1 && body.len() >= 24 {
                    be_u32(&body[20..24])
                } else {
                    be_u32(&body[12..16])
                };
            }
            b"minf" => minf = Some(body),
            _ => {}
        }
    }
    if !is_audio {
        return Ok(None);
    }
    let Some(minf) = minf else {
        return Ok(None);
    };
    let stbl = find_child_box(minf, b"stbl")
        .ok_or_else(|| Error::InvalidData("MP4 audio track missing stbl".into()))?;

    let mut stsd = None;
    let mut stts = None;
    let mut stsc = None;
    let mut stsz = None;
    let mut stco = None;
    let mut co64 = None;

    for (kind, body) in BoxIter::new(stbl) {
        match &kind {
            b"stsd" => stsd = Some(body),
            b"stts" => stts = Some(body),
            b"stsc" => stsc = Some(body),
            b"stsz" => stsz = Some(body),
            b"stco" => stco = Some(body),
            b"co64" => co64 = Some(body),
            _ => {}
        }
    }

    let stsd = stsd.ok_or_else(|| Error::InvalidData("MP4 missing stsd".into()))?;
    let (codec, mut sample_rate, channels, config, extra_delay) = parse_stsd(stsd)?;
    if sample_rate == 0 {
        sample_rate = timescale;
    }
    if sample_rate == 0 {
        return Err(Error::InvalidData(
            "MP4 audio track has zero sample rate".into(),
        ));
    }
    let stts = stts.ok_or_else(|| Error::InvalidData("MP4 missing stts".into()))?;
    let stsc = stsc.ok_or_else(|| Error::InvalidData("MP4 missing stsc".into()))?;
    let stsz = stsz.ok_or_else(|| Error::InvalidData("MP4 missing stsz".into()))?;

    // Parse chunk offsets (stco or co64).
    let chunk_offsets: Vec<u64> = if let Some(b) = co64 {
        if b.len() < 8 {
            return Err(Error::InvalidData("truncated co64".into()));
        }
        let n = be_u32(&b[4..8]) as usize;
        (0..n)
            .filter_map(|i| {
                let o = 8 + i * 8;
                (o + 8 <= b.len()).then(|| be_u64(&b[o..o + 8]))
            })
            .collect()
    } else if let Some(b) = stco {
        if b.len() < 8 {
            return Err(Error::InvalidData("truncated stco".into()));
        }
        let n = be_u32(&b[4..8]) as usize;
        (0..n)
            .filter_map(|i| {
                let o = 8 + i * 4;
                (o + 4 <= b.len()).then(|| be_u32(&b[o..o + 4]) as u64)
            })
            .collect()
    } else {
        return Err(Error::InvalidData("MP4 missing stco/co64".into()));
    };

    // Parse sample sizes (stsz).
    if stsz.len() < 12 {
        return Err(Error::InvalidData("truncated stsz".into()));
    }
    let uniform_size = be_u32(&stsz[4..8]);
    let sample_count = be_u32(&stsz[8..12]) as usize;

    // Parse stsc runs: (first_chunk_1based, samples_per_chunk).
    if stsc.len() < 8 {
        return Err(Error::InvalidData("truncated stsc".into()));
    }
    let stsc_count = be_u32(&stsc[4..8]) as usize;
    let mut stsc_runs = Vec::with_capacity(stsc_count);
    for i in 0..stsc_count {
        let o = 8 + i * 12;
        if o + 12 > stsc.len() {
            break;
        }
        stsc_runs.push((be_u32(&stsc[o..o + 4]), be_u32(&stsc[o + 4..o + 8])));
    }

    // Parse stts runs: (count, delta_in_timescale).
    if stts.len() < 8 {
        return Err(Error::InvalidData("truncated stts".into()));
    }
    let stts_count = be_u32(&stts[4..8]) as usize;
    let mut stts_runs = Vec::with_capacity(stts_count);
    for i in 0..stts_count {
        let o = 8 + i * 8;
        if o + 8 > stts.len() {
            break;
        }
        stts_runs.push((be_u32(&stts[o..o + 4]), be_u32(&stts[o + 4..o + 8])));
    }

    // Special case: uncompressed PCM stored as 1-sample entries in MOV/MP4 -> group by chunks for efficiency!
    if let CodecId::Pcm(pcm_fmt) = codec {
        let frame_bytes = (channels as u32) * (pcm_fmt.bytes_per_sample() as u32);
        let mut entries = Vec::with_capacity(chunk_offsets.len());
        let mut cur_sample = 0u64;
        for (chunk_idx, &chunk_off) in chunk_offsets.iter().enumerate() {
            let chunk_num = (chunk_idx + 1) as u32;
            let spc = stsc_samples_per_chunk(&stsc_runs, chunk_num);
            let remaining = (sample_count as u64).saturating_sub(cur_sample);
            let n_samples = (spc as u64).min(remaining) as u32;
            if n_samples == 0 {
                break;
            }
            entries.push(PacketEntry {
                offset: chunk_off,
                len: n_samples * frame_bytes,
                sample_start: cur_sample,
                sample_count: n_samples,
            });
            cur_sample += n_samples as u64;
        }
        return Ok(Some(TrackIndex {
            info: AudioStreamInfo {
                codec,
                sample_rate,
                channels,
                total_samples: cur_sample,
            },
            config,
            index: PacketIndex::Packets {
                entries,
                side_data: Vec::new(),
                total_samples: cur_sample,
                encoder_delay: 0,
            },
        }));
    }

    // Packetized codecs (AAC, ALAC, Opus, FLAC, MP3): build exact per-packet table.
    let mut entries = Vec::with_capacity(sample_count);
    let mut stts_run_idx = 0usize;
    let mut stts_used_in_run = 0u32;
    let mut sample_idx = 0usize;
    let mut media_ts = 0u64;
    let ts_den = timescale.max(1) as u64;

    for (chunk_idx, &chunk_off) in chunk_offsets.iter().enumerate() {
        let chunk_num = (chunk_idx + 1) as u32;
        let spc = stsc_samples_per_chunk(&stsc_runs, chunk_num);
        let mut off = chunk_off;
        for _ in 0..spc {
            if sample_idx >= sample_count {
                break;
            }
            let len = if uniform_size > 0 {
                uniform_size
            } else {
                let o = 12 + sample_idx * 4;
                if o + 4 > stsz.len() {
                    break;
                }
                be_u32(&stsz[o..o + 4])
            };

            let delta_ts = loop {
                if stts_run_idx >= stts_runs.len() {
                    break 1024u32;
                }
                let (cnt, d) = stts_runs[stts_run_idx];
                if stts_used_in_run < cnt {
                    stts_used_in_run += 1;
                    break d;
                }
                stts_run_idx += 1;
                stts_used_in_run = 0;
            };

            let pkt_sample_start = if ts_den == sample_rate as u64 {
                media_ts
            } else {
                (media_ts as u128 * sample_rate as u128 / ts_den as u128) as u64
            };
            let next_ts = media_ts + delta_ts as u64;
            let pkt_sample_end = if ts_den == sample_rate as u64 {
                next_ts
            } else {
                (next_ts as u128 * sample_rate as u128 / ts_den as u128) as u64
            };

            entries.push(PacketEntry {
                offset: off,
                len,
                sample_start: pkt_sample_start,
                sample_count: pkt_sample_end.saturating_sub(pkt_sample_start) as u32,
            });
            off += len as u64;
            media_ts = next_ts;
            sample_idx += 1;
        }
    }

    let raw_total = entries
        .last()
        .map_or(0, |e| e.sample_start + e.sample_count as u64);

    // Apply elst priming delay & edit duration (matches FFmpeg's MP4 edit list handling).
    let (encoder_delay, total_samples) = if let Some(ed) = edit {
        let delay = if ts_den == sample_rate as u64 {
            ed.media_time.max(0) as u32
        } else {
            ((ed.media_time.max(0) as u128 * sample_rate as u128) / ts_den as u128) as u32
        };
        let eff_delay = delay.max(extra_delay);
        let dur = if ed.segment_duration > 0 && movie_timescale > 0 {
            let scaled = (ed.segment_duration as u128 * sample_rate as u128
                + (movie_timescale as u128 / 2))
                / movie_timescale as u128;
            (scaled as u64).min(raw_total.saturating_sub(eff_delay as u64))
        } else {
            raw_total.saturating_sub(eff_delay as u64)
        };
        (eff_delay, dur)
    } else {
        (extra_delay, raw_total.saturating_sub(extra_delay as u64))
    };

    Ok(Some(TrackIndex {
        info: AudioStreamInfo {
            codec,
            sample_rate,
            channels,
            total_samples,
        },
        config,
        index: PacketIndex::Packets {
            entries,
            side_data: Vec::new(),
            total_samples,
            encoder_delay,
        },
    }))
}

#[inline]
fn stsc_samples_per_chunk(runs: &[(u32, u32)], chunk_num: u32) -> u32 {
    let idx = runs.partition_point(|&(first, _)| first <= chunk_num);
    if idx == 0 {
        runs.first().map_or(0, |&(_, spc)| spc)
    } else {
        runs[idx - 1].1
    }
}

fn parse_stsd(stsd: &[u8]) -> Result<(CodecId, u32, u16, CodecConfig, u32)> {
    if stsd.len() < 16 {
        return Err(Error::InvalidData("truncated stsd".into()));
    }
    let Some((fourcc, entry)) = BoxIter::new(&stsd[8..]).next() else {
        return Err(Error::InvalidData("empty stsd".into()));
    };
    if entry.len() < 28 {
        return Err(Error::InvalidData("truncated AudioSampleEntry".into()));
    }
    let version = be_u16(&entry[8..10]);
    let mut channels = be_u16(&entry[16..18]);
    let sample_size = be_u16(&entry[18..20]);
    let mut sample_rate = be_u32(&entry[24..28]) >> 16;

    let children_off = match version {
        0 => 28,
        1 => 28 + 16,
        2 => {
            if entry.len() < 64 {
                return Err(Error::InvalidData("truncated AudioSampleEntry v2".into()));
            }
            let sr = f64::from_bits(be_u64(&entry[48..56]));
            if sr.is_finite() && sr > 0.0 && sr <= 768_000.0 {
                sample_rate = sr.round() as u32;
            }
            channels = be_u32(&entry[56..60]) as u16;
            64
        }
        _ => 28,
    };
    let children = entry.get(children_off..).unwrap_or(&[]);

    match &fourcc {
        b"mp4a" => {
            // Find `esds` (directly or nested inside QuickTime `wave` atom).
            let esds = find_child_box(children, b"esds")
                .or_else(|| {
                    find_child_box(children, b"wave").and_then(|w| find_child_box(w, b"esds"))
                })
                .ok_or_else(|| Error::InvalidData("mp4a missing esds".into()))?;
            let (obj_type, asc) = parse_esds(esds)?;
            if obj_type == 0x69 || obj_type == 0x6B {
                return Ok((CodecId::Mp3, sample_rate, channels, CodecConfig::None, 0));
            }
            if obj_type != 0x40 {
                return Err(Error::Unsupported(format!(
                    "unsupported mp4a objectTypeIndication 0x{obj_type:02x}"
                )));
            }
            let (aot, sr, ch) = parse_audio_specific_config_summary(&asc)?;
            if aot != 2 {
                return Err(Error::Unsupported(format!(
                    "unsupported AAC object type {aot} (only AAC-LC = 2 supported)"
                )));
            }
            Ok((
                CodecId::AacLc,
                if sr > 0 { sr } else { sample_rate },
                if ch > 0 { ch } else { channels },
                CodecConfig::AacConfig {
                    audio_specific_config: asc,
                    is_adts: false,
                },
                0,
            ))
        }
        b"alac" => {
            let alac_box = find_child_box(children, b"alac")
                .or_else(|| {
                    find_child_box(children, b"wave").and_then(|w| find_child_box(w, b"alac"))
                })
                .ok_or_else(|| Error::InvalidData("alac entry missing alac cookie box".into()))?;
            // Strip 4-byte FullBox version/flags if present (28 bytes total -> last 24 bytes),
            // or nested `frma`/`alac` wrapper.
            let cookie = if alac_box.len() >= 28 && alac_box[0..4] == [0, 0, 0, 0] {
                alac_box[4..28].to_vec()
            } else if alac_box.len() >= 24 {
                alac_box[..24].to_vec()
            } else {
                return Err(Error::InvalidData("ALAC magic cookie too short".into()));
            };
            let cookie_channels = cookie[9] as u16;
            let cookie_rate = be_u32(&cookie[20..24]);
            Ok((
                CodecId::Alac,
                if cookie_rate > 0 {
                    cookie_rate
                } else {
                    sample_rate
                },
                if cookie_channels > 0 {
                    cookie_channels
                } else {
                    channels
                },
                CodecConfig::AlacCookie(cookie),
                0,
            ))
        }
        b"Opus" => {
            let dops = find_child_box(children, b"dOps")
                .ok_or_else(|| Error::InvalidData("MP4 Opus missing dOps box".into()))?;
            if dops.len() < 11 {
                return Err(Error::InvalidData("truncated dOps box".into()));
            }
            let ch = dops[1];
            let pre_skip = be_u16(&dops[2..4]);
            let input_rate = be_u32(&dops[4..8]);
            let gain = i16::from_be_bytes([dops[8], dops[9]]);
            let family = dops[10];
            let (sc, cc, map) = if family == 0 {
                (
                    1u8,
                    if ch == 2 { 1 } else { 0 },
                    if ch == 2 { vec![0, 1] } else { vec![0] },
                )
            } else {
                if dops.len() < 13 + ch as usize {
                    return Err(Error::InvalidData("truncated dOps mapping".into()));
                }
                (dops[11], dops[12], dops[13..13 + ch as usize].to_vec())
            };
            Ok((
                CodecId::Opus,
                48_000,
                ch as u16,
                CodecConfig::OpusHead {
                    channels: ch,
                    pre_skip,
                    input_sample_rate: input_rate,
                    output_gain_db_q8: gain,
                    mapping_family: family,
                    stream_count: sc,
                    coupled_count: cc,
                    channel_mapping: map,
                },
                pre_skip as u32,
            ))
        }
        b"fLaC" => {
            let dfla = find_child_box(children, b"dfLa")
                .ok_or_else(|| Error::InvalidData("MP4 fLaC missing dfLa box".into()))?;
            // dfLa = 4-byte FullBox header + 4-byte FLAC metadata block header + 34-byte STREAMINFO.
            if dfla.len() < 42 {
                return Err(Error::InvalidData("truncated dfLa box".into()));
            }
            let si = parse_streaminfo_bytes(&dfla[8..42])?;
            Ok((
                CodecId::Flac,
                si.sample_rate,
                si.channels as u16,
                CodecConfig::FlacStreamInfo {
                    min_block_size: si.min_block_size,
                    max_block_size: si.max_block_size,
                    sample_rate: si.sample_rate,
                    channels: si.channels,
                    bits_per_sample: si.bits_per_sample,
                },
                0,
            ))
        }
        b".mp3" | b"mp3 " => Ok((CodecId::Mp3, sample_rate, channels, CodecConfig::None, 0)),
        b"sowt" => {
            let fmt = match sample_size {
                16 => PcmFormat::I16Le,
                24 => PcmFormat::I24Le,
                32 => PcmFormat::I32Le,
                _ => return Err(Error::Unsupported(format!("sowt {sample_size}-bit"))),
            };
            Ok((
                CodecId::Pcm(fmt),
                sample_rate,
                channels,
                CodecConfig::None,
                0,
            ))
        }
        b"twos" => {
            let fmt = match sample_size {
                8 => PcmFormat::I8,
                16 => PcmFormat::I16Be,
                24 => PcmFormat::I24Be,
                32 => PcmFormat::I32Be,
                _ => return Err(Error::Unsupported(format!("twos {sample_size}-bit"))),
            };
            Ok((
                CodecId::Pcm(fmt),
                sample_rate,
                channels,
                CodecConfig::None,
                0,
            ))
        }
        b"in24" | b"in32" | b"fl32" | b"fl64" => {
            let is_le = find_child_box(children, b"enda")
                .or_else(|| {
                    find_child_box(children, b"wave").and_then(|w| find_child_box(w, b"enda"))
                })
                .is_some_and(|e| e.len() >= 2 && be_u16(&e[0..2]) == 1);
            let fmt = match (&fourcc, is_le) {
                (b"in24", true) => PcmFormat::I24Le,
                (b"in24", false) => PcmFormat::I24Be,
                (b"in32", true) => PcmFormat::I32Le,
                (b"in32", false) => PcmFormat::I32Be,
                (b"fl32", true) => PcmFormat::F32Le,
                (b"fl32", false) => PcmFormat::F32Be,
                (b"fl64", true) => PcmFormat::F64Le,
                (b"fl64", false) => PcmFormat::F64Be,
                _ => unreachable!(),
            };
            Ok((
                CodecId::Pcm(fmt),
                sample_rate,
                channels,
                CodecConfig::None,
                0,
            ))
        }
        b"raw " => Ok((
            CodecId::Pcm(PcmFormat::U8),
            sample_rate,
            channels,
            CodecConfig::None,
            0,
        )),
        _ => Err(Error::Unsupported(format!(
            "unsupported MP4 audio sample entry {:?}",
            String::from_utf8_lossy(&fourcc)
        ))),
    }
}

fn find_child_box<'a>(data: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    BoxIter::new(data)
        .find(|(k, _)| k == target)
        .map(|(_, b)| b)
}

/// Parse MPEG-4 `esds` FullBox to extract `(objectTypeIndication, AudioSpecificConfig)`.
fn parse_esds(esds: &[u8]) -> Result<(u8, Vec<u8>)> {
    if esds.len() < 8 {
        return Err(Error::InvalidData("truncated esds".into()));
    }
    let mut pos = 4usize; // skip version + flags
    let mut obj_type = 0u8;
    let mut asc = Vec::new();

    while pos < esds.len() {
        let tag = esds[pos];
        pos += 1;
        let mut size = 0usize;
        for _ in 0..4 {
            if pos >= esds.len() {
                break;
            }
            let b = esds[pos];
            pos += 1;
            size = (size << 7) | ((b & 0x7F) as usize);
            if (b & 0x80) == 0 {
                break;
            }
        }
        match tag {
            0x03 => {
                // ES_Descriptor: skip ES_ID (2) + flags (1) + optional fields.
                if pos + 3 > esds.len() {
                    break;
                }
                let flags = esds[pos + 2];
                pos += 3;
                if (flags & 0x80) != 0 {
                    pos += 2;
                }
                if (flags & 0x40) != 0 && pos < esds.len() {
                    let url_len = esds[pos] as usize;
                    pos += 1 + url_len;
                }
                if (flags & 0x20) != 0 {
                    pos += 2;
                }
            }
            0x04 => {
                // DecoderConfigDescriptor: 13 bytes header before DecoderSpecificInfo.
                if pos + 13 > esds.len() {
                    break;
                }
                obj_type = esds[pos];
                pos += 13;
            }
            0x05 => {
                // DecoderSpecificInfo = AudioSpecificConfig.
                let end = (pos + size).min(esds.len());
                asc = esds[pos..end].to_vec();
                break;
            }
            _ => {
                pos = pos.saturating_add(size);
            }
        }
    }
    Ok((obj_type, asc))
}

pub fn parse_audio_specific_config_summary(asc: &[u8]) -> Result<(u8, u32, u16)> {
    if asc.len() < 2 {
        return Err(Error::InvalidData("AudioSpecificConfig too short".into()));
    }
    let mut r = crate::bits::BitReader::new(asc);
    let mut aot = r.read(5) as u8;
    if aot == 31 {
        aot = 32 + r.read(6) as u8;
    }
    let sr_idx = r.read(4) as usize;
    let sample_rate = if sr_idx == 15 {
        r.read(24)
    } else {
        *AAC_SAMPLE_RATES
            .get(sr_idx)
            .ok_or_else(|| Error::InvalidData("invalid AAC sample rate index".into()))?
    };
    let ch_cfg = r.read(4) as u16;
    let channels = match ch_cfg {
        1..=6 => ch_cfg,
        7 => 8,
        0 => 2, // PCE in bitstream
        _ => return Err(Error::InvalidData("invalid AAC channel config".into())),
    };
    Ok((aot, sample_rate, channels))
}
