use serde::{Deserialize, Serialize};
use shrimply_property_model::{Color, timeline_value::TimelineValue};

const DEFAULT_ROTATION_DEGREES: panko::Vec3 = panko::Vec3::new(-35.0, -45.0, 0.0);
const DEFAULT_INTENSITY: f32 = 1.0;
const DEFAULT_ANGULAR_RADIUS_DEGREES: f32 = 0.266;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SunLightModifier {
    pub rotation_degrees: TimelineValue<panko::Vec3>,
    pub color: TimelineValue<Color<u8>>,
    pub intensity: TimelineValue<f32>,
    pub angular_radius_degrees: TimelineValue<f32>,
}

impl Default for SunLightModifier {
    fn default() -> Self {
        Self {
            rotation_degrees: TimelineValue::new_const(DEFAULT_ROTATION_DEGREES),
            color: TimelineValue::new_const(Color::<u8>::WHITE),
            intensity: TimelineValue::new_const(DEFAULT_INTENSITY),
            angular_radius_degrees: TimelineValue::new_const(DEFAULT_ANGULAR_RADIUS_DEGREES),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    SunLightModifier,
    "Sun",
    keywords: ["directional light", "daylight", "sunlight"],
    number: [intensity, angular_radius_degrees],
    number3: [rotation_degrees],
    color: [color],
);
