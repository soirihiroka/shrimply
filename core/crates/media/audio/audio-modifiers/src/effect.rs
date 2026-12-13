use serde::{Deserialize, Serialize};

use crate::{
    BitcrusherModifier, CacheModifier, ChorusModifier, CloseUpModifier, CompressorModifier,
    DenoiseModifier, DistortionModifier, EchoModifier, EqualizerModifier, FilterModifier,
    GainModifier, LimiterModifier, NoiseGateModifier, PanModifier, PitchModifier, ReverbModifier,
    StereoWidthModifier, TremoloModifier, VoiceChangeModifier, VoiceColorModifier,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "config", rename_all = "snake_case")]
pub enum AudioModifierEffect {
    Cache(CacheModifier),
    Gain(GainModifier),
    Pan(PanModifier),
    Pitch(Box<PitchModifier>),
    Denoise(Box<DenoiseModifier>),
    Equalizer(Box<EqualizerModifier>),
    Filter(Box<FilterModifier>),
    NoiseGate(Box<NoiseGateModifier>),
    StereoWidth(StereoWidthModifier),
    Tremolo(Box<TremoloModifier>),
    Bitcrusher(Box<BitcrusherModifier>),
    Chorus(Box<ChorusModifier>),
    Compressor(Box<CompressorModifier>),
    Limiter(Box<LimiterModifier>),
    Reverb(Box<ReverbModifier>),
    CloseUp(Box<CloseUpModifier>),
    VoiceColor(Box<VoiceColorModifier>),
    Echo(Box<EchoModifier>),
    Distortion(Box<DistortionModifier>),
    VoiceChange(Box<VoiceChangeModifier>),
}

impl AudioModifierEffect {
    pub const CATALOG: &[fn() -> Self] = &[
        || Self::Cache(Default::default()),
        || Self::Gain(Default::default()),
        || Self::Pan(Default::default()),
        || Self::Pitch(Default::default()),
        || Self::Denoise(Default::default()),
        || Self::Equalizer(Default::default()),
        || Self::Filter(Default::default()),
        || Self::NoiseGate(Default::default()),
        || Self::StereoWidth(Default::default()),
        || Self::Tremolo(Default::default()),
        || Self::Bitcrusher(Default::default()),
        || Self::Chorus(Default::default()),
        || Self::Compressor(Default::default()),
        || Self::Limiter(Default::default()),
        || Self::Reverb(Default::default()),
        || Self::CloseUp(Default::default()),
        || Self::VoiceColor(Default::default()),
        || Self::Echo(Default::default()),
        || Self::Distortion(Default::default()),
        || Self::VoiceChange(Default::default()),
    ];
}

shrimply_property_model::impl_modifier_model_enum!(
    AudioModifierEffect,
    Cache,
    Gain,
    Pan,
    Pitch,
    Denoise,
    Equalizer,
    Filter,
    NoiseGate,
    StereoWidth,
    Tremolo,
    Bitcrusher,
    Chorus,
    Compressor,
    Limiter,
    Reverb,
    CloseUp,
    VoiceColor,
    Echo,
    Distortion,
    VoiceChange,
);
