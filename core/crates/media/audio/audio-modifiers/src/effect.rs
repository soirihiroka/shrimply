#[cfg(feature = "dsp")]
use shrimply_property_model::Time;

#[cfg(feature = "dsp")]
use crate::dsp::AudioDsp;
use crate::{
    BitcrusherModifier, CacheModifier, ChorusModifier, CloseUpModifier, CompressorModifier,
    DenoiseModifier, DistortionModifier, EchoModifier, EqualizerModifier, FilterModifier,
    GainModifier, LimiterModifier, LoudnessNormalizeModifier, NoiseGateModifier, PanModifier,
    ParametricEqModifier, PitchModifier, ReverbModifier, StereoWidthModifier, TremoloModifier,
    VoiceChangeModifier, VoiceColorModifier,
};

macro_rules! define_audio_effects {
    ($($name:ident($ty:ty) => $label:literal,)+) => {
        shrimply_property_model::define_modifier_enum! {
            #[serde(tag = "kind", content = "config", rename_all = "snake_case")]
            pub enum AudioModifierEffect {
                $($name($ty),)+
            }
        }

        impl AudioModifierEffect {
            pub fn profiling_label(&self) -> &'static str {
                if let Self::Denoise(v) = self {
                    return match v.engine {
                        crate::DenoiseEngine::Rnnoise => "Audio effect / RNNoise",
                        crate::DenoiseEngine::DeepFilterNet => "Audio effect / DeepFilterNet",
                    };
                }
                match self {
                    $(Self::$name(_) => $label,)+
                }
            }
        }

        #[cfg(feature = "dsp")]
        pub struct BuiltinDspState(BuiltinDspStateInner);

        #[cfg(feature = "dsp")]
        enum BuiltinDspStateInner {
            Stateless,
            $($name(<$ty as AudioDsp>::State),)+
        }

        #[cfg(feature = "dsp")]
        impl BuiltinDspState {
            pub const fn stateless() -> Self {
                Self(BuiltinDspStateInner::Stateless)
            }

            pub fn new(effect: &AudioModifierEffect, sr: u32) -> Self {
                Self(match effect {
                    $(AudioModifierEffect::$name(v) => BuiltinDspStateInner::$name(v.init_dsp(sr)),)+
                })
            }

            pub fn warmup_frames(&self, sr: u32) -> usize {
                match &self.0 {
                    BuiltinDspStateInner::Stateless => 0,
                    $(BuiltinDspStateInner::$name(s) => <$ty as AudioDsp>::warmup_frames(s, sr),)+
                }
            }

            pub fn latency_frames(&self) -> usize {
                match &self.0 {
                    BuiltinDspStateInner::Stateless => 0,
                    $(BuiltinDspStateInner::$name(s) => <$ty as AudioDsp>::latency_frames(s),)+
                }
            }

            pub fn process(
                &mut self,
                effect: &AudioModifierEffect,
                samples: &mut [f32],
                start: Time,
                sr: u32,
            ) -> Result<(), String> {
                match (effect, &mut self.0) {
                    (_, BuiltinDspStateInner::Stateless) => {}
                    $((AudioModifierEffect::$name(v), BuiltinDspStateInner::$name(s)) => {
                        v.process_dsp(s, samples, start, sr);
                    })+
                    _ => return Err("audio modifier processor state mismatch".to_string()),
                }
                Ok(())
            }
        }
    };
}

define_audio_effects! {
    Cache(CacheModifier) => "Audio effect / Cache",
    Gain(GainModifier) => "Audio effect / Gain",
    Pan(PanModifier) => "Audio effect / Pan",
    Pitch(Box<PitchModifier>) => "Audio effect / Pitch",
    Denoise(Box<DenoiseModifier>) => "Audio effect / Denoise",
    Equalizer(Box<EqualizerModifier>) => "Audio effect / Equalizer",
    ParametricEq(Box<ParametricEqModifier>) => "Audio effect / Parametric EQ",
    LoudnessNormalize(Box<LoudnessNormalizeModifier>) => "Audio effect / Loudness normalize",
    Filter(Box<FilterModifier>) => "Audio effect / Filter",
    NoiseGate(Box<NoiseGateModifier>) => "Audio effect / Noise gate",
    StereoWidth(StereoWidthModifier) => "Audio effect / Stereo width",
    Tremolo(Box<TremoloModifier>) => "Audio effect / Tremolo",
    Bitcrusher(Box<BitcrusherModifier>) => "Audio effect / Bitcrusher",
    Chorus(Box<ChorusModifier>) => "Audio effect / Chorus",
    Compressor(Box<CompressorModifier>) => "Audio effect / Compressor",
    Limiter(Box<LimiterModifier>) => "Audio effect / Limiter",
    Reverb(Box<ReverbModifier>) => "Audio effect / Reverb",
    CloseUp(Box<CloseUpModifier>) => "Audio effect / Close up",
    VoiceColor(Box<VoiceColorModifier>) => "Audio effect / Phone mic",
    Echo(Box<EchoModifier>) => "Audio effect / Echo",
    Distortion(Box<DistortionModifier>) => "Audio effect / Distortion",
    VoiceChange(Box<VoiceChangeModifier>) => "Audio effect / Pneuma voice change",
}
