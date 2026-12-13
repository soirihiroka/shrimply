use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ColorCorrectionModifier {
    pub exposure: TimelineValue<f32>,
    pub gamma: TimelineValue<f32>,
    pub temperature: TimelineValue<f32>,
    pub tint: TimelineValue<f32>,
    pub brightness: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    pub hue_degrees: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    pub value: TimelineValue<f32>,
}

impl Default for ColorCorrectionModifier {
    fn default() -> Self {
        Self {
            exposure: TimelineValue::<f32>::new_const(0.0),
            gamma: TimelineValue::<f32>::new_const(1.0),
            temperature: TimelineValue::<f32>::new_const(0.0),
            tint: TimelineValue::<f32>::new_const(0.0),
            brightness: TimelineValue::<f32>::new_const(0.0),
            contrast: TimelineValue::<f32>::new_const(0.0),
            hue_degrees: TimelineValue::<f32>::new_const(0.0),
            saturation: TimelineValue::<f32>::new_const(1.0),
            value: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ColorCorrectionModifier,
    "Color correction",
    keywords: [
        "color grade",
        "colour grade",
        "grading",
        "exposure",
        "contrast",
    ],
    number: [
        exposure,
        gamma,
        temperature,
        tint,
        brightness,
        contrast,
        hue_degrees,
        saturation,
        value,
    ],
);
