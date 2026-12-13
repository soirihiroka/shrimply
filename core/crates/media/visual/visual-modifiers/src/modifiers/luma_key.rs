use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LumaKeyModifier {
    pub threshold: TimelineValue<f32>,
    pub softness: TimelineValue<f32>,
    pub invert: bool,
}

impl Default for LumaKeyModifier {
    fn default() -> Self {
        Self {
            threshold: TimelineValue::<f32>::new_const(0.5),
            softness: TimelineValue::<f32>::new_const(0.1),
            invert: false,
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    LumaKeyModifier,
    "Luma key",
    keywords: ["luminance key", "brightness key", "keying", "matte"],
    number: [threshold, softness],
);
