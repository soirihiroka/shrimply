//! Houdini DOP-style lazy deterministic fixed-step simulation cache with periodic
//! serialized checkpoints so timelines can scrub backwards or randomly with exact repeatability.

use std::collections::BTreeMap;

use panko::Vec3;

use crate::math::Transform3d;
use crate::physics::ragdoll::ActiveRagdoll;
use crate::physics::world::{PhysicsWorld, WorldSnapshot};
use crate::pose::Pose;
use crate::skeleton::Skeleton;

/// Per-step control input driving an active ragdoll and any external impulses at time `t`.
#[derive(Clone, Debug)]
pub struct SimInputFrame {
    pub target_pose: Pose,
    pub target_root: Transform3d,
    pub impulses: Vec<(Box<str>, Vec3)>,
}

/// Cached observable simulation output at a discrete fixed step.
#[derive(Clone, Debug)]
pub struct SimFrameOutput {
    pub step: u64,
    pub time_secs: f32,
    pub body_transforms: BTreeMap<Box<str>, Transform3d>,
    pub ragdoll_pose: Option<Pose>,
}

/// Lazy deterministic checkpoint cache for `PhysicsWorld` + optional `ActiveRagdoll`.
pub struct DeterministicSimCache {
    world: PhysicsWorld,
    ragdoll: Option<ActiveRagdoll>,
    checkpoint_interval: u64,
    checkpoints: BTreeMap<u64, WorldSnapshot>,
    frames: BTreeMap<u64, SimFrameOutput>,
}

impl DeterministicSimCache {
    pub fn new(
        world: PhysicsWorld,
        ragdoll: Option<ActiveRagdoll>,
        checkpoint_interval: u64,
    ) -> Self {
        let interval = checkpoint_interval.max(1);
        let initial = world.snapshot();
        let mut checkpoints = BTreeMap::new();
        checkpoints.insert(0, initial);
        Self {
            world,
            ragdoll,
            checkpoint_interval: interval,
            checkpoints,
            frames: BTreeMap::new(),
        }
    }

    pub fn fixed_dt(&self) -> f32 {
        self.world.config.fixed_dt
    }

    pub fn world(&self) -> &PhysicsWorld {
        &self.world
    }

    pub fn ragdoll(&self) -> Option<&ActiveRagdoll> {
        self.ragdoll.as_ref()
    }

    pub fn ragdoll_mut(&mut self) -> Option<&mut ActiveRagdoll> {
        self.ragdoll.as_mut()
    }

    /// Invalidate all cached frames and checkpoints at or after `time_secs`
    /// (preserves the already-simulated prefix strictly before an edited keyframe,
    /// always keeping the initial step-0 checkpoint).
    pub fn invalidate_from(&mut self, time_secs: f32) {
        let step = self.step_for_time(time_secs);
        self.checkpoints.retain(|&s, _| s == 0 || s < step);
        self.frames.retain(|&s, _| s < step);
        if self.world.step_index >= step {
            self.restore_nearest(step.saturating_sub(1));
        }
    }

    fn restore_nearest(&mut self, target_step: u64) {
        if let Some((_, snap)) = self.checkpoints.range(..=target_step).next_back() {
            let snap = snap.clone();
            self.world.restore(&snap);
        }
    }

    pub fn step_for_time(&self, time_secs: f32) -> u64 {
        let dt = self.world.config.fixed_dt.max(1e-5);
        (time_secs.max(0.0) / dt).floor() as u64
    }

    /// Sample the physics world deterministically at `time_secs`.
    /// If already cached, returns immediately; if scrubbing backwards, restores the nearest
    /// checkpoint `<= target_step` and steps deterministically forward.
    pub fn sample(
        &mut self,
        time_secs: f32,
        skeleton: Option<&Skeleton>,
        mut eval_input: impl FnMut(f32) -> Option<SimInputFrame>,
    ) -> SimFrameOutput {
        let target_step = self.step_for_time(time_secs);
        if let Some(hit) = self.frames.get(&target_step) {
            return hit.clone();
        }

        if self.world.step_index > target_step
            || self
                .checkpoints
                .range(..=target_step)
                .next_back()
                .is_some_and(|(&cp, _)| cp > self.world.step_index)
        {
            self.restore_nearest(target_step);
        }

        let dt = self.world.config.fixed_dt;
        while self.world.step_index < target_step {
            let step_t = self.world.step_index as f32 * dt;
            if let Some(input) = eval_input(step_t) {
                for (name, imp) in &input.impulses {
                    if let Some(&h) = self.world.named_bodies.get(name) {
                        self.world.apply_impulse(h, *imp);
                    }
                }
                if let (Some(ragdoll), Some(skel)) = (&self.ragdoll, skeleton) {
                    ragdoll.apply_pose_motors(
                        skel,
                        &input.target_pose,
                        input.target_root,
                        &mut self.world,
                    );
                }
            }
            self.world.step();

            let cur_step = self.world.step_index;
            if cur_step.is_multiple_of(self.checkpoint_interval) {
                self.checkpoints
                    .entry(cur_step)
                    .or_insert_with(|| self.world.snapshot());
            }
        }

        let ragdoll_pose = match (&self.ragdoll, skeleton) {
            (Some(ragdoll), Some(skel)) => {
                let target_input = eval_input(target_step as f32 * dt);
                let (fallback, root) = target_input
                    .map(|f| (f.target_pose, f.target_root))
                    .unwrap_or_else(|| (Pose::rest(skel), ragdoll.config.root_transform));
                Some(ragdoll.extract_pose(skel, &fallback, root, &self.world))
            }
            _ => None,
        };

        let out = SimFrameOutput {
            step: target_step,
            time_secs: target_step as f32 * dt,
            body_transforms: self.world.named_transforms(),
            ragdoll_pose,
        };
        self.frames.insert(target_step, out.clone());
        out
    }
}
