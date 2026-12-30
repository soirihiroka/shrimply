//! Analytic scene inputs. Only the control points and their threaded bounding
//! hierarchy are uploaded. All surface hits are evaluated in the fragment pass.
use super::{Aabb3, Mat4, Plan, Vec3, build_tree, placement, shader::RtField};
use std::f32::consts::TAU;

const STRAND: f32 = 6.;

type StrandBatch<'a> = (&'a [[[f32; 4]; 3]], &'a [[[f32; 4]; 3]], &'a [u32]);

fn field_bounds(f: &RtField) -> Aabb3 {
    let p = Vec3::new(f.center[0], f.center[1], f.center[2]);
    let r = Vec3::new(f.radius[0], f.radius[1], f.radius[2]);
    if f.center[3] == STRAND {
        // Both center and radius vary linearly, so each axis reaches its
        // extrema on one of the end spheres, including reversed tapers.
        let a = Vec3::splat(f.radius[3]);
        let b = Vec3::splat(f.shape[0]);
        return Aabb3 {
            min: (p - a).min(p + r - b),
            max: (p + a).max(p + r + b),
        };
    }
    if f.center[3] >= 2. {
        let d = Vec3::new(f.shape[0], f.shape[1], f.shape[2]);
        let w = Vec3::splat(f.radius[3]);
        // The extrema of p + t*(r + t*d) occur at the ends or at each
        // component's turning point. The control hull overestimates droop.
        let turn = |a: f32, b: f32| {
            if b == 0. {
                0.
            } else {
                (-0.5 * a / b).clamp(0., 1.)
            }
        };
        let t = Vec3::new(turn(r.x, d.x), turn(r.y, d.y), turn(r.z, d.z));
        let extremum = p + t * (r + t * d);
        let tip = p + (r + d);
        return Aabb3 {
            min: p.min(tip).min(extremum) - w,
            max: p.max(tip).max(extremum) + w,
        };
    }
    let [yaw, lean, dip, _] = f.shape;
    let (sn, cs) = yaw.sin_cos();
    let x = r.x * (1. + lean.abs());
    let extent = Vec3::new(
        cs.abs() * x + sn.abs() * r.y,
        sn.abs() * x + cs.abs() * r.y,
        r.z + x * dip.abs(),
    ) * if f.center[3] == 0. { 1.39 } else { 1.03 };
    Aabb3 {
        min: p - extent,
        max: p + extent,
    }
}

impl Plan {
    fn curve(&mut self, p: Vec3, a: Vec3, d: Vec3, w: f32, k: f32, v: f32) {
        self.fields.push(RtField::new(
            [p.x, p.y, p.z, k],
            [a.x, a.y, a.z, w],
            [d.x, d.y, d.z, v],
        ));
    }

    /// Allocate independent production rays from a pilot estimate. None keeps the fixed Hammersley sequence.
    pub fn with_adaptive_sampling(mut self, sampling: Option<(u32, f32)>) -> Result<Self, String> {
        self.params.adaptive = if let Some((min, threshold)) = sampling {
            if self.params.land[0] <= 0.
                || !(4..=self.params.samples).contains(&min)
                || self.params.samples > 256
                || !(threshold > 0. && threshold <= 1.)
            {
                return Err("invalid adaptive landscape sampling budget".into());
            }
            // Pilot samples weigh 1/max each. The remaining weight is
            // shared equally by the independent production samples.
            let pilot = (min / 2).min(4) as f32;
            let max = self.params.samples as f32;
            let effective = max * max / (pilot + (max - pilot).powi(2) / (min as f32 - pilot));
            let limit = threshold * threshold * effective * (pilot - 1.);
            [min as f32, limit, pilot, 0.]
        } else {
            [0.; 4]
        };
        Ok(self)
    }

    pub fn with_landscape(
        mut self,
        mut options: [f32; 4],
        [path, slope, water, bed, strata, botany]: [[f32; 4]; 6],
        counts: [u32; 4],
        blocks: &[[[f32; 4]; 3]],
        trees: &[[f32; 4]],
        decoders: &[[f32; 4]],
    ) -> Result<Self, String> {
        if !self.triangles.is_empty()
            || [bed, strata]
                .iter()
                .any(|v| !(0.00001..=1.).contains(&v[0]) || !(0.25..=0.75).contains(&v[1]))
            || !botany[..2].iter().all(|n| n.is_finite() && *n > 0.)
            || [bed, strata, botany]
                .iter()
                .any(|v| !v[2..].iter().all(|n| (0.0..=1.0).contains(n)))
            || decoders.len() != self.params.decoders.len()
            || trees.len() > 24
            || blocks.len() > 256
            || counts
                .iter()
                .zip([12000, 32000, 1600, 800])
                .any(|(&n, limit)| n > limit)
        {
            return Err("invalid analytic landscape input".into());
        }
        self.fields.clear();
        self.field_nodes.clear();
        self.strand_instances.clear();
        let mut state = (options[2] as u32).wrapping_add(1);
        let mut rand = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.
        };
        for &[center, radius, shape] in blocks {
            self.fields.push(RtField::new(center, radius, shape));
        }
        let [base, amp, freq, phase] = path;
        let [rise, start, grade, ridge] = slope;
        let [feature, persistence, roughness, _] = bed;
        let amplitude = 0.21 * feature * roughness;
        let max_relief = amplitude / (1. - persistence);
        // Plants rooted below the whole displacement envelope need no fine solve.
        let ground = |x: f32, y: f32, embed: f32| {
            let bank = |u: f32| 0.5 * (u + (u * u + 0.16).sqrt());
            let shoulder = (x - base - amp * (freq * y + phase).sin()).abs() - 0.75;
            let b = 2.07 * x + y;
            let c = 2.21 * y - 0.48 * x;
            let t = ((y - 5.) / 6.).clamp(0., 1.);
            let warp = t * t * (3. - 2. * t);
            let coarse = rise * y
                + grade * bank(x - start)
                + ridge * ((y - 8.) / 6.).clamp(0., 1.)
                + 0.138 * (bank(shoulder) - bank(shoulder - 2.))
                + 0.048 * (x * 2. + y * 0.77 + warp * 0.86 * (0.93 * y - 1.43 * x).sin()).sin()
                + 0.029 * (y * 2.6 - x * 0.9 + warp * 1.13 * (1.61 * x + 0.87 * y).sin()).sin()
                + 0.012 * (4.38 * x - 2.85 * y + 0.85 * b.sin()).sin()
                + 0.016 * (2.37 * x + 1.39 * y + 0.85 * c.sin()).sin()
                + 0.004 * (11.03 * x + 7.42 * y + 1.64 * (1.81 * b).sin()).sin()
                + 0.003 * (12.66 * y - 4.03 * x + 1.64 * (1.81 * c).sin()).sin();
            if max_relief <= embed {
                return coarse - embed;
            }
            // Approximate contact with the shader's implicit bed. Bound the
            // cost per anchor to three fixed-point steps and six octaves.
            let mut z = coarse;
            let mut previous = (z, 0.);
            for _ in 0..3 {
                let mut q = Vec3::new(x, y, z) / feature;
                let mut weight = amplitude;
                let mut relief = 0.;
                for _ in 0..6 {
                    if weight <= 0.000005 {
                        break;
                    }
                    let a = q.dot(Vec3::new(2.821, -4.341, 1.491));
                    let b = q.dot(Vec3::new(1.382, 2.264, 5.588));
                    let c = q.dot(Vec3::new(-5.125, 0.019, 1.709));
                    let d = q.dot(Vec3::new(-1.996, -3.975, 1.638));
                    let [e, f, g, h] = [0.31 * c, 0.34 * d, 0.29 * a, 0.33 * b];
                    let bend = |x: f32, y: f32| (x + 1.43 * (0.73 * y).sin()).sin();
                    let [i, j, k, l] = [bend(e, h), bend(f, e), bend(g, f), bend(h, g)];
                    let wave = |x: f32, y: f32, u: f32, w: f32| {
                        (x + 2.405 * u + 1.31 * (0.63 * y + 1.73 * w).sin()).sin()
                    };
                    let v = Vec3::new(wave(b, c, j, l), wave(c, d, k, i), wave(d, a, l, j));
                    let h = (wave(a, b, i, k) + v.x + v.y + v.z) * 0.25;
                    relief += weight * h * (0.72 + 0.28 * h);
                    q = Vec3::new(
                        q.dot(Vec3::new(0.36, -0.48, 0.8)),
                        q.dot(Vec3::new(0.8, 0.6, 0.)),
                        q.dot(Vec3::new(-0.48, 0.64, 0.6)),
                    ) * 2.13
                        + Vec3::new(1.17, 2.43, 0.67)
                        + 0.122 * v;
                    weight *= persistence;
                }
                let step = coarse + relief - z;
                if step.abs() <= 0.00002 {
                    break;
                }
                // Interpolate a bracketed crossing instead of oscillating on steep beds.
                let next = if step * previous.1 < 0. {
                    z + (previous.0 - z) * (step / (step - previous.1))
                } else {
                    z + step
                };
                previous = (z, step);
                z = next;
            }
            z - embed
        };
        // Use the same quadratic
        // for attachment and traversal so wind never separates a leaf.
        let radial = |angle: f32| {
            let (y, x) = angle.sin_cos();
            Vec3::new(x, y, 0.)
        };
        let on_curve = |p: Vec3, a: Vec3, d: Vec3, t: f32| p + t * (a + t * d);
        let mut scatter_ends = counts.map(|_| 0);
        for (kind, count) in counts.into_iter().enumerate() {
            for _ in 0..count {
                let side = if rand() < 0.5 { -1. } else { 1. };
                let y = 2.3 + (if kind == 1 { 5.6 } else { 13. }) * rand().powf(1.7);
                let trail = base + amp * (freq * y + phase).sin();
                let u = rand();
                let delta = match kind {
                    0 => u * y * 0.78,
                    1 => u * 1.54,
                    2 => 0.56 + u * u * y * 0.58,
                    _ => 0.94 + u * u * y * 0.62,
                };
                let x = trail + side * delta;
                let a = rand();
                if kind < 2 {
                    let shoulder = ((delta - 0.48) * 1.6).clamp(0., 1.);
                    let r = if kind == 1 {
                        0.0012 + 0.0065 * a * a
                    } else {
                        0.007
                            + 0.031 * a * a
                            + 0.086 * a.powi(22)
                            + shoulder * (0.091 * a + 0.138 * a.powi(6))
                    };
                    let h = r * (0.124 + rand() * 0.51);
                    let field = RtField::new(
                        [x, y, ground(x, y, 0.), 1.],
                        [
                            r * (1.0 + 0.36 * rand()),
                            r * (0.48 + 0.55 * rand()),
                            h,
                            rand(),
                        ],
                        [
                            TAU * rand(),
                            0.28 * (rand() - 0.5),
                            0.33 * (rand() - 0.5),
                            rand(),
                        ],
                    );
                    self.fields.push(field);
                    continue;
                }
                let shrub = kind == 3;
                let size = if shrub {
                    0.16 + 0.48 * a
                } else {
                    0.09 + 0.39 * a
                };
                let tint = rand();
                let blades = if shrub {
                    26
                } else {
                    24 + (rand() * 36.) as u32
                };
                let root = Vec3::new(x, y, 0.);
                for j in 0..blades {
                    let angle = rand() * TAU;
                    let lateral = radial(angle);
                    let u = rand();
                    let height = size * (0.36 + 0.79 * rand());
                    let reach = height * (0.13 + (0.42 + 0.57 * tint) * u);
                    let bend = height * (options[1] * 0.12 + (tint - 0.5) * 0.38);
                    let mut origin = root + lateral * (u * size * 0.17);
                    origin.z = ground(origin.x, origin.y, 0.011);
                    let axis = Vec3::Z * height + lateral * (reach * 0.18);
                    let curve = lateral * reach + Vec3::X * bend
                        - Vec3::Z * (height * u * if shrub { 0.48 } else { 0.89 });
                    let width = if shrub {
                        0.0021
                    } else {
                        0.00081 + 0.00145 * rand()
                    };
                    self.curve(
                        origin,
                        axis,
                        curve,
                        width,
                        if shrub { 3. } else { 2. },
                        tint,
                    );
                    if shrub {
                        for i in 0..6 {
                            let t = 0.29 + 0.13 * i as f32;
                            let dir = angle + i as f32 * 2.4;
                            let end = (radial(dir) + Vec3::Z * (0.36 + rand()))
                                * (0.015 + 0.031 * rand());
                            self.curve(
                                on_curve(origin, axis, curve, t),
                                end,
                                -Vec3::Z * 0.012,
                                0.0026 + 0.0032 * rand(),
                                4.,
                                tint,
                            );
                        }
                    } else if j % 9 == 0 {
                        self.curve(
                            origin + axis + curve,
                            (axis + 2. * curve) * 0.14,
                            Vec3::ZERO,
                            0.0026,
                            5.,
                            tint,
                        );
                    }
                }
            }
            scatter_ends[kind] = self.fields.len();
        }
        for &[x, y, h, r] in trees {
            let root = Vec3::new(x, y, ground(x, y, h * 0.018));
            let up = Vec3::Z * h;
            let phase = TAU * rand();
            let lean = radial(phase) * r * (0.07 + 0.19 * rand());
            let trunk = up * (0.31 + 0.1 * rand()) + lean;
            let bend = radial(phase + 2.3) * r * 0.15;
            self.curve(root, trunk, bend, h * 0.038, 3., 0.);
            for stem in 0..5 {
                let level = (stem as f32 + rand()) / 5.;
                let base = on_curve(root, trunk, bend, 0.32 + 0.63 * level);
                let angle = phase + stem as f32 * 2.4 + rand();
                let facing = radial(angle);
                let axis = up * (0.19 + 0.19 * rand()) + facing * r * (0.43 - 0.23 * level);
                let bow = radial(angle + 2.6 * rand() - 1.3) * r * 0.14 - up * (0.09 * rand());
                self.curve(base, axis, bow, h * (0.02 - 0.011 * level), 3., 0.);
                for j in 0..5 {
                    let u = 0.31 + 0.138 * (j as f32 + rand());
                    let joint = on_curve(base, axis, bow, u);
                    let dir = radial(angle + 2.4 * j as f32 + 1.2 * rand());
                    let reach = (dir + 0.35 * facing) * r * (0.18 + 0.27 * rand());
                    let branch = up * (0.12 + 0.15 * rand()) + reach * 0.65;
                    let fork = reach * 0.35 + up * (0.09 * level - 0.11 * rand());
                    self.curve(joint, branch, fork, h * (0.01 - 0.006 * u), 3., 0.);
                    let tint = 0.09 + 0.4 * rand() + 0.12 * level;
                    for k in 0..10 {
                        let t = 0.42 + 0.058 * (k as f32 + rand());
                        let socket = on_curve(joint, branch, fork, t);
                        let azimuth = angle + 2.4 * k as f32 + rand();
                        let lateral = radial(azimuth);
                        let spread = lateral * r * (0.09 + 0.18 * rand());
                        let twig = spread + up * (0.044 + 0.16 * rand());
                        let curl = Vec3::X * (options[1] * h * (0.005 + 0.01 * rand()))
                            - up * (0.065 * rand());
                        self.curve(socket, twig, curl, h * 0.00165, 3., 0.);
                        let leaves = 12 + (rand() * 10.) as u32;
                        for l in 0..leaves {
                            let f = 0.17 + 0.83 * (l as f32 + rand()) / leaves as f32;
                            let direction = radial(azimuth + 2.4 * l as f32 + rand());
                            // Smaller new leaves on the tips of each shoot.
                            // Keep the inclination independent of the blade width.
                            let length = (0.015 + 0.027 * rand()) * (1.12 - 0.36 * f * f);
                            let rise = length * (0.12 + 0.81 * rand());
                            let leaf = (direction + 0.22 * lateral) * (h * length) + up * rise;
                            let droop = length * (0.18 + 0.53 * rand());
                            let width = length * (0.18 + 0.14 * rand());
                            self.curve(
                                on_curve(socket, twig, curl, f),
                                leaf,
                                -up * droop,
                                h * width,
                                4.,
                                tint + 0.14 * f + 0.22 * rand(),
                            );
                        }
                    }
                }
            }
        }
        self.index_fields(0, [blocks.len()].into_iter().chain(scatter_ends));
        options[3] = self.field_nodes.len() as f32;
        self.params.decoders.copy_from_slice(decoders);
        self.params.land = options;
        self.params.path = path;
        self.params.slope = slope;
        self.params.water = water;
        self.params.bed = bed;
        self.params.strata = strata;
        self.params.botany = botany;
        Ok(self)
    }

    // Each interval forms a separate tree. Its last skip index is the
    // next root, so appending profiles never reorders the landscape.
    fn index_fields(&mut self, start: usize, ends: impl Iterator<Item = usize>) {
        let mut order = self.fields[start..]
            .iter()
            .enumerate()
            .map(|(i, f)| (i, field_bounds(f)))
            .collect::<Vec<_>>();
        self.field_nodes.reserve(2 * order.len());
        let mut first = start;
        for end in ends.chain([self.fields.len()]) {
            if end == first {
                continue;
            }
            build_tree(
                &mut order[first - start..end - start],
                first as u32,
                1,
                &mut self.field_nodes,
                |v| v.1,
            );
            first = end;
        }
        // Apply each permutation cycle in place. A second field array
        // would duplicate the whole forest every time the wind changes.
        let fields = &mut self.fields[start..];
        for first in 0..order.len() {
            if order[first].0 == first {
                continue;
            }
            let saved = fields[first];
            let mut i = first;
            loop {
                let source = std::mem::replace(&mut order[i].0, i);
                if source == first {
                    fields[i] = saved;
                    break;
                }
                fields[i] = fields[source];
                i = source;
            }
        }
    }

    /// Append analytic sweeps. Each row holds two [position, radius] ends,
    /// then their normalized arc positions, the full strand length and linear RGB8.
    pub fn with_strands(mut self, segments: &[[[f32; 4]; 3]]) -> Result<Self, String> {
        if segments.is_empty() {
            return Ok(self);
        }
        let [unit, wind, _, _] = self.params.land;
        if unit <= 0.
            || self
                .field_nodes
                .len()
                .saturating_add(segments.len().saturating_mul(2))
                > 1 << f32::MANTISSA_DIGITS
        {
            return Err(
                "strand fields require an analytic landscape within the node budget".into(),
            );
        }
        let start = self.fields.len();
        self.fields.reserve(segments.len());
        for &[mut a, mut b, [u, v, length, tint]] in segments {
            if !a
                .into_iter()
                .chain(b)
                .chain([u, v, length, tint])
                .all(f32::is_finite)
                || a[3] < 0.
                || b[3] < 0.
                || u < 0.
                || u > v
                || v > 1.
                || length < 0.
                || !(0.0..=16_777_215.).contains(&tint)
            {
                return Err("invalid analytic strand".into());
            }
            // Arc-length wind keeps shared controls coincident and roots fixed.
            let sway = 0.12 * wind * length;
            a[0] += sway * u * u;
            b[0] += sway * v * v;
            self.fields.push(RtField::new(
                [a[0], a[1], a[2], STRAND],
                [b[0] - a[0], b[1] - a[1], b[2] - a[2], a[3]],
                [b[3], u, v, tint],
            ));
        }
        self.index_fields(start, std::iter::empty());
        self.params.land[3] = self.field_nodes.len() as f32;
        Ok(self)
    }

    /// One object-space strand tree and a world-space placement tree per batch.
    /// Both share the analytic node buffer. No segment is repeated per transform.
    pub fn with_strand_instances(
        self,
        segments: &[[[f32; 4]; 3]],
        transforms: &[[[f32; 4]; 3]],
        tints: &[u32],
    ) -> Result<Self, String> {
        self.with_strand_batches([(segments, transforms, tints)])
    }

    /// Share one placement tree across all prototypes. Each batch supplies
    /// tapered segments, forward affine rows and optional linear RGB8 tints.
    pub fn with_strand_batches<'a>(
        mut self,
        batches: impl IntoIterator<Item = StrandBatch<'a>>,
    ) -> Result<Self, String> {
        let first = self.field_nodes.len();
        let mut rows = Vec::new();
        for (segments, transforms, tints) in batches {
            if segments.is_empty() || transforms.is_empty()
                || (!tints.is_empty() && tints.len() != transforms.len())
            {
                return Err("expected strand geometry and matching placements".into());
            }
            let root = self.field_nodes.len();
            self = self.with_strands(segments)?;
            let end = self.field_nodes.len();
            let count = rows.len().saturating_add(transforms.len());
            if end.saturating_add(count.saturating_mul(2)) > 1 << f32::MANTISSA_DIGITS {
                return Err("strand placements exceed the analytic node budget".into());
            }
            let node = &self.field_nodes[root];
            let bounds = Aabb3 {
                min: Vec3::new(node.bmin[0], node.bmin[1], node.bmin[2]),
                max: Vec3::new(node.bmax[0], node.bmax[1], node.bmax[2]),
            };
            rows.reserve(transforms.len());
            for (i, &matrix) in transforms.iter().enumerate() {
                let model = Mat4::from_affine_rows(matrix);
                let tint = tints.get(i).copied().unwrap_or(0xffffff);
                let instance = placement(model, [0, root as u32, tint, end as u32])?;
                let world = bounds.transformed(model);
                if !world.min.is_finite() || !world.max.is_finite() {
                    return Err("invalid strand instance bounds".into());
                }
                rows.push((instance, world));
            }
        }
        if rows.is_empty() {
            return Ok(self);
        }
        // The first miss link skips all local trees in world space. From
        // within the first tree a root miss also terminates that traversal.
        let start = self.field_nodes.len();
        self.field_nodes[first].bmin[3] = -(start as f32);
        build_tree(
            &mut rows,
            self.strand_instances.len() as u32,
            1,
            &mut self.field_nodes,
            |r| r.1,
        );
        // Negative leaf references index the shared affine instance buffer.
        for node in &mut self.field_nodes[start..] {
            node.bmax[3] = -node.bmax[3];
        }
        self.strand_instances.extend(rows.into_iter().map(|r| r.0));
        self.params.land[3] = self.field_nodes.len() as f32;
        Ok(self)
    }
}
