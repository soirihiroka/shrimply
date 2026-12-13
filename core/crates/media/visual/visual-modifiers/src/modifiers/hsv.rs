use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HsvModifier {
    pub hue_degrees: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    pub value: TimelineValue<f32>,
}

impl Default for HsvModifier {
    fn default() -> Self {
        Self {
            hue_degrees: TimelineValue::new_const(0.0),
            saturation: TimelineValue::new_const(1.0),
            value: TimelineValue::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    HsvModifier,
    "HSV",
    keywords: ["hue", "saturation", "value", "color", "colour"],
    number: [hue_degrees, saturation, value],
);
