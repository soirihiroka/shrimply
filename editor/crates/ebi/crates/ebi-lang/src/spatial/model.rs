//! 3D model loading, Houdini KineFX pose operators, Mixamo retargeting, and Rapier3D physics.
use crate::{
    native::Context,
    prelude::{ArgMap, Builtin, Execution, opt, req},
};
use ebi_core::{
    List, Type, Unit, Value,
    args::Args,
    math::{
        model_3d::{Model3D, Physics3D, PhysicsWorldSpec, Pose3D},
        projection::{Series, native::series_value, output_vector, read_vector},
    },
};
use ika::core_3d::{
    math::Transform3d,
    physics::{
        ActiveRagdollConfig, BodyKind, BoneMotorDrive, ColliderShape, PhysicsWorldConfig,
        RecoveryFacing, RigidBodySpec,
    },
    pose::{
        BoneMask, Pose, TwoBoneIk, additive_blend, blend, blend_masked, retarget_pose, sample_clip,
        solve_foot_lock, solve_look_at, solve_two_bone_ik,
    },
    skeleton::{BoneGroup, RootMotionMode, Skeleton},
};
use panko::{EulerRot, Quat, Vec3};
use std::sync::{Arc, OnceLock};

const NUM: Type = Type::Numeric(Unit::Number);
const LEN: Type = Type::Numeric(Unit::Length);
const ANG: Type = Type::Numeric(Unit::Angle);
const DUR: Type = Type::Numeric(Unit::Duration);

fn time_ty() -> Type {
    Type::union_of([DUR, NUM])
}

fn vec3_len() -> Type {
    Type::vec(LEN, 3)
}

fn vec3_num() -> Type {
    Type::vec(NUM, 3)
}

fn vec3_ang() -> Type {
    Type::vec(ANG, 3)
}

fn rigid_body_ty() -> Type {
    Type::record([
        ("name", Type::String),
        ("kind", Type::String),
        ("shape", Type::String),
        ("size", vec3_len()),
        ("radius", LEN),
        ("height", LEN),
        ("position", vec3_len()),
        ("rotation", vec3_ang()),
        ("mass", Type::opt(NUM)),
        ("friction", NUM),
        ("restitution", NUM),
    ])
}

fn recovery_anchor_ty() -> Type {
    Type::record([
        ("position", vec3_len()),
        ("yaw", ANG),
        ("orientation", Type::String),
    ])
}

fn morph_entry_ty() -> Type {
    Type::record([("name", Type::String), ("weight", NUM)])
}

pub(crate) fn builtins() -> Vec<Builtin> {
    let up_ty = Type::union_of([
        Type::StringLiteral("auto".into()),
        Type::StringLiteral("z".into()),
        Type::StringLiteral("y".into()),
    ]);
    let model_params = vec![
        req("src", Type::String),
        opt("scale", NUM),
        opt("up", up_ty.clone()),
    ];
    vec![
        Builtin::new(
            "Model3D",
            "Load a 3D model or animated rig (OBJ+MTL, STL, glTF/GLB/VRM, Adobe Mixamo FBX, or OpenUSD .usd/.usda/.usdc/.usdz) normalized into Z-up meters.",
            model_params.clone(),
            Type::Model3D,
            Execution::Source(load_model),
        ),
        Builtin::new(
            "Clip3D",
            "Load a 3D skeletal animation clip (including Mixamo \"Without Skin\" FBX, GLB, or OpenUSD SkelAnimation) for KineFX retargeting.",
            model_params,
            Type::Model3D,
            Execution::Source(load_model),
        ),
        Builtin::pure(
            "RigidBody3D",
            "Define a rigid body collider for PhysicsWorld3D (dynamic, static, or kinematic box, sphere, capsule, or ground plane).",
            vec![
                opt("name", Type::String),
                opt("kind", Type::String),
                opt("shape", Type::String),
                opt("size", vec3_len()),
                opt("radius", LEN),
                opt("height", LEN),
                opt("position", vec3_len()),
                opt("rotation", vec3_ang()),
                opt("mass", NUM),
                opt("friction", NUM),
                opt("restitution", NUM),
            ],
            rigid_body_ty(),
            rigid_body,
        ),
        Builtin::pure(
            "PhysicsWorld3D",
            "Create a deterministic Z-up Rapier3D physics world with rigid bodies, active-ragdoll skeleton PD motors, and lazy checkpoint caching for timeline scrubbing.",
            vec![
                opt("gravity", vec3_num()),
                opt("step", time_ty()),
                opt("ground_z", LEN),
                opt("bodies", Type::list(rigid_body_ty())),
                opt("ragdoll", Type::Model3D),
                opt("pose", Type::Pose3D),
                opt("stiffness", NUM),
                opt("damping", NUM),
                opt("max_torque", NUM),
                opt("weight", NUM),
                opt("root_position", vec3_len()),
                opt("checkpoint_interval", NUM),
            ],
            Type::Physics3D,
            physics_world,
        ),
    ]
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: OnceLock<Vec<Builtin>> = OnceLock::new();
    METHODS.get_or_init(|| {
        let root_motion_ty = Type::union_of([
            Type::StringLiteral("keep".into()),
            Type::StringLiteral("extract_xy".into()),
            Type::StringLiteral("extract_xy_yaw".into()),
            Type::StringLiteral("lock_in_place".into()),
        ]);
        vec![
            Builtin::pure(
                "Model3D.rest_pose",
                "Return the bind/rest Pose3D of a rigged 3D model.",
                vec![req("model", Type::Model3D)],
                Type::Pose3D,
                model_rest_pose,
            ),
            Builtin::pure(
                "Model3D.sample_clip",
                "Sample an animation clip on a 3D model or Clip3D at the given time.",
                vec![
                    req("model", Type::Model3D),
                    req("time", time_ty()),
                    opt("clip", Type::union_of([Type::String, NUM])),
                    opt("loop", Type::Bool),
                    opt("root_motion", root_motion_ty),
                ],
                Type::Pose3D,
                model_sample_clip,
            ),
            Builtin::pure(
                "Model3D.pose",
                "Mount a 3D model (optionally deformed by a KineFX or physics Pose3D and optionally textured with a Texture or live 2D SceneTexture) as a Scene3D object.",
                vec![
                    req("model", Type::Model3D),
                    opt("pose", Type::Pose3D),
                    opt("translation", vec3_len()),
                    opt("rotation", vec3_ang()),
                    opt("scale", Type::union_of([NUM, vec3_num()])),
                    opt("dual_quat", Type::Bool),
                    opt("texture", ebi_core::math::scene_texture::MeshTextureRef::ty()),
                    opt("repeat_x", Type::Bool),
                    opt("repeat_y", Type::Bool),
                    opt("fill", ebi_core::Paint::ty()),
                    opt("lit", Type::Bool),
                ],
                Series::ty(),
                model_pose_object,
            ),
            Builtin::pure(
                "Model3D.bones",
                "List bone names in a 3D model's primary skeleton.",
                vec![req("model", Type::Model3D)],
                Type::list(Type::String),
                model_bones,
            ),
            Builtin::pure(
                "Model3D.clips",
                "List animation clip names contained in a 3D model or Clip3D.",
                vec![req("model", Type::Model3D)],
                Type::list(Type::String),
                model_clips,
            ),
            Builtin::pure(
                "Model3D.morphs",
                "List named morph target / blendshape channels on a 3D model.",
                vec![req("model", Type::Model3D)],
                Type::list(Type::String),
                model_morphs,
            ),
            Builtin::pure(
                "Pose3D.retarget",
                "Retarget a humanoid Pose3D (e.g. from Mixamo, VRM, Rigify, or Unreal) onto a target Model3D's skeleton.",
                vec![req("pose", Type::Pose3D), req("target", Type::Model3D)],
                Type::Pose3D,
                pose_retarget,
            ),
            Builtin::pure(
                "Pose3D.blend",
                "Blend two Pose3D values with an optional anatomical bone group or explicit bone-name mask.",
                vec![
                    req("pose", Type::Pose3D),
                    req("other", Type::Pose3D),
                    req("weight", NUM),
                    opt("group", Type::String),
                    opt("bones", Type::list(Type::String)),
                ],
                Type::Pose3D,
                pose_blend,
            ),
            Builtin::pure(
                "Pose3D.additive",
                "Layer an additive pose delta (delta - reference) onto a base Pose3D.",
                vec![
                    req("pose", Type::Pose3D),
                    req("delta", Type::Pose3D),
                    req("reference", Type::Pose3D),
                    opt("weight", NUM),
                ],
                Type::Pose3D,
                pose_additive,
            ),
            Builtin::pure(
                "Pose3D.solve_ik",
                "Apply analytic two-bone IK to a 3-bone chain (root -> mid -> tip) toward a target point.",
                vec![
                    req("pose", Type::Pose3D),
                    req("root", Type::String),
                    req("mid", Type::String),
                    req("tip", Type::String),
                    req("target", vec3_len()),
                    opt("pole", vec3_len()),
                    opt("weight", NUM),
                ],
                Type::Pose3D,
                pose_solve_ik,
            ),
            Builtin::pure(
                "Pose3D.foot_lock",
                "Clamp humanoid feet onto a Z-up ground height using two-bone leg IK.",
                vec![
                    req("pose", Type::Pose3D),
                    opt("ground_z", LEN),
                    opt("ankle_height", LEN),
                    opt("weight", NUM),
                ],
                Type::Pose3D,
                pose_foot_lock,
            ),
            Builtin::pure(
                "Pose3D.look_at",
                "Aim a bone (such as Head or Neck) toward a world target with an angular clamp.",
                vec![
                    req("pose", Type::Pose3D),
                    req("bone", Type::String),
                    req("target", vec3_len()),
                    opt("max_angle", ANG),
                    opt("weight", NUM),
                ],
                Type::Pose3D,
                pose_look_at,
            ),
            Builtin::pure(
                "Pose3D.morph",
                "Set a named morph target / blendshape weight on a Pose3D.",
                vec![
                    req("pose", Type::Pose3D),
                    req("name", Type::String),
                    req("weight", NUM),
                ],
                Type::Pose3D,
                pose_morph,
            ),
            Builtin::pure(
                "Pose3D.morphs",
                "Apply a batch of named morph target / viseme weights (e.g. for lip-sync) onto a Pose3D.",
                vec![
                    req("pose", Type::Pose3D),
                    req("weights", Type::list(morph_entry_ty())),
                ],
                Type::Pose3D,
                pose_morphs,
            ),
            Builtin::pure(
                "Physics3D.sample_pose",
                "Deterministically simulate and sample the active-ragdoll skeleton Pose3D at a given time.",
                vec![
                    req("world", Type::Physics3D),
                    req("time", time_ty()),
                    opt("target_pose", Type::Pose3D),
                    opt("stiffness", NUM),
                    opt("damping", NUM),
                    opt("max_torque", NUM),
                    opt("weight", NUM),
                    opt("root_position", vec3_len()),
                    opt("impulse_bone", Type::String),
                    opt("impulse", vec3_num()),
                    opt("impulse_time", time_ty()),
                ],
                Type::Pose3D,
                physics_sample_pose,
            ),
            Builtin::pure(
                "Physics3D.recovery_anchor",
                "Compute the fallen ragdoll's ground-projected XY position, Z-yaw, and face_up/face_down orientation for stand-up preset transitions.",
                vec![
                    req("world", Type::Physics3D),
                    req("time", time_ty()),
                    opt("ground_z", LEN),
                ],
                recovery_anchor_ty(),
                physics_recovery_anchor,
            ),
        ]
    })
}

fn load_model(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    args.get("loaded")
        .cloned()
        .ok_or_else(|| "Model3D source asset was not loaded".into())
}

fn primary_skeleton(model: &Model3D) -> Result<Arc<Skeleton>, String> {
    model
        .asset
        .skeletons
        .first()
        .cloned()
        .map(Arc::new)
        .ok_or_else(|| "Model3D contains no skeleton".into())
}

fn read_time_secs(a: &Args<'_>, key: &str, default: Option<f32>) -> Result<f32, String> {
    let Some(v) = a.get(key) else {
        return default.ok_or_else(|| format!("missing '{key}'"));
    };
    let n = v.number()?;
    let val = ebi_core::math::to_f64(n.value)? as f32;
    if !val.is_finite() {
        return Err(format!("{key} must be finite"));
    }
    Ok(val)
}

fn read_vec3_f32(value: &Value, unit: Unit) -> Result<Vec3, String> {
    let [x, y, z] = read_vector::<3>(value, unit)?;
    Ok(Vec3::new(x as f32, y as f32, z as f32))
}

fn model_rest_pose(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let model = a.req("model")?.model_3d()?;
    let skel = primary_skeleton(model)?;
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        skel.clone(),
        Pose::rest(&skel),
    ))))
}

fn model_sample_clip(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let model = a.req("model")?.model_3d()?;
    let skel = primary_skeleton(model)?;
    if model.asset.clips.is_empty() {
        return Err("Model3D / Clip3D contains no animation clips".into());
    }
    let clip = match a.get("clip") {
        None => &model.asset.clips[0],
        Some(Value::String(name)) => model
            .asset
            .clips
            .iter()
            .find(|c| c.name.as_ref() == name.as_ref())
            .ok_or_else(|| format!("animation clip '{name}' not found"))?,
        Some(v) => {
            let idx = v.number()?.usize()?;
            model
                .asset
                .clips
                .get(idx)
                .ok_or_else(|| format!("animation clip index {idx} out of range"))?
        }
    };
    let time = read_time_secs(&a, "time", None)?;
    let looping = a.bool_or("loop", true)?;
    let root_motion = match a.str_or("root_motion", "keep")? {
        "keep" => RootMotionMode::Keep,
        "extract_xy" => RootMotionMode::ExtractXY,
        "extract_xy_yaw" => RootMotionMode::ExtractXYYaw,
        "lock_in_place" => RootMotionMode::LockInPlace,
        other => return Err(format!("unknown root_motion mode '{other}'")),
    };
    let pose = sample_clip(&skel, clip, time, looping, root_motion);
    Ok(Value::Pose3D(Arc::new(Pose3D::new(skel, pose))))
}

fn model_pose_object(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let model = a.req("model")?.model_3d()?.clone();
    let pose = a.get("pose").map(|v| v.pose_3d().cloned()).transpose()?;
    let dual_quat = a.bool_or("dual_quat", false)?;
    let model_mat = ebi_core::math::spatial::trs_model_matrix(args, "Model3D.pose")?;
    let mut series_args = ArgMap::new();
    series_args.insert("model_3d".into(), Value::Model3D(model));
    if let Some(p) = pose {
        series_args.insert("pose_3d".into(), Value::Pose3D(p));
    }
    series_args.insert("dual_quat".into(), Value::Bool(dual_quat));
    if let Some(tex) = a.get("texture") {
        series_args.insert("texture".into(), tex.clone());
    }
    if let Some(rx) = a.get("repeat_x") {
        series_args.insert("repeat_x".into(), rx.clone());
    }
    if let Some(ry) = a.get("repeat_y") {
        series_args.insert("repeat_y".into(), ry.clone());
    }
    if let Some(fill) = a.get("fill") {
        series_args.insert("fill".into(), fill.clone());
    }
    series_args.insert("lit".into(), Value::Bool(a.bool_or("lit", true)?));
    let Value::Record(mut record) =
        series_value("model", Value::List(Vec::new().into()), 0, &series_args)?
    else {
        unreachable!("series_value returns record");
    };
    record.insert(
        "model".into(),
        ebi_core::math::mesh_shader::model_value(&model_mat)?,
    );
    Ok(Value::Record(record))
}

fn model_bones(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let model = Args::new(args).req("model")?.model_3d()?;
    let names: Vec<Value> = model
        .asset
        .skeletons
        .first()
        .map(|s| {
            s.bones
                .iter()
                .map(|b| Value::String(b.name.as_ref().into()))
                .collect()
        })
        .unwrap_or_default();
    Ok(Value::List(List::typed(Type::String, names)))
}

fn model_clips(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let model = Args::new(args).req("model")?.model_3d()?;
    let names: Vec<Value> = model
        .asset
        .clips
        .iter()
        .map(|c| Value::String(c.name.as_ref().into()))
        .collect();
    Ok(Value::List(List::typed(Type::String, names)))
}

fn model_morphs(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let model = Args::new(args).req("model")?.model_3d()?;
    let mut seen = std::collections::BTreeSet::new();
    for mesh in &model.asset.meshes {
        for prim in &mesh.primitives {
            for target in &prim.morph_targets {
                seen.insert(target.name.as_ref());
            }
        }
    }
    let names = seen.into_iter().map(|s| Value::String(s.into())).collect();
    Ok(Value::List(List::typed(Type::String, names)))
}

fn pose_retarget(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let target = a.req("target")?.model_3d()?;
    let target_skel = primary_skeleton(target)?;
    let retargeted = retarget_pose(&src.pose, &src.skeleton, &target_skel);
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        target_skel,
        retargeted,
    ))))
}

fn parse_bone_group(name: &str) -> Result<BoneGroup, String> {
    match name {
        "full_body" | "full" => Ok(BoneGroup::FullBody),
        "upper_body" | "upper" => Ok(BoneGroup::UpperBody),
        "lower_body" | "lower" => Ok(BoneGroup::LowerBody),
        "torso" => Ok(BoneGroup::Torso),
        "head" => Ok(BoneGroup::Head),
        "left_arm" => Ok(BoneGroup::LeftArm),
        "right_arm" => Ok(BoneGroup::RightArm),
        "left_hand" => Ok(BoneGroup::LeftHand),
        "right_hand" => Ok(BoneGroup::RightHand),
        "left_leg" => Ok(BoneGroup::LeftLeg),
        "right_leg" => Ok(BoneGroup::RightLeg),
        other => Err(format!("unknown BoneGroup '{other}'")),
    }
}

fn pose_blend(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let base = a.req("pose")?.pose_3d()?;
    let other = a.req("other")?.pose_3d()?;
    let weight = a.f64("weight")? as f32;
    let out = if let Some(group_name) = a.opt_str("group")? {
        let mask = BoneMask::from_group(&base.skeleton, parse_bone_group(group_name)?, 1.0);
        blend_masked(&base.pose, &other.pose, &mask, weight)
    } else if let Some(bones_val) = a.opt_list("bones")? {
        let mut mask = BoneMask::full(&base.skeleton, 0.0);
        for item in bones_val.iter() {
            let name = item.string()?;
            if let Some(idx) = base.skeleton.bone_index(name) {
                mask.weights[idx] = 1.0;
            }
        }
        blend_masked(&base.pose, &other.pose, &mask, weight)
    } else {
        blend(&base.pose, &other.pose, weight)
    };
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        base.skeleton.clone(),
        out,
    ))))
}

fn pose_additive(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let base = a.req("pose")?.pose_3d()?;
    let delta = a.req("delta")?.pose_3d()?;
    let reference = a.req("reference")?.pose_3d()?;
    let weight = a.f64_or("weight", 1.0)? as f32;
    let out = additive_blend(&base.pose, &delta.pose, &reference.pose, weight);
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        base.skeleton.clone(),
        out,
    ))))
}

fn pose_solve_ik(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let skel = &src.skeleton;
    let find = |k: &str| -> Result<usize, String> {
        let name = a.str(k)?;
        skel.bone_index(name)
            .ok_or_else(|| format!("bone '{name}' not found in skeleton"))
    };
    let (root, mid, tip) = (find("root")?, find("mid")?, find("tip")?);
    let target = read_vec3_f32(a.req("target")?, Unit::Length)?;
    let pole = a
        .get("pole")
        .map(|v| read_vec3_f32(v, Unit::Length))
        .transpose()?;
    let weight = a.f64_or("weight", 1.0)? as f32;
    let mut pose = src.pose.clone();
    solve_two_bone_ik(
        &mut pose,
        skel,
        TwoBoneIk {
            root,
            mid,
            tip,
            target,
            pole,
            weight,
        },
    );
    Ok(Value::Pose3D(Arc::new(Pose3D::new(skel.clone(), pose))))
}

fn pose_foot_lock(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let ground_z = a.f64_or("ground_z", 0.0)? as f32;
    let ankle_height = a.f64_or("ankle_height", 0.08)? as f32;
    let weight = a.f64_or("weight", 1.0)? as f32;
    let mut pose = src.pose.clone();
    solve_foot_lock(
        &mut pose,
        &src.skeleton,
        |_, _| ground_z,
        ankle_height,
        weight,
    );
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        src.skeleton.clone(),
        pose,
    ))))
}

fn pose_look_at(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let bone_name = a.str("bone")?;
    let bone = src
        .skeleton
        .bone_index(bone_name)
        .ok_or_else(|| format!("bone '{bone_name}' not found in skeleton"))?;
    let target = read_vec3_f32(a.req("target")?, Unit::Length)?;
    let max_angle = (a.f64_or("max_angle", 70.0)? as f32).to_radians();
    let weight = a.f64_or("weight", 1.0)? as f32;
    let mut pose = src.pose.clone();
    solve_look_at(
        &mut pose,
        &src.skeleton,
        bone,
        target,
        Vec3::NEG_Y,
        max_angle,
        weight,
    );
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        src.skeleton.clone(),
        pose,
    ))))
}

fn pose_morph(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let name = a.str("name")?;
    let weight = a.f64("weight")? as f32;
    let mut pose = src.pose.clone();
    pose.set_morph(name, weight);
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        src.skeleton.clone(),
        pose,
    ))))
}

fn pose_morphs(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let src = a.req("pose")?.pose_3d()?;
    let entries = a.req("weights")?.list()?;
    let mut pose = src.pose.clone();
    for entry in entries.iter() {
        let fields = entry.fields()?;
        let ef = Args::new(fields);
        pose.set_morph(ef.str("name")?, ef.f64("weight")? as f32);
    }
    Ok(Value::Pose3D(Arc::new(Pose3D::new(
        src.skeleton.clone(),
        pose,
    ))))
}

fn rigid_body(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let name = a.str_or("name", "body")?;
    let kind = a.str_or("kind", "dynamic")?;
    let shape = a.str_or("shape", "box")?;
    let size = a
        .get("size")
        .map(|v| read_vector::<3>(v, Unit::Length))
        .transpose()?
        .unwrap_or([1., 1., 1.]);
    let radius = a.positive_f64("radius", 0.5)?;
    let height = a.positive_f64("height", 1.0)?;
    let position = a
        .get("position")
        .map(|v| read_vector::<3>(v, Unit::Length))
        .transpose()?
        .unwrap_or([0., 0., 0.]);
    let rotation = a
        .get("rotation")
        .map(|v| read_vector::<3>(v, Unit::Angle))
        .transpose()?
        .unwrap_or([0., 0., 0.]);
    let mass = a
        .get("mass")
        .map(|_| a.positive_f64("mass", 1.0))
        .transpose()?;
    let friction = a.f64_or("friction", 0.6)?;
    let restitution = a.f64_or("restitution", 0.1)?;
    Ok(Value::record([
        ("name", Value::String(name.into())),
        ("kind", Value::String(kind.into())),
        ("shape", Value::String(shape.into())),
        ("size", output_vector(size, Unit::Length)?),
        ("radius", Value::approx(radius, Unit::Length)?),
        ("height", Value::approx(height, Unit::Length)?),
        ("position", output_vector(position, Unit::Length)?),
        ("rotation", output_vector(rotation, Unit::Angle)?),
        (
            "mass",
            Value::opt(mass.map(|m| Value::approx(m, Unit::Number)).transpose()?),
        ),
        ("friction", Value::approx(friction, Unit::Number)?),
        ("restitution", Value::approx(restitution, Unit::Number)?),
    ]))
}

fn parse_rigid_body_spec(val: &Value) -> Result<RigidBodySpec, String> {
    let fields = val.fields()?;
    let a = Args::new(fields);
    let name = a.str("name")?;
    let kind = match a.str("kind")? {
        "dynamic" => BodyKind::Dynamic,
        "static" | "fixed" => BodyKind::Fixed,
        "kinematic" => BodyKind::KinematicPosition,
        other => return Err(format!("unknown RigidBody3D kind '{other}'")),
    };
    let size = read_vec3_f32(a.req("size")?, Unit::Length)?;
    let radius = a.positive_f64("radius", 0.5)? as f32;
    let height = a.positive_f64("height", 1.0)? as f32;
    let shape = match a.str("shape")? {
        "box" => ColliderShape::Box {
            half_extents: (size * 0.5).max(Vec3::splat(1e-4)),
        },
        "sphere" => ColliderShape::Sphere { radius },
        "capsule" => ColliderShape::CapsuleZ {
            half_height: (height * 0.5).max(1e-4),
            radius,
        },
        "ground" => ColliderShape::HalfSpaceGround { normal: Vec3::Z },
        other => return Err(format!("unknown RigidBody3D shape '{other}'")),
    };
    let pos = read_vec3_f32(a.req("position")?, Unit::Length)?;
    let [rx, ry, rz] =
        read_vector::<3>(a.req("rotation")?, Unit::Angle)?.map(|d| (d as f32).to_radians());
    let rot = Quat::from_euler(EulerRot::XYZ, rx, ry, rz);
    let mass = a
        .opt_some("mass")?
        .map(|v| ebi_core::math::to_f64(v.number()?.value).map(|m| m as f32))
        .transpose()?;
    Ok(RigidBodySpec {
        name: name.into(),
        kind,
        transform: Transform3d::new(pos, rot, Vec3::ONE),
        shape,
        mass,
        friction: a.f64_or("friction", 0.6)? as f32,
        restitution: a.f64_or("restitution", 0.1)? as f32,
        linear_damping: 0.05,
        angular_damping: 0.05,
        ccd: false,
        collision_group: 1,
        collision_mask: u32::MAX,
    })
}

fn physics_world(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let gravity = a
        .get("gravity")
        .map(|v| read_vec3_f32(v, Unit::Number))
        .transpose()?
        .unwrap_or(Vec3::new(0.0, 0.0, -9.81));
    let fixed_dt = read_time_secs(&a, "step", Some(1.0 / 120.0))?;
    if fixed_dt <= 1e-4 || fixed_dt > 0.25 {
        return Err("PhysicsWorld3D step must be between 0.0001s and 0.25s".into());
    }
    let ground_z = a
        .get("ground_z")
        .map(|_| a.f64("ground_z").map(|v| v as f32))
        .transpose()?;
    let bodies = match a.opt_list("bodies")? {
        Some(list) => list
            .iter()
            .map(parse_rigid_body_spec)
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let (ragdoll_skeleton, ragdoll_initial_pose, ragdoll_config) =
        if let Some(model_val) = a.get("ragdoll") {
            let model = model_val.model_3d()?;
            let skel = primary_skeleton(model)?;
            let init_pose = match a.get("pose") {
                Some(p) => p.pose_3d()?.pose.clone(),
                None => Pose::rest(&skel),
            };
            let root_pos = a
                .get("root_position")
                .map(|v| read_vec3_f32(v, Unit::Length))
                .transpose()?
                .unwrap_or(Vec3::ZERO);
            let cfg = ActiveRagdollConfig {
                root_transform: Transform3d::from_translation(root_pos),
                default_drive: BoneMotorDrive {
                    weight: (a.f64_or("weight", 0.85)? as f32).clamp(0.0, 1.0),
                    stiffness: a.f64_or("stiffness", 160.0)? as f32,
                    damping: a.f64_or("damping", 18.0)? as f32,
                    max_torque: a.f64_or("max_torque", 120.0)? as f32,
                },
                ..Default::default()
            };
            (Some(skel), Some(init_pose), Some(cfg))
        } else {
            (None, None, None)
        };
    let checkpoint_interval = a.usize_in("checkpoint_interval", 1, 10_000, 30)? as u64;
    let spec = PhysicsWorldSpec {
        config: PhysicsWorldConfig {
            gravity,
            fixed_dt,
            ..Default::default()
        },
        ground_z,
        bodies,
        ragdoll_skeleton,
        ragdoll_initial_pose,
        ragdoll_config,
        checkpoint_interval,
    };
    Ok(Value::Physics3D(Arc::new(Physics3D::new(spec))))
}

fn physics_sample_pose(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let world = a.req("world")?.physics_3d()?;
    let time = read_time_secs(&a, "time", None)?;
    let target_pose = a.get("target_pose").map(|v| v.pose_3d()).transpose()?;
    let drive = if ["stiffness", "damping", "max_torque", "weight"]
        .iter()
        .any(|k| args.contains_key(*k))
    {
        let base = world
            .spec
            .ragdoll_config
            .as_ref()
            .map_or_else(BoneMotorDrive::default, |c| c.default_drive);
        Some(BoneMotorDrive {
            weight: (a.f64_or("weight", f64::from(base.weight))? as f32).clamp(0.0, 1.0),
            stiffness: a.f64_or("stiffness", f64::from(base.stiffness))? as f32,
            damping: a.f64_or("damping", f64::from(base.damping))? as f32,
            max_torque: a.f64_or("max_torque", f64::from(base.max_torque))? as f32,
        })
    } else {
        None
    };
    let target_root = a
        .get("root_position")
        .map(|v| read_vec3_f32(v, Unit::Length).map(Transform3d::from_translation))
        .transpose()?;
    let mut impulses = Vec::new();
    if let (Some(bone), Some(imp_val)) = (a.opt_str("impulse_bone")?, a.get("impulse")) {
        impulses.push((bone.into(), read_vec3_f32(imp_val, Unit::Number)?));
    }
    let impulse_time = args
        .contains_key("impulse_time")
        .then(|| read_time_secs(&a, "impulse_time", None))
        .transpose()?;
    let pose = world.sample_pose(
        time,
        target_pose.map(Arc::as_ref),
        drive,
        target_root,
        impulse_time,
        &impulses,
    )?;
    Ok(Value::Pose3D(Arc::new(pose)))
}

fn physics_recovery_anchor(_name: &str, args: &ArgMap, _ctx: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let world = a.req("world")?.physics_3d()?;
    let time = read_time_secs(&a, "time", None)?;
    let ground_z = a.f64_or("ground_z", f64::from(world.spec.ground_z.unwrap_or(0.0)))? as f32;
    let rec = world.recovery_anchor(time, ground_z)?;
    let yaw_deg =
        f64::from(ika::core_3d::math::extract_z_yaw(rec.world_anchor.rotation).to_degrees());
    let orient = match rec.facing {
        RecoveryFacing::FaceUp => "face_up",
        RecoveryFacing::FaceDown => "face_down",
    };
    let pos = rec.world_anchor.translation;
    Ok(Value::record([
        (
            "position",
            output_vector(
                [f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)],
                Unit::Length,
            )?,
        ),
        ("yaw", Value::approx(yaw_deg, Unit::Angle)?),
        ("orientation", Value::String(orient.into())),
    ]))
}
