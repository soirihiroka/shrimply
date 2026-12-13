use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HalftoneMode {
    #[default]
    Monochrome,
    RgbDots,
    CmykDots,
}

shrimply_property_model::timeline_value::timeline_step_type!(
    HalftoneMode,
    HalftoneMode::Monochrome,
    &[
        TimelineStepVariant {
            value: HalftoneMode::Monochrome,
            key: "monochrome",
            label: "Monochrome",
            icon: None
        },
        TimelineStepVariant {
            value: HalftoneMode::RgbDots,
            key: "rgb_dots",
            label: "RGB dots",
            icon: None
        },
        TimelineStepVariant {
            value: HalftoneMode::CmykDots,
            key: "cmyk_dots",
            label: "CMYK dots",
            icon: None
        },
    ]
);

fn default_rgb_distance() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(4.0)
}

fn default_channel_angle_offset() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(30.0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HalftoneModifier {
    pub size: TimelineValue<f32>,
    pub angle_degrees: TimelineValue<f32>,
    pub contrast: TimelineValue<f32>,
    #[serde(default, deserialize_with = "deserialize_timeline_value")]
    pub mode: TimelineValue<HalftoneMode>,
    #[serde(default = "default_rgb_distance")]
    pub rgb_distance: TimelineValue<f32>,
    #[serde(default = "default_channel_angle_offset")]
    pub channel_angle_offset: TimelineValue<f32>,
}

impl Default for HalftoneModifier {
    fn default() -> Self {
        Self {
            size: TimelineValue::<f32>::new_const(8.0),
            angle_degrees: TimelineValue::<f32>::new_const(45.0),
            contrast: TimelineValue::<f32>::new_const(1.0),
            mode: TimelineValue::new_const(HalftoneMode::Monochrome),
            rgb_distance: default_rgb_distance(),
            channel_angle_offset: default_channel_angle_offset(),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    HalftoneModifier,
    "Halftone",
    keywords: ["dots", "comic", "print", "newspaper"],
    number: [
        size,
        angle_degrees,
        contrast,
        rgb_distance,
        channel_angle_offset,
    ],
    other: [mode],
);
