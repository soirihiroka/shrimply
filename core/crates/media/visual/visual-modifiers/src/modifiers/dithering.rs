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

timeline_struct! {
    pub struct DitheringModifier {
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl pattern: DitheringPattern = DitheringPattern::Bayer4x4,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl color_mode: DitheringColorMode = DitheringColorMode::Color,
        tl levels: f32 = 4.0,
        tl amount: f32 = 1.0,
        sub palette: Vec<TimelineValue<Color<u8>>> = vec![
            TimelineValue::new_const(Color::<u8>::BLACK),
            TimelineValue::new_const(Color::<u8>::WHITE),
        ],
    }
}

impl super::ModifierModel for DitheringModifier {
    fn display_name(&self) -> &'static str {
        "Dithering"
    }

    fn keywords(&self) -> &'static [&'static str] {
        &["dither", "ordered noise", "error diffusion", "retro"]
    }
}
