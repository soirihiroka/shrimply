use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChromaKeyModifier {
    pub key_color: TimelineValue<shrimply_property_model::Color<u8>>,
    pub similarity: TimelineValue<f32>,
    pub softness: TimelineValue<f32>,
    pub spill_suppression: TimelineValue<f32>,
}

impl Default for ChromaKeyModifier {
    fn default() -> Self {
        Self {
            key_color: TimelineValue::<Color<u8>>::new_const(Color::<u8>::from_rgb(0, 255, 0)),
            similarity: TimelineValue::<f32>::new_const(0.35),
            softness: TimelineValue::<f32>::new_const(0.1),
            spill_suppression: TimelineValue::<f32>::new_const(0.5),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ChromaKeyModifier,
    "Chroma key",
    keywords: ["green screen", "blue screen", "keying"],
    number: [similarity, softness, spill_suppression],
    color: [key_color],
);
