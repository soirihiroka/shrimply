use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    modifier_model::{VisitTimelines, impl_visit_timelines},
    timeline_value::TimelineValue,
};
use uuid::Uuid;

pub const DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ: f32 = 440.0;
pub const DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH: f32 = 0.5;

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
pub enum AudioWaveform {
    #[default]
    Sine,
    #[strum(to_string = "Square / Pulse")]
    SquarePulse,
    Triangle,
    Sawtooth,
    #[strum(to_string = "White Noise")]
    WhiteNoise,
    #[strum(to_string = "Pink Noise")]
    PinkNoise,
    #[strum(to_string = "Brown Noise")]
    BrownNoise,
}

impl AudioWaveform {
    pub fn is_noise(self) -> bool {
        matches!(self, Self::WhiteNoise | Self::PinkNoise | Self::BrownNoise)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioGenerator {
    pub waveform: AudioWaveform,
    pub frequency_hz: TimelineValue<f32>,
    pub pulse_width: TimelineValue<f32>,
    pub seed: TimelineValue<f32>,
}

impl Default for AudioGenerator {
    fn default() -> Self {
        Self {
            waveform: AudioWaveform::default(),
            frequency_hz: TimelineValue::new_const(DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ),
            pulse_width: TimelineValue::new_const(DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH),
            seed: TimelineValue::new_const(0.0),
        }
    }
}

impl_visit_timelines!(AudioGenerator, fields: [frequency_hz, pulse_width, seed]);

impl AudioGenerator {
    pub fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }
}
