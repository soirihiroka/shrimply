//! General deterministic Z-up rigid-body, collider, and constraint world backed by `rapier3d`.

use std::collections::BTreeMap;

use panko::{Quat, Vec3};
use rapier3d::prelude as rp;
use serde::{Deserialize, Serialize};

use crate::Ika3dError;
use crate::math::Transform3d;

#[inline]
pub(crate) fn to_rp_vec3(v: Vec3) -> rp::Vec3 {
    rp::Vec3::new(v.x, v.y, v.z)
}

#[inline]
pub(crate) fn from_rp_vec3(v: rp::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

#[inline]
pub(crate) fn to_rp_quat(q: Quat) -> rp::Rotation {
    rp::Rotation::from_xyzw(q.x, q.y, q.z, q.w).normalize()
}

#[inline]
pub(crate) fn from_rp_quat(q: rp::Rotation) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w).normalize()
}

#[inline]
pub(crate) fn to_rp_pose(t: Transform3d) -> rp::Pose {
    rp::Pose::from_parts(to_rp_vec3(t.translation), to_rp_quat(t.rotation))
}

#[inline]
pub(crate) fn from_rp_pose(p: rp::Pose) -> Transform3d {
    Transform3d {
        translation: from_rp_vec3(p.translation),
        rotation: from_rp_quat(p.rotation),
        scale: Vec3::ONE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsWorldConfig {
    /// Gravity vector in Z-up meters/s^2 (defaults to `[0.0, 0.0, -9.81]`).
    pub gravity: Vec3,
    /// Fixed simulation timestep in seconds (defaults to `1.0 / 120.0`).
    pub fixed_dt: f32,
    /// Substeps per fixed step (defaults to `1`).
    pub substeps: u32,
}

impl Default for PhysicsWorldConfig {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, 0.0, -9.81),
            fixed_dt: 1.0 / 120.0,
            substeps: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind {
    Dynamic,
    Fixed,
    KinematicPosition,
    KinematicVelocity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColliderShape {
    Box {
        half_extents: Vec3,
    },
    Sphere {
        radius: f32,
    },
    CapsuleZ {
        half_height: f32,
        radius: f32,
    },
    HalfSpaceGround {
        normal: Vec3,
    },
    ConvexHull {
        points: Vec<Vec3>,
    },
    TriMesh {
        vertices: Vec<Vec3>,
        indices: Vec<[u32; 3]>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigidBodySpec {
    pub name: Box<str>,
    pub kind: BodyKind,
    pub transform: Transform3d,
    pub shape: ColliderShape,
    pub mass: Option<f32>,
    pub friction: f32,
    pub restitution: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub ccd: bool,
    pub collision_group: u32,
    pub collision_mask: u32,
}

impl RigidBodySpec {
    pub fn dynamic_box(name: impl Into<Box<str>>, half_extents: Vec3, pos: Vec3) -> Self {
        Self {
            name: name.into(),
            kind: BodyKind::Dynamic,
            transform: Transform3d::from_translation(pos),
            shape: ColliderShape::Box { half_extents },
            mass: None,
            friction: 0.6,
            restitution: 0.1,
            linear_damping: 0.05,
            angular_damping: 0.05,
            ccd: false,
            collision_group: 0xFFFF_FFFF,
            collision_mask: 0xFFFF_FFFF,
        }
    }

    pub fn ground_plane(name: impl Into<Box<str>>, z: f32) -> Self {
        Self {
            name: name.into(),
            kind: BodyKind::Fixed,
            transform: Transform3d::from_translation(Vec3::new(0.0, 0.0, z)),
            shape: ColliderShape::HalfSpaceGround { normal: Vec3::Z },
            mass: None,
            friction: 0.85,
            restitution: 0.05,
            linear_damping: 0.0,
            angular_damping: 0.0,
            ccd: false,
            collision_group: 0xFFFF_FFFF,
            collision_mask: 0xFFFF_FFFF,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointSpec {
    Fixed {
        anchor1: Vec3,
        anchor2: Vec3,
    },
    Spherical {
        anchor1: Vec3,
        anchor2: Vec3,
        /// `[swing_x, swing_y, twist_min, twist_max]` in radians.
        limits: Option<[f32; 4]>,
    },
    Revolute {
        anchor1: Vec3,
        anchor2: Vec3,
        axis: Vec3,
        limits: Option<[f32; 2]>,
    },
}

/// Serializable full checkpoint of the deterministic Rapier3D physics world.
#[derive(Clone, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub step_index: u64,
    pub config: PhysicsWorldConfig,
    pub islands: rp::IslandManager,
    pub broad_phase: rp::BroadPhaseBvh,
    pub narrow_phase: rp::NarrowPhase,
    pub bodies: rp::RigidBodySet,
    pub colliders: rp::ColliderSet,
    pub impulse_joints: rp::ImpulseJointSet,
    pub multibody_joints: rp::MultibodyJointSet,
    pub soft_bodies: rp::SoftBodySet,
    pub ccd_solver: rp::CCDSolver,
    pub named_bodies: BTreeMap<Box<str>, rp::RigidBodyHandle>,
}

/// Full deterministic Z-up physics world hosting arbitrary rigid bodies,
/// environment colliders, constraints, and active-ragdoll skeletons.
pub struct PhysicsWorld {
    pub config: PhysicsWorldConfig,
    pub step_index: u64,
    pub pipeline: rp::PhysicsPipeline,
    pub islands: rp::IslandManager,
    pub broad_phase: rp::BroadPhaseBvh,
    pub narrow_phase: rp::NarrowPhase,
    pub bodies: rp::RigidBodySet,
    pub colliders: rp::ColliderSet,
    pub impulse_joints: rp::ImpulseJointSet,
    pub multibody_joints: rp::MultibodyJointSet,
    pub soft_bodies: rp::SoftBodySet,
    pub ccd_solver: rp::CCDSolver,
    pub named_bodies: BTreeMap<Box<str>, rp::RigidBodyHandle>,
}

impl PhysicsWorld {
    pub fn new(config: PhysicsWorldConfig) -> Self {
        Self {
            config,
            step_index: 0,
            pipeline: rp::PhysicsPipeline::new(),
            islands: rp::IslandManager::new(),
            broad_phase: rp::BroadPhaseBvh::new(),
            narrow_phase: rp::NarrowPhase::new(),
            bodies: rp::RigidBodySet::new(),
            colliders: rp::ColliderSet::new(),
            impulse_joints: rp::ImpulseJointSet::new(),
            multibody_joints: rp::MultibodyJointSet::new(),
            soft_bodies: rp::SoftBodySet::new(),
            ccd_solver: rp::CCDSolver::new(),
            named_bodies: BTreeMap::new(),
        }
    }

    pub fn add_body(&mut self, spec: &RigidBodySpec) -> Result<rp::RigidBodyHandle, Ika3dError> {
        let rb = match spec.kind {
            BodyKind::Dynamic => rp::RigidBodyBuilder::dynamic(),
            BodyKind::Fixed => rp::RigidBodyBuilder::fixed(),
            BodyKind::KinematicPosition => rp::RigidBodyBuilder::kinematic_position_based(),
            BodyKind::KinematicVelocity => rp::RigidBodyBuilder::kinematic_velocity_based(),
        }
        .pose(to_rp_pose(spec.transform))
        .linear_damping(spec.linear_damping)
        .angular_damping(spec.angular_damping)
        .ccd_enabled(spec.ccd);
        let mut col = match &spec.shape {
            ColliderShape::Box { half_extents } => {
                rp::ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
            }
            ColliderShape::Sphere { radius } => rp::ColliderBuilder::ball(radius.max(1e-4)),
            ColliderShape::CapsuleZ {
                half_height,
                radius,
            } => rp::ColliderBuilder::capsule_z(half_height.max(1e-4), radius.max(1e-4)),
            ColliderShape::HalfSpaceGround { normal } => {
                let n = normal.try_normalize().unwrap_or(Vec3::Z);
                rp::ColliderBuilder::new(rp::SharedShape::halfspace(to_rp_vec3(n)))
            }
            ColliderShape::ConvexHull { points } => {
                let pts: Vec<rp::Vec3> = points.iter().copied().map(to_rp_vec3).collect();
                rp::ColliderBuilder::convex_hull(&pts).ok_or_else(|| {
                    Ika3dError::new(format!("degenerate convex hull `{}`", spec.name))
                })?
            }
            ColliderShape::TriMesh { vertices, indices } => {
                let verts: Vec<rp::Vec3> = vertices.iter().copied().map(to_rp_vec3).collect();
                rp::ColliderBuilder::trimesh(verts, indices.clone())
                    .map_err(|e| Ika3dError::new(format!("invalid trimesh `{}`: {e}", spec.name)))?
            }
        }
        .friction(spec.friction)
        .restitution(spec.restitution)
        .collision_groups(rp::InteractionGroups::new(
            rp::Group::from_bits_truncate(spec.collision_group),
            rp::Group::from_bits_truncate(spec.collision_mask),
            rp::InteractionTestMode::And,
        ));
        if let Some(m) = spec.mass {
            // Setting mass on the collider preserves exact shape inertia tensor!
            col = col.mass(m.max(1e-4));
        }
        let handle = self.bodies.insert(rb.build());
        self.colliders
            .insert_with_parent(col.build(), handle, &mut self.bodies);
        self.named_bodies.insert(spec.name.clone(), handle);
        Ok(handle)
    }

    pub fn add_impulse_joint(
        &mut self,
        parent: rp::RigidBodyHandle,
        child: rp::RigidBodyHandle,
        spec: JointSpec,
        wake: bool,
    ) -> rp::ImpulseJointHandle {
        let joint: rp::GenericJoint = match spec {
            JointSpec::Fixed { anchor1, anchor2 } => rp::FixedJointBuilder::new()
                .local_anchor1(to_rp_vec3(anchor1))
                .local_anchor2(to_rp_vec3(anchor2))
                .build()
                .into(),
            JointSpec::Spherical {
                anchor1,
                anchor2,
                limits,
            } => {
                let mut builder = rp::SphericalJointBuilder::new()
                    .local_anchor1(to_rp_vec3(anchor1))
                    .local_anchor2(to_rp_vec3(anchor2));
                if let Some([sx, sy, tmin, tmax]) = limits {
                    builder = builder
                        .limits(rp::JointAxis::AngX, [-sx.abs(), sx.abs()])
                        .limits(rp::JointAxis::AngY, [-sy.abs(), sy.abs()])
                        .limits(rp::JointAxis::AngZ, [tmin, tmax]);
                }
                builder.build().into()
            }
            JointSpec::Revolute {
                anchor1,
                anchor2,
                axis,
                limits,
            } => {
                let a = axis.try_normalize().unwrap_or(Vec3::X);
                let mut builder = rp::RevoluteJointBuilder::new(to_rp_vec3(a))
                    .local_anchor1(to_rp_vec3(anchor1))
                    .local_anchor2(to_rp_vec3(anchor2));
                if let Some([lo, hi]) = limits {
                    builder = builder.limits([lo, hi]);
                }
                builder.build().into()
            }
        };
        self.impulse_joints.insert(parent, child, joint, wake)
    }

    pub fn apply_impulse(&mut self, handle: rp::RigidBodyHandle, impulse: Vec3) {
        if let Some(body) = self.bodies.get_mut(handle) {
            body.apply_impulse(to_rp_vec3(impulse), true);
        }
    }

    pub fn body_transform(&self, handle: rp::RigidBodyHandle) -> Option<Transform3d> {
        self.bodies.get(handle).map(|b| from_rp_pose(*b.position()))
    }

    pub fn named_transforms(&self) -> BTreeMap<Box<str>, Transform3d> {
        self.named_bodies
            .iter()
            .filter_map(|(name, &h)| self.body_transform(h).map(|t| (name.clone(), t)))
            .collect()
    }

    /// Advance the world by one deterministic fixed timestep.
    pub fn step(&mut self) {
        let substeps = self.config.substeps.max(1);
        let dt = self.config.fixed_dt / substeps as f32;
        let params = rp::IntegrationParameters {
            dt,
            ..Default::default()
        };
        let gravity = to_rp_vec3(self.config.gravity);
        for _ in 0..substeps {
            self.pipeline.step(
                gravity,
                &params,
                &mut self.islands,
                &mut self.broad_phase,
                &mut self.narrow_phase,
                &mut self.bodies,
                &mut self.colliders,
                &mut self.impulse_joints,
                &mut self.multibody_joints,
                &mut self.soft_bodies,
                &mut self.ccd_solver,
                &(),
                &(),
            );
        }
        self.step_index += 1;
    }

    pub fn snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            step_index: self.step_index,
            config: self.config,
            islands: self.islands.clone(),
            broad_phase: self.broad_phase.clone(),
            narrow_phase: self.narrow_phase.clone(),
            bodies: self.bodies.clone(),
            colliders: self.colliders.clone(),
            impulse_joints: self.impulse_joints.clone(),
            multibody_joints: self.multibody_joints.clone(),
            soft_bodies: self.soft_bodies.clone(),
            ccd_solver: self.ccd_solver.clone(),
            named_bodies: self.named_bodies.clone(),
        }
    }

    pub fn restore(&mut self, snap: &WorldSnapshot) {
        self.step_index = snap.step_index;
        self.config = snap.config;
        self.islands = snap.islands.clone();
        self.broad_phase = snap.broad_phase.clone();
        self.narrow_phase = snap.narrow_phase.clone();
        self.bodies = snap.bodies.clone();
        self.colliders = snap.colliders.clone();
        self.impulse_joints = snap.impulse_joints.clone();
        self.multibody_joints = snap.multibody_joints.clone();
        self.soft_bodies = snap.soft_bodies.clone();
        self.ccd_solver = snap.ccd_solver.clone();
        self.named_bodies = snap.named_bodies.clone();
    }
}
