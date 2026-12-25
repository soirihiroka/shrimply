//! Retained 3D model, KineFX skeleton pose, and deterministic Rapier3D physics world
//! handles for Ebi, backed directly by `ika::core_3d` (`ika-3d-core`).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, atomic::AtomicU64};

use ika::core_3d::asset::{SceneAsset, SceneRendererMode};
use ika::core_3d::math::Transform3d;
use ika::core_3d::physics::{
    ActiveRagdoll, ActiveRagdollConfig, BoneMotorDrive, DeterministicSimCache, PhysicsWorld,
    PhysicsWorldConfig, RigidBodySpec, SimInputFrame,
};
use ika::core_3d::pose::Pose;
use ika::core_3d::skeleton::Skeleton;
use panko::Vec3;
use serde::{Deserialize, Deserializer, Serialize};

pub use ika::core_3d::asset::SceneRendererMode as RendererMode;

fn next_model_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    crate::next_revision(&NEXT)
}

/// Opaque retained 3D scene/model asset (OBJ+MTL, glTF/GLB/VRM, Mixamo FBX, or OpenUSD)
/// normalized to Z-up right-handed meters.
#[derive(Clone, Debug, Serialize)]
pub struct Model3D {
    pub asset: Arc<SceneAsset>,
    pub fingerprint: Box<str>,
    #[serde(default)]
    pub sidecars: Box<[(Box<str>, Box<str>)]>,
    #[serde(skip)]
    revision: u64,
}

impl Model3D {
    pub fn new(
        asset: Arc<SceneAsset>,
        fingerprint: impl Into<Box<str>>,
        sidecars: Vec<(String, String)>,
    ) -> Self {
        Self {
            asset,
            fingerprint: fingerprint.into(),
            sidecars: sidecars
                .into_iter()
                .map(|(p, v)| (p.into_boxed_str(), v.into_boxed_str()))
                .collect(),
            revision: next_model_revision(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn retained_bytes(&self) -> usize {
        let mesh_bytes: usize = self
            .asset
            .meshes
            .iter()
            .flat_map(|m| m.primitives.iter())
            .map(|p| {
                let morph_bytes: usize = p
                    .morph_targets
                    .iter()
                    .map(|mt| {
                        mt.name.len()
                            + mt.position_deltas.len() * 12
                            + mt.normal_deltas.len() * 12
                            + mt.tangent_deltas.len() * 12
                    })
                    .sum();
                p.positions.len() * 12
                    + p.normals.len() * 12
                    + p.tangents.len() * 16
                    + p.uv0.len() * 8
                    + p.uv1.len() * 8
                    + p.colors.len() * 16
                    + p.indices.len() * 4
                    + p.joints.len() * 8
                    + p.weights.len() * 16
                    + morph_bytes
            })
            .sum();
        let tex_bytes: usize = self.asset.textures.iter().map(|t| t.rgba8.len()).sum();
        let skel_bytes: usize = self
            .asset
            .skeletons
            .iter()
            .map(|s| s.bones.len() * 128)
            .sum();
        let skin_bytes: usize = self.asset.skins.iter().map(|s| s.joints.len() * 72).sum();
        let clip_bytes: usize = self
            .asset
            .clips
            .iter()
            .map(|c| {
                c.bone_tracks
                    .iter()
                    .map(|t| {
                        t.translation.as_ref().map_or(0, |k| k.values.len() * 16)
                            + t.rotation.as_ref().map_or(0, |k| k.values.len() * 20)
                            + t.scale.as_ref().map_or(0, |k| k.values.len() * 16)
                    })
                    .sum::<usize>()
                    + c.morph_tracks
                        .iter()
                        .map(|m| m.weights.values.len() * 8)
                        .sum::<usize>()
            })
            .sum();
        let node_bytes = self.asset.nodes.len() * 96;
        std::mem::size_of::<Self>()
            + mesh_bytes
            + tex_bytes
            + skel_bytes
            + skin_bytes
            + clip_bytes
            + node_bytes
    }
}

impl PartialEq for Model3D {
    fn eq(&self, other: &Self) -> bool {
        (self.revision != 0 && self.revision == other.revision)
            || self.fingerprint == other.fingerprint
    }
}

impl<'de> Deserialize<'de> for Model3D {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            asset: Arc<SceneAsset>,
            fingerprint: Box<str>,
            #[serde(default)]
            sidecars: Vec<(String, String)>,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self::new(raw.asset, raw.fingerprint, raw.sidecars))
    }
}

/// First-class composable Houdini KineFX Pose value paired with its owning `Skeleton`.
#[derive(Clone, Debug, Serialize)]
pub struct Pose3D {
    pub skeleton: Arc<Skeleton>,
    pub pose: Pose,
    #[serde(skip)]
    revision: u64,
}

impl Pose3D {
    pub fn new(skeleton: Arc<Skeleton>, pose: Pose) -> Self {
        Self {
            skeleton,
            pose,
            revision: next_model_revision(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.pose.locals.len() * std::mem::size_of::<Transform3d>()
            + self.pose.morphs.len() * 32
    }
}

impl PartialEq for Pose3D {
    fn eq(&self, other: &Self) -> bool {
        (self.revision != 0 && self.revision == other.revision)
            || (self.skeleton == other.skeleton && self.pose == other.pose)
    }
}

impl<'de> Deserialize<'de> for Pose3D {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            skeleton: Arc<Skeleton>,
            pose: Pose,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self::new(raw.skeleton, raw.pose))
    }
}

/// Deterministic Z-up Rapier3D physics world specification with lazy DOP checkpoint cache.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsWorldSpec {
    pub config: PhysicsWorldConfig,
    pub ground_z: Option<f32>,
    pub bodies: Vec<RigidBodySpec>,
    pub ragdoll_skeleton: Option<Arc<Skeleton>>,
    pub ragdoll_initial_pose: Option<Pose>,
    pub ragdoll_config: Option<ActiveRagdollConfig>,
    pub checkpoint_interval: u64,
}

struct CachedSim {
    input_key: u64,
    cache: DeterministicSimCache,
}

pub struct Physics3D {
    pub spec: PhysicsWorldSpec,
    revision: u64,
    cache: Mutex<Option<CachedSim>>,
}

impl std::fmt::Debug for Physics3D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Physics3D")
            .field("revision", &self.revision)
            .field("gravity", &self.spec.config.gravity)
            .field("bodies", &self.spec.bodies.len())
            .finish()
    }
}

impl Clone for Physics3D {
    fn clone(&self) -> Self {
        Self::new(self.spec.clone())
    }
}

impl PartialEq for Physics3D {
    fn eq(&self, other: &Self) -> bool {
        (self.revision != 0 && self.revision == other.revision) || self.spec == other.spec
    }
}

impl Serialize for Physics3D {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.spec.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Physics3D {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::new(PhysicsWorldSpec::deserialize(deserializer)?))
    }
}

fn hash_sim_inputs(
    drive: BoneMotorDrive,
    pose_rev: u64,
    root: Transform3d,
    impulse_step: u64,
    impulses: &[(Box<str>, Vec3)],
) -> u64 {
    let mut h = DefaultHasher::new();
    drive.weight.to_bits().hash(&mut h);
    drive.stiffness.to_bits().hash(&mut h);
    drive.damping.to_bits().hash(&mut h);
    drive.max_torque.to_bits().hash(&mut h);
    pose_rev.hash(&mut h);
    for v in root.translation.to_array() {
        v.to_bits().hash(&mut h);
    }
    for v in root.rotation.to_array() {
        v.to_bits().hash(&mut h);
    }
    impulse_step.hash(&mut h);
    impulses.len().hash(&mut h);
    for (bone, imp) in impulses {
        bone.hash(&mut h);
        for v in imp.to_array() {
            v.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

impl Physics3D {
    pub fn new(spec: PhysicsWorldSpec) -> Self {
        Self {
            spec,
            revision: next_model_revision(),
            cache: Mutex::new(None),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.spec.bodies.len() * std::mem::size_of::<RigidBodySpec>()
    }

    fn build_cache(&self) -> Result<DeterministicSimCache, String> {
        let mut world = PhysicsWorld::new(self.spec.config);
        if let Some(gz) = self.spec.ground_z {
            world
                .add_body(&RigidBodySpec::ground_plane("ground", gz))
                .map_err(|e| e.to_string())?;
        }
        for body in &self.spec.bodies {
            world.add_body(body).map_err(|e| e.to_string())?;
        }
        let ragdoll = match (
            &self.spec.ragdoll_skeleton,
            &self.spec.ragdoll_initial_pose,
            &self.spec.ragdoll_config,
        ) {
            (Some(skel), Some(init_pose), Some(cfg)) => Some(
                ActiveRagdoll::spawn("ragdoll", skel, init_pose, cfg.clone(), &mut world)
                    .map_err(|e| e.to_string())?,
            ),
            _ => None,
        };
        Ok(DeterministicSimCache::new(
            world,
            ragdoll,
            self.spec.checkpoint_interval.max(1),
        ))
    }

    fn ensure_cache<'a>(
        &self,
        guard: &'a mut Option<CachedSim>,
        input_key: u64,
        drive: BoneMotorDrive,
    ) -> Result<&'a mut DeterministicSimCache, String> {
        if guard.is_none() {
            *guard = Some(CachedSim {
                input_key,
                cache: self.build_cache()?,
            });
        }
        let entry = guard.as_mut().expect("cache initialized");
        if entry.input_key != input_key {
            entry.input_key = input_key;
            entry.cache.invalidate_from(0.0);
        }
        if let Some(ragdoll) = entry.cache.ragdoll_mut() {
            ragdoll.config.default_drive = drive;
        }
        Ok(&mut entry.cache)
    }

    /// Deterministically sample the active-ragdoll skeleton pose at `time_secs`.
    /// Pure with respect to arguments: if `(drive, target_pose, target_root, impulses)` change,
    /// the trajectory cache invalidates cleanly from `t = 0` so results never depend on call order.
    pub fn sample_pose(
        &self,
        time_secs: f32,
        target_pose: Option<&Pose3D>,
        drive: Option<BoneMotorDrive>,
        target_root: Option<Transform3d>,
        impulse_time: Option<f32>,
        impulses: &[(Box<str>, Vec3)],
    ) -> Result<Pose3D, String> {
        let skel = self
            .spec
            .ragdoll_skeleton
            .as_ref()
            .ok_or("PhysicsWorld3D has no active ragdoll configured")?;
        let eff_drive = drive.unwrap_or_else(|| {
            self.spec
                .ragdoll_config
                .as_ref()
                .map_or_else(BoneMotorDrive::default, |c| c.default_drive)
        });
        let root = target_root.unwrap_or_else(|| {
            self.spec
                .ragdoll_config
                .as_ref()
                .map_or(Transform3d::IDENTITY, |c| c.root_transform)
        });
        let pose_rev = target_pose.map_or(0, Pose3D::revision);
        let dt = self.spec.config.fixed_dt.max(1e-5);
        let imp_t = impulse_time.unwrap_or(0.0).max(0.0);
        let imp_step = (imp_t / dt).floor() as u64;
        let input_key = hash_sim_inputs(eff_drive, pose_rev, root, imp_step, impulses);

        let mut guard = self
            .cache
            .lock()
            .map_err(|_| "physics cache lock poisoned")?;
        let cache = self.ensure_cache(&mut guard, input_key, eff_drive)?;
        let pose_in = target_pose
            .map(|p| p.pose.clone())
            .or_else(|| self.spec.ragdoll_initial_pose.clone())
            .unwrap_or_else(|| Pose::rest(skel));
        let imp = impulses.to_vec();
        let out = cache.sample(time_secs, Some(skel), move |step_t| {
            let cur_step = (step_t / dt).round() as u64;
            let step_imp = if !imp.is_empty() && cur_step == imp_step {
                imp.clone()
            } else {
                Vec::new()
            };
            Some(SimInputFrame {
                target_pose: pose_in.clone(),
                target_root: root,
                impulses: step_imp,
            })
        });
        let pose = out
            .ragdoll_pose
            .ok_or("physics simulation produced no ragdoll pose")?;
        Ok(Pose3D::new(skel.clone(), pose))
    }

    /// Extract the fallen ragdoll recovery anchor (ground XY + Z-yaw + face-up/face-down) at `time_secs`.
    pub fn recovery_anchor(
        &self,
        time_secs: f32,
        ground_z: f32,
    ) -> Result<ika::core_3d::physics::RagdollRecovery, String> {
        let skel = self
            .spec
            .ragdoll_skeleton
            .as_ref()
            .ok_or("PhysicsWorld3D has no active ragdoll configured")?;
        let eff_drive = self
            .spec
            .ragdoll_config
            .as_ref()
            .map_or_else(BoneMotorDrive::default, |c| c.default_drive);
        let root = self
            .spec
            .ragdoll_config
            .as_ref()
            .map_or(Transform3d::IDENTITY, |c| c.root_transform);
        let input_key = hash_sim_inputs(eff_drive, 0, root, 0, &[]);
        let mut guard = self
            .cache
            .lock()
            .map_err(|_| "physics cache lock poisoned")?;
        let cache = self.ensure_cache(&mut guard, input_key, eff_drive)?;
        let fallback = self
            .spec
            .ragdoll_initial_pose
            .clone()
            .unwrap_or_else(|| Pose::rest(skel));
        let _ = cache.sample(time_secs, Some(skel), |_| {
            Some(SimInputFrame {
                target_pose: fallback.clone(),
                target_root: root,
                impulses: Vec::new(),
            })
        });
        cache
            .ragdoll()
            .and_then(|r| r.compute_recovery_anchor(cache.world(), ground_z))
            .ok_or_else(|| "could not compute ragdoll recovery anchor".into())
    }
}

/// A posed 3D model mounted inside Ebi's `Scene3D` (world transform lives in `Series.model`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelInstance3D {
    pub model: Arc<Model3D>,
    pub pose: Option<Arc<Pose3D>>,
    pub dual_quat: bool,
}

impl ModelInstance3D {
    /// Local-space AABB corners of the model (evaluating full node hierarchy + posed joints).
    pub fn local_bounds_corners(&self) -> [[f64; 3]; 8] {
        let mut aabb = self.model.asset.aabb().unwrap_or(panko::Aabb3::EMPTY);
        if let Some(pose) = &self.pose {
            for m in pose.pose.model_transforms(&pose.skeleton) {
                let p = m.w_axis.truncate();
                if p.is_finite() {
                    aabb.expand(p);
                }
            }
        }
        let bounds = if aabb.is_valid() {
            aabb
        } else {
            panko::Aabb3 {
                min: panko::Vec3::new(-0.5, -0.5, 0.0),
                max: panko::Vec3::new(0.5, 0.5, 1.8),
            }
        };
        bounds.corners().map(|c| c.as_dvec3().to_array())
    }
}

pub fn parse_renderer_mode(raw: &str) -> Result<SceneRendererMode, String> {
    match raw {
        "raster" | "rasterization" => Ok(SceneRendererMode::Raster),
        "ray_tracing" | "raytracing" | "path_tracing" => Ok(SceneRendererMode::RayTracing),
        other => Err(format!(
            "unknown Scene3D renderer '{other}'; expected \"raster\" or \"ray_tracing\""
        )),
    }
}
