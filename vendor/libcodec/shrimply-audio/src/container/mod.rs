// SPDX-License-Identifier: LGPL-3.0-or-later

//! Container parsers and exact sample-accurate packet indexers.

pub mod adts;
pub mod aiff;
pub mod flac;
pub mod mp3;
pub mod mp4;
pub mod ogg;
pub mod wav;

use crate::index::PacketIndex;
use crate::source::MediaSource;

/// Audio codec identifier supported by `shrimply-audio`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodecId {
    Pcm(PcmFormat),
    Flac,
    Alac,
    Mp3,
    AacLc,
    Vorbis,
    Opus,
}

/// Uncompressed PCM sample layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmFormat {
    U8,
    I8,
    I16Le,
    I16Be,
    I24Le,
    I24Be,
    I32Le,
    I32Be,
    F32Le,
    F32Be,
    F64Le,
    F64Be,
}

impl PcmFormat {
    #[inline]
    pub fn bytes_per_sample(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::I16Le | Self::I16Be => 2,
            Self::I24Le | Self::I24Be => 3,
            Self::I32Le | Self::I32Be | Self::F32Le | Self::F32Be => 4,
            Self::F64Le | Self::F64Be => 8,
        }
    }
}

/// Codec-specific out-of-band initialization data parsed from the container.
#[derive(Clone, Debug)]
pub enum CodecConfig {
    None,
    FlacStreamInfo {
        min_block_size: u16,
        max_block_size: u16,
        sample_rate: u32,
        channels: u8,
        bits_per_sample: u8,
    },
    /// Raw ALAC magic cookie (24 bytes or 36-byte full box payload).
    AlacCookie(Vec<u8>),
    /// Raw ISO 14496-3 AudioSpecificConfig (for MP4 AAC-LC) or empty for ADTS.
    AacConfig {
        audio_specific_config: Vec<u8>,
        is_adts: bool,
    },
    /// Vorbis identification + setup header packets.
    VorbisHeaders {
        ident: Vec<u8>,
        setup: Vec<u8>,
    },
    /// OpusHead configuration (pre-skip, output gain, channel mapping).
    OpusHead {
        channels: u8,
        pre_skip: u16,
        input_sample_rate: u32,
        output_gain_db_q8: i16,
        mapping_family: u8,
        stream_count: u8,
        coupled_count: u8,
        channel_mapping: Vec<u8>,
    },
}

/// Stream metadata exposed to callers.
#[derive(Clone, Debug)]
pub struct AudioStreamInfo {
    pub codec: CodecId,
    pub sample_rate: u32,
    pub channels: u16,
    pub total_samples: u64,
}

/// Parsed container track ready for instant random-access decoding.
pub struct TrackIndex {
    pub info: AudioStreamInfo,
    pub config: CodecConfig,
    pub index: PacketIndex,
}

/// Container and codec errors.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Unsupported(String),
    InvalidData(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Unsupported(msg) => write!(f, "unsupported: {msg}"),
            Self::InvalidData(msg) => write!(f, "invalid data: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Probe container format and build an exact sample-accurate `TrackIndex` for audio track `track_index`.
pub fn parse_container(source: &mut MediaSource, track_index: usize) -> Result<TrackIndex> {
    let mut probe = [0u8; 32];
    let n = source.read_at(0, &mut probe)?;
    if n < 4 {
        return Err(Error::InvalidData("file too short".into()));
    }
    let head = &probe[..n];

    // RIFF WAVE / RF64
    if n >= 12
        && (&head[0..4] == b"RIFF" || &head[0..4] == b"RF64")
        && &head[8..12] == b"WAVE"
    {
        if track_index > 0 {
            return Err(Error::Unsupported("WAV only has audio track 0".into()));
        }
        return wav::parse(source);
    }

    // AIFF / AIFC
    if n >= 12
        && &head[0..4] == b"FORM"
        && (&head[8..12] == b"AIFF" || &head[8..12] == b"AIFC")
    {
        if track_index > 0 {
            return Err(Error::Unsupported("AIFF only has audio track 0".into()));
        }
        return aiff::parse(source);
    }

    // Native FLAC
    if &head[0..4] == b"fLaC" {
        if track_index > 0 {
            return Err(Error::Unsupported("FLAC only has audio track 0".into()));
        }
        return flac::parse(source);
    }

    // Ogg (Vorbis / Opus / OggFLAC)
    if &head[0..4] == b"OggS" {
        return ogg::parse(source, track_index);
    }

    // ISO BMFF (MP4 / M4A / MOV)
    if n >= 8
        && matches!(
            &head[4..8],
            b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide" | b"pnot"
        )
    {
        return mp4::parse(source, track_index);
    }

    // Skip leading ID3v2 tag if present (common on MP3, FLAC, ADTS).
    let payload_offset = skip_id3v2(source)?;
    let mut after = [0u8; 16];
    let an = source.read_at(payload_offset, &mut after)?;
    if an >= 4 {
        if &after[0..4] == b"fLaC" {
            if track_index > 0 {
                return Err(Error::Unsupported("FLAC only has audio track 0".into()));
            }
            return flac::parse_at(source, payload_offset);
        }
        if adts::looks_like_adts(&after[..an]) {
            if track_index > 0 {
                return Err(Error::Unsupported("ADTS only has audio track 0".into()));
            }
            return adts::parse(source, payload_offset);
        }
        if mp3::looks_like_mp3_at(source, payload_offset)? {
            if track_index > 0 {
                return Err(Error::Unsupported("MP3 only has audio track 0".into()));
            }
            return mp3::parse(source, payload_offset);
        }
    }

    Err(Error::Unsupported("unrecognized audio container format".into()))
}

/// Skip zero or more leading ID3v2 tags, returning the byte offset of the audio stream.
pub fn skip_id3v2(source: &mut MediaSource) -> Result<u64> {
    let mut offset = 0u64;
    let total = source.len();
    while offset + 10 <= total {
        let mut hdr = [0u8; 10];
        source.read_exact_at(offset, &mut hdr)?;
        if &hdr[0..3] != b"ID3" {
            break;
        }
        let flags = hdr[5];
        let size = (((hdr[6] & 0x7F) as u64) << 21)
            | (((hdr[7] & 0x7F) as u64) << 14)
            | (((hdr[8] & 0x7F) as u64) << 7)
            | ((hdr[9] & 0x7F) as u64);
        let footer = if (flags & 0x10) != 0 { 10 } else { 0 };
        offset = offset.saturating_add(10 + size + footer).min(total);
    }
    Ok(offset)
}
