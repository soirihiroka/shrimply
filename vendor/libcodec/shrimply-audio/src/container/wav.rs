// SPDX-License-Identifier: LGPL-3.0-or-later

//! RIFF WAVE / RF64 container parser (O(1) arithmetic random seek).

use crate::container::{
    AudioStreamInfo, CodecConfig, CodecId, Error, PcmFormat, Result, TrackIndex,
};
use crate::index::PacketIndex;
use crate::source::MediaSource;

const WAVE_FORMAT_PCM: u16 = 0x0001;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

pub fn parse(source: &mut MediaSource) -> Result<TrackIndex> {
    let total_len = source.len();
    let mut hdr = [0u8; 12];
    source.read_exact_at(0, &mut hdr)?;
    let is_rf64 = &hdr[0..4] == b"RF64";
    if (!is_rf64 && &hdr[0..4] != b"RIFF") || &hdr[8..12] != b"WAVE" {
        return Err(Error::InvalidData("not a WAV container".into()));
    }

    let mut pos = 12u64;
    let mut rf64_data_size: Option<u64> = None;
    let mut fmt_info: Option<(PcmFormat, u16, u32, u32)> = None;
    let mut data_chunk: Option<(u64, u64)> = None;

    while pos + 8 <= total_len {
        let mut ch = [0u8; 8];
        source.read_exact_at(pos, &mut ch)?;
        let id = &ch[0..4];
        let mut size = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]) as u64;
        pos += 8;

        if id == b"ds64" && is_rf64 && size >= 28 {
            let mut ds = [0u8; 28];
            source.read_exact_at(pos, &mut ds)?;
            rf64_data_size = Some(u64::from_le_bytes(ds[8..16].try_into().unwrap()));
        } else if id == b"fmt " {
            if size < 16 {
                return Err(Error::InvalidData("WAV fmt chunk too short".into()));
            }
            let read_len = size.min(64) as usize;
            let mut buf = [0u8; 64];
            source.read_exact_at(pos, &mut buf[..read_len])?;

            let mut tag = u16::from_le_bytes([buf[0], buf[1]]);
            let channels = u16::from_le_bytes([buf[2], buf[3]]);
            let sample_rate = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
            let block_align = u16::from_le_bytes([buf[12], buf[13]]) as u32;
            let bits = u16::from_le_bytes([buf[14], buf[15]]);

            if tag == WAVE_FORMAT_EXTENSIBLE && read_len >= 40 {
                let subformat: [u8; 16] = buf[24..40].try_into().unwrap();
                if subformat == KSDATAFORMAT_SUBTYPE_PCM {
                    tag = WAVE_FORMAT_PCM;
                } else if subformat == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                    tag = WAVE_FORMAT_IEEE_FLOAT;
                }
            }

            let pcm_fmt = match (tag, bits) {
                (WAVE_FORMAT_PCM, 8) => PcmFormat::U8,
                (WAVE_FORMAT_PCM, 16) => PcmFormat::I16Le,
                (WAVE_FORMAT_PCM, 24) => PcmFormat::I24Le,
                (WAVE_FORMAT_PCM, 32) => PcmFormat::I32Le,
                (WAVE_FORMAT_IEEE_FLOAT, 32) => PcmFormat::F32Le,
                (WAVE_FORMAT_IEEE_FLOAT, 64) => PcmFormat::F64Le,
                _ => {
                    return Err(Error::Unsupported(format!(
                        "unsupported WAV format tag=0x{tag:04x} bits={bits}"
                    )));
                }
            };
            if channels == 0 || sample_rate == 0 {
                return Err(Error::InvalidData("invalid WAV channel/rate".into()));
            }
            let expected_align = (channels as u32) * (pcm_fmt.bytes_per_sample() as u32);
            if block_align != 0 && block_align < expected_align {
                return Err(Error::InvalidData(
                    "WAV block_align smaller than sample frame".into(),
                ));
            }
            let align = if block_align == 0 {
                expected_align
            } else {
                block_align
            };
            fmt_info = Some((pcm_fmt, channels, sample_rate, align));
        } else if id == b"data" {
            if is_rf64 && size == 0xFFFF_FFFF {
                size = rf64_data_size.unwrap_or(total_len.saturating_sub(pos));
            }
            let avail = total_len.saturating_sub(pos);
            let actual = if size == 0 { avail } else { size.min(avail) };
            data_chunk = Some((pos, actual));
            if fmt_info.is_some() {
                break;
            }
        }

        // Chunks are word-aligned (padded to even byte boundary).
        let advance = size.saturating_add(size & 1);
        pos = pos.saturating_add(advance);
    }

    let (pcm_fmt, channels, sample_rate, block_align) =
        fmt_info.ok_or_else(|| Error::InvalidData("WAV missing fmt chunk".into()))?;
    let (data_offset, data_len) =
        data_chunk.ok_or_else(|| Error::InvalidData("WAV missing data chunk".into()))?;
    let total_samples = data_len / u64::from(block_align);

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
