use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

pub use shrimply_project_types::{ColorGradingGamut, ColorGradingTransfer};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorGradingModifier {
    pub input_transfer: ColorGradingTransfer,
    pub output_transfer: ColorGradingTransfer,
    pub input_gamut: ColorGradingGamut,
    pub output_gamut: ColorGradingGamut,
    pub kelvin: TimelineValue<f32>,
    pub tint: TimelineValue<f32>,
    pub exposure: TimelineValue<f32>,
    pub highlight_recovery: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    pub midpoint: TimelineValue<f32>,
    pub highlights: TimelineValue<f32>,
    pub shadows: TimelineValue<f32>,
    pub saturation: TimelineValue<f32>,
    pub lift: [TimelineValue<f32>; 3],
    pub gamma: [TimelineValue<f32>; 3],
    pub gain: [TimelineValue<f32>; 3],
    pub offset: [TimelineValue<f32>; 3],
    pub hue_shift: TimelineValue<f32>,
    pub vibrance: TimelineValue<f32>,
    pub mix: TimelineValue<f32>,
    pub hue_center: TimelineValue<f32>,
    pub hue_range: TimelineValue<f32>,
    pub luma_min: TimelineValue<f32>,
    pub luma_max: TimelineValue<f32>,
    pub lut_path: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub use_embedded_braw_lut: bool,
    // Missing values in saved grades use their original post-grade LUT order.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lut_before_grade: bool,
    pub lut_intensity: TimelineValue<f32>,
}

impl Default for ColorGradingModifier {
    fn default() -> Self {
        let c = TimelineValue::new_const;
        let c3 = |v| std::array::from_fn(|_| TimelineValue::new_const(v));
        Self {
            input_transfer: ColorGradingTransfer::Srgb,
            output_transfer: ColorGradingTransfer::Srgb,
            input_gamut: ColorGradingGamut::Rec709,
            output_gamut: ColorGradingGamut::Rec709,
            kelvin: c(5600.0),
            tint: c(0.0),
            exposure: c(0.0),
            highlight_recovery: c(0.0),
            contrast: c(1.0),
            midpoint: c(0.5),
            highlights: c(0.0),
            shadows: c(0.0),
            saturation: c(1.0),
            lift: c3(0.0),
            gamma: c3(1.0),
            gain: c3(1.0),
            offset: c3(0.0),
            hue_shift: c(0.0),
            vibrance: c(0.0),
            mix: c(1.0),
            hue_center: c(0.0),
            hue_range: c(360.0),
            luma_min: c(0.0),
            luma_max: c(1.0),
            lut_path: String::new(),
            use_embedded_braw_lut: false,
            lut_before_grade: true,
            lut_intensity: c(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ColorGradingModifier,
    "Color grading",
    keywords: [
        "lut",
        "3d lut",
        "cube",
        "highlight recovery",
        "white balance",
        "kelvin",
        "log",
        "film",
        "braw",
        "raw",
        "color grade",
        "colour grade",
        "lift gamma gain",
        "primary colors",
        "hue qualifier",
    ],
    fields: [
        kelvin, tint, exposure, highlight_recovery, contrast, midpoint, highlights, shadows,
        saturation, lift, gamma, gain, offset, hue_shift, vibrance, mix, hue_center, hue_range,
        luma_min, luma_max, lut_intensity
    ],
);
