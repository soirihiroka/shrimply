use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::TimelineValue;

const DEFAULT_SIZE: f32 = 2.0;
const DEFAULT_SHADOW_STRENGTH: f32 = 1.0;
const DEFAULT_REFLECTION: f32 = 0.0;
const DEFAULT_ROUGHNESS: f32 = 0.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundKind {
    #[default]
    Infinite,
    Square,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroundModifier {
    pub kind: GroundKind,
    pub size: TimelineValue<f32>,
    pub composite_enabled: bool,
    pub intensity: TimelineValue<f32>,
    pub position: TimelineValue<panko::Vec3>,
    pub rotation_degrees: TimelineValue<panko::Vec3>,
    pub opacity: TimelineValue<f32>,
    pub shadow_strength: TimelineValue<f32>,
    pub reflection: TimelineValue<f32>,
    pub roughness: TimelineValue<f32>,
}

impl Default for GroundModifier {
    fn default() -> Self {
        Self {
            kind: GroundKind::Infinite,
            size: TimelineValue::new_const(DEFAULT_SIZE),
            composite_enabled: true,
            intensity: TimelineValue::new_const(
                shrimply_scene_3d::DEFAULT_COMPOSED_PLANE_INTENSITY,
            ),
            position: TimelineValue::new_const(shrimply_scene_3d::DEFAULT_SHADOW_RECEIVER_POSITION),
            rotation_degrees: TimelineValue::new_const(panko::Vec3::ZERO),
            opacity: TimelineValue::new_const(shrimply_scene_3d::DEFAULT_SHADOW_RECEIVER_OPACITY),
            shadow_strength: TimelineValue::new_const(DEFAULT_SHADOW_STRENGTH),
            reflection: TimelineValue::new_const(DEFAULT_REFLECTION),
            roughness: TimelineValue::new_const(DEFAULT_ROUGHNESS),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    GroundModifier,
    "Ground",
    keywords: ["floor", "plane", "shadow catcher"],
    number: [size, intensity, opacity, shadow_strength, reflection, roughness],
    number3: [position, rotation_degrees],
);
