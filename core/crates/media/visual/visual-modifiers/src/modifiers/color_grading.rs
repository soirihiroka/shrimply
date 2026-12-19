use shrimply_property_model::timeline_value::*;

pub use shrimply_project_types::{ColorGradingGamut, ColorGradingTransfer};

fn const_rgb(v: f32) -> [TimelineValue<f32>; 3] {
    std::array::from_fn(|_| TimelineValue::new_const(v))
}

timeline_struct! {
    #[serde(default)]
    pub struct ColorGradingModifier {
        tl kelvin: f32 = 5600.0,
        tl tint: f32 = 0.0,
        tl exposure: f32 = 0.0,
        tl highlight_recovery: f32 = 0.0,
        tl contrast: f32 = 1.0,
        tl midpoint: f32 = 0.5,
        tl highlights: f32 = 0.0,
        tl shadows: f32 = 0.0,
        tl saturation: f32 = 1.0,
        sub lift: [TimelineValue<f32>; 3] = const_rgb(0.0),
        sub gamma: [TimelineValue<f32>; 3] = const_rgb(1.0),
        sub gain: [TimelineValue<f32>; 3] = const_rgb(1.0),
        sub offset: [TimelineValue<f32>; 3] = const_rgb(0.0),
        tl lift_saturation: f32 = 1.0,
        tl gamma_saturation: f32 = 1.0,
        tl gain_saturation: f32 = 1.0,
        tl hue_shift: f32 = 0.0,
        tl vibrance: f32 = 0.0,
        tl mix: f32 = 1.0,
        tl hue_center: f32 = 0.0,
        tl hue_range: f32 = 360.0,
        tl luma_min: f32 = 0.0,
        tl luma_max: f32 = 1.0,
    }
}

impl super::ModifierModel for ColorGradingModifier {
    fn display_name(&self) -> &'static str {
        "Color grading"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "color grade",
            "colour grade",
            "wheels",
            "lift gamma gain",
            "primary colors",
            "white balance",
            "kelvin",
            "highlight recovery",
            "hue qualifier",
        ]
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct ColorSpaceTransformModifier {
        plain input_transfer: ColorGradingTransfer = ColorGradingTransfer::Srgb,
        plain input_gamut: ColorGradingGamut = ColorGradingGamut::Rec709,
        plain output_transfer: ColorGradingTransfer = ColorGradingTransfer::Srgb,
        plain output_gamut: ColorGradingGamut = ColorGradingGamut::Rec709,
    }
}

impl super::ModifierModel for ColorSpaceTransformModifier {
    fn display_name(&self) -> &'static str {
        "Color space transform"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "cst",
            "color space",
            "colour space",
            "transfer",
            "gamut",
            "log",
            "aces",
            "rec709",
            "rec2020",
            "slog",
            "logc",
            "braw",
            "raw",
            "hdr",
        ]
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct LutModifier {
        plain lut_path: String = String::new(),
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        plain use_embedded_braw_lut: bool = false,
        tl intensity: f32 = 1.0,
    }
}

impl super::ModifierModel for LutModifier {
    fn display_name(&self) -> &'static str {
        "LUT"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &[
            "lut", "3d lut", "1d lut", "cube", "spi1d", "spi3d", "film", "look", "braw",
        ]
    }
}
