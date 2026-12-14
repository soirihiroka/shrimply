mod math;
mod mesh;

use panko::Vec3;
use serde::{Deserialize, Serialize};
use shrimply_property_model::{modifier_model::ModifierModel, timeline_value::timeline_struct};
use shrimply_scene_3d::{ObjMesh, PbrMaterial, Transform3d};

pub const MIN_SMOOTHNESS: f32 = 1.0;
pub const MAX_SMOOTHNESS: f32 = 12.0;
pub const DEFAULT_SMOOTHNESS: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape3dKind {
    #[default]
    Box,
    Disk,
    Triangle,
    Star,
    Arrow,
    Diamond,
    Pentagon,
    Hexagon,
    Heart,
    Octagon,
    Cross,
    Sphere,
    Cone,
    Torus,
    Capsule,
}

impl Shape3dKind {
    pub const fn is_extruded(self) -> bool {
        !matches!(
            self,
            Self::Sphere | Self::Cone | Self::Torus | Self::Capsule
        )
    }

    pub const fn has_profile_corners(self) -> bool {
        self.is_extruded() && !matches!(self, Self::Disk | Self::Heart)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape3dRoundingStrategy {
    #[default]
    Continuous,
    Circular,
    Chamfer,
}

timeline_struct! {
    pub struct Shape3dModifier {
        plain shape: Shape3dKind = Shape3dKind::Box,
        tl size: Vec3 = Vec3::ONE,
        tl corner_radius: f32 = 0.0,
        plain rounding_strategy: Shape3dRoundingStrategy = Shape3dRoundingStrategy::Continuous,
        tl edge_roundness: f32 = 0.0,
        tl smoothness: f32 = DEFAULT_SMOOTHNESS,
        tl star_points: f32 = 5.0,
        tl star_inner_radius_percent: f32 = 0.4,
        tl arrow_shaft_width_percent: f32 = 0.4,
        tl arrow_head_length_percent: f32 = 0.4,
        tl cross_arm_thickness_percent: f32 = 0.35,
        tl disk_inner_radius_percent: f32 = 0.0,
        tl disk_completion_degrees: f32 = 360.0,
        tl torus_inner_radius_percent: f32 = 0.5,
        sub transform: Transform3d = Transform3d::default(),
        sub material: PbrMaterial = PbrMaterial::default(),
    }
}

impl ModifierModel for Shape3dModifier {
    fn display_name(&self) -> &'static str {
        "3D Shape"
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["primitive", "geometry", "mesh"]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub shape: Shape3dKind,
    pub size: Vec3,
    pub corner_radius: f32,
    pub rounding_strategy: Shape3dRoundingStrategy,
    pub edge_roundness: f32,
    pub smoothness: f32,
    pub star_points: f32,
    pub star_inner_radius_percent: f32,
    pub arrow_shaft_width_percent: f32,
    pub arrow_head_length_percent: f32,
    pub cross_arm_thickness_percent: f32,
    pub disk_inner_radius_percent: f32,
    pub disk_completion_degrees: f32,
    pub torus_inner_radius_percent: f32,
}

#[derive(Debug)]
pub struct Shape3dError(String);

impl std::fmt::Display for Shape3dError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Shape3dError {}

pub fn generate_mesh(geometry: Geometry) -> Result<ObjMesh, Shape3dError> {
    if !geometry.size.is_finite()
        || [
            geometry.corner_radius,
            geometry.edge_roundness,
            geometry.smoothness,
            geometry.star_points,
            geometry.star_inner_radius_percent,
            geometry.arrow_shaft_width_percent,
            geometry.arrow_head_length_percent,
            geometry.cross_arm_thickness_percent,
            geometry.disk_inner_radius_percent,
            geometry.disk_completion_degrees,
            geometry.torus_inner_radius_percent,
        ]
        .into_iter()
        .any(|value| !value.is_finite())
    {
        return Err(Shape3dError("3D shape geometry is not finite".to_string()));
    }
    let size = geometry.size.abs().max(Vec3::splat(f32::EPSILON));
    let smoothness = geometry
        .smoothness
        .round()
        .clamp(MIN_SMOOTHNESS, MAX_SMOOTHNESS) as u32;
    match geometry.shape {
        Shape3dKind::Sphere => mesh::sphere(size, smoothness),
        Shape3dKind::Cone => mesh::cone(size, geometry.edge_roundness, smoothness),
        Shape3dKind::Torus => mesh::torus(
            size,
            geometry.torus_inner_radius_percent.clamp(0.05, 0.95),
            smoothness,
        ),
        Shape3dKind::Capsule => mesh::capsule(size, smoothness),
        _ => mesh::extrude(
            math::profile(&geometry, size.truncate(), smoothness),
            size.z,
            geometry.edge_roundness.max(0.0),
            smoothness,
        ),
    }
}
