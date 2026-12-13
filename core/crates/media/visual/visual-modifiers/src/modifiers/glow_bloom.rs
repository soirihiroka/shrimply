use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GlowBloomModifier {
    pub threshold: TimelineValue<f32>,
    pub radius: TimelineValue<f32>,
    pub intensity: TimelineValue<f32>,
}

impl Default for GlowBloomModifier {
    fn default() -> Self {
        Self {
            threshold: TimelineValue::<f32>::new_const(0.7),
            radius: TimelineValue::<f32>::new_const(10.0),
            intensity: TimelineValue::<f32>::new_const(1.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    GlowBloomModifier,
    "Glow",
    keywords: ["bloom", "glare", "halo", "light spill"],
    number: [threshold, radius, intensity],
);
