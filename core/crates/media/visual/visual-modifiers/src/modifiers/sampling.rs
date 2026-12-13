use serde::{Deserialize, Serialize};
use shrimply_property_model::{VideoSampleMethod, timeline_value::TimelineValue};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SamplingModifier {
    pub method: TimelineValue<VideoSampleMethod>,
}

impl Default for SamplingModifier {
    fn default() -> Self {
        Self {
            method: TimelineValue::new_const(VideoSampleMethod::Lanczos3),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    SamplingModifier,
    "Sampling",
    keywords: ["filtering", "nearest", "linear", "interpolation"],
    sample_method: [method],
);
