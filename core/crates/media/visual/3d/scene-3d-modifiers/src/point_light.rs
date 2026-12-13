use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

const DEFAULT_POSITION: panko::Vec3 = panko::Vec3::splat(2.0);
const DEFAULT_INTENSITY: f32 = 25.0;
const DEFAULT_RANGE: f32 = 10.0;
const DEFAULT_RADIUS: f32 = 0.25;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PointLightModifier {
    pub position: TimelineValue<panko::Vec3>,
    pub color: TimelineValue<Color<u8>>,
    pub intensity: TimelineValue<f32>,
    pub range: TimelineValue<f32>,
    pub radius: TimelineValue<f32>,
}

impl Default for PointLightModifier {
    fn default() -> Self {
        Self {
            position: TimelineValue::new_const(DEFAULT_POSITION),
            color: TimelineValue::new_const(Color::<u8>::WHITE),
            intensity: TimelineValue::new_const(DEFAULT_INTENSITY),
            range: TimelineValue::new_const(DEFAULT_RANGE),
            radius: TimelineValue::new_const(DEFAULT_RADIUS),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    PointLightModifier,
    "Point Light",
    keywords: ["lamp", "bulb", "omnidirectional"],
    number: [intensity, range, radius],
    number3: [position],
    color: [color],
);
