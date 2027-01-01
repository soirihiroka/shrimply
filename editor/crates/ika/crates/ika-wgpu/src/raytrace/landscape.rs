//! Analytic scene inputs. Only the control points and their threaded bounding
//! hierarchy are uploaded. All surface hits are evaluated in the fragment pass.
use super::{
    Aabb3, Mat4, Plan, Vec3, build_tree, placement,
    shader::{RtField, RtFieldNode},
};
use panko::math::landscape::StrandSegment;
use std::f32::consts::TAU;
use std::hash::{DefaultHasher, Hash, Hasher};

const STRAND: f32 = 6.;
const CULM: f32 = 7.;

type LandscapeShapes<'a> = (&'a [[[f32; 4]; 3]], &'a [[f32; 4]]);
type StrandBatch<'a> = (&'a [StrandSegment], &'a [[[f32; 4]; 3]], &'a [u32]);

// Keep the factors before multiplication, not the difference between two
// sampled poses. Interpolating rounded poses would drift at leaf attachments.
enum Bend {
    Blade {
        spread: f32,
        u: f32,
    },
    Twig {
        height: f32,
        gain: f32,
        drop: f32,
        start: u32,
        count: u32,
    },
}

#[derive(Default)]
struct Wind {
    bends: Vec<(u32, Bend)>,
    leaves: Vec<f32>,
}

fn blade_x(spread: f32, height: f32, tint: f32, wind: f32) -> f32 {
    spread + height * (wind * 0.12 + (tint - 0.5) * 0.38)
}

fn twig_curve(height: f32, gain: f32, drop: f32, wind: f32) -> Vec3 {
    Vec3::X * (wind * height * gain) - Vec3::Z * height * drop
}

const HEAD: f32 = 0.962;
const SHRUB_LEAVES: usize = 6;

impl Wind {
    fn bytes(&self) -> usize {
        self.bends.capacity() * size_of::<(u32, Bend)>() + self.leaves.capacity() * size_of::<f32>()
    }

    fn apply(&self, fields: &mut [RtField], wind: f32) {
        for &(id, ref bend) in &self.bends {
            let i = id as usize;
            let field = &mut fields[i];
            let [x, _, _, kind] = field.center;
            let [a, _, height, _] = field.radius;
            let attached = |d: f32, t: f32| x + t * (a + t * d);
            match *bend {
                Bend::Blade { spread, u } => {
                    let curve = blade_x(spread, height, field.shape[3], wind);
                    if kind == CULM {
                        let arc = curve * (0.34 + 0.25 * u);
                        field.shape[0] = arc;
                        let head = &mut fields[i + 1];
                        head.center[0] = attached(arc, HEAD);
                        head.radius[0] = (a + 2. * HEAD * arc) * (0.11 + 0.08 * u);
                    } else {
                        field.shape[0] = curve;
                        if kind == 3. {
                            for j in 0..SHRUB_LEAVES {
                                fields[i + 1 + j].center[0] =
                                    attached(curve, 0.29 + 0.13 * j as f32);
                            }
                        }
                    }
                }
                Bend::Twig {
                    height,
                    gain,
                    drop,
                    start,
                    count,
                } => {
                    let curl = twig_curve(height, gain, drop, wind);
                    field.shape[..3].copy_from_slice(&curl.to_array());
                    let positions = &self.leaves[start as usize..(start + count) as usize];
                    for (leaf, &t) in fields[i + 1..].iter_mut().zip(positions) {
                        leaf.center[0] = attached(curl.x, t);
                    }
                }
            }
        }
    }
}

/// One reusable wind-independent forest. An internal entry stores its
/// absolute skip link. A negative entry encodes the original field index.
#[derive(Default)]
pub struct LandscapeIndex {
    key: u64,
    links: Box<[i32]>,
    // The hashed layout fixes the order of rock, blade and tree anchors.
    // Only the curve coefficients change with wind.
    heights: Box<[f32]>,
    rest: Box<[RtField]>,
    fixed: Box<[RtFieldNode]>,
    wind: Wind,
    limit: usize,
}

impl LandscapeIndex {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            limit: max_bytes,
            ..Self::default()
        }
    }

    pub fn usage(&self) -> (usize, usize) {
        (
            size_of_val(&*self.links)
                + size_of_val(&*self.heights)
                + size_of_val(&*self.rest)
                + size_of_val(&*self.fixed)
                + self.wind.bytes(),
            usize::from(!self.links.is_empty()),
        )
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.limit);
    }
}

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
        self,
        options: [f32; 4],
        controls: [[f32; 4]; 6],
        counts: [u32; 4],
        blocks: &[[[f32; 4]; 3]],
        trees: &[[f32; 4]],
        decoders: &[[f32; 4]],
    ) -> Result<Self, String> {
        self.with_indexed_landscape(
            options,
            controls,
            counts,
            (blocks, trees),
            decoders,
            &mut LandscapeIndex::default(),
        )
    }

    pub fn with_indexed_landscape(
        mut self,
        mut options: [f32; 4],
        [path, slope, water, bed, strata, botany]: [[f32; 4]; 6],
        counts: [u32; 4],
        (blocks, trees): LandscapeShapes<'_>,
        decoders: &[[f32; 4]],
        index: &mut LandscapeIndex,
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
        let seed = options[2] as u32;
        let wind = options[1];
        let terrain = panko::math::landscape::Bed {
            path,
            slope,
            relief: bed,
        };
        let mut hash = DefaultHasher::new();
        seed.hash(&mut hash);
        counts.hash(&mut hash);
        for controls in [&[path, slope, bed][..], blocks.as_flattened(), trees] {
            bytemuck::cast_slice::<_, u8>(controls).hash(&mut hash);
        }
        let key = hash.finish();
        // The wind and affine transforms animate. Changes to the source
        // layout invalidate the correspondence between consecutive frames.
        options[0].to_bits().hash(&mut hash);
        self.plant_layout = hash;
        self.field_nodes.clear();
        self.strand_instances.clear();
        self.strand_ids = None;
        // Build in still air so seeking directly to a windy frame and
        // playing through it visit overlapping fields in the same order.
        let reuse = index.key == key && !index.links.is_empty();
        if !reuse {
            index.clear();
            let mut heights = Vec::new();
            let mut motion = Wind::default();
            let ends = self.grow_fields(
                terrain.path,
                counts,
                seed,
                (0., (index.limit != 0).then_some(&mut motion)),
                (blocks, trees),
                |x, y, embed| {
                    let z = terrain.height(x, y, embed);
                    if wind != 0. || index.limit != 0 {
                        heights.push(z);
                    }
                    z
                },
            );
            self.index_fields(0, [blocks.len()].into_iter().chain(ends));
            if wind != 0. || self.field_nodes.len() * size_of::<i32>() <= index.limit {
                index.heights = heights.into_boxed_slice();
                index.links = self
                    .field_nodes
                    .iter()
                    .map(|n| {
                        if n.bmax[3] == 0. {
                            n.bmin[3] as i32
                        } else {
                            -(n.bmax[3] as i32)
                        }
                    })
                    .collect();
            }
            // The first three trees (blocks, gravel, grit) never move.
            // Every nonempty tree with n singleton leaves has 2n-1 nodes.
            let fixed = [blocks.len(), counts[0] as usize, counts[1] as usize]
                .map(|n| (2 * n).saturating_sub(1))
                .into_iter()
                .sum::<usize>();
            let bytes =
                size_of_val(self.fields.as_slice()) + size_of_val(&*index.links) + motion.bytes();
            if bytes <= index.limit && !index.links.is_empty() {
                index.heights = Box::default();
                index.rest = self.fields.clone().into_boxed_slice();
                index.wind = motion;
                if size_of_val(&self.field_nodes[..fixed]) <= index.limit - bytes {
                    index.fixed = self.field_nodes[..fixed].into();
                }
            }
            index.key = key;
        }
        if reuse || wind != 0. {
            if !index.rest.is_empty() {
                if reuse {
                    self.fields.clear();
                    self.fields.extend_from_slice(&index.rest);
                }
                index.wind.apply(&mut self.fields, wind);
            } else {
                let mut heights = index.heights.iter();
                self.grow_fields(
                    terrain.path,
                    counts,
                    seed,
                    (wind, None),
                    (blocks, trees),
                    |x, y, embed| {
                        heights
                            .next()
                            .copied()
                            .unwrap_or_else(|| terrain.height(x, y, embed))
                    },
                );
            }
            self.refit_fields(&index.links, &index.fixed)?;
        }
        if index.usage().0 > index.limit {
            index.heights = Box::default();
            if index.usage().0 > index.limit {
                index.clear();
            }
        }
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

    fn grow_fields(
        &mut self,
        path: [f32; 4],
        counts: [u32; 4],
        seed: u32,
        (wind, mut motion): (f32, Option<&mut Wind>),
        (blocks, trees): LandscapeShapes<'_>,
        mut anchor: impl FnMut(f32, f32, f32) -> f32,
    ) -> [usize; 4] {
        self.fields.clear();
        let mut state = seed.wrapping_add(1);
        let mut rand = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.
        };
        for &[center, radius, shape] in blocks {
            self.fields.push(RtField::new(center, radius, shape));
        }
        let [base, amp, freq, phase] = path;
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
                        [x, y, anchor(x, y, 0.), 1.],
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
                    let spread = lateral * reach;
                    if let Some(cache) = &mut motion {
                        cache.bends.push((
                            self.fields.len() as u32,
                            Bend::Blade {
                                spread: spread.x,
                                u,
                            },
                        ));
                    }
                    let mut origin = root + lateral * (u * size * 0.17);
                    origin.z = anchor(origin.x, origin.y, 0.011);
                    let axis = Vec3::Z * height + lateral * (reach * 0.18);
                    let curve = Vec3::new(
                        blade_x(spread.x, height, tint, wind),
                        spread.y,
                        -height * u * if shrub { 0.48 } else { 0.89 },
                    );
                    let width = if shrub {
                        0.0021
                    } else {
                        0.00081 + 0.00145 * rand()
                    };
                    if !shrub && j % 9 == 0 {
                        // A seed head grows on a cylindrical culm. A flat leaf
                        // tapers to zero and vanishes when viewed edge-on.
                        let width = 0.0011 + 0.48 * width;
                        let arc = curve * (0.34 + 0.25 * u);
                        self.curve(origin, axis, arc, width, CULM, tint);
                        let t = HEAD;
                        let tangent = axis + 2. * t * arc;
                        self.curve(
                            on_curve(origin, axis, arc, t),
                            tangent * (0.11 + 0.08 * u),
                            Vec3::ZERO,
                            width * (1.33 + 0.57 * tint),
                            5.,
                            tint,
                        );
                        continue;
                    }
                    self.curve(
                        origin,
                        axis,
                        curve,
                        width,
                        if shrub { 3. } else { 2. },
                        tint,
                    );
                    if shrub {
                        for i in 0..SHRUB_LEAVES {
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
                    }
                }
            }
            scatter_ends[kind] = self.fields.len();
        }
        for &[x, y, h, r] in trees {
            let root = Vec3::new(x, y, anchor(x, y, h * 0.018));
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
                        let gain = 0.005 + 0.01 * rand();
                        let drop = 0.065 * rand();
                        let curl = twig_curve(h, gain, drop, wind);
                        let leaves = 12 + (rand() * 10.) as u32;
                        if let Some(cache) = &mut motion {
                            cache.bends.push((
                                self.fields.len() as u32,
                                Bend::Twig {
                                    height: h,
                                    gain,
                                    drop,
                                    start: cache.leaves.len() as u32,
                                    count: leaves,
                                },
                            ));
                        }
                        self.curve(socket, twig, curl, h * 0.00165, 3., 0.);
                        for l in 0..leaves {
                            let f = 0.17 + 0.83 * (l as f32 + rand()) / leaves as f32;
                            if let Some(cache) = &mut motion {
                                cache.leaves.push(f);
                            }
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
        scatter_ends
    }

    fn refit_fields(&mut self, links: &[i32], fixed: &[RtFieldNode]) -> Result<(), String> {
        // Preorder stores the right child immediately after the left subtree.
        // Visit children first, rebuilding all bounds from the new geometry.
        self.field_nodes.clear();
        self.field_nodes.reserve(links.len());
        self.field_nodes.extend_from_slice(fixed);
        self.field_nodes.resize(links.len(), RtFieldNode::default());
        let nodes = &mut self.field_nodes;
        let mut leaves = fixed.iter().filter(|n| n.bmax[3] > 0.).count();
        let xyz = |v: [f32; 4]| Vec3::new(v[0], v[1], v[2]);
        for i in (fixed.len()..links.len()).rev() {
            let link = links[i];
            let (bounds, next, id) = if link < 0 {
                let leaf = (-link) as usize - 1;
                leaves += 1;
                let field = self
                    .fields
                    .get(leaf)
                    .ok_or("invalid landscape field index")?;
                (field_bounds(field), i + 1, leaf + 1)
            } else {
                let left = &nodes[i + 1];
                let right = &nodes[left.bmin[3] as usize];
                let bounds = Aabb3 {
                    min: xyz(left.bmin).min(xyz(right.bmin)),
                    max: xyz(left.bmax).max(xyz(right.bmax)),
                };
                (bounds, link as usize, 0)
            };
            nodes[i] = RtFieldNode::new(
                bounds.min.extend(next as f32).to_array(),
                bounds.max.extend(id as f32).to_array(),
            );
        }
        if leaves != self.fields.len() {
            return Err("landscape field count changed during wind refit".into());
        }
        Ok(())
    }

    // Each interval forms a separate tree. Its last skip index is the
    // next root, so appending profiles never reorders the landscape.
    fn index_fields(&mut self, start: usize, ends: impl Iterator<Item = usize>) {
        let first_node = self.field_nodes.len();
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
        // Remap the leaf references in place. Keep fields in generation
        // order so the same links work on every frame, including refits.
        for node in &mut self.field_nodes[first_node..] {
            if node.bmax[3] > 0. {
                let slot = node.bmax[3] as usize - 1 - start;
                node.bmax[3] = (start + order[slot].0 + 1) as f32;
            }
        }
    }

    /// Append analytic sweeps. Each row holds two [position, radius] ends,
    /// then their normalized arc positions, the full strand length and linear RGB8.
    pub fn with_strands(mut self, segments: &[StrandSegment]) -> Result<Self, String> {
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
        segments.len().hash(&mut self.plant_layout);
        let start = self.fields.len();
        self.fields.reserve(segments.len());
        for &StrandSegment(mut a, mut b, [u, v, length, tint], base) in segments {
            if !a
                .into_iter()
                .chain(b)
                .chain([u, v, length, tint, base])
                .all(f32::is_finite)
                || a[3] < 0.
                || b[3] < 0.
                || u < 0.
                || u > v
                || v > 1.
                || length < 0.
                || base < 0.
                || !(0.0..=16_777_215.).contains(&tint)
            {
                return Err("invalid analytic strand".into());
            }
            // Fully collapsed segments are omitted. Track strand boundaries
            // even when the total number of visible segments stays constant.
            (u == 0., v == 1.).hash(&mut self.plant_layout);
            // Both endpoints inherit the same parent movement. The child's
            // own arc coordinates remain local for shading and history.
            let inherited = 0.12 * wind * base;
            let sway = 0.12 * wind * length;
            a[0] += inherited + sway * u * u;
            b[0] += inherited + sway * v * v;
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
        segments: &[StrandSegment],
        transforms: &[[[f32; 4]; 3]],
        tints: &[u32],
    ) -> Result<Self, String> {
        self.with_strand_batches([(segments, transforms, tints)])
    }

    /// Share one placement tree across all prototypes. Each batch supplies
    /// tapered segments, forward affine rows and optional linear RGB8 tints.
    pub fn with_strand_batches<'a>(
        self,
        batches: impl IntoIterator<Item = StrandBatch<'a>>,
    ) -> Result<Self, String> {
        self.with_tracked_strand_batches(batches, None)
    }

    /// IDs are unique across the flattened input. Keep prototype order
    /// stable, even when individual placements move between batches.
    pub fn with_tracked_strand_batches<'a>(
        mut self,
        batches: impl IntoIterator<Item = StrandBatch<'a>>,
        ids: Option<std::sync::Arc<[i64]>>,
    ) -> Result<Self, String> {
        if self.strand_ids.is_some() || (ids.is_some() && !self.strand_instances.is_empty()) {
            return Err("supply tracked strand batches together".into());
        }
        let first = self.field_nodes.len();
        let mut rows = Vec::new();
        let mut input_count = 0;
        let mut visible_ids = None;
        for (batch, (segments, transforms, tints)) in batches.into_iter().enumerate() {
            if transforms.is_empty() || (!tints.is_empty() && tints.len() != transforms.len()) {
                return Err("expected strand geometry and matching placements".into());
            }
            let start = input_count;
            input_count += transforms.len();
            if segments.is_empty() {
                if let Some(ids) = &ids
                    && visible_ids.is_none()
                {
                    visible_ids = Some(ids.get(..start).ok_or("missing strand IDs")?.to_vec());
                }
                continue;
            }
            batch.hash(&mut self.plant_layout);
            if let Some(ids) = &ids
                && let Some(visible) = &mut visible_ids
            {
                visible.extend_from_slice(ids.get(start..input_count).ok_or("missing strand IDs")?);
            }
            // Averaged guides have no unique hit to remap between prototypes.
            if ids.is_none() || self.params.samples > 1 {
                transforms.len().hash(&mut self.plant_layout);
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
            self.strand_instances.reserve(transforms.len());
            for (i, &matrix) in transforms.iter().enumerate() {
                let model = Mat4::from_affine_rows(matrix);
                let tint = tints.get(i).copied().unwrap_or(0xffffff);
                let instance = placement(
                    model,
                    [
                        self.strand_instances.len() as u32,
                        root as u32,
                        tint,
                        end as u32,
                    ],
                )?;
                let world = bounds.transformed(model);
                if !world.min.is_finite() || !world.max.is_finite() {
                    return Err("invalid strand instance bounds".into());
                }
                rows.push((self.strand_instances.len(), world));
                self.strand_instances.push(instance);
            }
        }
        if let Some(ids) = ids {
            if ids.len() != input_count {
                return Err("expected one ID per strand placement".into());
            }
            if ids.iter().collect::<std::collections::HashSet<_>>().len() != input_count {
                return Err("strand placement IDs must be unique".into());
            }
            self.strand_ids = Some(visible_ids.map_or(ids, Into::into));
        }
        if rows.is_empty() {
            return Ok(self);
        }
        // The first miss link skips all local trees in world space. From
        // within the first tree a root miss also terminates that traversal.
        let start = self.field_nodes.len();
        self.field_nodes[first].bmin[3] = -(start as f32);
        build_tree(&mut rows, 0, 1, &mut self.field_nodes, |r| r.1);
        // Keep instance IDs in input order for motion vectors. A BVH split
        // can change when the wind bends a prototype across a bin boundary.
        for node in &mut self.field_nodes[start..] {
            if node.bmax[3] > 0. {
                let slot = node.bmax[3] as usize - 1;
                node.bmax[3] = -((rows[slot].0 + 1) as f32);
            }
        }
        self.params.land[3] = self.field_nodes.len() as f32;
        Ok(self)
    }
}

/// The three consecutive RGBA16F layers stay on the same device across
/// Vulkan and CUDA. Raw barriers use separate encoders per wgpu's HAL API.
#[cfg(ika_optix)]
pub(super) fn denoise_landscape(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: wgpu::Texture,
    blend: f32,
    upscale: bool,
) -> Result<wgpu::Texture, String> {
    use wgpu::hal::{Device as _, api::Vulkan};
    let extent = texture.size();
    let dimensions = [extent.width, extent.height];
    let layout = crate::optix::layout(dimensions, upscale)?;
    let size = layout.size;
    if size > device.limits().max_buffer_size {
        return Err("OptiX guide planes exceed device buffer limits".into());
    }
    let wait = |index: Option<wgpu::SubmissionIndex>| {
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index.ok_or("OptiX command submission failed")?),
                timeout: None,
            })
            .map_err(|e| format!("OptiX transfer failed: {e}"))
    };
    // SAFETY: all copies and HAL commands use this device and queue. Initialize
    // all bytes, including pitch padding, before exposing the allocation to wgpu.
    let (buffer, fd, allocation, uuid) = unsafe {
        let mut clear = device.create_command_encoder(&Default::default());
        let hal = device.as_hal::<Vulkan>().ok_or("OptiX requires Vulkan")?;
        let (raw, fd, allocation, uuid) = hal.export_transfer_buffer(size)?;
        let init = clear.as_hal_mut::<Vulkan, _, _>(|cmd| {
            hal.clear_external_transfer(cmd.ok_or("missing Vulkan clear encoder")?, &raw);
            Ok::<_, String>(())
        });
        let init = init.and_then(|_| wait(queue.submit([clear.finish()])));
        if let Err(error) = init {
            // The normal import accounts for this raw buffer on success.
            hal.add_raw_buffer(&raw);
            hal.destroy_buffer(raw);
            return Err(error);
        }
        drop(hal);
        let buffer = device.create_buffer_from_hal::<Vulkan>(
            raw,
            &wgpu::BufferDescriptor {
                label: Some("Ika OptiX HDR and guides"),
                size,
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        );
        (buffer, fd, allocation, uuid)
    };
    let barrier = |acquire| -> Result<_, String> {
        let mut encoder = device.create_command_encoder(&Default::default());
        // SAFETY: caller retains buffer until both submissions finish. CUDA
        // accesses it exclusively between release completion and reacquire.
        unsafe {
            let hal = device.as_hal::<Vulkan>().ok_or("missing Vulkan device")?;
            let raw = buffer.as_hal::<Vulkan>().ok_or("missing Vulkan buffer")?;
            encoder.as_hal_mut::<Vulkan, _, _>(|cmd| {
                hal.transfer_external(
                    cmd.ok_or("missing Vulkan ownership encoder")?,
                    &raw,
                    acquire,
                );
                Ok::<_, String>(())
            })?;
        }
        Ok(encoder.finish())
    };
    let shared = wgpu::TexelCopyBufferInfo {
        buffer: &buffer,
        layout: wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(layout.input_pitch),
            rows_per_image: Some(extent.height),
        },
    };
    let mut export = device.create_command_encoder(&Default::default());
    export.copy_texture_to_buffer(texture.as_image_copy(), shared, extent);
    let release = barrier(false)?;
    let acquire = barrier(true)?;
    wait(queue.submit([export.finish(), release]))?;
    // SAFETY: the preceding wait completed the release of this exact allocation.
    if let Err(error) = unsafe { crate::optix::denoise(&layout, fd, allocation, uuid, blend) } {
        wait(queue.submit([acquire]))?;
        return Err(error);
    }
    let mut import = device.create_command_encoder(&Default::default());
    let output = if upscale {
        device.create_texture(&crate::texture_descriptor_2d(
            "Ika OptiX 2x HDR",
            [extent.width * 2, extent.height * 2],
            1,
            1,
            super::LAYER_FORMAT,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        ))
    } else {
        texture
    };
    import.copy_buffer_to_texture(
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: layout.offset,
                bytes_per_row: Some(layout.output_pitch),
                rows_per_image: None,
            },
        },
        output.as_image_copy(),
        wgpu::Extent3d {
            depth_or_array_layers: 1,
            ..output.size()
        },
    );
    wait(queue.submit([acquire, import.finish()]))?;
    Ok(output)
}
