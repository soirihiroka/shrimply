//! Canonical humanoid skeleton, skin binding, animation clips, and VRM spring chains.

use std::collections::BTreeMap;

use panko::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::math::{Transform3d, eval_hierarchy_mats, hermite_weights};

/// 55 canonical humanoid bones shared by Mixamo, VRM 0.x/1.0, Rigify, and custom rigs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanoidBone {
    Hips,
    Spine,
    Chest,
    UpperChest,
    Neck,
    Head,
    LeftEye,
    RightEye,
    Jaw,
    LeftShoulder,
    LeftUpperArm,
    LeftLowerArm,
    LeftHand,
    RightShoulder,
    RightUpperArm,
    RightLowerArm,
    RightHand,
    LeftUpperLeg,
    LeftLowerLeg,
    LeftFoot,
    LeftToes,
    RightUpperLeg,
    RightLowerLeg,
    RightFoot,
    RightToes,
    LeftThumbProximal,
    LeftThumbIntermediate,
    LeftThumbDistal,
    LeftIndexProximal,
    LeftIndexIntermediate,
    LeftIndexDistal,
    LeftMiddleProximal,
    LeftMiddleIntermediate,
    LeftMiddleDistal,
    LeftRingProximal,
    LeftRingIntermediate,
    LeftRingDistal,
    LeftLittleProximal,
    LeftLittleIntermediate,
    LeftLittleDistal,
    RightThumbProximal,
    RightThumbIntermediate,
    RightThumbDistal,
    RightIndexProximal,
    RightIndexIntermediate,
    RightIndexDistal,
    RightMiddleProximal,
    RightMiddleIntermediate,
    RightMiddleDistal,
    RightRingProximal,
    RightRingIntermediate,
    RightRingDistal,
    RightLittleProximal,
    RightLittleIntermediate,
    RightLittleDistal,
}

impl HumanoidBone {
    pub const ALL: [Self; 55] = [
        Self::Hips,
        Self::Spine,
        Self::Chest,
        Self::UpperChest,
        Self::Neck,
        Self::Head,
        Self::LeftEye,
        Self::RightEye,
        Self::Jaw,
        Self::LeftShoulder,
        Self::LeftUpperArm,
        Self::LeftLowerArm,
        Self::LeftHand,
        Self::RightShoulder,
        Self::RightUpperArm,
        Self::RightLowerArm,
        Self::RightHand,
        Self::LeftUpperLeg,
        Self::LeftLowerLeg,
        Self::LeftFoot,
        Self::LeftToes,
        Self::RightUpperLeg,
        Self::RightLowerLeg,
        Self::RightFoot,
        Self::RightToes,
        Self::LeftThumbProximal,
        Self::LeftThumbIntermediate,
        Self::LeftThumbDistal,
        Self::LeftIndexProximal,
        Self::LeftIndexIntermediate,
        Self::LeftIndexDistal,
        Self::LeftMiddleProximal,
        Self::LeftMiddleIntermediate,
        Self::LeftMiddleDistal,
        Self::LeftRingProximal,
        Self::LeftRingIntermediate,
        Self::LeftRingDistal,
        Self::LeftLittleProximal,
        Self::LeftLittleIntermediate,
        Self::LeftLittleDistal,
        Self::RightThumbProximal,
        Self::RightThumbIntermediate,
        Self::RightThumbDistal,
        Self::RightIndexProximal,
        Self::RightIndexIntermediate,
        Self::RightIndexDistal,
        Self::RightMiddleProximal,
        Self::RightMiddleIntermediate,
        Self::RightMiddleDistal,
        Self::RightRingProximal,
        Self::RightRingIntermediate,
        Self::RightRingDistal,
        Self::RightLittleProximal,
        Self::RightLittleIntermediate,
        Self::RightLittleDistal,
    ];

    pub fn in_group(self, group: BoneGroup) -> bool {
        use HumanoidBone::*;
        match group {
            BoneGroup::FullBody => true,
            BoneGroup::Torso => matches!(self, Hips | Spine | Chest | UpperChest),
            BoneGroup::Head => matches!(self, Neck | Head | LeftEye | RightEye | Jaw),
            BoneGroup::LeftArm => {
                matches!(self, LeftShoulder | LeftUpperArm | LeftLowerArm | LeftHand)
                    || self.in_group(BoneGroup::LeftHand)
            }
            BoneGroup::RightArm => {
                matches!(
                    self,
                    RightShoulder | RightUpperArm | RightLowerArm | RightHand
                ) || self.in_group(BoneGroup::RightHand)
            }
            BoneGroup::LeftHand => matches!(
                self,
                LeftThumbProximal
                    | LeftThumbIntermediate
                    | LeftThumbDistal
                    | LeftIndexProximal
                    | LeftIndexIntermediate
                    | LeftIndexDistal
                    | LeftMiddleProximal
                    | LeftMiddleIntermediate
                    | LeftMiddleDistal
                    | LeftRingProximal
                    | LeftRingIntermediate
                    | LeftRingDistal
                    | LeftLittleProximal
                    | LeftLittleIntermediate
                    | LeftLittleDistal
            ),
            BoneGroup::RightHand => matches!(
                self,
                RightThumbProximal
                    | RightThumbIntermediate
                    | RightThumbDistal
                    | RightIndexProximal
                    | RightIndexIntermediate
                    | RightIndexDistal
                    | RightMiddleProximal
                    | RightMiddleIntermediate
                    | RightMiddleDistal
                    | RightRingProximal
                    | RightRingIntermediate
                    | RightRingDistal
                    | RightLittleProximal
                    | RightLittleIntermediate
                    | RightLittleDistal
            ),
            BoneGroup::LeftLeg => matches!(self, LeftUpperLeg | LeftLowerLeg | LeftFoot | LeftToes),
            BoneGroup::RightLeg => {
                matches!(self, RightUpperLeg | RightLowerLeg | RightFoot | RightToes)
            }
            BoneGroup::UpperBody => {
                matches!(self, Spine | Chest | UpperChest)
                    || self.in_group(BoneGroup::Head)
                    || self.in_group(BoneGroup::LeftArm)
                    || self.in_group(BoneGroup::RightArm)
            }
            BoneGroup::LowerBody => {
                self == Hips
                    || self.in_group(BoneGroup::LeftLeg)
                    || self.in_group(BoneGroup::RightLeg)
            }
        }
    }

    /// Anatomical swing/twist joint limits in radians `(swing_x, swing_y, twist_min, twist_max)`
    /// used as sensible defaults when auto-generating active ragdoll joints.
    pub fn default_joint_limits(self) -> [f32; 4] {
        use HumanoidBone::*;
        let d = f32::to_radians;
        match self {
            Spine | Chest | UpperChest => [d(30.0), d(35.0), d(-25.0), d(25.0)],
            Neck => [d(35.0), d(40.0), d(-45.0), d(45.0)],
            Head => [d(30.0), d(30.0), d(-40.0), d(40.0)],
            LeftShoulder | RightShoulder => [d(20.0), d(20.0), d(-15.0), d(15.0)],
            LeftUpperArm | RightUpperArm => [d(95.0), d(95.0), d(-70.0), d(70.0)],
            LeftLowerArm | RightLowerArm => [d(10.0), d(135.0), d(-15.0), d(15.0)],
            LeftHand | RightHand => [d(55.0), d(35.0), d(-45.0), d(45.0)],
            LeftUpperLeg | RightUpperLeg => [d(90.0), d(55.0), d(-45.0), d(45.0)],
            LeftLowerLeg | RightLowerLeg => [d(135.0), d(5.0), d(-10.0), d(10.0)],
            LeftFoot | RightFoot => [d(45.0), d(25.0), d(-20.0), d(20.0)],
            LeftToes | RightToes => [d(35.0), d(10.0), d(-5.0), d(5.0)],
            _ => [d(45.0), d(20.0), d(-15.0), d(15.0)],
        }
    }
}

/// High-level body group mask for KineFX blending and active-ragdoll stiffness overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoneGroup {
    FullBody,
    UpperBody,
    LowerBody,
    Torso,
    Head,
    LeftArm,
    RightArm,
    LeftHand,
    RightHand,
    LeftLeg,
    RightLeg,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HumanoidProfile {
    pub skeleton_index: usize,
    pub bones: BTreeMap<HumanoidBone, usize>,
    pub source_convention: Box<str>,
}

impl HumanoidProfile {
    pub fn bone(&self, slot: HumanoidBone) -> Option<usize> {
        self.bones.get(&slot).copied()
    }

    pub fn slot_for_bone(&self, bone_index: usize) -> Option<HumanoidBone> {
        self.bones
            .iter()
            .find_map(|(&slot, &idx)| (idx == bone_index).then_some(slot))
    }

    pub fn is_valid_humanoid(&self) -> bool {
        self.bones.contains_key(&HumanoidBone::Hips)
            && self.bones.contains_key(&HumanoidBone::Spine)
            && self.bones.contains_key(&HumanoidBone::LeftUpperLeg)
            && self.bones.contains_key(&HumanoidBone::RightUpperLeg)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: Box<str>,
    pub parent: Option<usize>,
    /// Rest transform relative to parent bone (or skeleton root) in Z-up meters.
    pub rest_local: Transform3d,
    /// Cached rest model-space transform (world-relative to skeleton root).
    pub rest_model: Mat4,
    /// Estimated physical segment length along bone child direction (meters).
    pub length: f32,
    pub humanoid: Option<HumanoidBone>,
}

/// Topologically ordered skeleton (every parent index is strictly `<` child index).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skeleton {
    pub name: Box<str>,
    pub bones: Box<[Bone]>,
    pub hips_height: f32,
}

impl Skeleton {
    /// Build a `Skeleton` from bone names, parent links, and local rest transforms,
    /// computing cached rest model-space matrices, bone lengths, and hips height.
    pub fn build(
        name: impl Into<Box<str>>,
        mut bones: Vec<Bone>,
        humanoid: Option<&HumanoidProfile>,
    ) -> Self {
        let count = bones.len();
        let model = eval_hierarchy_mats(
            count,
            |i| bones[i].parent,
            |i| bones[i].rest_local.to_mat4(),
        );
        for (i, bone) in bones.iter_mut().enumerate() {
            bone.rest_model = model[i];
            if let Some(profile) = humanoid {
                bone.humanoid = profile.slot_for_bone(i);
            }
        }
        // Estimate physical length of each bone from the average distance to its direct children.
        let mut child_sum = vec![0.0f32; count];
        let mut child_cnt = vec![0u32; count];
        for i in 0..count {
            if let Some(p) = bones[i].parent
                && p < count
            {
                let pos_p = bones[p].rest_model.w_axis.truncate();
                let pos_c = bones[i].rest_model.w_axis.truncate();
                let dist = pos_p.distance(pos_c);
                if dist.is_finite() && dist > 1e-4 {
                    child_sum[p] += dist;
                    child_cnt[p] += 1;
                }
            }
        }
        for (i, bone) in bones.iter_mut().enumerate() {
            if bone.length <= 1e-4 {
                bone.length = if child_cnt[i] > 0 {
                    child_sum[i] / child_cnt[i] as f32
                } else {
                    0.12
                };
            }
        }
        let hips_height = humanoid
            .and_then(|h| h.bone(HumanoidBone::Hips))
            .and_then(|idx| bones.get(idx))
            .map(|b| b.rest_model.w_axis.z.abs())
            .filter(|&h| h > 0.05)
            .unwrap_or_else(|| {
                bones
                    .iter()
                    .map(|b| b.rest_model.w_axis.z)
                    .fold(0.0f32, f32::max)
                    * 0.55
            })
            .max(0.1);
        Self {
            name: name.into(),
            bones: bones.into_boxed_slice(),
            hips_height,
        }
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name.as_ref() == name)
    }

    pub fn bone_by_humanoid(&self, slot: HumanoidBone) -> Option<usize> {
        self.bones.iter().position(|b| b.humanoid == Some(slot))
    }

    pub fn children_of(&self, parent: usize) -> Vec<usize> {
        self.bones
            .iter()
            .enumerate()
            .filter_map(|(i, b)| (b.parent == Some(parent)).then_some(i))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub name: Box<str>,
    pub skeleton: usize,
    /// Indices into `Skeleton::bones`.
    pub joints: Box<[usize]>,
    /// One inverse bind matrix per entry in `joints` (in Z-up meters).
    pub inverse_bind_matrices: Box<[Mat4]>,
}

/// Secondary spring-bone chain (from VRM spring bones or user authoring).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpringBoneChain {
    pub name: Box<str>,
    pub bones: Box<[usize]>,
    pub stiffness: f32,
    pub drag: f32,
    pub gravity_power: f32,
    pub gravity_dir: Vec3,
    pub hit_radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackInterpolation {
    Step,
    #[default]
    Linear,
    CubicSpline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootMotionMode {
    /// Keep all hips translation & rotation inside the pose.
    #[default]
    Keep,
    /// Extract hips XY translation into `Pose::root_delta`, zeroing hips XY inside pose.
    ExtractXY,
    /// Extract hips XY translation + Z yaw into `Pose::root_delta`.
    ExtractXYYaw,
    /// Lock hips XY at rest position (classic in-place walk cycle).
    LockInPlace,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyframeTrack<T> {
    pub times: Box<[f32]>,
    /// For `Step`/`Linear`: length == `times.len()`.
    /// For `CubicSpline`: length == `3 * times.len()` (`[in_tangent, value, out_tangent]`).
    pub values: Box<[T]>,
    pub interpolation: TrackInterpolation,
}

impl<T: Copy> KeyframeTrack<T> {
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    pub fn duration(&self) -> f32 {
        self.times.last().copied().unwrap_or(0.0)
    }

    pub fn sample_with(
        &self,
        time: f32,
        lerp: impl Fn(T, T, f32) -> T,
        cubic: impl Fn(T, T, T, T, f32, f32) -> T,
    ) -> Option<T> {
        let n = self.times.len();
        let required = if self.interpolation == TrackInterpolation::CubicSpline {
            n.saturating_mul(3)
        } else {
            n
        };
        if n == 0 || self.values.len() < required {
            return None;
        }
        let get = |i: usize| match self.interpolation {
            TrackInterpolation::CubicSpline => self.values[i * 3 + 1],
            _ => self.values[i],
        };
        if n == 1 || time <= self.times[0] {
            return Some(get(0));
        }
        if time >= self.times[n - 1] {
            return Some(get(n - 1));
        }
        let hi = self.times.partition_point(|&t| t <= time).min(n - 1);
        let lo = hi.saturating_sub(1);
        let dt = self.times[hi] - self.times[lo];
        if dt <= 1e-8 || self.interpolation == TrackInterpolation::Step {
            return Some(get(lo));
        }
        let s = ((time - self.times[lo]) / dt).clamp(0.0, 1.0);
        match self.interpolation {
            TrackInterpolation::Step => Some(get(lo)),
            TrackInterpolation::Linear => Some(lerp(get(lo), get(hi), s)),
            TrackInterpolation::CubicSpline => {
                let p0 = self.values[lo * 3 + 1];
                let m0 = self.values[lo * 3 + 2];
                let m1 = self.values[hi * 3];
                let p1 = self.values[hi * 3 + 1];
                Some(cubic(p0, m0, m1, p1, s, dt))
            }
        }
    }
}

pub fn sample_vec3_track(track: &KeyframeTrack<Vec3>, time: f32) -> Option<Vec3> {
    track.sample_with(
        time,
        |a, b, s| a.lerp(b, s),
        |p0, m0, m1, p1, s, dt| {
            let [h00, h10, h01, h11] = hermite_weights(s, dt);
            p0 * h00 + m0 * h10 + p1 * h01 + m1 * h11
        },
    )
}

pub fn sample_quat_track(track: &KeyframeTrack<Quat>, time: f32) -> Option<Quat> {
    track.sample_with(
        time,
        |a, b, s| a.slerp(b, s),
        |p0, m0, m1, p1, s, dt| {
            let [h00, h10, h01, h11] = hermite_weights(s, dt);
            let (a, b, c, d) = (p0.to_array(), m0.to_array(), p1.to_array(), m1.to_array());
            let q = Quat::from_array(std::array::from_fn(|i| {
                a[i] * h00 + b[i] * h10 + c[i] * h01 + d[i] * h11
            }));
            let norm = q.normalize_or_identity();
            if q.length_squared() > 1e-10 {
                norm
            } else {
                p0.slerp(p1, s)
            }
        },
    )
}

pub fn sample_scalar_track(track: &KeyframeTrack<f32>, time: f32) -> Option<f32> {
    track.sample_with(
        time,
        |a, b, s| a + (b - a) * s,
        |p0, m0, m1, p1, s, dt| {
            let [h00, h10, h01, h11] = hermite_weights(s, dt);
            p0 * h00 + m0 * h10 + p1 * h01 + m1 * h11
        },
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneTrack {
    /// Target bone name (resolved to bone index on the source or target skeleton).
    pub bone_name: Box<str>,
    /// Optional resolved bone index in the clip's source skeleton.
    pub bone_index: Option<usize>,
    /// Optional canonical humanoid slot (enables instant Mixamo/VRM retargeting).
    pub humanoid: Option<HumanoidBone>,
    pub translation: Option<KeyframeTrack<Vec3>>,
    pub rotation: Option<KeyframeTrack<Quat>>,
    pub scale: Option<KeyframeTrack<Vec3>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphTrack {
    pub target_name: Box<str>,
    pub weights: KeyframeTrack<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: Box<str>,
    pub duration: f32,
    pub bone_tracks: Box<[BoneTrack]>,
    pub morph_tracks: Box<[MorphTrack]>,
}
