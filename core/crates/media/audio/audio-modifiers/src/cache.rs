use serde::{Deserialize, Serialize};

shrimply_property_model::define_modifier! {
    #[serde(default)]
    pub struct CacheModifier("Cache", ["bake", "render cache", "proxy"]) {
        plain format: CacheFormat = CacheFormat::Opus,
        plain opus_quality: OpusCacheQuality = OpusCacheQuality::Balanced,
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum CacheFormat {
    #[default]
    Opus,
    #[strum(to_string = "FLAC")]
    Flac,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum OpusCacheQuality {
    Compact,
    #[default]
    Balanced,
    High,
}

impl OpusCacheQuality {
    pub const fn bitrate(self) -> usize {
        match self {
            Self::Compact => 96_000,
            Self::Balanced => 160_000,
            Self::High => 256_000,
        }
    }
}
