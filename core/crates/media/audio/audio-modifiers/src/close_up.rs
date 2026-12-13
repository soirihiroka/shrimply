use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CloseUpModifier {
    pub distance_cm: TimelineValue<f32>,
}

impl Default for CloseUpModifier {
    fn default() -> Self {
        Self {
            distance_cm: TimelineValue::new_const(15.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    CloseUpModifier,
    "Close up",
    keywords: ["close mic", "intimate", "proximity", "warm", "podcast"],
    number: [distance_cm],
);
