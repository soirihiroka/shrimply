use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceColorModifier {
    pub amount: TimelineValue<f32>,
    #[serde(default = "super::default_true")]
    pub auto_level: bool,
}

impl Default for VoiceColorModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::new_const(0.35),
            auto_level: true,
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    VoiceColorModifier,
    "Phone mic",
    keywords: ["microphone", "phone", "recording", "preamp", "AGC"],
    number: [amount],
);
