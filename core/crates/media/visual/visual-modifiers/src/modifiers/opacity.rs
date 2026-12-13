use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpacityModifier {
    pub opacity: TimelineValue<f32>,
}

impl Default for OpacityModifier {
    fn default() -> Self {
        Self {
            opacity: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(OpacityModifier, "Opacity", number: [opacity]);
