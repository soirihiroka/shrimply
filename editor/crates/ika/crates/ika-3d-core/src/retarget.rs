//! Canonical humanoid bone auto-mapping (Adobe Mixamo, VRM 0.x/1.0, Blender Rigify,
//! Unreal Mannequin, and generic naming) plus rest-pose-delta skeletal retargeting.

use std::collections::BTreeMap;

use panko::{Mat4, Quat, Vec3};

use crate::math::{Transform3d, eval_hierarchy_mats, mat4_rotation};
use crate::skeleton::{Bone, HumanoidBone, HumanoidProfile, Skeleton};

/// Normalize a bone name by stripping Mixamo/namespace prefixes (`mixamorig:`, `mixamorig1:`,
/// `Armature/`, `DEF-`, `ORG-`, `bip01 `, etc.) and collapsing separators to lowercase ASCII.
pub fn normalize_bone_name(raw: &str) -> String {
    let after_colon = raw.rsplit_once(':').map_or(raw, |(_, tail)| tail);
    let trimmed = after_colon
        .rsplit_once('/')
        .map_or(after_colon, |(_, tail)| tail);
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("mixamorig")
        .map(|rest| rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_' || c == ':'))
        .or_else(|| lower.strip_prefix("def-"))
        .or_else(|| lower.strip_prefix("def_"))
        .or_else(|| lower.strip_prefix("org-"))
        .or_else(|| lower.strip_prefix("bip01_"))
        .or_else(|| lower.strip_prefix("bip01 "))
        .or_else(|| lower.strip_prefix("cc_base_"))
        .or_else(|| lower.strip_prefix("j_bip_c_"))
        .unwrap_or(&lower);
    stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Detect whether a raw bone name uses Adobe Mixamo conventions.
pub fn is_mixamo_bone_name(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("mixamorig")
}

/// Map a VRM 0.x / VRM 1.0 camelCase bone name to a canonical `HumanoidBone`.
pub fn map_vrm_bone_name(name: &str) -> Option<HumanoidBone> {
    use HumanoidBone::*;
    Some(match name {
        "hips" => Hips,
        "spine" => Spine,
        "chest" => Chest,
        "upperChest" => UpperChest,
        "neck" => Neck,
        "head" => Head,
        "leftEye" => LeftEye,
        "rightEye" => RightEye,
        "jaw" => Jaw,
        "leftShoulder" => LeftShoulder,
        "leftUpperArm" => LeftUpperArm,
        "leftLowerArm" => LeftLowerArm,
        "leftHand" => LeftHand,
        "rightShoulder" => RightShoulder,
        "rightUpperArm" => RightUpperArm,
        "rightLowerArm" => RightLowerArm,
        "rightHand" => RightHand,
        "leftUpperLeg" => LeftUpperLeg,
        "leftLowerLeg" => LeftLowerLeg,
        "leftFoot" => LeftFoot,
        "leftToes" => LeftToes,
        "rightUpperLeg" => RightUpperLeg,
        "rightLowerLeg" => RightLowerLeg,
        "rightFoot" => RightFoot,
        "rightToes" => RightToes,
        "leftThumbMetacarpal" => LeftThumbProximal,
        "leftThumbProximal" | "leftThumbIntermediate" => LeftThumbIntermediate,
        "leftThumbDistal" => LeftThumbDistal,
        "leftIndexProximal" => LeftIndexProximal,
        "leftIndexIntermediate" => LeftIndexIntermediate,
        "leftIndexDistal" => LeftIndexDistal,
        "leftMiddleProximal" => LeftMiddleProximal,
        "leftMiddleIntermediate" => LeftMiddleIntermediate,
        "leftMiddleDistal" => LeftMiddleDistal,
        "leftRingProximal" => LeftRingProximal,
        "leftRingIntermediate" => LeftRingIntermediate,
        "leftRingDistal" => LeftRingDistal,
        "leftLittleProximal" => LeftLittleProximal,
        "leftLittleIntermediate" => LeftLittleIntermediate,
        "leftLittleDistal" => LeftLittleDistal,
        "rightThumbMetacarpal" => RightThumbProximal,
        "rightThumbProximal" | "rightThumbIntermediate" => RightThumbIntermediate,
        "rightThumbDistal" => RightThumbDistal,
        "rightIndexProximal" => RightIndexProximal,
        "rightIndexIntermediate" => RightIndexIntermediate,
        "rightIndexDistal" => RightIndexDistal,
        "rightMiddleProximal" => RightMiddleProximal,
        "rightMiddleIntermediate" => RightMiddleIntermediate,
        "rightMiddleDistal" => RightMiddleDistal,
        "rightRingProximal" => RightRingProximal,
        "rightRingIntermediate" => RightRingIntermediate,
        "rightRingDistal" => RightRingDistal,
        "rightLittleProximal" => RightLittleProximal,
        "rightLittleIntermediate" => RightLittleIntermediate,
        "rightLittleDistal" => RightLittleDistal,
        _ => return None,
    })
}

/// Map a raw bone name (Mixamo, VRM, Rigify, Unreal Mannequin, or generic) to a `HumanoidBone`.
pub fn guess_humanoid_bone(raw: &str) -> Option<HumanoidBone> {
    if let Some(vrm) = map_vrm_bone_name(raw) {
        return Some(vrm);
    }
    let key = normalize_bone_name(raw);
    use HumanoidBone::*;
    Some(match key.as_str() {
        // Core spine / head (Mixamo: Hips, Spine, Spine1, Spine2, Neck, Head)
        "hips" | "pelvis" | "hip" | "roothips" => Hips,
        "spine" | "spine01" | "spine001" => Spine,
        "spine1" | "spine02" | "spine002" | "chest" => Chest,
        "spine2" | "spine03" | "spine003" | "upperchest" => UpperChest,
        "neck" | "neck01" | "neck001" => Neck,
        "head" => Head,
        "lefteye" | "eyel" => LeftEye,
        "righteye" | "eyer" => RightEye,
        "jaw" => Jaw,

        // Left arm (Mixamo: LeftShoulder, LeftArm, LeftForeArm, LeftHand)
        "leftshoulder" | "shoulderl" | "claviclel" | "lclavicle" | "lshoulder" => LeftShoulder,
        "leftarm" | "leftupperarm" | "upperarml" | "lupperarm" | "arml" => LeftUpperArm,
        "leftforearm" | "leftlowerarm" | "lowerarml" | "forearml" | "llowerarm" | "lforearm" => {
            LeftLowerArm
        }
        "lefthand" | "handl" | "lhand" | "wristl" => LeftHand,

        // Right arm
        "rightshoulder" | "shoulderr" | "clavicler" | "rclavicle" | "rshoulder" => RightShoulder,
        "rightarm" | "rightupperarm" | "upperarmr" | "rupperarm" | "armr" => RightUpperArm,
        "rightforearm" | "rightlowerarm" | "lowerarmr" | "forearmr" | "rlowerarm" | "rforearm" => {
            RightLowerArm
        }
        "righthand" | "handr" | "rhand" | "wristr" => RightHand,

        // Left leg (Mixamo: LeftUpLeg, LeftLeg, LeftFoot, LeftToeBase)
        "leftupleg" | "leftupperleg" | "thighl" | "upperlegl" | "lthigh" | "lupleg" => LeftUpperLeg,
        "leftleg" | "leftlowerleg" | "calfl" | "shinl" | "lowerlegl" | "lcalf" | "lleg" => {
            LeftLowerLeg
        }
        "leftfoot" | "footl" | "lfoot" | "anklel" => LeftFoot,
        "lefttoebase" | "lefttoes" | "lefttoe" | "toel" | "toesl" | "balll" => LeftToes,

        // Right leg
        "rightupleg" | "rightupperleg" | "thighr" | "upperlegr" | "rthigh" | "rupleg" => {
            RightUpperLeg
        }
        "rightleg" | "rightlowerleg" | "calfr" | "shinr" | "lowerlegr" | "rcalf" | "rleg" => {
            RightLowerLeg
        }
        "rightfoot" | "footr" | "rfoot" | "ankler" => RightFoot,
        "righttoebase" | "righttoes" | "righttoe" | "toer" | "toesr" | "ballr" => RightToes,

        // Left fingers (Mixamo: LeftHandThumb1/2/3, LeftHandIndex1/2/3, ...)
        "lefthandthumb1" | "leftthumbproximal" | "thumb01l" => LeftThumbProximal,
        "lefthandthumb2" | "leftthumbintermediate" | "thumb02l" => LeftThumbIntermediate,
        "lefthandthumb3" | "leftthumbdistal" | "thumb03l" => LeftThumbDistal,
        "lefthandindex1" | "leftindexproximal" | "index01l" => LeftIndexProximal,
        "lefthandindex2" | "leftindexintermediate" | "index02l" => LeftIndexIntermediate,
        "lefthandindex3" | "leftindexdistal" | "index03l" => LeftIndexDistal,
        "lefthandmiddle1" | "leftmiddleproximal" | "middle01l" => LeftMiddleProximal,
        "lefthandmiddle2" | "leftmiddleintermediate" | "middle02l" => LeftMiddleIntermediate,
        "lefthandmiddle3" | "leftmiddledistal" | "middle03l" => LeftMiddleDistal,
        "lefthandring1" | "leftringproximal" | "ring01l" => LeftRingProximal,
        "lefthandring2" | "leftringintermediate" | "ring02l" => LeftRingIntermediate,
        "lefthandring3" | "leftringdistal" | "ring03l" => LeftRingDistal,
        "lefthandpinky1" | "leftlittleproximal" | "pinky01l" => LeftLittleProximal,
        "lefthandpinky2" | "leftlittleintermediate" | "pinky02l" => LeftLittleIntermediate,
        "lefthandpinky3" | "leftlittledistal" | "pinky03l" => LeftLittleDistal,

        // Right fingers
        "righthandthumb1" | "rightthumbproximal" | "thumb01r" => RightThumbProximal,
        "righthandthumb2" | "rightthumbintermediate" | "thumb02r" => RightThumbIntermediate,
        "righthandthumb3" | "rightthumbdistal" | "thumb03r" => RightThumbDistal,
        "righthandindex1" | "rightindexproximal" | "index01r" => RightIndexProximal,
        "righthandindex2" | "rightindexintermediate" | "index02r" => RightIndexIntermediate,
        "righthandindex3" | "rightindexdistal" | "index03r" => RightIndexDistal,
        "righthandmiddle1" | "rightmiddleproximal" | "middle01r" => RightMiddleProximal,
        "righthandmiddle2" | "rightmiddleintermediate" | "middle02r" => RightMiddleIntermediate,
        "righthandmiddle3" | "rightmiddledistal" | "middle03r" => RightMiddleDistal,
        "righthandring1" | "rightringproximal" | "ring01r" => RightRingProximal,
        "righthandring2" | "rightringintermediate" | "ring02r" => RightRingIntermediate,
        "righthandring3" | "rightringdistal" | "ring03r" => RightRingDistal,
        "righthandpinky1" | "rightlittleproximal" | "pinky01r" => RightLittleProximal,
        "righthandpinky2" | "rightlittleintermediate" | "pinky02r" => RightLittleIntermediate,
        "righthandpinky3" | "rightlittledistal" | "pinky03r" => RightLittleDistal,
        _ => return None,
    })
}

/// Automatically detect a canonical `HumanoidProfile` from a skeleton's bone list.
pub fn auto_detect_humanoid(skeleton_index: usize, bones: &[Bone]) -> Option<HumanoidProfile> {
    let mut map = BTreeMap::new();
    let mut saw_mixamo = false;
    for (idx, bone) in bones.iter().enumerate() {
        if is_mixamo_bone_name(&bone.name) {
            saw_mixamo = true;
        }
        if let Some(slot) = bone.humanoid.or_else(|| guess_humanoid_bone(&bone.name)) {
            map.entry(slot).or_insert(idx);
        }
    }
    let profile = HumanoidProfile {
        skeleton_index,
        bones: map,
        source_convention: if saw_mixamo {
            "mixamo".into()
        } else {
            "auto".into()
        },
    };
    profile.is_valid_humanoid().then_some(profile)
}

/// Proportion ratio between target and source skeleton hips heights.
#[inline]
pub fn hips_height_scale(source: &Skeleton, target: &Skeleton) -> f32 {
    (target.hips_height / source.hips_height.max(1e-4)).clamp(0.1, 10.0)
}

/// Retarget a posed source skeleton's model-space transforms onto a target skeleton
/// using rest-pose delta alignment (`R_tgt = R_src * inv(R_src_rest) * R_tgt_rest`)
/// and hips-height proportion scaling (handles arbitrary bone ordering & parent scales).
pub fn retarget_locals(
    source_skeleton: &Skeleton,
    source_model: &[Mat4],
    target_skeleton: &Skeleton,
) -> Vec<Transform3d> {
    let count = target_skeleton.bones.len();
    let height_scale = hips_height_scale(source_skeleton, target_skeleton);

    let mut src_by_slot = BTreeMap::new();
    for (idx, bone) in source_skeleton.bones.iter().enumerate() {
        if let Some(slot) = bone.humanoid.or_else(|| guess_humanoid_bone(&bone.name)) {
            src_by_slot.entry(slot).or_insert(idx);
        }
    }

    // Desired model-space rotations for mapped target bones.
    let mut target_model_rot: Vec<Option<Quat>> = vec![None; count];
    let mut hips_world_pos: Vec<Option<Vec3>> = vec![None; count];

    for (tgt_idx, tgt_bone) in target_skeleton.bones.iter().enumerate() {
        let src_match = tgt_bone
            .humanoid
            .or_else(|| guess_humanoid_bone(&tgt_bone.name))
            .and_then(|slot| src_by_slot.get(&slot).copied())
            .or_else(|| source_skeleton.bone_index(&tgt_bone.name));

        if let Some(src_idx) = src_match
            && src_idx < source_model.len()
        {
            let src_rest_rot = mat4_rotation(source_skeleton.bones[src_idx].rest_model);
            let src_anim_rot = mat4_rotation(source_model[src_idx]);
            let tgt_rest_rot = mat4_rotation(tgt_bone.rest_model);
            let delta = (src_anim_rot * src_rest_rot.inverse()).normalize_or_identity();
            target_model_rot[tgt_idx] = Some((delta * tgt_rest_rot).normalize_or_identity());

            let is_hips = tgt_bone.humanoid == Some(HumanoidBone::Hips)
                || (tgt_bone.parent.is_none()
                    && guess_humanoid_bone(&tgt_bone.name) == Some(HumanoidBone::Hips));
            if is_hips {
                let src_rest_pos = source_skeleton.bones[src_idx].rest_model.w_axis.truncate();
                let src_anim_pos = source_model[src_idx].w_axis.truncate();
                let delta_p = (src_anim_pos - src_rest_pos) * height_scale;
                hips_world_pos[tgt_idx] = Some(tgt_bone.rest_model.w_axis.truncate() + delta_p);
            }
        }
    }

    // Reconstruct target model matrices top-down (order-independent) so parent scale/rotation are exact.
    let mut target_locals: Vec<Transform3d> =
        target_skeleton.bones.iter().map(|b| b.rest_local).collect();
    let parent_mats = eval_hierarchy_mats(
        count,
        |i| target_skeleton.bones[i].parent,
        |i| {
            let b = &target_skeleton.bones[i];
            let mut local = b.rest_local;
            if let Some(rot) = target_model_rot[i] {
                let parent_rest_rot = b
                    .parent
                    .and_then(|p| {
                        target_model_rot[p]
                            .or_else(|| Some(mat4_rotation(target_skeleton.bones[p].rest_model)))
                    })
                    .unwrap_or(Quat::IDENTITY);
                local.rotation = (parent_rest_rot.inverse() * rot).normalize_or_identity();
            }
            local.to_mat4()
        },
    );

    for i in 0..count {
        let parent_m = target_skeleton.bones[i]
            .parent
            .and_then(|p| parent_mats.get(p).copied())
            .unwrap_or(Mat4::IDENTITY);
        if let Some(rot) = target_model_rot[i] {
            let parent_rot = mat4_rotation(parent_m);
            target_locals[i].rotation = (parent_rot.inverse() * rot).normalize_or_identity();
        }
        if let Some(pos) = hips_world_pos[i] {
            target_locals[i].translation = parent_m.inverse().transform_point3(pos);
        }
    }

    target_locals
}
