use serde::{Deserialize, Deserializer, Serialize};
use shrimply_property_model::{
    DEFAULT_TEXT_FONT_FAMILY, FontFamily, FontVariation, TextDirection, TextFontStyle,
    TextHorizontalAlign, VerticalAlign, timeline_value::TimelineValue,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Text3dModifier {
    pub text: TimelineValue<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_families: Vec<FontFamily>,
    pub font_style: TextFontStyle,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_variations: Vec<FontVariation>,
    pub font_weight: TimelineValue<f32>,
    pub h_align: TextHorizontalAlign,
    pub v_align: VerticalAlign,
    pub direction: TextDirection,
    pub font_size: TimelineValue<f32>,
    pub transform: Transform3d,
    pub depth: TimelineValue<f32>,
    pub roundness: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_smoothness")]
    pub smoothness: TimelineValue<f32>,
    pub material: PbrMaterial,
}

impl Default for Text3dModifier {
    fn default() -> Self {
        Self {
            text: TimelineValue::new_const("Text".to_string()),
            font_families: vec![FontFamily::GoogleFonts {
                name: DEFAULT_TEXT_FONT_FAMILY.to_string(),
            }],
            font_style: TextFontStyle::Normal,
            font_variations: Vec::new(),
            font_weight: TimelineValue::new_const(400.0),
            h_align: TextHorizontalAlign::Center,
            v_align: VerticalAlign::Middle,
            direction: TextDirection::Horizontal,
            font_size: TimelineValue::new_const(DEFAULT_FONT_SIZE),
            transform: Transform3d::default(),
            depth: TimelineValue::new_const(DEFAULT_DEPTH),
            roundness: TimelineValue::new_const(DEFAULT_ROUNDNESS),
            smoothness: TimelineValue::new_const(DEFAULT_SMOOTHNESS),
            material: PbrMaterial::default(),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    Text3dModifier,
    "3D Text",
    keywords: ["extruded text", "type", "typography"],
    fields: [text, font_weight, font_size, transform, depth, roundness, smoothness, material],
);

fn deserialize_smoothness<'de, D>(deserializer: D) -> Result<TimelineValue<f32>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Timeline(TimelineValue<f32>),
        Legacy(f32),
    }
    Ok(match Value::deserialize(deserializer)? {
        Value::Timeline(value) => value,
        Value::Legacy(value) => TimelineValue::new_const(value),
    })
}
