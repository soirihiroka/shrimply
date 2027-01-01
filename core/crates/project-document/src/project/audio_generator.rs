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

snake_enum! {
    pub enum KeyboardSound {
        #[default]
        Piano,
        Guitar,
        Bow,
        Flute,
        Clarinet,
        Horn,
        Voice,
        Drums,
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeyboardNote {
    pub id: uuid::Uuid,
    pub start: u32,
    pub length: u32,
    pub pitch: u8,
    pub velocity: u8,
    pub pan: f32,
    #[serde(default)]
    pub attack_ms: Option<u16>,
    #[serde(default)]
    pub release_ms: Option<u16>,
}

impl KeyboardNote {
    pub fn new(pitch: u8, velocity: u8) -> Self {
        Self {
            id: uuid::Uuid::new_v4(),
            start: 0,
            length: 1,
            pitch,
            velocity,
            pan: 0.,
            attack_ms: None,
            release_ms: None,
        }
    }

    /// Unedited notes follow the instrument, even when the player changes it.
    pub fn envelope_ms(&self, sound: KeyboardSound) -> (u16, u16) {
        use KeyboardSound::*;
        let (attack, release) = match sound {
            Drums => (0, 8),
            Piano => (3, 185),
            Guitar => (1, 140),
            Bow => (36, 130),
            Flute => (29, 85),
            Clarinet => (21, 70),
            Horn => (32, 100),
            Voice => (38, 110),
        };
        (
            self.attack_ms.unwrap_or(attack),
            self.release_ms.unwrap_or(release),
        )
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Keyboard {
    pub name: Box<str>,
    pub sound: KeyboardSound,
    pub bpm: u16,
    pub notes: Vec<KeyboardNote>,
}
impl Default for Keyboard {
    fn default() -> Self {
        Self {
            name: "Keyboard".into(),
            sound: KeyboardSound::Piano,
            bpm: 120,
            notes: Vec::new(),
        }
    }
}

impl Keyboard {
    pub const TICKS: u32 = 96;
    pub const GRID: u32 = Self::TICKS / 4;
    pub fn title(&self) -> &str {
        let title = self.name.trim();
        if title.is_empty() { "Keyboard" } else { title }
    }
    pub fn time(&self, ticks: u32) -> super::Time {
        super::Time::from_fraction(
            i64::from(ticks) * 60,
            i64::from(self.bpm.max(1)) * i64::from(Self::TICKS),
        )
    }
}
