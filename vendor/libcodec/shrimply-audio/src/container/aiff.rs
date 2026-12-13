// SPDX-License-Identifier: LGPL-3.0-or-later

//! AIFF / AIFC container parser (O(1) arithmetic random seek).

use crate::container::{
    AudioStreamInfo, CodecConfig, CodecId, Error, PcmFormat, Result, TrackIndex,
};
use crate::index::PacketIndex;
use crate::source::MediaSource;

/// Decode an 80-bit IEEE 754 extended-precision big-endian float (used for AIFF sample rate).
fn parse_extended_f80(b: &[u8; 10]) -> f64 {
    let sign = (b[0] & 0x80) != 0;
    let exp = (((b[0] & 0x7F) as i32) << 8) | (b[1] as i32);
    let mant = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    if exp == 0 && mant == 0 {
        return 0.0;
    }
    if exp == 0x7FFF {
        return if mant == 0 { f64::INFINITY } else { f64::NAN };
    }
    let val = (mant as f64) * 2.0f64.powi(exp - 16383 - 63);
    if sign { -val } else { val }
}

pub fn parse(source: &mut MediaSource) -> Result<TrackIndex> {
    let total_len = source.len();
    let mut hdr = [0u8; 12];
    source.read_exact_at(0, &mut hdr)?;
    if &hdr[0..4] != b"FORM" || (&hdr[8..12] != b"AIFF" && &hdr[8..12] != b"AIFC") {
        return Err(Error::InvalidData("not an AIFF container".into()));
    }
    let is_aifc = &hdr[8..12] == b"AIFC";

    let mut pos = 12u64;
    let mut comm: Option<(PcmFormat, u16, u32, u64)> = None;
    let mut ssnd: Option<(u64, u64)> = None;

    while pos + 8 <= total_len {
        let mut ch = [0u8; 8];
        source.read_exact_at(pos, &mut ch)?;
        let id = &ch[0..4];
        let size = u32::from_be_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
        pos += 8;

        if id == b"COMM" {
            if size < 18 {
                return Err(Error::InvalidData("AIFF COMM chunk too short".into()));
            }
            let read_len = size.min(32) as usize;
            let mut buf = [0u8; 32];
            source.read_exact_at(pos, &mut buf[..read_len])?;

            let channels = u16::from_be_bytes([buf[0], buf[1]]);
            let num_frames = u32::from_be_bytes([buf[2], buf[3], buf[4], buf[5]]) as u64;
            let bits = u16::from_be_bytes([buf[6], buf[7]]);
            let rate_bytes: [u8; 10] = buf[8..18].try_into().unwrap();
            let rate = parse_extended_f80(&rate_bytes);
            if !rate.is_finite() || rate <= 0.0 || rate > 768_000.0 {
                return Err(Error::InvalidData("invalid AIFF sample rate".into()));
            }
            let sample_rate = rate.round() as u32;

            let comp = if is_aifc && read_len >= 22 {
                [buf[18], buf[19], buf[20], buf[21]]
            } else {
                *b"NONE"
            };

            let pcm_fmt = match (&comp, bits) {
                (b"NONE" | b"twos", 8) => PcmFormat::I8,
                (b"raw ", 8) => PcmFormat::U8,
                (b"NONE" | b"twos", 16) => PcmFormat::I16Be,
                (b"sowt", 16) => PcmFormat::I16Le,
                (b"NONE" | b"twos", 24) => PcmFormat::I24Be,
                (b"sowt", 24) => PcmFormat::I24Le,
                (b"NONE" | b"twos", 32) => PcmFormat::I32Be,
                (b"sowt", 32) => PcmFormat::I32Le,
                (b"fl32" | b"FL32", 32) => PcmFormat::F32Be,
                (b"fl64" | b"FL64", 64) => PcmFormat::F64Be,
                _ => {
                    return Err(Error::Unsupported(format!(
                        "unsupported AIFF compression {:?} bits={bits}",
                        String::from_utf8_lossy(&comp)
                    )));
                }
            };
            if channels == 0 || sample_rate == 0 {
                return Err(Error::InvalidData(
                    "invalid AIFF channels/sample_rate".into(),
                ));
            }
            comm = Some((pcm_fmt, channels, sample_rate, num_frames));
        } else if id == b"SSND" {
            if size < 8 {
                return Err(Error::InvalidData("AIFF SSND chunk too short".into()));
            }
            let mut sbuf = [0u8; 8];
            source.read_exact_at(pos, &mut sbuf)?;
            let block_offset = u32::from_be_bytes([sbuf[0], sbuf[1], sbuf[2], sbuf[3]]) as u64;
            let data_start = pos + 8 + block_offset;
            let data_len = size
                .saturating_sub(8 + block_offset)
                .min(total_len.saturating_sub(data_start));
            ssnd = Some((data_start, data_len));
            if comm.is_some() {
                break;
            }
        }

        let advance = size.saturating_add(size & 1);
        pos = pos.saturating_add(advance);
    }

    let (pcm_fmt, channels, sample_rate, num_frames) =
        comm.ok_or_else(|| Error::InvalidData("AIFF missing COMM chunk".into()))?;
    let (data_offset, data_len) =
        ssnd.ok_or_else(|| Error::InvalidData("AIFF missing SSND chunk".into()))?;
    let block_align = (channels as u32) * (pcm_fmt.bytes_per_sample() as u32);
    let max_frames = data_len / u64::from(block_align);
    let total_samples = if num_frames == 0 {
        max_frames
    } else {
        num_frames.min(max_frames)
    };

    Ok(TrackIndex {
        info: AudioStreamInfo {
            codec: CodecId::Pcm(pcm_fmt),
            sample_rate,
            channels,
            total_samples,
        },
        config: CodecConfig::None,
        index: PacketIndex::UniformPcm {
            data_offset,
            block_align,
            total_samples,
        },
    })
}
