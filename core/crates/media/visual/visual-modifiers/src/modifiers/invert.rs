use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvertModifier {
    pub amount: TimelineValue<f32>,
}

impl Default for InvertModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(InvertModifier, "Invert", number: [amount]);
