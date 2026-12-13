use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PosterizeModifier {
    pub levels: TimelineValue<f32>,
}

impl Default for PosterizeModifier {
    fn default() -> Self {
        Self {
            levels: TimelineValue::<f32>::new_const(8.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(PosterizeModifier, "Posterize", number: [levels]);
