mod ground;
mod object;
mod point_light;
mod sun_light;

use serde::{Deserialize, Serialize};

pub use ground::{GroundKind, GroundModifier};
pub use object::Object3dModifier;
pub use point_light::PointLightModifier;
pub use shrimply_shape_3d::{Shape3dKind, Shape3dModifier, Shape3dRoundingStrategy};
pub use shrimply_text_3d::Text3dModifier;
pub use sun_light::SunLightModifier;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "config", rename_all = "snake_case")]
pub enum Scene3dModifierEffect {
    Object(Box<Object3dModifier>),
    Text(Box<Text3dModifier>),
    Shape(Box<Shape3dModifier>),
    Ground(Box<GroundModifier>),
    PointLight(Box<PointLightModifier>),
    SunLight(Box<SunLightModifier>),
}

impl Scene3dModifierEffect {
    pub const CATALOG: &[fn() -> Self] = &[
        || Self::Shape(Box::default()),
        || Self::Text(Box::default()),
        || Self::Object(Box::default()),
        || Self::Ground(Box::default()),
        || Self::PointLight(Box::default()),
        || Self::SunLight(Box::default()),
    ];
}

shrimply_property_model::impl_modifier_model_enum!(
    Scene3dModifierEffect,
    Object,
    Text,
    Shape,
    Ground,
    PointLight,
    SunLight,
);
