use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EdgeDetectionModifier {
    pub amount: TimelineValue<f32>,
    pub edge_color: TimelineValue<shrimply_property_model::Color<u8>>,
    pub background_color: TimelineValue<shrimply_property_model::Color<u8>>,
}

impl Default for EdgeDetectionModifier {
    fn default() -> Self {
        Self {
            amount: TimelineValue::<f32>::new_const(1.0),
            edge_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::WHITE),
            background_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::BLACK),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    EdgeDetectionModifier,
    "Edge detection",
    number: [amount],
    color: [edge_color, background_color],
);
