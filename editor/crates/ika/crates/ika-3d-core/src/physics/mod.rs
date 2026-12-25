//! Full Houdini-style deterministic Z-up physics world (`rapier3d`),
//! articulated active-ragdoll skeletons with per-bone PD joint motors,
//! ragdoll-to-preset recovery, and lazy fixed-step simulation checkpoint caching.

pub mod cache;
pub mod ragdoll;
pub mod world;

pub use cache::{DeterministicSimCache, SimFrameOutput, SimInputFrame};
pub use ragdoll::{
    ActiveRagdoll, ActiveRagdollConfig, BoneMotorDrive, RagdollRecovery, RecoveryFacing,
};
pub use world::{
    BodyKind, ColliderShape, JointSpec, PhysicsWorld, PhysicsWorldConfig, RigidBodySpec,
    WorldSnapshot,
};
