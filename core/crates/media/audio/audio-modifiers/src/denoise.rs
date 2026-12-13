use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DenoiseModifier {
    #[serde(default)]
    pub engine: DenoiseEngine,
    pub amount: TimelineValue<f32>,
    pub reduction_db: TimelineValue<f32>,
}

impl Default for DenoiseModifier {
    fn default() -> Self {
        Self {
            engine: DenoiseEngine::default(),
            amount: TimelineValue::new_const(1.0),
            reduction_db: TimelineValue::new_const(12.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenoiseEngine {
    #[default]
    Rnnoise,
    DeepFilterNet,
}

shrimply_property_model::impl_modifier_model!(
    DenoiseModifier,
    "Denoise",
    keywords: ["noise removal", "noise reduction", "cleanup", "RNNoise"],
    number: [amount, reduction_db],
);
