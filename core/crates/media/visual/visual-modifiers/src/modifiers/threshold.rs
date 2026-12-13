use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThresholdModifier {
    pub threshold: TimelineValue<f32>,
    pub low_color: TimelineValue<shrimply_property_model::Color<u8>>,
    pub high_color: TimelineValue<shrimply_property_model::Color<u8>>,
}

impl Default for ThresholdModifier {
    fn default() -> Self {
        Self {
            threshold: TimelineValue::<f32>::new_const(0.5),
            low_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::BLACK),
            high_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::WHITE),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ThresholdModifier,
    "Threshold",
    number: [threshold],
    color: [low_color, high_color],
);
