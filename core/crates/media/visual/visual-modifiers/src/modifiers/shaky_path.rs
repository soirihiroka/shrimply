use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

fn default_amplitude() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(4.0)
}

fn default_step_size() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(10.0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShakyPathModifier {
    #[serde(default = "default_amplitude")]
    pub amplitude: TimelineValue<f32>,
    #[serde(default = "default_step_size")]
    pub step_size: TimelineValue<f32>,
    #[serde(default)]
    pub seed: TimelineValue<f32>,
    #[serde(default)]
    pub evolution: TimelineValue<f32>,
}

impl Default for ShakyPathModifier {
    fn default() -> Self {
        Self {
            amplitude: default_amplitude(),
            step_size: default_step_size(),
            seed: TimelineValue::<f32>::new_const(0.0),
            evolution: TimelineValue::<f32>::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ShakyPathModifier,
    "Shaky path",
    keywords: ["shake", "jitter", "wiggle", "distortion", "warp", "roughen"],
    number: [amplitude, step_size, seed, evolution],
);
