use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::*};

step_enum! {
    pub enum DitheringPattern {
        Bayer2x2 => ("bayer_2x2", "Bayer 2x2"),
        #[default]
        Bayer4x4 => ("bayer_4x4", "Bayer 4x4"),
        Bayer8x8 => ("bayer_8x8", "Bayer 8x8"),
    }
}

step_enum! {
    pub enum DitheringColorMode {
        #[default]
        Color => ("color", "Color"),
        Grayscale => ("grayscale", "Grayscale"),
        Palette => ("palette", "Palette"),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DitheringModifier {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub pattern: TimelineValue<DitheringPattern>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub color_mode: TimelineValue<DitheringColorMode>,
    pub levels: TimelineValue<f32>,
    pub amount: TimelineValue<f32>,
    pub palette: Vec<TimelineValue<Color<u8>>>,
}

impl Default for DitheringModifier {
    fn default() -> Self {
        Self {
            pattern: TimelineValue::new_const(DitheringPattern::Bayer4x4),
            color_mode: TimelineValue::new_const(DitheringColorMode::Color),
            levels: TimelineValue::new_const(4.0),
            amount: TimelineValue::new_const(1.0),
            palette: vec![
                TimelineValue::new_const(Color::<u8>::BLACK),
                TimelineValue::new_const(Color::<u8>::WHITE),
            ],
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    DitheringModifier,
    "Dithering",
    keywords: ["dither", "ordered noise", "error diffusion", "retro"],
    number: [levels, amount],
    color_vec: [palette],
    other: [pattern, color_mode],
);
