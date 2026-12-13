use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DropShadowModifier {
    pub offset: TimelineValue<panko::Vec2>,
    pub blur_radius: TimelineValue<f32>,
    pub color: TimelineValue<shrimply_property_model::Color<u8>>,
}

impl Default for DropShadowModifier {
    fn default() -> Self {
        Self {
            offset: TimelineValue::<panko::Vec2>::new_const(panko::Vec2::splat(10.0)),
            blur_radius: TimelineValue::<f32>::new_const(10.0),
            color: TimelineValue::<shrimply_property_model::Color<u8>>::new_const(
                shrimply_property_model::Color::<u8>::BLACK.with_alpha(128),
            ),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    DropShadowModifier,
    "Drop shadow",
    number: [blur_radius],
    number2: [offset],
    color: [color],
);
