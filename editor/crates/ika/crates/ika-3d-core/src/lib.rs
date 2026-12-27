//! Unified Z-up 3D core engine for `ika` (shared by Ebi and Shrimply):
//! - Indexed PBR/toon meshes, morph targets, cameras, and lights
//! - Proper OBJ+MTL, glTF 2.0/GLB/VRM, and direct Mixamo FBX (`ufbx`) loaders
//! - Canonical 55-bone humanoid skeleton & cross-rig retargeter
//! - Houdini KineFX composable `Pose` operators + 2-bone/FABRIK IK + foot-locking + look-at
//! - Deterministic `rapier3d` physics world, active-ragdoll PD motors, recovery, and DOP checkpoint cache

pub mod asset;
pub mod import;
pub mod math;
#[cfg(feature = "physics")]
pub mod physics;
pub mod pose;
pub mod retarget;
pub mod skeleton;

use std::fmt;

pub use asset::{
    AlphaMode, Camera3d, CameraPose3d, Light3d, Material3d, Mesh3d, MorphTarget, Node3d,
    Primitive3d, Projection3d, SceneAsset, SceneRendererMode, Texture3d, TextureRef, ToonParams,
    WrapMode,
};
pub use import::{ImportOptions, ModelFormat, SourceUpAxis, load_bytes, load_path};
pub use math::{Aabb3, DualQuat, Transform3d};
pub use pose::{
    BoneMask, DeformedPrimitive, Pose, TwoBoneIk, additive_blend, blend, blend_masked,
    deform_primitive, retarget_pose, sample_clip, solve_fabrik_ik, solve_foot_lock, solve_look_at,
    solve_two_bone_ik,
};
pub use retarget::{auto_detect_humanoid, guess_humanoid_bone, normalize_bone_name};
pub use skeleton::{
    AnimationClip, Bone, BoneGroup, BoneTrack, HumanoidBone, HumanoidProfile, KeyframeTrack,
    MorphTrack, RootMotionMode, Skeleton, Skin, SpringBoneChain, TrackInterpolation,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ika3dError(pub String);

impl Ika3dError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Ika3dError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Ika3dError {}
