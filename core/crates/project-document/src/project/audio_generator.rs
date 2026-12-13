use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    modifier_model::{VisitTimelines, impl_visit_timelines},
    timeline_value::TimelineValue,
};
use uuid::Uuid;

pub const DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ: f32 = 440.0;
pub const DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH: f32 = 0.5;

snake_enum! {
    #[derive(strum::Display, strum::EnumIter)]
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
}

impl AudioWaveform {
    pub fn is_noise(self) -> bool {
        matches!(self, Self::WhiteNoise | Self::PinkNoise | Self::BrownNoise)
    }
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct AudioGenerator {
        pub waveform: AudioWaveform,
        pub frequency_hz: TimelineValue<f32> = TimelineValue::new_const(DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ),
        pub pulse_width: TimelineValue<f32> = TimelineValue::new_const(DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH),
        pub seed: TimelineValue<f32>,
    }
}

impl_visit_timelines!(AudioGenerator, fields: [frequency_hz, pulse_width, seed]);

impl AudioGenerator {
    pub fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }
}
