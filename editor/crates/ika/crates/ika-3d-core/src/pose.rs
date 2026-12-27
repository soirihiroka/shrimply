//! Houdini KineFX-style composable `Pose` pipeline: clip sampling, root-motion
//! extraction, cross-rig retargeting, masked/additive blending, 2-bone & FABRIK IK,
//! ground foot-locking, look-at aiming, and CPU skinning/morph evaluation.

use std::collections::BTreeMap;

use panko::{Mat3, Mat4, Quat, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::asset::Primitive3d;
use crate::math::{DualQuat, Transform3d, eval_hierarchy_mats, extract_z_yaw, mat4_rotation};
use crate::retarget::{guess_humanoid_bone, hips_height_scale, retarget_locals};
use crate::skeleton::{
    AnimationClip, BoneGroup, HumanoidBone, RootMotionMode, Skeleton, Skin, sample_quat_track,
    sample_scalar_track, sample_vec3_track,
};

/// Per-bone weight mask in `[0, 1]` for masked KineFX blending or physics overrides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneMask {
    pub weights: Vec<f32>,
}

impl BoneMask {
    pub fn full(skeleton: &Skeleton, weight: f32) -> Self {
        Self {
            weights: vec![weight.clamp(0.0, 1.0); skeleton.bones.len()],
        }
    }

    pub fn from_group(skeleton: &Skeleton, group: BoneGroup, weight: f32) -> Self {
        let w = weight.clamp(0.0, 1.0);
        let weights = skeleton
            .bones
            .iter()
            .map(|b| {
                let slot = b.humanoid.or_else(|| guess_humanoid_bone(&b.name));
                if slot.is_some_and(|s| s.in_group(group)) {
                    w
                } else {
                    0.0
                }
            })
            .collect();
        Self { weights }
    }

    pub fn from_bone_names(skeleton: &Skeleton, names: &[&str], weight: f32) -> Self {
        let w = weight.clamp(0.0, 1.0);
        let weights = skeleton
            .bones
            .iter()
            .map(|b| {
                if names.iter().any(|&n| n == b.name.as_ref()) {
                    w
                } else {
                    0.0
                }
            })
            .collect();
        Self { weights }
    }

    pub fn weight_at(&self, index: usize) -> f32 {
        self.weights.get(index).copied().unwrap_or(0.0)
    }
}

/// First-class KineFX Pose flowing through composable animation, IK, and physics operators.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// Local TRS transforms for every bone in the target `Skeleton`.
    pub locals: Vec<Transform3d>,
    /// Named morph target (blendshape) weights (e.g. facial expressions, lip-sync visemes).
    pub morphs: BTreeMap<Box<str>, f32>,
    /// Extracted root-motion transform (hips XY translation + Z yaw in Z-up meters).
    pub root_motion: Transform3d,
}

impl Pose {
    pub fn rest(skeleton: &Skeleton) -> Self {
        Self {
            locals: skeleton.bones.iter().map(|b| b.rest_local).collect(),
            morphs: BTreeMap::new(),
            root_motion: Transform3d::IDENTITY,
        }
    }

    /// Evaluate all bone model-space matrices relative to the skeleton root.
    pub fn model_transforms(&self, skeleton: &Skeleton) -> Vec<Mat4> {
        eval_hierarchy_mats(
            skeleton.bones.len(),
            |i| skeleton.bones[i].parent,
            |i| {
                self.locals
                    .get(i)
                    .copied()
                    .unwrap_or(skeleton.bones[i].rest_local)
                    .to_mat4()
            },
        )
    }

    /// Compute the GPU skinning matrix palette (`model[joint] * inverse_bind[joint]`).
    pub fn skin_matrices(&self, skeleton: &Skeleton, skin: &Skin) -> Vec<Mat4> {
        let model = self.model_transforms(skeleton);
        skin.joints
            .iter()
            .zip(&skin.inverse_bind_matrices)
            .map(|(&joint, &inv_bind)| {
                let m = model.get(joint).copied().unwrap_or(Mat4::IDENTITY);
                m * inv_bind
            })
            .collect()
    }

    /// Compute dual quaternions for volume-preserving skinning.
    pub fn skin_dual_quats(&self, skeleton: &Skeleton, skin: &Skin) -> Vec<DualQuat> {
        self.skin_matrices(skeleton, skin)
            .into_iter()
            .map(DualQuat::from_mat4)
            .collect()
    }

    pub fn set_morph(&mut self, name: impl Into<Box<str>>, weight: f32) {
        self.morphs.insert(name.into(), weight.clamp(0.0, 2.0));
    }

    /// Apply lip-sync viseme weights (`viseme_name -> weight`) onto this pose's morphs.
    pub fn apply_morph_weights<'a>(&mut self, weights: impl IntoIterator<Item = (&'a str, f32)>) {
        for (name, w) in weights {
            self.morphs.insert(name.into(), w.clamp(0.0, 2.0));
        }
    }
}

/// Sample an `AnimationClip` onto `skeleton` at `time_secs`, with optional looping and
/// root-motion extraction (hips XY translation + Z yaw in Z-up space).
pub fn sample_clip(
    skeleton: &Skeleton,
    clip: &AnimationClip,
    time_secs: f32,
    looping: bool,
    root_motion: RootMotionMode,
) -> Pose {
    let mut pose = Pose::rest(skeleton);
    let t = if clip.duration <= 1e-6 {
        0.0
    } else if looping {
        time_secs.rem_euclid(clip.duration)
    } else {
        time_secs.clamp(0.0, clip.duration)
    };

    for track in &clip.bone_tracks {
        let bone_idx = track
            .bone_index
            .filter(|&i| {
                skeleton.bones.get(i).is_some_and(|b| {
                    b.name.as_ref() == track.bone_name.as_ref()
                        || (track.humanoid.is_some() && b.humanoid == track.humanoid)
                })
            })
            .or_else(|| skeleton.bone_index(&track.bone_name))
            .or_else(|| {
                track
                    .humanoid
                    .or_else(|| guess_humanoid_bone(&track.bone_name))
                    .and_then(|slot| skeleton.bone_by_humanoid(slot))
            });
        let Some(idx) = bone_idx else {
            continue;
        };
        if let Some(tr) = &track.translation
            && let Some(v) = sample_vec3_track(tr, t)
        {
            pose.locals[idx].translation = v;
        }
        if let Some(rot) = &track.rotation
            && let Some(q) = sample_quat_track(rot, t)
        {
            pose.locals[idx].rotation = q;
        }
        if let Some(sc) = &track.scale
            && let Some(s) = sample_vec3_track(sc, t)
        {
            pose.locals[idx].scale = s;
        }
    }

    for morph in &clip.morph_tracks {
        if let Some(w) = sample_scalar_track(&morph.weights, t) {
            pose.morphs.insert(morph.target_name.clone(), w);
        }
    }

    if root_motion != RootMotionMode::Keep {
        let hips_idx = skeleton
            .bone_by_humanoid(HumanoidBone::Hips)
            .or_else(|| skeleton.bones.iter().position(|b| b.parent.is_none()));
        if let Some(hips) = hips_idx {
            let model = pose.model_transforms(skeleton);
            let parent_m = skeleton.bones[hips]
                .parent
                .and_then(|p| model.get(p).copied())
                .unwrap_or(Mat4::IDENTITY);
            let parent_inv = parent_m.inverse();
            let rest_pos = skeleton.bones[hips].rest_model.w_axis.truncate();
            let cur_pos = model[hips].w_axis.truncate();
            let delta_xy = Vec3::new(cur_pos.x - rest_pos.x, cur_pos.y - rest_pos.y, 0.0);
            let locked_pos = Vec3::new(rest_pos.x, rest_pos.y, cur_pos.z);

            match root_motion {
                RootMotionMode::Keep => {}
                RootMotionMode::LockInPlace => {
                    pose.locals[hips].translation = parent_inv.transform_point3(locked_pos);
                }
                RootMotionMode::ExtractXY => {
                    pose.root_motion.translation = delta_xy;
                    pose.locals[hips].translation = parent_inv.transform_point3(locked_pos);
                }
                RootMotionMode::ExtractXYYaw => {
                    let rest_rot = mat4_rotation(skeleton.bones[hips].rest_model);
                    let cur_rot = mat4_rotation(model[hips]);
                    let yaw = extract_z_yaw((cur_rot * rest_rot.inverse()).normalize_or_identity());
                    let yaw_q = Quat::from_axis_angle(Vec3::Z, yaw);
                    let parent_rot = mat4_rotation(parent_m);
                    let new_model_rot = (yaw_q.inverse() * cur_rot).normalize_or_identity();
                    pose.root_motion.translation = delta_xy;
                    pose.root_motion.rotation = yaw_q;
                    pose.locals[hips].translation = parent_inv.transform_point3(locked_pos);
                    pose.locals[hips].rotation =
                        (parent_rot.inverse() * new_model_rot).normalize_or_identity();
                }
            }
        }
    }

    pose
}

/// Retarget a `Pose` authored on `source_skeleton` onto `target_skeleton` (e.g. Mixamo -> VRM).
pub fn retarget_pose(
    source_pose: &Pose,
    source_skeleton: &Skeleton,
    target_skeleton: &Skeleton,
) -> Pose {
    let source_model = source_pose.model_transforms(source_skeleton);
    let locals = retarget_locals(source_skeleton, &source_model, target_skeleton);
    let height_scale = hips_height_scale(source_skeleton, target_skeleton);
    let mut root_motion = source_pose.root_motion;
    root_motion.translation *= height_scale;
    Pose {
        locals,
        morphs: source_pose.morphs.clone(),
        root_motion,
    }
}

/// Uniform KineFX blend between `a` (`weight = 0`) and `b` (`weight = 1`).
pub fn blend(a: &Pose, b: &Pose, weight: f32) -> Pose {
    let w = weight.clamp(0.0, 1.0);
    let count = a.locals.len().min(b.locals.len());
    let locals = (0..count)
        .map(|i| a.locals[i].lerp(b.locals[i], w))
        .collect();
    let mut morphs = a.morphs.clone();
    for (k, &vb) in &b.morphs {
        let va = morphs.get(k).copied().unwrap_or(0.0);
        morphs.insert(k.clone(), va + (vb - va) * w);
    }
    for (k, va) in morphs.iter_mut() {
        if !b.morphs.contains_key(k) {
            *va *= 1.0 - w;
        }
    }
    Pose {
        locals,
        morphs,
        root_motion: a.root_motion.lerp(b.root_motion, w),
    }
}

/// Masked KineFX blend (`base` blended toward `overlay` by `mask.weight_at(bone) * weight`).
pub fn blend_masked(base: &Pose, overlay: &Pose, mask: &BoneMask, weight: f32) -> Pose {
    let global_w = weight.clamp(0.0, 1.0);
    let count = base.locals.len().min(overlay.locals.len());
    let locals = (0..count)
        .map(|i| {
            let w = (mask.weight_at(i) * global_w).clamp(0.0, 1.0);
            if w <= 1e-6 {
                base.locals[i]
            } else {
                base.locals[i].lerp(overlay.locals[i], w)
            }
        })
        .collect();
    let morph_w = mask.weights.iter().copied().fold(0.0f32, f32::max).min(1.0) * global_w;
    let mut morphs = base.morphs.clone();
    if morph_w > 1e-6 {
        for (k, &vo) in &overlay.morphs {
            let vb = morphs.get(k).copied().unwrap_or(0.0);
            morphs.insert(k.clone(), vb + (vo - vb) * morph_w);
        }
    }
    Pose {
        locals,
        morphs,
        root_motion: base.root_motion,
    }
}

/// Additive KineFX blend: `base + weight * (additive - reference)`.
pub fn additive_blend(base: &Pose, additive: &Pose, reference: &Pose, weight: f32) -> Pose {
    let w = weight.clamp(0.0, 2.0);
    let count = base
        .locals
        .len()
        .min(additive.locals.len())
        .min(reference.locals.len());
    let locals = (0..count)
        .map(|i| {
            let b = base.locals[i];
            let a = additive.locals[i];
            let r = reference.locals[i];
            let delta_t = (a.translation - r.translation) * w;
            let delta_q = Quat::IDENTITY.slerp((a.rotation * r.rotation.inverse()).normalize(), w);
            let delta_s = Vec3::ONE.lerp(
                Vec3::new(
                    if r.scale.x.abs() > 1e-6 {
                        a.scale.x / r.scale.x
                    } else {
                        1.0
                    },
                    if r.scale.y.abs() > 1e-6 {
                        a.scale.y / r.scale.y
                    } else {
                        1.0
                    },
                    if r.scale.z.abs() > 1e-6 {
                        a.scale.z / r.scale.z
                    } else {
                        1.0
                    },
                ),
                w,
            );
            Transform3d {
                translation: b.translation + delta_t,
                rotation: (delta_q * b.rotation).normalize(),
                scale: b.scale * delta_s,
            }
        })
        .collect();
    let mut morphs = base.morphs.clone();
    for (k, &va) in &additive.morphs {
        let vr = reference.morphs.get(k).copied().unwrap_or(0.0);
        let vb = morphs.get(k).copied().unwrap_or(0.0);
        morphs.insert(k.clone(), (vb + (va - vr) * w).clamp(0.0, 2.0));
    }
    Pose {
        locals,
        morphs,
        root_motion: base.root_motion,
    }
}

/// Apply a model-space rotation delta to a single bone while updating its local rotation.
fn apply_model_rotation_delta(
    pose: &mut Pose,
    skeleton: &Skeleton,
    model: &[Mat4],
    bone: usize,
    delta: Quat,
) {
    let parent_rot = skeleton.bones[bone]
        .parent
        .and_then(|p| model.get(p).copied())
        .map(mat4_rotation)
        .unwrap_or(Quat::IDENTITY);
    let cur_model_rot = mat4_rotation(model[bone]);
    let new_model_rot = (delta * cur_model_rot).normalize();
    pose.locals[bone].rotation = (parent_rot.inverse() * new_model_rot).normalize();
}

/// Parameters for analytic 2-bone IK in skeleton model space.
#[derive(Clone, Copy, Debug)]
pub struct TwoBoneIk {
    pub root: usize,
    pub mid: usize,
    pub tip: usize,
    pub target: Vec3,
    pub pole: Option<Vec3>,
    pub weight: f32,
}

/// Analytic 2-bone IK (e.g. shoulder->elbow->wrist or hip->knee->ankle) in skeleton model space.
pub fn solve_two_bone_ik(pose: &mut Pose, skeleton: &Skeleton, ik: TwoBoneIk) {
    let TwoBoneIk {
        root,
        mid,
        tip,
        target,
        pole,
        weight,
    } = ik;
    let w = weight.clamp(0.0, 1.0);
    if w <= 1e-5
        || root >= skeleton.bones.len()
        || mid >= skeleton.bones.len()
        || tip >= skeleton.bones.len()
    {
        return;
    }
    let model = pose.model_transforms(skeleton);
    let a = model[root].w_axis.truncate();
    let b = model[mid].w_axis.truncate();
    let c = model[tip].w_axis.truncate();

    let l1 = (b - a).length();
    let l2 = (c - b).length();
    if l1 <= 1e-4 || l2 <= 1e-4 {
        return;
    }
    let eps = (l1.min(l2) * 0.01).min(1e-4);
    let eff_target = c.lerp(target, w);
    let to_target = eff_target - a;
    let dist = to_target
        .length()
        .clamp((l1 - l2).abs() + eps, l1 + l2 - eps);
    let dir = match to_target.try_normalize() {
        Some(d) => d,
        None => return,
    };

    let cos_root = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_root = (1.0 - cos_root * cos_root).max(0.0).sqrt();

    let pole_dir = pole.map(|p| p - a).unwrap_or_else(|| b - a);
    let bend_dir = (pole_dir - dir * pole_dir.dot(dir))
        .try_normalize()
        .unwrap_or_else(|| dir.any_orthonormal_vector());

    let new_b = a + dir * (l1 * cos_root) + bend_dir * (l1 * sin_root);

    let old_u = (b - a).normalize_or_zero();
    let new_u = (new_b - a).normalize_or_zero();
    let rot_root = Quat::from_rotation_arc(old_u, new_u);
    apply_model_rotation_delta(pose, skeleton, &model, root, rot_root);

    let model2 = pose.model_transforms(skeleton);
    let b2 = model2[mid].w_axis.truncate();
    let c2 = model2[tip].w_axis.truncate();
    let old_l = (c2 - b2).normalize_or_zero();
    let new_l = (eff_target - b2).normalize_or_zero();
    if old_l.length_squared() > 1e-6 && new_l.length_squared() > 1e-6 {
        let rot_mid = Quat::from_rotation_arc(old_l, new_l);
        apply_model_rotation_delta(pose, skeleton, &model2, mid, rot_mid);
    }
}

/// Multi-bone FABRIK IK solver for arbitrary chains (spine, tentacles, robotic arms).
pub fn solve_fabrik_ik(
    pose: &mut Pose,
    skeleton: &Skeleton,
    chain: &[usize],
    target: Vec3,
    iterations: usize,
    weight: f32,
) {
    let w = weight.clamp(0.0, 1.0);
    if chain.len() < 2 || w <= 1e-5 {
        return;
    }
    let model = pose.model_transforms(skeleton);
    if chain.iter().any(|&b| b >= model.len()) {
        return;
    }
    let mut pts: Vec<Vec3> = chain.iter().map(|&b| model[b].w_axis.truncate()).collect();
    let lengths: Vec<f32> = pts.windows(2).map(|p| p[0].distance(p[1])).collect();
    let origin = pts[0];
    let eff_target = pts[pts.len() - 1].lerp(target, w);

    for _ in 0..iterations.max(1) {
        if pts[pts.len() - 1].distance(eff_target) <= 1e-4 {
            break;
        }
        let last = pts.len() - 1;
        pts[last] = eff_target;
        for i in (0..last).rev() {
            let dir = (pts[i] - pts[i + 1]).normalize_or_zero();
            pts[i] = pts[i + 1] + dir * lengths[i];
        }
        pts[0] = origin;
        for i in 0..last {
            let dir = (pts[i + 1] - pts[i]).normalize_or_zero();
            pts[i + 1] = pts[i] + dir * lengths[i];
        }
    }

    for i in 0..chain.len() - 1 {
        let cur_model = pose.model_transforms(skeleton);
        let a = cur_model[chain[i]].w_axis.truncate();
        let b = cur_model[chain[i + 1]].w_axis.truncate();
        let old_dir = (b - a).normalize_or_zero();
        let new_dir = (pts[i + 1] - a).normalize_or_zero();
        if old_dir.length_squared() > 1e-6 && new_dir.length_squared() > 1e-6 {
            let delta = Quat::from_rotation_arc(old_dir, new_dir);
            apply_model_rotation_delta(pose, skeleton, &cur_model, chain[i], delta);
        }
    }
}

/// Lock humanoid feet to a ground height function `ground_z(x, y)` using 2-bone leg IK.
pub fn solve_foot_lock(
    pose: &mut Pose,
    skeleton: &Skeleton,
    ground_z: impl Fn(f32, f32) -> f32,
    ankle_height: f32,
    weight: f32,
) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 1e-5 {
        return;
    }
    let legs = [
        (
            HumanoidBone::LeftUpperLeg,
            HumanoidBone::LeftLowerLeg,
            HumanoidBone::LeftFoot,
        ),
        (
            HumanoidBone::RightUpperLeg,
            HumanoidBone::RightLowerLeg,
            HumanoidBone::RightFoot,
        ),
    ];
    for (u_slot, l_slot, f_slot) in legs {
        let (Some(u), Some(l), Some(f)) = (
            skeleton.bone_by_humanoid(u_slot),
            skeleton.bone_by_humanoid(l_slot),
            skeleton.bone_by_humanoid(f_slot),
        ) else {
            continue;
        };
        let model = pose.model_transforms(skeleton);
        let foot_pos = model[f].w_axis.truncate();
        let min_z = ground_z(foot_pos.x, foot_pos.y) + ankle_height;
        if foot_pos.z < min_z {
            let target = Vec3::new(foot_pos.x, foot_pos.y, min_z);
            let knee_pos = model[l].w_axis.truncate();
            let hips_fwd = skeleton
                .bone_by_humanoid(HumanoidBone::Hips)
                .map(|h| (mat4_rotation(model[h]) * Vec3::new(0.0, -1.0, 0.0)).normalize_or_zero())
                .filter(|v| v.length_squared() > 1e-4)
                .unwrap_or(Vec3::new(0.0, -1.0, 0.0));
            let pole = knee_pos + hips_fwd * 0.5;
            solve_two_bone_ik(
                pose,
                skeleton,
                TwoBoneIk {
                    root: u,
                    mid: l,
                    tip: f,
                    target,
                    pole: Some(pole),
                    weight: w,
                },
            );
        }
    }
}

/// Aim a bone (e.g. Head, Neck, Eyes) toward a model-space `target` point with angular clamping.
pub fn solve_look_at(
    pose: &mut Pose,
    skeleton: &Skeleton,
    bone: usize,
    target: Vec3,
    local_forward: Vec3,
    max_angle_rad: f32,
    weight: f32,
) {
    let w = weight.clamp(0.0, 1.0);
    if w <= 1e-5 || bone >= skeleton.bones.len() {
        return;
    }
    let model = pose.model_transforms(skeleton);
    let origin = model[bone].w_axis.truncate();
    let Some(desired) = (target - origin).try_normalize() else {
        return;
    };
    let cur_rot = mat4_rotation(model[bone]);
    let cur_forward = (cur_rot * local_forward.normalize_or_zero()).normalize_or_zero();
    if cur_forward.length_squared() <= 1e-6 {
        return;
    }
    let full = Quat::from_rotation_arc(cur_forward, desired);
    let angle = 2.0 * full.w.clamp(-1.0, 1.0).acos();
    let clamped_w = if angle > max_angle_rad && angle > 1e-5 {
        (max_angle_rad / angle) * w
    } else {
        w
    };
    let delta = Quat::IDENTITY.slerp(full, clamped_w);
    apply_model_rotation_delta(pose, skeleton, &model, bone, delta);
}

/// CPU-evaluated deformed geometry (morph targets + LBS or Dual-Quaternion skinning).
#[derive(Clone, Debug)]
pub struct DeformedPrimitive {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<Vec4>,
}

/// Apply active morph target weights and optional bone skinning to a `Primitive3d`.
pub fn deform_primitive(
    primitive: &Primitive3d,
    skin_matrices: Option<&[Mat4]>,
    morph_weights: &BTreeMap<Box<str>, f32>,
    use_dual_quat: bool,
) -> DeformedPrimitive {
    let n = primitive.positions.len();
    let mut positions = primitive.positions.to_vec();
    let mut normals = if primitive.normals.len() == n {
        primitive.normals.to_vec()
    } else {
        vec![Vec3::Z; n]
    };
    let mut tangents = if primitive.tangents.len() == n {
        primitive.tangents.to_vec()
    } else {
        vec![Vec4::new(1.0, 0.0, 0.0, 1.0); n]
    };

    for target in &primitive.morph_targets {
        let Some(&w) = morph_weights.get(target.name.as_ref()) else {
            continue;
        };
        if w.abs() <= 1e-6 {
            continue;
        }
        if target.position_deltas.len() == n {
            for (p, &dp) in positions.iter_mut().zip(&target.position_deltas) {
                *p += dp * w;
            }
        }
        if target.normal_deltas.len() == n {
            for (nrm, &dn) in normals.iter_mut().zip(&target.normal_deltas) {
                *nrm += dn * w;
            }
        }
        if target.tangent_deltas.len() == n {
            for (tan, &dt) in tangents.iter_mut().zip(&target.tangent_deltas) {
                tan.x += dt.x * w;
                tan.y += dt.y * w;
                tan.z += dt.z * w;
            }
        }
    }

    if !primitive.morph_targets.is_empty() && !morph_weights.is_empty() {
        for nrm in &mut normals {
            *nrm = nrm.try_normalize().unwrap_or(Vec3::Z);
        }
        for tan in &mut tangents {
            let d = Vec3::new(tan.x, tan.y, tan.z)
                .try_normalize()
                .unwrap_or(Vec3::X);
            *tan = Vec4::new(d.x, d.y, d.z, tan.w);
        }
    }

    if let Some(palette) = skin_matrices
        && primitive.is_skinned()
        && !palette.is_empty()
    {
        if use_dual_quat {
            let dqs: Vec<DualQuat> = palette.iter().copied().map(DualQuat::from_mat4).collect();
            for i in 0..n {
                let j = primitive.joints[i];
                let w = primitive.weights[i];
                let sample = [
                    dqs.get(j[0] as usize)
                        .copied()
                        .unwrap_or(DualQuat::IDENTITY),
                    dqs.get(j[1] as usize)
                        .copied()
                        .unwrap_or(DualQuat::IDENTITY),
                    dqs.get(j[2] as usize)
                        .copied()
                        .unwrap_or(DualQuat::IDENTITY),
                    dqs.get(j[3] as usize)
                        .copied()
                        .unwrap_or(DualQuat::IDENTITY),
                ];
                let blended = DualQuat::blend(&sample, w);
                positions[i] = blended.transform_point(positions[i]);
                normals[i] = blended
                    .transform_vector(normals[i])
                    .try_normalize()
                    .unwrap_or(Vec3::Z);
                let t_dir = blended
                    .transform_vector(Vec3::new(tangents[i].x, tangents[i].y, tangents[i].z))
                    .try_normalize()
                    .unwrap_or(Vec3::X);
                tangents[i] = Vec4::new(t_dir.x, t_dir.y, t_dir.z, tangents[i].w);
            }
        } else {
            for i in 0..n {
                let j = primitive.joints[i];
                let w = primitive.weights[i];
                let mut m = Mat4::from_cols(Vec4::ZERO, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
                let mut total = 0.0f32;
                for lane in 0..4 {
                    let wl = w[lane];
                    if wl > 0.0 {
                        let jm = palette
                            .get(j[lane] as usize)
                            .copied()
                            .unwrap_or(Mat4::IDENTITY);
                        m.x_axis += jm.x_axis * wl;
                        m.y_axis += jm.y_axis * wl;
                        m.z_axis += jm.z_axis * wl;
                        m.w_axis += jm.w_axis * wl;
                        total += wl;
                    }
                }
                if total <= 1e-6 {
                    continue;
                }
                let inv = total.recip();
                m.x_axis *= inv;
                m.y_axis *= inv;
                m.z_axis *= inv;
                m.w_axis *= inv;
                positions[i] = m.transform_point3(positions[i]);
                let nmat = m.normal_matrix();
                let linear = Mat3::from_mat4(m);
                normals[i] = (nmat * normals[i]).try_normalize().unwrap_or(Vec3::Z);
                let t_dir = (linear * Vec3::new(tangents[i].x, tangents[i].y, tangents[i].z))
                    .try_normalize()
                    .unwrap_or(Vec3::X);
                tangents[i] = Vec4::new(t_dir.x, t_dir.y, t_dir.z, tangents[i].w);
            }
        }
    }

    DeformedPrimitive {
        positions,
        normals,
        tangents,
    }
}

/// One evaluated mesh primitive from a `SceneAsset`, with node hierarchy transform,
/// morph targets, and optional LBS/DQS skinning applied once in one canonical place.
pub struct EvaluatedPrimitive<'a> {
    pub primitive: &'a Primitive3d,
    pub node_world: Mat4,
    pub deformed: Option<DeformedPrimitive>,
}

impl<'a> EvaluatedPrimitive<'a> {
    pub fn positions(&self) -> &[Vec3] {
        self.deformed
            .as_ref()
            .map_or(&self.primitive.positions, |d| d.positions.as_slice())
    }

    pub fn normals(&self) -> &[Vec3] {
        self.deformed
            .as_ref()
            .map_or(&self.primitive.normals, |d| d.normals.as_slice())
    }

    pub fn tangents(&self) -> &[Vec4] {
        self.deformed
            .as_ref()
            .map_or(&self.primitive.tangents, |d| d.tangents.as_slice())
    }
}

/// Evaluate all visible mesh primitives in `asset` (hierarchy transforms + skin palettes + morph targets).
/// Skinned nodes use `Mat4::IDENTITY` for `node_world` since vertices are already in model space.
pub fn evaluate_scene_primitives<'a>(
    asset: &'a crate::asset::SceneAsset,
    pose: Option<&Pose>,
    use_dual_quat: bool,
) -> Vec<EvaluatedPrimitive<'a>> {
    let node_worlds = crate::math::eval_hierarchy_mats(
        asset.nodes.len(),
        |i| asset.nodes[i].parent,
        |i| asset.nodes[i].rest.to_mat4(),
    );
    let skin_palettes: Vec<Option<Vec<Mat4>>> = asset
        .skins
        .iter()
        .map(|skin| {
            let skel = asset.skeletons.get(skin.skeleton)?;
            let p = pose?;
            Some(p.skin_matrices(skel, skin))
        })
        .collect();
    let empty_morphs = BTreeMap::new();
    let morphs = pose.map_or(&empty_morphs, |p| &p.morphs);

    let mut out = Vec::new();
    for (node_idx, node) in asset.nodes.iter().enumerate() {
        let Some(mesh_idx) = node.mesh else { continue };
        let Some(mesh) = asset.meshes.get(mesh_idx) else {
            continue;
        };
        let skin_palette = node
            .skin
            .and_then(|si| skin_palettes.get(si))
            .and_then(|p| p.as_deref());
        let node_world = if skin_palette.is_some() {
            Mat4::IDENTITY
        } else {
            node_worlds[node_idx]
        };
        for primitive in &mesh.primitives {
            let deformed = (skin_palette.is_some() || !morphs.is_empty())
                .then(|| deform_primitive(primitive, skin_palette, morphs, use_dual_quat));
            out.push(EvaluatedPrimitive {
                primitive,
                node_world,
                deformed,
            });
        }
    }
    out
}
