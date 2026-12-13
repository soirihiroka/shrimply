use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharpenModifier {
    pub amount: TimelineValue<f32>,
    pub radius: TimelineValue<f32>,
}

impl Default for SharpenModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::<f32>::new_const(0.5),
            radius: TimelineValue::<f32>::new_const(2.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    SharpenModifier,
    "Sharpen",
    number: [amount, radius],
);
