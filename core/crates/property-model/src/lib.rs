pub use shrimply_timeline_value::{ShapeKind, ShapeRoundingStrategy};
pub mod modifier_model;
pub mod param;
pub mod timeline_value;

pub use param::{DynamicControl, DynamicValue, NumberRange, Param};

pub use panko::{Color, LayerBlendMode};
use serde::{Deserialize, Serialize};
pub use shrimply_project_types::VideoSampleMethod;
pub use shrimply_timeline_value::{
    FRACTION_ZERO, Time, deserialize_fraction, fraction_as_f64, fraction_as_label,
    fraction_denominator, fraction_from_f64, fraction_from_integer, fraction_is_finite,
    fraction_new, fraction_numerator, serialize_fraction,
};

pub const DEFAULT_TEXT_FONT_FAMILY: &str = ika_fonts::Font::DEFAULT_SANS_SERIF_FAMILY;

pub use ika_fonts::FontFamily;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TextFontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FontVariation {
    pub axis: String,
    pub value: f32,
}

#[derive(Clone, Copy, Debug, Default, Hash, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TextHorizontalAlign {
    Left,
    #[default]
    Center,
    Right,
    Fill,
}

#[derive(Clone, Copy, Debug, Default, Hash, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TextDirection {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, Hash, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlign {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureAddressMode {
    #[default]
    Transparent,
    ClampToEdge,
    Repeat,
    MirrorRepeat,
    BlurredMirror,
    Stochastic,
}

macro_rules! step_type {
    ($ty:ident, $default:ident, [$(($var:ident, $key:literal, $label:literal, $icon:expr)),+ $(,)?]) => {
        shrimply_timeline_value::timeline_step_type!(
            $ty,
            $ty::$default,
            &[$(shrimply_timeline_value::TimelineStepVariant {
                value: $ty::$var,
                key: $key,
                label: $label,
                icon: $icon,
            }),+]
        );
    };
}

step_type!(
    TextFontStyle,
    Normal,
    [
        (Normal, "normal", "Normal", None),
        (Italic, "italic", "Italic", None),
        (Oblique, "oblique", "Oblique", None),
    ]
);
step_type!(
    TextHorizontalAlign,
    Center,
    [
        (Left, "left", "Left", Some("text-left-symbolic")),
        (Center, "center", "Center", Some("text-center-symbolic")),
        (Right, "right", "Right", Some("text-right-symbolic")),
        (Fill, "fill", "Fill", Some("text-fill-symbolic")),
    ]
);
step_type!(
    VerticalAlign,
    Bottom,
    [
        (Top, "top", "Top", Some("valign-start-symbolic")),
        (Middle, "middle", "Middle", Some("valign-center-symbolic")),
        (Bottom, "bottom", "Bottom", Some("valign-end-symbolic")),
    ]
);
step_type!(
    TextDirection,
    Horizontal,
    [
        (
            Horizontal,
            "horizontal",
            "Horizontal",
            Some("text-direction-horizontal-symbolic")
        ),
        (
            Vertical,
            "vertical",
            "Vertical",
            Some("text-direction-vertical-symbolic")
        ),
    ]
);
step_type!(
    TextureAddressMode,
    Transparent,
    [
        (Transparent, "transparent", "Transparent", None),
        (ClampToEdge, "clamp", "Clamp to edge", None),
        (Repeat, "repeat", "Repeat", None),
        (MirrorRepeat, "mirror", "Mirror repeat", None),
        (BlurredMirror, "blurred_mirror", "Blurred mirror", None),
        (Stochastic, "stochastic", "Stochastic", None),
    ]
);

shrimply_timeline_value::timeline_struct! {
    pub struct VisualEdges {
        tl top: f32 = 0.0,
        tl right: f32 = 0.0,
        tl bottom: f32 = 0.0,
        tl left: f32 = 0.0,
    }
}
