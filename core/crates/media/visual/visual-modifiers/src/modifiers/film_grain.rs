use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilmGrainModifier {
    pub amount: TimelineValue<f32>,
    pub size: TimelineValue<f32>,
    pub colored: TimelineValue<f32>,
    pub seed: TimelineValue<f32>,
}

impl Default for FilmGrainModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::<f32>::new_const(0.1),
            size: TimelineValue::<f32>::new_const(1.0),
            colored: TimelineValue::<f32>::new_const(0.0),
            seed: TimelineValue::<f32>::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    FilmGrainModifier,
    "Noise",
    keywords: ["film grain", "grain", "analog", "texture"],
    number: [amount, size, colored, seed],
);
