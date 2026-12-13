use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilterModifier {
    #[serde(default)]
    pub mode: FilterMode,
    pub cutoff_hz: TimelineValue<f32>,
    pub resonance: TimelineValue<f32>,
}

impl Default for FilterModifier {
    fn default() -> Self {
        Self {
            mode: FilterMode::default(),
            cutoff_hz: TimelineValue::new_const(5_000.0),
            resonance: TimelineValue::new_const(std::f32::consts::FRAC_1_SQRT_2),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    #[default]
    LowPass,
    HighPass,
}

shrimply_property_model::impl_modifier_model!(
    FilterModifier,
    "Filter",
    keywords: ["low pass", "high pass", "band pass", "cutoff", "EQ"],
    number: [cutoff_hz, resonance],
);
