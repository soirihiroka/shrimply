//! Solve Δu = f on the active voxels. Inactive faces contribute a prescribed
//! value, an outward flux, or a mixture of the two.
use super::*;
use std::collections::HashMap;

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    let grid = volume::field_type();
    (
        vec![
            ("volume", grid.clone(), true),
            ("max_iterations", NUM, false),
            ("error_threshold", NUM, false),
            ("threshold_mode", Type::String, false),
            ("boundary", Type::String, false),
            ("boundary_value", strands::field_type(NUM), false),
            (
                "boundary_gradient",
                strands::field_type(Type::vec(NUM, 3)),
                false,
            ),
            ("boundary_factor", strands::field_type(NUM), false),
            ("boundary_indices", points_type(3, Unit::Number), false),
        ],
        Type::record([
            ("solution", grid),
            ("success", Type::Bool),
            ("iterations", NUM),
            ("absolute_error", NUM),
            ("relative_error", NUM),
        ]),
    )
}

// Keep the six-neighbor storage on orthogonal grids. A slot refers to
// the same stencil coefficient across all rows, even at masked boundaries.
struct Row<const N: usize> {
    neighbors: [usize; N],
    slots: [u8; N],
    count: u8,
    anchored: bool,
    diagonal: f64,
}

impl<const N: usize> AsRef<[usize]> for Row<N> {
    fn as_ref(&self) -> &[usize] {
        &self.neighbors[..self.count as usize]
    }
}

// Pure gradient components have a constant null space. The load must sum
// to zero on each one separately, including isolated active voxels.
fn compatible<const N: usize>(rows: &[Row<N>], rhs: &[f64]) -> bool {
    let (ids, count) = topology::components(rows);
    let mut sums = vec![(false, 0., 0.); count];
    for ((row, &b), id) in rows.iter().zip(rhs).zip(ids) {
        let (anchored, sum, norm) = &mut sums[id];
        *anchored |= row.anchored;
        *sum += b;
        *norm += b.abs();
    }
    sums.into_iter().all(|(anchored, sum, norm)| {
        anchored || sum.abs() <= norm * (rows.len() as f64 * f64::EPSILON)
    })
}

pub(super) fn evaluate(
    a: Args<'_>,
    reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (grid, layout) = volume::lattice(a)?;
    // In index space the world Laplacian contracts the Hessian with
    // B^-1 B^-T. Keep spacing² on the load for the original error units.
    let dual = layout.frame.dual;
    let mut stencil = Vec::with_capacity(18);
    for (axis, row) in dual.iter().enumerate() {
        let weight = row.length_squared();
        if !weight.is_finite() || weight == 0. {
            return Err("grid basis exceeds Poisson precision".into());
        }
        for sign in [-1, 1] {
            let mut d = [0; 3];
            d[axis] = sign;
            stencil.push((d, weight));
        }
    }
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let cross = dual[i].dot(dual[j]);
        if cross.abs() <= 64. * f64::EPSILON * dual[i].length() * dual[j].length() {
            continue;
        }
        // Both symmetric mixed derivatives contribute to each edge.
        for x in [-1, 1] {
            for y in [-1, 1] {
                let mut d = [0; 3];
                d[i] = x;
                d[j] = y;
                stencil.push((d, 0.5 * cross * f64::from(x * y)));
            }
        }
    }
    if stencil.len() == 6 {
        solve::<6>(a, grid, layout, &stencil, reserve)
    } else {
        solve::<18>(a, grid, layout, &stencil, reserve)
    }
}

fn solve<const N: usize>(
    a: Args<'_>,
    grid: Args<'_>,
    layout: volume::Layout,
    stencil: &[([i32; 3], f64)],
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = layout.count;
    let spacing = layout.spacing;
    let unit = N == 6 && stencil.iter().all(|&(_, w)| w == 1.);
    let limit = a.usize_in("max_iterations", 0, 10000, 100)?;
    let threshold = a.f64_in("error_threshold", 0., f64::MAX, 0.001)?;
    let relative = match a.str_or("threshold_mode", "relative")? {
        "relative" => true,
        "absolute" => false,
        _ => return Err("expected relative or absolute threshold mode".into()),
    };
    let blend = match a.str_or("boundary", "fixed")? {
        "fixed" => Some(0.),
        "gradient" => Some(1.),
        "mixed" => None,
        _ => return Err("expected fixed, gradient or mixed boundary".into()),
    };
    reserve(NativeCost {
        bytes: n * (size_of::<bool>() + size_of::<usize>() + size_of::<f64>()),
        work: 4 * n,
        ..point_cost(n + 2)
    })?;
    let mut values = volume::read_values(grid, n)?;
    let active = topology::bool_field(grid, "active", n, true)?;
    let count = active.iter().filter(|&&v| v).count();
    let indices = a.opt_list("boundary_indices")?;
    let m = indices.map_or(0, |v| v.len());
    if m > count * stencil.len() {
        return Err("too many boundary indices".into());
    }
    reserve(NativeCost {
        bytes: count * (size_of::<Row<N>>() + size_of::<[f64; 9]>()) + m * 128,
        work: count * stencil.len() * 8 + m * 12,
        output_bytes: 0,
    })?;
    // A boundary field is evaluated one voxel outside the active set.
    // Multiple missing faces may reach the same (possibly negative) index.
    let mut lookup = HashMap::with_capacity(m);
    for (i, coord) in indices.into_iter().flatten().enumerate() {
        let xyz = coord.list()?;
        if xyz.len() != 3 {
            return Err("expected XYZ boundary indices".into());
        }
        let p = [
            elements::signed(&xyz[0])?,
            elements::signed(&xyz[1])?,
            elements::signed(&xyz[2])?,
        ];
        if lookup.insert(p, i).is_some() {
            return Err("duplicate boundary index".into());
        }
    }
    let value = strands::profile_field(a, (m, m), "boundary_value", 0., guides::scalar)?;
    let factor = strands::profile_field(a, (m, m), "boundary_factor", 0., |v| {
        let f = guides::scalar(v)?;
        if !(0. ..=1.).contains(&f) {
            return Err("boundary_factor must be between zero and one".into());
        }
        Ok(f)
    })?;
    let (constant, gradients) = match a.opt("boundary_gradient") {
        Some(v) if matches!(v.list()?.front(), Some(Value::List(_))) => {
            let rows = guides::column(a, "boundary_gradient", m)?.unwrap();
            let fields = rows
                .iter()
                .map(|p| read_vector(p, Unit::Number))
                .collect::<Result<Vec<_>, _>>()?;
            ([0.; 3], fields)
        }
        Some(v) => (read_vector(v, Unit::Number)?, Vec::new()),
        None => ([0.; 3], Vec::new()),
    };
    let mut map = vec![usize::MAX; n];
    let mut rows = Vec::with_capacity(count);
    let mut residual = Vec::with_capacity(count);
    for (i, &enabled) in active.iter().enumerate() {
        if enabled {
            map[i] = residual.len();
            residual.push(-spacing * spacing * values[i]);
        }
    }
    for (i, &id) in map.iter().enumerate() {
        if id == usize::MAX {
            continue;
        }
        let xyz = layout.xyz(i).map(|v| v as i32);
        let mut row = Row {
            neighbors: [0; N],
            slots: [0; N],
            count: 0,
            anchored: false,
            diagonal: 0.,
        };
        for (slot, &(offset, weight)) in stencil.iter().enumerate() {
            let p = std::array::from_fn(|k| xyz[k] + offset[k]);
            let face = slot < 6;
            if let Some(j) = volume::index(layout.dims, p.map(|v| v as usize))
                && map[j] != usize::MAX
            {
                row.neighbors[row.count as usize] = map[j];
                row.slots[row.count as usize] = slot as u8;
                row.count += 1;
                if face {
                    row.diagonal += weight;
                }
                continue;
            }
            let k = if m == 0 {
                0
            } else {
                *lookup.get(&p).ok_or("missing exterior boundary index")?
            };
            let f = blend.unwrap_or_else(|| factor(k, k));
            if N > 6 && f != 0. {
                return Err("gradient boundaries require orthogonal voxel axes".into());
            }
            row.anchored |= f < 1.;
            if face {
                row.diagonal += (1. - f) * weight;
            }
            let mut outside = (1. - f) * value(k, k);
            if f != 0. {
                let grad = DVec3::from_array(gradients.get(k).copied().unwrap_or(constant));
                let step = layout
                    .frame
                    .offset(DVec3::from_array(offset.map(f64::from)));
                outside += f * spacing * step.dot(grad);
            }
            residual[id] += weight * outside;
        }
        rows.push(row);
    }

    // Jacobi-preconditioned conjugate gradients. Charge the actual number
    // of active rows visited and stop as soon as the infinity norm converges.
    let peak = residual.iter().fold(0f64, |a, b| a.max(b.abs()));
    let mut error = peak;
    let mut steps = 0;
    let solvable = peak == 0. || blend == Some(0.) || compatible(&rows, &residual);
    // GN checks the relative tolerance before the first update. The
    // absolute stopping test starts after one iteration for nonzero loads.
    let mut success = peak == 0. || (solvable && relative && threshold >= 1.);
    let mut direction = vec![0.; count];
    let mut product = vec![0.; count];
    let mut solution = vec![0.; count];
    let mut previous = 0.;
    while solvable && !success && steps < limit {
        reserve(NativeCost {
            work: count * (16 + stencil.len() * if unit { 1 } else { 2 }),
            ..point_cost(0)
        })?;
        let mut rho = 0.;
        for (i, row) in rows.iter().enumerate() {
            let r = residual[i];
            product[i] = if row.diagonal > 0. {
                r / row.diagonal
            } else {
                0.
            };
            rho += r * product[i];
        }
        let beta = if steps == 0 { 0. } else { rho / previous };
        previous = rho;
        for (p, z) in direction.iter_mut().zip(&product) {
            *p = z + beta * *p;
        }
        let mut denominator = 0.;
        for (i, row) in rows.iter().enumerate() {
            let adjacent = row.as_ref().iter().map(|&j| direction[j]);
            let neighbors = if unit {
                adjacent.sum::<f64>()
            } else {
                adjacent
                    .zip(&row.slots)
                    .map(|(v, &s)| v * stencil[s as usize].1)
                    .sum()
            };
            product[i] = row.diagonal * direction[i] - neighbors;
            denominator += direction[i] * product[i];
        }
        if denominator <= 0. || !denominator.is_finite() {
            break;
        }
        let alpha = rho / denominator;
        error = 0.;
        for i in 0..count {
            solution[i] += alpha * direction[i];
            residual[i] -= alpha * product[i];
            error = error.max(residual[i].abs());
        }
        steps += 1;
        success = if relative { error / peak } else { error } <= threshold;
    }
    for (v, &i) in values.iter_mut().zip(&map) {
        if i != usize::MAX {
            *v = solution[i];
        }
    }
    let scalar = |x| super::super::from_visual_f64(x).map(Value::scalar);
    Ok(Value::record([
        ("solution", volume::grid(grid, values, &active, 0.)?),
        ("success", Value::Bool(success)),
        ("iterations", Value::scalar(steps as u64)),
        ("absolute_error", scalar(error)?),
        (
            "relative_error",
            scalar(if peak > 0. { error / peak } else { 0. })?,
        ),
    ]))
}
