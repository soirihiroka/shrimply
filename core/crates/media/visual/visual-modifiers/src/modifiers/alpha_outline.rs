use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlphaOutlineModifier {
    pub width: TimelineValue<f32>,
    pub color: TimelineValue<shrimply_property_model::Color<u8>>,
}

impl Default for AlphaOutlineModifier {
    fn default() -> Self {
        Self {
            width: TimelineValue::<f32>::new_const(3.0),
            color: TimelineValue::<shrimply_property_model::Color<u8>>::new_const(
                shrimply_property_model::Color::<u8>::BLACK,
            ),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    AlphaOutlineModifier,
    "Alpha outline",
    keywords: ["stroke", "border", "contour", "edge"],
    number: [width],
    color: [color],
);
