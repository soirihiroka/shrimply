use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GaussianBlurChannels {
    #[default]
    Rgba,
    Rgb,
    Alpha,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GaussianBlurModifier {
    pub radius: TimelineValue<panko::Vec2>,
    #[serde(default)]
    pub channels: GaussianBlurChannels,
}

impl Default for GaussianBlurModifier {
    fn default() -> Self {
        Self {
            radius: TimelineValue::new_const(panko::Vec2::splat(10.0)),
            channels: GaussianBlurChannels::Rgba,
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    GaussianBlurModifier,
    "Gaussian blur",
    number2: [radius],
);
