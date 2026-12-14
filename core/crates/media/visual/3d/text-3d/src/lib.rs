use shrimply_property_model::{
    DEFAULT_TEXT_FONT_FAMILY, FontFamily, FontVariation, TextDirection, TextFontStyle,
    TextHorizontalAlign, VerticalAlign,
    modifier_model::ModifierModel,
    timeline_value::{deserialize_timeline_value, timeline_struct},
};
use shrimply_scene_3d::{PbrMaterial, Transform3d};

#[cfg(all(feature = "mesh", not(target_arch = "wasm32")))]
mod mesh;
#[cfg(all(feature = "mesh", not(target_arch = "wasm32")))]
pub use ika_fonts::native::register_application_font;
#[cfg(all(feature = "mesh", not(target_arch = "wasm32")))]
pub use mesh::{Geometry, Text3dError, generate_mesh};

pub const MIN_SMOOTHNESS: f32 = 1.0;
pub const MAX_SMOOTHNESS: f32 = 12.0;
pub const DEFAULT_SMOOTHNESS: f32 = 4.0;
pub const DEFAULT_FONT_SIZE: f32 = 1.0;
pub const DEFAULT_DEPTH: f32 = 0.2;
pub const DEFAULT_ROUNDNESS: f32 = 0.03;

timeline_struct! {
    #[serde(default)]
    pub struct Text3dModifier {
        tl text: String = "Text".to_string(),
        #[serde(skip_serializing_if = "Vec::is_empty")]
        plain font_families: Vec<FontFamily> = vec![FontFamily::GoogleFonts {
            name: DEFAULT_TEXT_FONT_FAMILY.to_string(),
        }],
        plain font_style: TextFontStyle = TextFontStyle::Normal,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        plain font_variations: Vec<FontVariation> = Vec::new(),
        tl font_weight: f32 = 400.0,
        plain h_align: TextHorizontalAlign = TextHorizontalAlign::Center,
        plain v_align: VerticalAlign = VerticalAlign::Middle,
        plain direction: TextDirection = TextDirection::Horizontal,
        tl font_size: f32 = DEFAULT_FONT_SIZE,
        sub transform: Transform3d = Transform3d::default(),
        tl depth: f32 = DEFAULT_DEPTH,
        tl roundness: f32 = DEFAULT_ROUNDNESS,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl smoothness: f32 = DEFAULT_SMOOTHNESS,
        sub material: PbrMaterial = PbrMaterial::default(),
    }
}

impl ModifierModel for Text3dModifier {
    fn display_name(&self) -> &'static str {
        "3D Text"
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["extruded text", "type", "typography"]
    }
}
