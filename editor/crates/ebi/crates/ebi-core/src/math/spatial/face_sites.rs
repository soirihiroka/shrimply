//! Triangle-local random streams keep sites stable as density changes.
use super::{geometry::Mesh, *};
use panko::Vec3;
use rstar::RTree;

pub(super) struct Site {
    pub face: usize,
    pub weights: [f64; 3],
    pub position: [f64; 3],
    pub id: i32,
}

// POSIX rand48 stream. Store the 48-bit register in the high bits so u64
// wrapping performs the modulus and the upper 31 bits give a uniform draw.
fn uniform(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(25_214_903_917).wrapping_add(11 << 16);
    (*state >> 33) as f32 / (1u32 << 31) as f32
}

pub(super) fn generate(
    mesh: &Mesh,
    seed: i32,
    density: &[[f32; 3]],
    poisson: Option<(f32, f32)>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<Site>, String> {
    let n = mesh.faces.len();
    if density.len() != n {
        return Err("expected three corner densities per face".into());
    }
    // Enforce the proposal budget before allocating the point set or index.
    let limit = if poisson.is_some() {
        16 * MAX_POINTS
    } else {
        MAX_POINTS
    };
    reserve(NativeCost {
        work: n * 32,
        bytes: n * size_of::<([Vec3; 3], u64, usize)>(),
        output_bytes: 0,
    })?;
    let mut plans = Vec::with_capacity(n);
    let mut total = 0;
    let seed = seed.wrapping_mul(5_383_843);
    for (face, &vertices) in mesh.faces.iter().enumerate() {
        let [a, b, c] = vertices.map(|i| mesh.point(i).as_vec3());
        let area = (a - b).cross(b - c).length() * 0.5;
        let rate = match poisson {
            Some((max, _)) => max,
            None => density[face].iter().sum::<f32>() / 3.,
        };
        let expected = area * rate;
        if !expected.is_finite() || expected < 0. || expected > limit as f32 {
            return Err("invalid or excessive face density".into());
        }
        let stream = elements::hash_pair(face as i32, seed) as u32;
        let mut state = (u64::from(stream) << 32) | 0x330e_0000;
        let count = expected as usize + usize::from(uniform(&mut state) < expected.fract());
        total += count;
        if total > limit {
            return Err(format!("face sampling exceeds {limit} proposals"));
        }
        plans.push(([a, b, c], state, count));
    }

    let distance = poisson.map_or(0., |(_, d)| d);
    let spacing = distance > 0.;
    let mut cost = NativeCost {
        work: total * 32,
        bytes: total * (size_of::<Site>() + size_of::<bool>()),
        output_bytes: 0,
    };
    if spacing {
        cost.work += total * (1 + total.max(1).ilog2() as usize);
        cost.bytes += total * size_of::<[Vec3; 8]>();
    }
    reserve(cost)?;
    let mut sites = Vec::with_capacity(total);
    let mut removed = Vec::with_capacity(if poisson.is_some() { total } else { 0 });
    let mut tree = RTree::new();
    // R-tree split costs sum volumes of 3D boxes. Bound each axis so even
    // boxes spanning opposite extremes keep their overlap costs finite.
    let coordinate_limit = if spacing {
        f32::MAX.cbrt() / 8.
    } else {
        f32::MAX
    };
    for (face, ([a, b, c], mut state, count)) in plans.into_iter().enumerate() {
        for _ in 0..count {
            let [u, v] = [uniform(&mut state), uniform(&mut state)];
            let (x, y) = if u + v > 1. { (1. - u, 1. - v) } else { (u, v) };
            let weights = [x, y, 1. - x - y];
            let position = a * x + b * y + c * weights[2];
            if !position.is_finite() || position.abs().max_element() > coordinate_limit {
                return Err("face sample exceeds coordinate precision".into());
            }
            let p = position.to_array();
            let hash = texture::float_hash(&weights);
            if poisson.is_some() {
                // Exclusion precedes density thinning. A point that fails
                // the factor test still blocks later neighbors on any face.
                let blocked = spacing
                    && tree
                        .locate_within_distance(p, distance * distance)
                        .next()
                        .is_some();
                if spacing && !blocked {
                    tree.insert(p);
                }
                let probability = Vec3::from_array(density[face]).dot(Vec3::from_array(weights));
                removed.push(blocked || hash as f32 / u32::MAX as f32 > probability);
            }
            sites.push(Site {
                face,
                weights: weights.map(f64::from),
                position: p.map(f64::from),
                id: elements::hash_pair(hash as i32, face as i32),
            });
        }
    }
    // Output order is observable through Index and every downstream field.
    for (i, discard) in removed.into_iter().enumerate().rev() {
        if discard {
            sites.swap_remove(i);
        }
    }
    if sites.len() > MAX_POINTS {
        return Err("too many distributed points".into());
    }
    Ok(sites)
}
