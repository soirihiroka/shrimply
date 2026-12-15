use shrimply_property_model::timeline_value::timeline_struct;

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

timeline_struct! {
    #[derive(PartialEq)]
    #[serde(default)]
    pub struct AudioGenerator {
        plain waveform: AudioWaveform = AudioWaveform::default(),
        tl frequency_hz: f32 = DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ,
        tl pulse_width: f32 = DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH,
        tl seed: f32 = 0.0,
    }
}
