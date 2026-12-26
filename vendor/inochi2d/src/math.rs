//! Grid interpolation, hierarchy evaluation, and fixed-step secondary motion.
use super::{Puppet, Sample, Transform};
use panko::{Affine2, Vec2};
use std::f32::consts::{PI, TAU};

pub type Pose = Box<[Vec2]>;

pub(super) struct State {
    pub world: Affine2,
    pub opacity: f32,
    pub z: f32,
    pub deform: Vec<Vec2>,
    local: Transform,
    enabled: bool,
}

fn weights(axis: &[f32], value: f32, mode: &str) -> [(usize, f32); 4] {
    let last = axis.len() - 1;
    let i = axis.partition_point(|&p| p <= value).saturating_sub(1);
    let j = (i + 1).min(last);
    let t = if i == j {
        0.
    } else {
        ((value - axis[i]) / (axis[j] - axis[i])).clamp(0., 1.)
    };
    let [a, b, c, d] = match mode {
        "Nearest" => {
            if t < 0.5 {
                [0., 1., 0., 0.]
            } else {
                [0., 0., 1., 0.]
            }
        }
        "Cubic" => {
            let t2 = t * t;
            let t3 = t * t2;
            [
                t2 - 0.5 * (t3 + t),
                1. - 2.5 * t2 + 1.5 * t3,
                0.5 * t + 2. * t2 - 1.5 * t3,
                0.5 * (t3 - t2),
            ]
        }
        _ => [0., 1. - t, t, 0.],
    };
    [
        (i.saturating_sub(1), a),
        (i, b),
        (j, c),
        ((j + 1).min(last), d),
    ]
}

impl Puppet {
    pub(super) fn states(&self, pose: &[Vec2], geometry: bool) -> Vec<State> {
        let mut states: Vec<_> = self
            .nodes
            .iter()
            .map(|n| State {
                world: Affine2::IDENTITY,
                local: n.transform,
                z: n.zsort,
                enabled: n.enabled,
                opacity: n.opacity.unwrap_or(1.),
                deform: Vec::new(),
            })
            .collect();
        for (param, &value) in self.parameters.iter().zip(pose) {
            let point =
                (value - param.min) / (param.max - param.min).max(Vec2::splat(f32::EPSILON));
            for binding in &param.bindings {
                let name = binding.param_name.as_ref();
                if !geometry && name == "deform" {
                    continue;
                }
                let state = &mut states[binding.node];
                let x = weights(&param.axis_points[0], point.x, &binding.interpolate_mode);
                let y = weights(&param.axis_points[1], point.y, &binding.interpolate_mode);
                let mut value = 0.;
                for (i, u) in x {
                    if u == 0. {
                        continue;
                    }
                    for (j, v) in y {
                        if v == 0. {
                            continue;
                        }
                        match &binding.values[i][j] {
                            Sample::Value(s) => value += s * u * v,
                            Sample::Deform(delta) => {
                                state.deform.resize(delta.len(), Vec2::ZERO);
                                for (offset, &d) in state.deform.iter_mut().zip(delta) {
                                    *offset += d * (u * v)
                                }
                            }
                        }
                    }
                }
                match name {
                    "transform.t.x" => state.local.trans[0] += value,
                    "transform.t.y" => state.local.trans[1] += value,
                    "transform.r.x" => state.local.rot[0] += value,
                    "transform.r.y" => state.local.rot[1] += value,
                    "transform.r.z" => state.local.rot[2] += value,
                    "transform.s.x" => state.local.scale.x *= value,
                    "transform.s.y" => state.local.scale.y *= value,
                    "zSort" => state.z += value,
                    "opacity" => state.opacity *= value,
                    _ => {}
                }
            }
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let (ancestors, current) = states.split_at_mut(i);
            let state = &mut current[0];
            state.world = state.local.matrix();
            if let Some(parent) = node.parent {
                let p = &ancestors[parent];
                state.world = p.world * state.world;
                state.z += p.z;
                state.enabled &= p.enabled;
            }
            if !state.enabled {
                state.opacity = 0.
            }
        }
        states
    }
}

impl Transform {
    fn matrix(&self) -> Affine2 {
        let [x, y, z] = self.rot;
        Affine2::from_scale_angle_translation(
            self.scale * Vec2::new(y.cos(), x.cos()),
            z,
            Vec2::new(self.trans[0], self.trans[1]),
        )
    }
}

#[derive(Default, Clone)]
pub struct Simulation {
    bobs: Vec<Option<(Vec2, Vec2)>>,
}

impl Simulation {
    /// An inactive driver releases its parameter and restarts at rest when re-enabled.
    pub fn step(
        &mut self,
        puppet: &Puppet,
        pose: &mut [Vec2],
        dt: f32,
        enabled: impl Fn(&str) -> bool,
    ) {
        if puppet.drivers.is_empty() {
            return;
        }
        self.bobs.resize(puppet.drivers.len(), None);
        let states = puppet.states(pose, false);
        for (bob, &(node, param)) in self.bobs.iter_mut().zip(&puppet.drivers) {
            let s = &states[node];
            if !s.enabled || !enabled(&puppet.nodes[node].name) {
                *bob = None;
                continue;
            }
            let d = puppet.nodes[node].driver.as_ref().unwrap();
            let world = if d.local_only {
                s.local.matrix()
            } else {
                s.world
            };
            let anchor = world.translation;
            let (position, velocity) = bob.get_or_insert((anchor + Vec2::Y * d.length, Vec2::ZERO));
            let g = puppet.gravity * d.gravity;
            let omega = (TAU * d.frequency).clamp(0., 60.);
            let rigid = d.model_type.as_ref() != "SpringPendulum";
            let steps = (dt * super::PHYSICS_HZ as f32).ceil().max(1.) as u32;
            let h = dt / steps as f32;
            for _ in 0..steps {
                let delta = *position - anchor;
                let axis = delta.normalize_or_zero();
                let radial = axis * velocity.dot(axis);
                let drag =
                    (*velocity - radial) * (2. * d.angle_damping * (g.abs() / d.length).sqrt());
                let mut force = Vec2::Y * g - drag;
                if !rigid {
                    force -= axis * ((delta.length() - d.length) * omega * omega + g)
                        + radial * (2. * omega * d.length_damping);
                }
                *velocity += force * h;
                *position += *velocity * h;
                if rigid {
                    let axis = (*position - anchor).normalize_or_zero();
                    *position = anchor + axis * d.length;
                    *velocity -= axis * velocity.dot(axis);
                }
            }
            let local = world
                .inverse()
                .transform_vector2(*position - anchor)
                .normalize_or_zero();
            let length = position.distance(anchor) / d.length;
            let angle = (-local.x).atan2(local.y) / PI;
            let xy = Vec2::new(local.x * length, 1. - local.y * length);
            let value = match d.map_mode.as_ref() {
                "AngleLength" => Vec2::new(angle, length),
                "LengthAngle" => Vec2::new(length, angle),
                "YX" => Vec2::new(xy.y, xy.x),
                _ => xy,
            } * d.output_scale;
            if value.is_finite() {
                pose[param] = value
            } else {
                *bob = None
            }
        }
    }
}

/// Interpolate a MeshGroup's displacements at a child vertex in group space.
pub(super) fn warp(point: Vec2, mesh: &super::Mesh, state: &State) -> Vec2 {
    if state.deform.is_empty() {
        return point;
    }
    let local = state.world.inverse().transform_point2(point) + mesh.origin;
    let vertices = mesh.verts.as_chunks::<2>().0;
    for &tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| i as usize);
        let [p, q, r] = [a, b, c].map(|i| Vec2::from_array(vertices[i]));
        let determinant = (q - p).perp_dot(r - p);
        if determinant.abs() < f32::EPSILON {
            continue;
        }
        let u = (local - p).perp_dot(r - p) / determinant;
        let v = (q - p).perp_dot(local - p) / determinant;
        if u >= 0. && v >= 0. && u + v <= 1. {
            let delta = state.deform[a] * (1. - u - v) + state.deform[b] * u + state.deform[c] * v;
            return point + state.world.transform_vector2(delta);
        }
    }
    point
}
