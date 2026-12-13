use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

use crate::default_true;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PitchModifier {
    pub semitones: TimelineValue<f32>,
    #[serde(default = "default_formant_semitones")]
    pub formant_semitones: TimelineValue<f32>,
    #[serde(default = "default_true")]
    pub preserve_formants: bool,
    #[serde(default)]
    pub quality: PitchQuality,
    #[serde(default = "default_true")]
    pub link_channels: bool,
}

impl Default for PitchModifier {
    fn default() -> Self {
        Self {
            semitones: TimelineValue::new_const(0.0),
            formant_semitones: default_formant_semitones(),
            preserve_formants: true,
            quality: PitchQuality::default(),
            link_channels: true,
        }
    }
}

fn default_formant_semitones() -> TimelineValue<f32> {
    TimelineValue::new_const(0.0)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchQuality {
    LowLatency,
    #[default]
    Balanced,
}

shrimply_property_model::impl_modifier_model!(
    PitchModifier,
    "Pitch",
    keywords: ["transpose", "semitones", "formant", "tune"],
    number: [semitones, formant_semitones],
);
