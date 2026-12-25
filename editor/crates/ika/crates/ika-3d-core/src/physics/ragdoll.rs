//! Articulated active-ragdoll skeleton coupled into `PhysicsWorld`:
//! - Auto-generates per-bone capsules & anatomical swing/twist joint limits
//! - Per-bone PD joint motors (`weight` 0 = limp ragdoll, 0..1 = active ragdoll, 1 = stiff driven pose)
//! - Smooth ragdoll-to-preset recovery anchor (fallen hips XY + Z-yaw + face-up/face-down)

use panko::{Mat4, Quat, Vec3};
use rapier3d::prelude as rp;
use serde::{Deserialize, Serialize};

use crate::Ika3dError;
use crate::math::eval_hierarchy_mats;
use crate::math::{Transform3d, extract_z_yaw};
use crate::physics::world::{
    BodyKind, ColliderShape, JointSpec, PhysicsWorld, RigidBodySpec, from_rp_pose, from_rp_vec3,
    to_rp_pose, to_rp_vec3,
};
use crate::pose::Pose;
use crate::retarget::guess_humanoid_bone;
use crate::skeleton::{BoneGroup, HumanoidBone, Skeleton};

/// Per-bone active-ragdoll PD motor drive parameters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneMotorDrive {
    /// Blend weight in `[0, 1]`:
    /// `0.0` = pure limp ragdoll, `0.0..1.0` = active physical animation, `1.0` = stiff pose tracking.
    pub weight: f32,
    /// Proportional angular spring gain (N*m/rad).
    pub stiffness: f32,
    /// Derivative angular damping gain (N*m*s/rad).
    pub damping: f32,
    /// Maximum torque magnitude (N*m) applied by the bone motor.
    pub max_torque: f32,
}

impl Default for BoneMotorDrive {
    fn default() -> Self {
        Self {
            weight: 0.75,
            stiffness: 180.0,
            damping: 24.0,
            max_torque: 120.0,
        }
    }
}

impl BoneMotorDrive {
    pub const LIMP: Self = Self {
        weight: 0.0,
        stiffness: 0.0,
        damping: 1.5,
        max_torque: 0.0,
    };

    pub const STIFF: Self = Self {
        weight: 1.0,
        stiffness: 420.0,
        damping: 42.0,
        max_torque: 300.0,
    };
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveRagdollConfig {
    pub root_transform: Transform3d,
    pub total_mass_kg: f32,
    pub capsule_radius_scale: f32,
    pub collision_group: u32,
    /// Self-collision mask excludes the ragdoll's own group bit by default.
    pub collision_mask: u32,
    pub default_drive: BoneMotorDrive,
    /// Optional per-bone motor overrides (indexed by skeleton bone index).
    pub per_bone_drive: Vec<Option<BoneMotorDrive>>,
    /// Root hips linear PD drive when active (`weight > 0`).
    pub root_linear_stiffness: f32,
    pub root_linear_damping: f32,
    pub root_max_force: f32,
}

impl Default for ActiveRagdollConfig {
    fn default() -> Self {
        Self {
            root_transform: Transform3d::IDENTITY,
            total_mass_kg: 72.0,
            capsule_radius_scale: 0.22,
            collision_group: 0b0010,
            collision_mask: !0b0010,
            default_drive: BoneMotorDrive::default(),
            per_bone_drive: Vec::new(),
            root_linear_stiffness: 650.0,
            root_linear_damping: 65.0,
            root_max_force: 1200.0,
        }
    }
}

impl ActiveRagdollConfig {
    pub fn set_group_drive(
        &mut self,
        skeleton: &Skeleton,
        group: BoneGroup,
        drive: BoneMotorDrive,
    ) {
        if self.per_bone_drive.len() < skeleton.bones.len() {
            self.per_bone_drive.resize(skeleton.bones.len(), None);
        }
        for (i, bone) in skeleton.bones.iter().enumerate() {
            let slot = bone.humanoid.or_else(|| guess_humanoid_bone(&bone.name));
            if slot.is_some_and(|s| s.in_group(group)) {
                self.per_bone_drive[i] = Some(drive);
            }
        }
    }

    pub fn drive_for(&self, bone_idx: usize) -> BoneMotorDrive {
        self.per_bone_drive
            .get(bone_idx)
            .and_then(|d| *d)
            .unwrap_or(self.default_drive)
    }
}

/// Whether a fallen ragdoll is lying on its back or stomach (guides stand-up preset selection).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryFacing {
    FaceUp,
    FaceDown,
}

/// World-space anchor extracted from a fallen ragdoll for seamless recovery into a preset clip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RagdollRecovery {
    /// Ground-projected world anchor `(hips.x, hips.y, ground_z)` + facing Z-yaw rotation.
    pub world_anchor: Transform3d,
    pub hips_world_position: Vec3,
    pub facing: RecoveryFacing,
}

/// Runtime handles binding a `Skeleton` to articulated rigid bodies & joints in `PhysicsWorld`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveRagdoll {
    pub name: Box<str>,
    pub bone_bodies: Vec<Option<rp::RigidBodyHandle>>,
    pub bone_joints: Vec<Option<rp::ImpulseJointHandle>>,
    pub hips_bone: usize,
    pub config: ActiveRagdollConfig,
}

impl ActiveRagdoll {
    /// Spawn articulated capsules and anatomical spherical/hinge joints for `skeleton`
    /// initialized at `initial_pose`.
    pub fn spawn(
        name: impl Into<Box<str>>,
        skeleton: &Skeleton,
        initial_pose: &Pose,
        config: ActiveRagdollConfig,
        world: &mut PhysicsWorld,
    ) -> Result<Self, Ika3dError> {
        let name: Box<str> = name.into();
        let count = skeleton.bones.len();
        let model = initial_pose.model_transforms(skeleton);
        let root_m = config.root_transform.to_mat4();
        let hips_bone = skeleton
            .bone_by_humanoid(HumanoidBone::Hips)
            .or_else(|| skeleton.bones.iter().position(|b| b.parent.is_none()))
            .unwrap_or(0);

        // Select physicalized bones: major structural bones (skip individual finger phalanges for stability).
        let is_physical = |idx: usize| -> bool {
            let slot = skeleton.bones[idx]
                .humanoid
                .or_else(|| guess_humanoid_bone(&skeleton.bones[idx].name));
            match slot {
                Some(s) if s.in_group(BoneGroup::LeftHand) || s.in_group(BoneGroup::RightHand) => {
                    false
                }
                Some(HumanoidBone::LeftEye | HumanoidBone::RightEye | HumanoidBone::Jaw) => false,
                _ => true,
            }
        };

        let physical_count = (0..count).filter(|&i| is_physical(i)).count().max(1);
        let per_bone_mass = (config.total_mass_kg / physical_count as f32).clamp(0.4, 25.0);

        let mut bone_bodies = vec![None; count];
        let mut bone_joints = vec![None; count];

        for i in 0..count {
            if !is_physical(i) {
                continue;
            }
            let world_m = root_m * model[i];
            let world_t = Transform3d::from_mat4(world_m);
            let len = skeleton.bones[i].length.clamp(0.06, 0.75);
            let radius = (len * config.capsule_radius_scale).clamp(0.03, 0.14);
            let half_h = (len * 0.5 - radius).max(0.01);

            let spec = RigidBodySpec {
                name: format!("{name}/{}", skeleton.bones[i].name).into(),
                kind: BodyKind::Dynamic,
                transform: world_t,
                shape: ColliderShape::CapsuleZ {
                    half_height: half_h,
                    radius,
                },
                mass: Some(per_bone_mass),
                friction: 0.7,
                restitution: 0.05,
                linear_damping: 0.35,
                angular_damping: 0.65,
                ccd: true,
                collision_group: config.collision_group,
                collision_mask: config.collision_mask,
            };
            let handle = world.add_body(&spec)?;
            bone_bodies[i] = Some(handle);
        }

        // Connect each physical child bone to its nearest physical ancestor via anatomical joint.
        for i in 0..count {
            let Some(child_h) = bone_bodies[i] else {
                continue;
            };
            let mut ancestor = skeleton.bones[i].parent;
            let parent_idx = loop {
                match ancestor {
                    Some(p) if bone_bodies[p].is_some() => break Some(p),
                    Some(p) => ancestor = skeleton.bones[p].parent,
                    None => break None,
                }
            };
            let Some(p_idx) = parent_idx else {
                continue;
            };
            let parent_h = bone_bodies[p_idx].unwrap();
            let p_world = root_m * model[p_idx];
            let c_world = root_m * model[i];
            let anchor_in_parent = p_world
                .inverse()
                .transform_point3(c_world.w_axis.truncate());
            let limits = skeleton.bones[i]
                .humanoid
                .or_else(|| guess_humanoid_bone(&skeleton.bones[i].name))
                .map(HumanoidBone::default_joint_limits);
            let jh = world.add_impulse_joint(
                parent_h,
                child_h,
                JointSpec::Spherical {
                    anchor1: anchor_in_parent,
                    anchor2: Vec3::ZERO,
                    limits,
                },
                true,
            );
            bone_joints[i] = Some(jh);
        }

        Ok(Self {
            name,
            bone_bodies,
            bone_joints,
            hips_bone,
            config,
        })
    }

    /// Drive all active-ragdoll bone motors toward `target_pose` (anchored at `target_root`)
    /// before stepping `world`. When a bone's drive `weight == 0`, it goes completely limp.
    pub fn apply_pose_motors(
        &self,
        skeleton: &Skeleton,
        target_pose: &Pose,
        target_root: Transform3d,
        world: &mut PhysicsWorld,
    ) {
        let model = target_pose.model_transforms(skeleton);
        let root_m = target_root.to_mat4();

        for (i, body_opt) in self.bone_bodies.iter().enumerate() {
            let Some(handle) = *body_opt else {
                continue;
            };
            let Some(body) = world.bodies.get_mut(handle) else {
                continue;
            };
            // Always clear previous step's user forces/torques so motors never accumulate or stick on limp bones.
            body.reset_forces(false);
            body.reset_torques(false);

            let drive = self.config.drive_for(i);
            let w = drive.weight.clamp(0.0, 1.0);
            if w <= 1e-4 {
                continue;
            }
            let target_world = Transform3d::from_mat4(root_m * model[i]);
            let cur = from_rp_pose(*body.position());
            let mut q_err = (target_world.rotation * cur.rotation.inverse()).normalize();
            if q_err.w < 0.0 {
                q_err = -q_err;
            }
            let sin_half = Vec3::new(q_err.x, q_err.y, q_err.z);
            let sin_len = sin_half.length();
            let rot_err_vec = if sin_len > 1e-6 {
                let angle = 2.0 * sin_len.atan2(q_err.w);
                (sin_half / sin_len) * angle
            } else {
                Vec3::ZERO
            };
            let ang_vel = from_rp_vec3(body.angvel());
            let mut torque = rot_err_vec * (drive.stiffness * w) - ang_vel * (drive.damping * w);
            let t_len = torque.length();
            if t_len > drive.max_torque && drive.max_torque > 0.0 {
                torque *= drive.max_torque / t_len;
            }
            body.add_torque(to_rp_vec3(torque), true);

            if i == self.hips_bone {
                let pos_err = target_world.translation - cur.translation;
                let lin_vel = from_rp_vec3(body.linvel());
                let mut force = pos_err * (self.config.root_linear_stiffness * w)
                    - lin_vel * (self.config.root_linear_damping * w);
                let f_len = force.length();
                if f_len > self.config.root_max_force && self.config.root_max_force > 0.0 {
                    force *= self.config.root_max_force / f_len;
                }
                body.add_force(to_rp_vec3(force), true);
            }
        }
    }

    /// Teleport/snap the ragdoll directly to a kinematic `pose` (used when entering physics cleanly).
    pub fn snap_to_pose(
        &self,
        skeleton: &Skeleton,
        pose: &Pose,
        root_transform: Transform3d,
        world: &mut PhysicsWorld,
    ) {
        let model = pose.model_transforms(skeleton);
        let root_m = root_transform.to_mat4();
        for (i, body_opt) in self.bone_bodies.iter().enumerate() {
            if let Some(handle) = *body_opt
                && let Some(body) = world.bodies.get_mut(handle)
            {
                let target = Transform3d::from_mat4(root_m * model[i]);
                body.set_position(to_rp_pose(target), true);
                body.set_linvel(rp::Vec3::ZERO, true);
                body.set_angvel(rp::Vec3::ZERO, true);
            }
        }
    }

    /// Read back a KineFX `Pose` from the simulated Rapier rigid bodies (preserving non-physical
    /// bones such as fingers and morph weights from `fallback_pose`).
    pub fn extract_pose(
        &self,
        skeleton: &Skeleton,
        fallback_pose: &Pose,
        root_transform: Transform3d,
        world: &PhysicsWorld,
    ) -> Pose {
        let root_inv = root_transform.to_mat4().inverse();
        let body_mats: Vec<Option<Mat4>> = self
            .bone_bodies
            .iter()
            .map(|h| {
                h.and_then(|handle| world.body_transform(handle))
                    .map(|t| root_inv * t.to_mat4())
            })
            .collect();
        let world_mats = eval_hierarchy_mats(
            skeleton.bones.len(),
            |i| {
                if body_mats[i].is_some() {
                    None
                } else {
                    skeleton.bones[i].parent
                }
            },
            |i| {
                body_mats[i].unwrap_or_else(|| {
                    fallback_pose
                        .locals
                        .get(i)
                        .copied()
                        .unwrap_or(skeleton.bones[i].rest_local)
                        .to_mat4()
                })
            },
        );

        let mut locals = fallback_pose.locals.clone();
        for i in 0..skeleton.bones.len() {
            let local_m = match skeleton.bones[i].parent {
                Some(p) if p < world_mats.len() => world_mats[p].inverse() * world_mats[i],
                _ => world_mats[i],
            };
            let mut local = Transform3d::from_mat4(local_m);
            local.scale = fallback_pose.locals.get(i).map_or(Vec3::ONE, |t| t.scale);
            if i < locals.len() {
                locals[i] = local;
            }
        }

        Pose {
            locals,
            morphs: fallback_pose.morphs.clone(),
            root_motion: fallback_pose.root_motion,
        }
    }

    /// Compute the ground anchor `(hips.x, hips.y, ground_z)` + facing Z-yaw and face-up/face-down
    /// state from the simulated ragdoll so a stand-up preset clip aligns cleanly to where it fell.
    pub fn compute_recovery_anchor(
        &self,
        world: &PhysicsWorld,
        ground_z: f32,
    ) -> Option<RagdollRecovery> {
        let hips_h = self.bone_bodies.get(self.hips_bone).and_then(|h| *h)?;
        let hips = world.body_transform(hips_h)?;
        // In Z-up, local -Y is character forward; check its world Z component to detect face-up vs face-down.
        let forward_world = hips.rotation * Vec3::new(0.0, -1.0, 0.0);
        let facing = if forward_world.z >= 0.0 {
            RecoveryFacing::FaceUp
        } else {
            RecoveryFacing::FaceDown
        };
        let yaw = extract_z_yaw(hips.rotation);
        let anchor = Transform3d {
            translation: Vec3::new(hips.translation.x, hips.translation.y, ground_z),
            rotation: Quat::from_axis_angle(Vec3::Z, yaw),
            scale: Vec3::ONE,
        };
        Some(RagdollRecovery {
            world_anchor: anchor,
            hips_world_position: hips.translation,
            facing,
        })
    }
}
