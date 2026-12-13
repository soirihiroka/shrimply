#[cfg(feature = "dsp")]
use panko_media::math::audio::{StateVariableFilter, StereoLimiter};
#[cfg(feature = "dsp")]
use shrimply_property_model::Time;

use crate::{
    BitcrusherModifier, CacheModifier, ChorusModifier, CloseUpModifier, CompressorModifier,
    DenoiseModifier, DistortionModifier, EchoModifier, EqualizerModifier, FilterModifier,
    GainModifier, LimiterModifier, NoiseGateModifier, PanModifier, PitchModifier, ReverbModifier,
    StereoWidthModifier, TremoloModifier, VoiceChangeModifier, VoiceColorModifier,
};
#[cfg(feature = "dsp")]
use crate::{
    dsp::{CHANNELS, FilterBank},
    modifiers::{
        BitcrusherState, ChorusState, CloseUpState, DistortionState, EchoState, NoiseGateState,
        ReverbState, VoiceColorState,
    },
};

shrimply_property_model::define_modifier_enum! {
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
}

impl AudioModifierEffect {
    pub fn profiling_label(&self) -> &'static str {
        match self {
            Self::Cache(_) => "Audio effect / Cache",
            Self::Gain(_) => "Audio effect / Gain",
            Self::Pan(_) => "Audio effect / Pan",
            Self::Pitch(_) => "Audio effect / Pitch",
            Self::Denoise(v) => match v.engine {
                crate::DenoiseEngine::Rnnoise => "Audio effect / RNNoise",
                crate::DenoiseEngine::DeepFilterNet => "Audio effect / DeepFilterNet",
            },
            Self::Equalizer(_) => "Audio effect / Equalizer",
            Self::Filter(_) => "Audio effect / Filter",
            Self::NoiseGate(_) => "Audio effect / Noise gate",
            Self::StereoWidth(_) => "Audio effect / Stereo width",
            Self::Tremolo(_) => "Audio effect / Tremolo",
            Self::Bitcrusher(_) => "Audio effect / Bitcrusher",
            Self::Chorus(_) => "Audio effect / Chorus",
            Self::Compressor(_) => "Audio effect / Compressor",
            Self::Limiter(_) => "Audio effect / Limiter",
            Self::Reverb(_) => "Audio effect / Reverb",
            Self::CloseUp(_) => "Audio effect / Close up",
            Self::VoiceColor(_) => "Audio effect / Phone mic",
            Self::Echo(_) => "Audio effect / Echo",
            Self::Distortion(_) => "Audio effect / Distortion",
            Self::VoiceChange(_) => "Audio effect / Pneuma voice change",
        }
    }
}

#[cfg(feature = "dsp")]
pub enum BuiltinDspState {
    Stateless,
    Equalizer([FilterBank<3>; CHANNELS]),
    Filter([StateVariableFilter; CHANNELS]),
    NoiseGate(NoiseGateState),
    Bitcrusher(BitcrusherState),
    Chorus(ChorusState),
    Compressor(f32),
    Limiter(StereoLimiter, f32),
    Reverb(Box<ReverbState>),
    CloseUp(CloseUpState),
    VoiceColor(VoiceColorState),
    Echo(EchoState),
    Distortion(DistortionState),
}

#[cfg(feature = "dsp")]
impl BuiltinDspState {
    pub fn new(effect: &AudioModifierEffect, sr: u32) -> Self {
        match effect {
            AudioModifierEffect::Equalizer(v) => Self::Equalizer(v.init_dsp(sr)),
            AudioModifierEffect::Filter(v) => Self::Filter(v.init_dsp(sr)),
            AudioModifierEffect::NoiseGate(v) => Self::NoiseGate(v.init_dsp()),
            AudioModifierEffect::Bitcrusher(v) => Self::Bitcrusher(v.init_dsp()),
            AudioModifierEffect::Chorus(v) => Self::Chorus(v.init_dsp(sr)),
            AudioModifierEffect::Compressor(_) => Self::Compressor(0.0),
            AudioModifierEffect::Limiter(v) => {
                let (unit, ms) = v.init_dsp(sr);
                Self::Limiter(unit, ms)
            }
            AudioModifierEffect::Reverb(v) => Self::Reverb(v.init_dsp(sr)),
            AudioModifierEffect::CloseUp(v) => Self::CloseUp(v.init_dsp(sr)),
            AudioModifierEffect::VoiceColor(v) => Self::VoiceColor(v.init_dsp(sr)),
            AudioModifierEffect::Echo(v) => Self::Echo(v.init_dsp(sr)),
            AudioModifierEffect::Distortion(v) => Self::Distortion(v.init_dsp()),
            _ => Self::Stateless,
        }
    }

    pub fn warmup_frames(&self, sr: u32) -> usize {
        match self {
            Self::Limiter(..) => sr as usize / 200,
            Self::Reverb(s) => s.warmup_frames,
            Self::VoiceColor(s) => s.warmup,
            Self::Echo(s) => s.warmup,
            Self::Chorus(_) => (0.04 * sr as f32).ceil() as usize,
            _ => 0,
        }
    }

    pub fn latency_frames(&self) -> usize {
        match self {
            Self::Limiter(u, _) => u.latency_frames(),
            _ => 0,
        }
    }

    pub fn process(
        &mut self,
        effect: &AudioModifierEffect,
        samples: &mut [f32],
        start: Time,
        sr: u32,
    ) -> Result<(), String> {
        match (effect, self) {
            (AudioModifierEffect::Cache(_) | AudioModifierEffect::VoiceChange(_), Self::Stateless) => {}
            (AudioModifierEffect::Gain(v), _) => v.process(samples, start, sr),
            (AudioModifierEffect::Pan(v), _) => v.process(samples, start, sr),
            (AudioModifierEffect::StereoWidth(v), _) => v.process(samples, start, sr),
            (AudioModifierEffect::Tremolo(v), _) => v.process(samples, start, sr),
            (AudioModifierEffect::Equalizer(v), Self::Equalizer(s)) => v.process(s, samples),
            (AudioModifierEffect::Filter(v), Self::Filter(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::NoiseGate(v), Self::NoiseGate(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::Bitcrusher(v), Self::Bitcrusher(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::Chorus(v), Self::Chorus(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::Compressor(v), Self::Compressor(env)) => v.process(env, samples, start, sr),
            (AudioModifierEffect::Limiter(v), Self::Limiter(u, ms)) => v.process(u, ms, samples, start, sr),
            (AudioModifierEffect::Reverb(v), Self::Reverb(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::CloseUp(v), Self::CloseUp(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::VoiceColor(v), Self::VoiceColor(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::Echo(v), Self::Echo(s)) => v.process(s, samples, start, sr),
            (AudioModifierEffect::Distortion(v), Self::Distortion(s)) => v.process(s, samples, start, sr),
            _ => return Err("audio modifier processor state mismatch".to_string()),
        }
        Ok(())
    }
}
