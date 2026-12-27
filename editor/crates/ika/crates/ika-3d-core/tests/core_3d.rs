use ika_3d_core::import::{ImportOptions, load_bytes};
use ika_3d_core::math::Transform3d;
use ika_3d_core::physics::{
    ActiveRagdoll, ActiveRagdollConfig, BoneMotorDrive, DeterministicSimCache, PhysicsWorld,
    PhysicsWorldConfig, RigidBodySpec, SimInputFrame,
};
use ika_3d_core::pose::{
    BoneMask, Pose, TwoBoneIk, blend, blend_masked, deform_primitive, retarget_pose, sample_clip,
    solve_fabrik_ik, solve_foot_lock, solve_look_at, solve_two_bone_ik,
};
use ika_3d_core::retarget::{auto_detect_humanoid, guess_humanoid_bone, normalize_bone_name};
use ika_3d_core::skeleton::{
    AnimationClip, Bone, BoneGroup, BoneTrack, HumanoidBone, KeyframeTrack, RootMotionMode,
    Skeleton, TrackInterpolation,
};
use panko::{Mat4, Quat, Vec3};

fn make_test_humanoid(prefix: &str, scale: f32) -> Skeleton {
    let raw = vec![
        Bone {
            name: format!("{prefix}Hips").into(),
            parent: None,
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, 0.95 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.2 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}Spine").into(),
            parent: Some(0),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, 0.2 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.25 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}Head").into(),
            parent: Some(1),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, 0.35 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.2 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}LeftUpLeg").into(),
            parent: Some(0),
            rest_local: Transform3d::from_translation(Vec3::new(-0.1 * scale, 0.0, -0.05 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.45 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}LeftLeg").into(),
            parent: Some(3),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, -0.45 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.45 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}LeftFoot").into(),
            parent: Some(4),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, -0.45 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.15 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}RightUpLeg").into(),
            parent: Some(0),
            rest_local: Transform3d::from_translation(Vec3::new(0.1 * scale, 0.0, -0.05 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.45 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}RightLeg").into(),
            parent: Some(6),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, -0.45 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.45 * scale,
            humanoid: None,
        },
        Bone {
            name: format!("{prefix}RightFoot").into(),
            parent: Some(7),
            rest_local: Transform3d::from_translation(Vec3::new(0.0, 0.0, -0.45 * scale)),
            rest_model: Mat4::IDENTITY,
            length: 0.15 * scale,
            humanoid: None,
        },
    ];
    let profile = auto_detect_humanoid(0, &raw).expect("valid humanoid");
    Skeleton::build("test_humanoid", raw, Some(&profile))
}

#[test]
fn obj_mtl_preserves_uvs_normals_groups_and_zup() {
    let obj = br#"
mtllib test.mtl
o QuadGroup
usemtl RedMat
v 0 1 0
v 1 1 0
v 1 2 0
v 0 2 0
vt 0 0
vt 1 0
vt 1 1
vt 0 1
vn 0 0 1
f 1/1/1 2/2/1 3/3/1 4/4/1
"#;
    let mtl = br#"
newmtl RedMat
Kd 0.8 0.2 0.1
Pr 0.35
Pm 0.75
"#;
    let resolver = |name: &str| {
        if name == "test.mtl" {
            Ok(mtl.to_vec())
        } else {
            Err("not found".into())
        }
    };
    let asset = load_bytes(
        obj,
        "quad",
        Some("obj"),
        ImportOptions::default(),
        Some(&resolver),
    )
    .expect("parse OBJ+MTL");
    assert_eq!(asset.meshes.len(), 1);
    assert_eq!(asset.meshes[0].name.as_ref(), "QuadGroup");
    let prim = &asset.meshes[0].primitives[0];
    assert_eq!(prim.positions.len(), 4);
    assert_eq!(prim.indices.len(), 6);
    assert_eq!(prim.uv0.len(), 4);
    // Y-up (0, 1, 0) -> Z-up (0, 0, 1)
    assert!((prim.positions[0].z - 1.0).abs() < 1e-5);
    assert_eq!(asset.materials[0].name.as_ref(), "RedMat");
    assert!((asset.materials[0].base_color.r - 0.8).abs() < 1e-5);
    assert!((asset.materials[0].metallic - 0.75).abs() < 1e-5);
}

#[test]
fn openusd_usda_loads_mesh_preview_surface_and_usdskel() {
    let usda = br#"#usda 1.0
(
    upAxis = "Y"
    metersPerUnit = 1.0
    timeCodesPerSecond = 24
)

def SkelRoot "Hero" {
    def Skeleton "Rig" (
        prepend apiSchemas = ["SkelBindingAPI"]
    ) {
        uniform token[] joints = ["mixamorig:Hips", "mixamorig:Hips/mixamorig:Spine", "mixamorig:Hips/mixamorig:LeftUpLeg", "mixamorig:Hips/mixamorig:RightUpLeg"]
        uniform matrix4d[] restTransforms = [
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,1,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,0.3,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (-0.1,0,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0.1,0,0,1) )
        ]
        uniform matrix4d[] bindTransforms = [
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,1,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0,1.3,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (-0.1,1,0,1) ),
            ( (1,0,0,0), (0,1,0,0), (0,0,1,0), (0.1,1,0,1) )
        ]
        rel skel:animationSource = </Hero/WalkAnim>
    }

    def SkelAnimation "WalkAnim" {
        uniform token[] joints = ["mixamorig:Hips"]
        float3[] translations.timeSamples = {
            0: [(0, 1, 0)],
            24: [(0, 1, 2)]
        }
        quatf[] rotations = [(1, 0, 0, 0)]
        half3[] scales = [(1, 1, 1)]
    }

    def Mesh "Body" (
        prepend apiSchemas = ["MaterialBindingAPI"]
    ) {
        point3f[] points = [(0,0,0), (1,0,0), (0,1,0)]
        int[] faceVertexCounts = [3]
        int[] faceVertexIndices = [0, 1, 2]
        rel material:binding = </Hero/Mat>
    }

    def Material "Mat" {
        token outputs:surface.connect = </Hero/Mat/PBR.outputs:surface>
        def Shader "PBR" {
            uniform token info:id = "UsdPreviewSurface"
            color3f inputs:diffuseColor = (0.2, 0.6, 0.9)
            float inputs:roughness = 0.25
            token outputs:surface
        }
    }
}
"#;
    let asset = load_bytes(usda, "hero", Some("usda"), ImportOptions::default(), None)
        .expect("parse OpenUSD usda");
    assert_eq!(asset.meshes.len(), 1);
    // Point (0, 1, 0) Y-up -> (0, 0, 1) Z-up!
    assert!((asset.meshes[0].primitives[0].positions[2].z - 1.0).abs() < 1e-5);
    assert_eq!(asset.skeletons.len(), 1);
    assert!(
        asset
            .humanoid
            .as_ref()
            .is_some_and(|h| h.source_convention.as_ref() == "mixamo")
    );
    assert_eq!(asset.clips.len(), 1);
    assert!((asset.clips[0].duration - 1.0).abs() < 1e-4);
    assert!((asset.materials[0].base_color.g - 0.6).abs() < 1e-4);
    assert!((asset.materials[0].roughness - 0.25).abs() < 1e-4);
}

#[test]
fn mixamo_retargeting_kinefx_ops_and_ik_work_cleanly() {
    assert_eq!(normalize_bone_name("mixamorig:LeftUpLeg"), "leftupleg");
    assert_eq!(normalize_bone_name("Char:Armature/Hips"), "hips");
    assert_eq!(
        guess_humanoid_bone("mixamorig1:RightForeArm"),
        Some(HumanoidBone::RightLowerArm)
    );

    let src_skel = make_test_humanoid("mixamorig:", 1.0);
    let tgt_skel = make_test_humanoid("", 1.2);

    let clip = AnimationClip {
        name: "walk".into(),
        duration: 1.0,
        bone_tracks: vec![BoneTrack {
            bone_name: "mixamorig:Hips".into(),
            bone_index: Some(0),
            humanoid: Some(HumanoidBone::Hips),
            translation: Some(KeyframeTrack {
                times: vec![0.0, 1.0].into_boxed_slice(),
                values: vec![Vec3::new(0.0, 0.0, 0.95), Vec3::new(0.0, -1.0, 0.95)]
                    .into_boxed_slice(),
                interpolation: TrackInterpolation::Linear,
            }),
            rotation: Some(KeyframeTrack {
                times: vec![0.0, 1.0].into_boxed_slice(),
                values: vec![Quat::IDENTITY, Quat::from_axis_angle(Vec3::Z, 0.5)]
                    .into_boxed_slice(),
                interpolation: TrackInterpolation::Linear,
            }),
            scale: None,
        }]
        .into_boxed_slice(),
        morph_tracks: Box::new([]),
    };

    let sampled = sample_clip(&src_skel, &clip, 0.5, false, RootMotionMode::ExtractXYYaw);
    assert!((sampled.root_motion.translation.y - (-0.5)).abs() < 1e-4);

    let retargeted = retarget_pose(&sampled, &src_skel, &tgt_skel);
    assert!((retargeted.root_motion.translation.y - (-0.6)).abs() < 1e-4);

    let rest = Pose::rest(&tgt_skel);
    let blended = blend(&rest, &retargeted, 0.5);
    let mask = BoneMask::from_group(&tgt_skel, BoneGroup::UpperBody, 1.0);
    let _masked = blend_masked(&rest, &blended, &mask, 1.0);

    // 2-bone leg IK + FABRIK + foot lock + look-at
    let mut ik_pose = Pose::rest(&tgt_skel);
    let target = Vec3::new(-0.12, -0.35, 0.25);
    solve_two_bone_ik(
        &mut ik_pose,
        &tgt_skel,
        TwoBoneIk {
            root: 3,
            mid: 4,
            tip: 5,
            target,
            pole: Some(Vec3::new(-0.12, -0.6, 0.5)),
            weight: 1.0,
        },
    );
    let foot = ik_pose.model_transforms(&tgt_skel)[5].w_axis.truncate();
    assert!(
        foot.distance(target) < 0.05,
        "2-bone IK foot {foot:?} vs {target:?}"
    );

    solve_fabrik_ik(&mut ik_pose, &tgt_skel, &[3, 4, 5], target, 8, 1.0);
    solve_foot_lock(&mut ik_pose, &tgt_skel, |_, _| 0.1, 0.08, 1.0);
    let foot_locked = ik_pose.model_transforms(&tgt_skel)[5].w_axis.truncate();
    assert!(foot_locked.z >= 0.17);

    solve_look_at(
        &mut ik_pose,
        &tgt_skel,
        2,
        Vec3::new(0.5, -1.0, 1.6),
        Vec3::new(0.0, -1.0, 0.0),
        1.0,
        1.0,
    );
    let _ = deform_primitive;
}

#[test]
fn rapier_active_ragdoll_and_deterministic_checkpoint_scrubbing() {
    let skel = make_test_humanoid("mixamorig:", 1.0);
    let rest = Pose::rest(&skel);

    let mut world = PhysicsWorld::new(PhysicsWorldConfig::default());
    world
        .add_body(&RigidBodySpec::ground_plane("ground", 0.0))
        .expect("ground");

    let start_root = Transform3d::from_translation(Vec3::new(0.0, 0.0, 2.0));
    let mut cfg = ActiveRagdollConfig::default();
    cfg.root_transform = start_root;
    cfg.default_drive = BoneMotorDrive::LIMP;
    let ragdoll = ActiveRagdoll::spawn("hero", &skel, &rest, cfg, &mut world).expect("ragdoll");

    let mut cache = DeterministicSimCache::new(world, Some(ragdoll), 15);
    let make_input = |_t: f32| {
        Some(SimInputFrame {
            target_pose: rest.clone(),
            target_root: start_root,
            impulses: Vec::new(),
        })
    };

    // Simulate forward to t = 0.5s (limp ragdoll falls under Z-up gravity -9.81)
    let f_half = cache.sample(0.5, Some(&skel), make_input);
    let hips_start_z = rest.model_transforms(&skel)[0].w_axis.z;
    let hips_half_z = f_half
        .ragdoll_pose
        .as_ref()
        .unwrap()
        .model_transforms(&skel)[0]
        .w_axis
        .z;
    assert!(
        hips_half_z < hips_start_z - 0.5,
        "limp ragdoll should fall under Z-up gravity: start={hips_start_z}, at_0.5s={hips_half_z}"
    );

    // Scrub backwards to 0.25s and forward again to 0.5s -> bit-identical deterministic result!
    let _f_quarter = cache.sample(0.25, Some(&skel), make_input);
    cache.invalidate_from(0.26);
    let f_half_again = cache.sample(0.5, Some(&skel), make_input);
    let hips_half_z_again = f_half_again
        .ragdoll_pose
        .as_ref()
        .unwrap()
        .model_transforms(&skel)[0]
        .w_axis
        .z;
    assert!((hips_half_z - hips_half_z_again).abs() < 1e-5);

    // Recovery anchor computes valid fallen hips XY + facing
    let recovery = cache
        .ragdoll()
        .unwrap()
        .compute_recovery_anchor(cache.world(), 0.0)
        .expect("recovery anchor");
    assert!(recovery.world_anchor.is_finite());
}
