use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColorizeDuotoneModifier {
    pub shadow_color: TimelineValue<shrimply_property_model::Color<u8>>,
    pub highlight_color: TimelineValue<shrimply_property_model::Color<u8>>,
}

impl Default for ColorizeDuotoneModifier {
    fn default() -> Self {
        Self {
            shadow_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::BLACK),
            highlight_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::WHITE),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ColorizeDuotoneModifier,
    "Duotone",
    keywords: ["colorize", "tint", "recolor", "two color", "two colour"],
    color: [shadow_color, highlight_color],
);
