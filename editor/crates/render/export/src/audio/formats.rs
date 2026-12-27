#[cfg(not(target_arch = "wasm32"))]
use ffmpeg_next as ffmpeg;
use serde::{Deserialize, Serialize};

pub(super) enum Sample {
    Float,
    Planar,
    Pcm,
}

#[cfg(not(target_arch = "wasm32"))]
impl From<Sample> for ffmpeg::format::Sample {
    fn from(value: Sample) -> Self {
        use ffmpeg::format::sample::Type;
        match value {
            Sample::Float => Self::F32(Type::Packed),
            Sample::Planar => Self::F32(Type::Planar),
            Sample::Pcm => Self::I16(Type::Packed),
        }
    }
}

pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
pub const DEFAULT_BITRATE_KBPS: u32 = 192;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpusBitrateMode {
    #[default]
    Variable,
    Constrained,
    Constant,
}

#[derive(Clone, Copy)]
pub(crate) enum Bitrate {
    Range([u32; 3]),
    Choices(&'static [u32]),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    #[default]
    Opus,
    ShrimplyAac,
    Aac,
    #[cfg(target_os = "macos")]
    AudioToolboxAac,
    Pcm,
    Flac,
    Mp3,
    Vorbis,
}

const MP3_BITRATES: &[u32] = &[
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];

impl Codec {
    pub(super) fn info(
        self,
    ) -> (
        &'static str,
        Option<(&'static str, Sample)>,
        Option<Bitrate>,
    ) {
        let range = Some(Bitrate::Range([32, 512, 8]));
        match self {
            Self::Opus => ("Opus", Some(("libopus", Sample::Float)), range),
            Self::ShrimplyAac => ("Shrimply AAC", None, range),
            Self::Aac => ("AAC", Some(("aac", Sample::Planar)), range),
            #[cfg(target_os = "macos")]
            Self::AudioToolboxAac => ("AudioToolbox AAC", Some(("aac_at", Sample::Pcm)), range),
            Self::Pcm => ("PCM (16-bit)", Some(("pcm_s16le", Sample::Pcm)), None),
            Self::Flac => ("FLAC", Some(("flac", Sample::Pcm)), None),
            Self::Mp3 => (
                "MP3",
                Some(("libmp3lame", Sample::Planar)),
                Some(Bitrate::Choices(MP3_BITRATES)),
            ),
            Self::Vorbis => (
                "Vorbis",
                Some(("libvorbis", Sample::Planar)),
                Some(Bitrate::Range([64, 256, 8])),
            ),
        }
    }

    pub fn ffmpeg_name(self) -> Option<&'static str> {
        self.info().1.map(|(name, _)| name)
    }

    pub fn label(self) -> &'static str {
        self.info().0
    }
    pub(crate) fn bitrate(self) -> Option<Bitrate> {
        self.info().2
    }
    pub(crate) fn available(self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return true;
        #[cfg(not(target_arch = "wasm32"))]
        self.info()
            .1
            .is_none_or(|(name, _)| ffmpeg::codec::encoder::find_by_name(name).is_some())
    }

    pub(crate) fn sample_rates(self) -> Vec<u32> {
        let advertised: &[u32] = match self {
            Self::Opus => &[DEFAULT_SAMPLE_RATE, 24_000, 16_000, 12_000, 8_000],
            Self::Mp3 => &[32_000, 44_100, DEFAULT_SAMPLE_RATE],
            Self::Vorbis => &[44_100, DEFAULT_SAMPLE_RATE],
            _ => &[44_100, DEFAULT_SAMPLE_RATE, 96_000],
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rates) = self
            .ffmpeg_name()
            .and_then(ffmpeg::codec::encoder::find_by_name)
            .and_then(|c| c.audio().ok())
            .and_then(|c| c.rates())
        {
            let supported: Vec<_> = rates.map(|v| v as u32).collect();
            if self == Self::Opus {
                return supported;
            }
            return advertised
                .iter()
                .copied()
                .filter(|v| supported.contains(v))
                .collect();
        }
        advertised.to_vec()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Format {
    Wav,
    Flac,
    Mp3,
    Ogg,
    #[default]
    Opus,
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Opus, Self::Wav, Self::Flac, Self::Mp3, Self::Ogg];

    pub(super) fn info(self) -> (&'static str, &'static str, &'static str, &'static [Codec]) {
        use Codec::*;
        match self {
            Self::Wav => ("wav", "WAV", "wav", &[Pcm]),
            Self::Flac => ("flac", "FLAC", "flac", &[Flac]),
            Self::Mp3 => ("mp3", "MP3", "mp3", &[Mp3]),
            Self::Ogg => ("ogg", "Ogg", "ogg", &[Vorbis, Opus, Flac]),
            Self::Opus => ("opus", "Opus", "ogg", &[Opus]),
        }
    }

    pub fn muxer(self) -> &'static str {
        self.info().2
    }
    pub fn extension(self) -> &'static str {
        self.info().0
    }
    pub fn label(self) -> &'static str {
        self.info().1
    }
    pub fn audio_codecs(self) -> &'static [Codec] {
        self.info().3
    }
}

#[derive(Clone, Copy)]
pub struct ExportSettings {
    pub format: Format,
    pub codec: Codec,
    pub sample_rate: u32,
    pub bitrate_kbps: u32,
    pub opus_bitrate_mode: OpusBitrateMode,
}

impl From<Format> for ExportSettings {
    fn from(format: Format) -> Self {
        Self {
            format,
            codec: format.audio_codecs()[0],
            sample_rate: DEFAULT_SAMPLE_RATE,
            bitrate_kbps: DEFAULT_BITRATE_KBPS,
            opus_bitrate_mode: OpusBitrateMode::default(),
        }
    }
}
