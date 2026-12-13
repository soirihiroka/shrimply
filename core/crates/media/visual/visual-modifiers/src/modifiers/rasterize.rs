use serde::{Deserialize, Serialize};
use shrimply_property_model::{VideoSampleMethod, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RasterizeModifier {
    #[serde(default)]
    marker: bool,
    #[serde(
        default,
        deserialize_with = "shrimply_property_model::timeline_value::deserialize_timeline_value"
    )]
    pub sample_method: TimelineValue<VideoSampleMethod>,
    #[serde(default)]
    size: TimelineValue<panko::Vec2>,
}

impl Default for RasterizeModifier {
    fn default() -> Self {
        Self::new(panko::Vec2::ZERO)
    }
}

impl RasterizeModifier {
    pub fn new(size: panko::Vec2) -> Self {
        Self {
            marker: false,
            sample_method: TimelineValue::new_const(Default::default()),
            size: TimelineValue::new_const(size),
        }
    }

    pub fn size(&self) -> &TimelineValue<panko::Vec2> {
        &self.size
    }
}

shrimply_property_model::impl_modifier_model!(
    RasterizeModifier,
    "Rasterize",
    number2: [size],
    sample_method: [sample_method],
);
