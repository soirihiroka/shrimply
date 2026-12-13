mod object;

use serde::{Deserialize, Serialize};
use shrimply_property_model::{
    Color, NumberRange as R, Param, define_modifier, define_modifier_enum,
};

pub use object::Object3dModifier;
pub use shrimply_shape_3d::{Shape3dKind, Shape3dModifier, Shape3dRoundingStrategy};
pub use shrimply_text_3d::Text3dModifier;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundKind {
    #[default]
    Infinite,
    Square,
}

define_modifier! {
    pub struct GroundModifier("Ground", ["floor", "plane", "shadow catcher"]) {
        plain kind: GroundKind = GroundKind::Infinite,
        number size = 2.0,
        plain composite_enabled: bool = true,
        number intensity = shrimply_scene_3d::DEFAULT_COMPOSED_PLANE_INTENSITY,
        number3 position = shrimply_scene_3d::DEFAULT_SHADOW_RECEIVER_POSITION,
        number3 rotation_degrees = panko::Vec3::ZERO,
        number opacity = shrimply_scene_3d::DEFAULT_SHADOW_RECEIVER_OPACITY,
        number shadow_strength = 1.0,
        number reflection = 0.0,
        number roughness = 0.0,
    }
    params(self) => {
        let mut out = vec![Param::selector(
            "kind",
            "Kind",
            match self.kind { GroundKind::Infinite => "infinite", GroundKind::Square => "square" },
            &[("infinite", "Infinite"), ("square", "Square")],
            "edit-ground-kind",
        )];
        if self.kind == GroundKind::Square {
            out.push(Param::scalar("size", "Size", &self.size, R::range(f64::EPSILON, R::UNBOUNDED_MAX, "")));
        }
        out.push(Param::selector(
            "composite_enabled",
            "Composite background",
            if self.composite_enabled { "true" } else { "false" },
            &[("false", "Off"), ("true", "On")],
            "edit-ground-composite",
        ));
        if self.composite_enabled {
            out.push(Param::scalar("intensity", "Ground intensity", &self.intensity, R::range(0.0, R::UNBOUNDED_MAX, "")));
        }
        out.extend([
            Param::vec3("position", "Position", &self.position, R::POS_3D, false),
            Param::vec3("rotation_degrees", "Rotation", &self.rotation_degrees, R::DEG_SYM, false),
            Param::scalar("opacity", "Opacity", &self.opacity, R::UNIT),
            Param::scalar("shadow_strength", "Shadow strength", &self.shadow_strength, R::UNIT),
            Param::scalar("reflection", "Reflection opacity", &self.reflection, R::UNIT),
            Param::scalar("roughness", "Roughness", &self.roughness, R::UNIT),
        ]);
        out
    };

    pub struct PointLightModifier("Point Light", ["lamp", "bulb", "omnidirectional"]) {
        number3 position = panko::Vec3::splat(2.0),
        color color = Color::<u8>::WHITE,
        number intensity = 25.0,
        number range = 10.0,
        number radius = 0.25,
    }
    params(self) => vec![
        Param::vec3("position", "Position", &self.position, R::POS_3D, false),
        Param::color("color", "Color", &self.color),
        Param::scalar("intensity", "Intensity", &self.intensity, R::range(0.0, R::UNBOUNDED_MAX, "")),
        Param::scalar("range", "Range", &self.range, R::range(f64::EPSILON, R::UNBOUNDED_MAX, "")),
        Param::scalar("radius", "Radius", &self.radius, R::range(0.0, R::UNBOUNDED_MAX, "")),
    ];

    pub struct SunLightModifier("Sun", ["directional light", "daylight", "sunlight"]) {
        number3 rotation_degrees = panko::Vec3::new(-35.0, -45.0, 0.0),
        color color = Color::<u8>::WHITE,
        number intensity = 1.0,
        number angular_radius_degrees = 0.266,
    }
    params(self) => vec![
        Param::vec3("rotation_degrees", "Rotation", &self.rotation_degrees, R::DEG_SYM, true),
        Param::color("color", "Color", &self.color),
        Param::scalar("intensity", "Intensity", &self.intensity, R::range(0.0, R::UNBOUNDED_MAX, "")),
        Param::scalar("angular_radius_degrees", "Angular radius", &self.angular_radius_degrees, R::range(0.0, 45.0, "°")),
    ];
}

define_modifier_enum! {
    #[serde(tag = "kind", content = "config", rename_all = "snake_case")]
    pub enum Scene3dModifierEffect {
        Shape(Box<Shape3dModifier>),
        Text(Box<Text3dModifier>),
        Object(Box<Object3dModifier>),
        Ground(Box<GroundModifier>),
        PointLight(Box<PointLightModifier>),
        SunLight(Box<SunLightModifier>),
    }
}
