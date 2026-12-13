use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

fn default_amplitude() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(2.0)
}

fn default_spacing() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(12.0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PathOffsetModifier {
    #[serde(default = "default_amplitude")]
    pub amplitude: TimelineValue<f32>,
    #[serde(default = "default_spacing")]
    pub spacing: TimelineValue<f32>,
    #[serde(default)]
    pub seed: TimelineValue<f32>,
    #[serde(default)]
    pub evolution: TimelineValue<f32>,
}

impl Default for PathOffsetModifier {
    fn default() -> Self {
        Self {
            amplitude: default_amplitude(),
            spacing: default_spacing(),
            seed: TimelineValue::<f32>::new_const(0.0),
            evolution: TimelineValue::<f32>::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    PathOffsetModifier,
    "Path offset",
    keywords: ["wiggle", "wave", "displace", "distortion", "warp"],
    number: [amplitude, spacing, seed, evolution],
);
