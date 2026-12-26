//! Canonical immutable 3D scene assets, indexed meshes, PBR/toon materials,
//! morph targets, cameras, and lights (Z-up right-handed meters).

use std::sync::Arc;

use panko::{Color, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::math::{Aabb3, Transform3d};
use crate::skeleton::{AnimationClip, HumanoidProfile, Skeleton, Skin, SpringBoneChain};

/// Per-scene selectable rendering backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneRendererMode {
    /// Traditional GPU rasterizer (upgraded with skinning, morphs, PBR, toon,
    /// shadows, programmable shaders, and SceneTexture; runs on desktop + WASM).
    #[default]
    Raster,
    /// Compute path-tracing / ray-tracing pipeline consuming the same skinned
    /// and morphed buffers on desktop.
    RayTracing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaMode {
    #[default]
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WrapMode {
    ClampToEdge,
    MirroredRepeat,
    #[default]
    Repeat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Texture3d {
    pub name: Box<str>,
    pub width: u32,
    pub height: u32,
    pub srgb: bool,
    /// Straight RGBA8 pixels (`width * height * 4`).
    pub rgba8: Arc<[u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextureRef {
    pub texture: usize,
    pub uv_set: u8,
    pub offset: Vec2,
    pub scale: Vec2,
    pub rotation: f32,
    pub wrap_u: WrapMode,
    pub wrap_v: WrapMode,
    pub nearest: bool,
}

impl TextureRef {
    pub fn transform(self) -> [f32; 4] {
        [self.offset.x, self.offset.y, self.scale.x, self.scale.y]
    }
    pub fn wrap(self) -> [u32; 2] {
        [self.wrap_u, self.wrap_v].map(|mode| match mode {
            WrapMode::ClampToEdge => 0,
            WrapMode::MirroredRepeat => 1,
            WrapMode::Repeat => 2,
        })
    }
    pub fn simple(texture: usize) -> Self {
        Self {
            texture,
            uv_set: 0,
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            rotation: 0.0,
            wrap_u: WrapMode::Repeat,
            wrap_v: WrapMode::Repeat,
            nearest: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToonParams {
    pub enabled: bool,
    pub bands: f32,
    pub shadow_color: Color<f32>,
    pub shadow_strength: f32,
    pub rim_color: Color<f32>,
    pub rim_strength: f32,
    pub rim_power: f32,
    pub outline_width: f32,
    pub outline_color: Color<f32>,
}

impl Default for ToonParams {
    fn default() -> Self {
        Self {
            enabled: false,
            bands: 4.0,
            shadow_color: Color::from_rgb8(0x22, 0x1b, 0x3d),
            shadow_strength: 0.65,
            rim_color: Color::from_rgb8(0x66, 0xe3, 0xff),
            rim_strength: 0.8,
            rim_power: 3.0,
            outline_width: 0.0,
            outline_color: Color::from_rgb8(0x08, 0x09, 0x12),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material3d {
    pub name: Box<str>,
    pub base_color: Color<f32>,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: Vec3,
    pub normal_scale: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub unlit: bool,
    pub base_color_texture: Option<TextureRef>,
    pub metallic_roughness_texture: Option<TextureRef>,
    pub normal_texture: Option<TextureRef>,
    pub emissive_texture: Option<TextureRef>,
    pub toon: ToonParams,
}

impl Default for Material3d {
    fn default() -> Self {
        Self {
            name: "default".into(),
            base_color: Color::WHITE,
            metallic: 0.0,
            roughness: 0.5,
            emissive: Vec3::ZERO,
            normal_scale: 1.0,
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            unlit: false,
            base_color_texture: None,
            metallic_roughness_texture: None,
            normal_texture: None,
            emissive_texture: None,
            toon: ToonParams::default(),
        }
    }
}

/// Named morph target (blendshape) storing per-vertex deltas in bind space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphTarget {
    pub name: Box<str>,
    /// Position deltas (length matches `Primitive3d::positions`, or empty).
    pub position_deltas: Box<[Vec3]>,
    /// Normal deltas (length matches `Primitive3d::normals`, or empty).
    pub normal_deltas: Box<[Vec3]>,
    /// Tangent xyz deltas (length matches `Primitive3d::tangents`, or empty).
    pub tangent_deltas: Box<[Vec3]>,
}

/// One indexed triangle primitive with optional UVs, vertex colors, 4-bone skinning, and morphs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Primitive3d {
    pub positions: Box<[Vec3]>,
    pub normals: Box<[Vec3]>,
    pub tangents: Box<[Vec4]>,
    pub uv0: Box<[Vec2]>,
    pub uv1: Box<[Vec2]>,
    pub colors: Box<[Color<f32>]>,
    /// Up to 4 joint indices into the bound `Skin::joints` per vertex. Empty if unskinned.
    pub joints: Box<[[u16; 4]]>,
    /// Normalized joint weights matching `joints`. Empty if unskinned.
    pub weights: Box<[[f32; 4]]>,
    pub indices: Box<[u32]>,
    pub morph_targets: Box<[MorphTarget]>,
    pub material: Option<usize>,
}

impl Primitive3d {
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_skinned(&self) -> bool {
        !self.joints.is_empty()
            && self.joints.len() == self.positions.len()
            && self.weights.len() == self.positions.len()
    }

    pub fn aabb(&self) -> Option<Aabb3> {
        Aabb3::from_points(&self.positions)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh3d {
    pub name: Box<str>,
    pub primitives: Box<[Primitive3d]>,
    pub default_morph_weights: Box<[f32]>,
}

impl Mesh3d {
    pub fn aabb(&self) -> Option<Aabb3> {
        let mut combined = Aabb3::EMPTY;
        for prim in &self.primitives {
            if let Some(b) = prim.aabb() {
                combined.merge(b);
            }
        }
        combined.is_valid().then_some(combined)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node3d {
    pub name: Box<str>,
    pub parent: Option<usize>,
    pub children: Box<[usize]>,
    pub rest: Transform3d,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Projection3d {
    Perspective { fov_y_rad: f32, near: f32, far: f32 },
    Orthographic { height: f32, near: f32, far: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum CameraPose3d {
    Orbit {
        azimuth_rad: f32,
        elevation_rad: f32,
        roll_rad: f32,
        target: Vec3,
        distance: f32,
    },
    LookAt {
        position: Vec3,
        target: Vec3,
        up: Vec3,
        roll_rad: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera3d {
    pub pose: CameraPose3d,
    pub projection: Projection3d,
    pub parent_bone: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Light3d {
    Sun {
        direction: Vec3,
        color: Color<f32>,
        intensity: f32,
        angular_radius_rad: f32,
    },
    Point {
        position: Vec3,
        color: Color<f32>,
        intensity: f32,
        range: f32,
        radius: f32,
    },
    Spot {
        position: Vec3,
        direction: Vec3,
        color: Color<f32>,
        intensity: f32,
        range: f32,
        inner_cone_rad: f32,
        outer_cone_rad: f32,
    },
    Ambient {
        color: Color<f32>,
        intensity: f32,
    },
}

/// Complete immutable imported 3D asset (model, rig, clips, materials, textures)
/// normalized to Z-up right-handed meters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneAsset {
    pub name: Box<str>,
    pub nodes: Box<[Node3d]>,
    pub root_nodes: Box<[usize]>,
    pub meshes: Box<[Mesh3d]>,
    pub materials: Box<[Material3d]>,
    pub textures: Box<[Texture3d]>,
    pub skeletons: Box<[Skeleton]>,
    pub skins: Box<[Skin]>,
    pub clips: Box<[AnimationClip]>,
    pub humanoid: Option<HumanoidProfile>,
    pub spring_chains: Box<[SpringBoneChain]>,
}

impl SceneAsset {
    pub fn primary_skeleton(&self) -> Option<&Skeleton> {
        self.skeletons.first()
    }

    pub fn clip_by_name(&self, name: &str) -> Option<&AnimationClip> {
        self.clips.iter().find(|c| c.name.as_ref() == name)
    }

    pub fn aabb(&self) -> Option<Aabb3> {
        let world = crate::math::eval_hierarchy_mats(
            self.nodes.len(),
            |i| self.nodes[i].parent,
            |i| self.nodes[i].rest.to_mat4(),
        );
        let mut combined = Aabb3::EMPTY;
        for (i, node) in self.nodes.iter().enumerate() {
            if let Some(mi) = node.mesh
                && let Some(b) = self.meshes.get(mi).and_then(Mesh3d::aabb)
            {
                combined.merge(b.transformed(world[i]));
            }
        }
        combined.is_valid().then_some(combined)
    }
}
