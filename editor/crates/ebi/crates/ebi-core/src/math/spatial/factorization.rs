//! Separate affine components or factor the full linear map, including shear.
use super::{DMat4, DQuat, DVec3, EulerRot, PI};
use std::f64::consts::FRAC_PI_2;

fn linear(m: DMat4) -> [DVec3; 3] {
    [m.x_axis, m.y_axis, m.z_axis].map(|c| c.truncate())
}

/// Fixed XYZ angles in radians, including the gimbal lock convention of
/// the single-precision rotation field. The inputs are normalized columns.
pub(super) fn euler([x, y, z]: [DVec3; 3]) -> DVec3 {
    let horizontal = x.x.hypot(x.y);
    let pitch = (-x.z).atan2(horizontal);
    if horizontal <= 16. * f64::from(f32::EPSILON) {
        return DVec3::new((-z.y).atan2(y.y), pitch, 0.);
    }
    let roll = y.z.atan2(z.z);
    let yaw = x.y.atan2(x.x);
    // The two XYZ branches have absolute-angle sums L and 3π - L.
    if roll.abs() + pitch.abs() + yaw.abs() > 1.5 * PI {
        DVec3::new(
            roll - PI.copysign(roll),
            PI.copysign(pitch) - pitch,
            yaw - PI.copysign(yaw),
        )
    } else {
        DVec3::new(roll, pitch, yaw)
    }
}

pub(super) fn decompose(m: DMat4) -> Result<(DVec3, DQuat, DVec3), String> {
    let mut basis = linear(m);
    let mut lengths = DVec3::ZERO;
    for (axis, column) in basis.iter_mut().enumerate() {
        // As in the float field, axes too small to normalize collapse.
        let squared = column.length_squared();
        if squared > 1e-35 {
            lengths[axis] = squared.sqrt();
            *column /= lengths[axis];
        } else {
            *column = DVec3::ZERO;
        }
    }
    if !lengths.is_finite() {
        return Err("transform scale exceeds numeric range".into());
    }
    let angles = euler(basis);
    let q = DQuat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x);
    Ok((m.w_axis.truncate(), q, lengths))
}

// Two-sided Jacobi preserves the axis choices of the rotation fields, including
// the sign of each singular vector. A QR-based SVD can flip or permute the axes.
pub(super) fn svd(m: DMat4) -> Result<(DMat4, DVec3, DMat4), String> {
    let mut a = linear(m);
    let mut u = linear(DMat4::IDENTITY);
    let mut v = u;
    let peak = a
        .iter()
        .flat_map(|c| c.to_array())
        .map(f64::abs)
        .fold(0., f64::max);
    let tolerance = 16. * f64::EPSILON * peak;
    // Each sweep visits the three coordinate planes.
    for _ in 0..32 {
        let mut changed = false;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let (p, q, r, s) = (a[i][i], a[j][i], a[i][j], a[j][j]);
            if q.abs().max(r.abs()) <= tolerance {
                continue;
            }
            changed = true;
            // The left minus right angle cancels the skew part. Their
            // sum diagonalizes the symmetric part. Choose the smallest
            // right rotation to avoid swapping axes during the sweep.
            let skew = (r - q).atan2(p + s);
            let sum = (r + q).atan2(p - s);
            let right = (sum - skew) * 0.5;
            let right = right - (right / FRAC_PI_2 - 0.5).ceil() * FRAC_PI_2;
            let left = right + skew;
            let turn = |basis: &mut [DVec3; 3], (sin, cos): (f64, f64)| {
                let (x, y) = (basis[i], basis[j]);
                basis[i] = x * cos + y * sin;
                basis[j] = y * cos - x * sin;
            };
            let (sin, cos) = left.sin_cos();
            let rotation = right.sin_cos();
            turn(&mut v, rotation);
            turn(&mut a, rotation);
            turn(&mut u, (sin, cos));
            for c in &mut a {
                (c[i], c[j]) = (c[i] * cos + c[j] * sin, c[j] * cos - c[i] * sin);
            }
        }
        if changed {
            continue;
        }
        let mut values = [0.; 3];
        for k in 0..3 {
            values[k] = a[k][k].abs();
            if a[k][k] < 0. {
                u[k] = -u[k];
            }
        }
        for i in 0..2 {
            let mut largest = i;
            for j in i + 1..3 {
                if values[j] > values[largest] {
                    largest = j;
                }
            }
            values.swap(i, largest);
            u.swap(i, largest);
            v.swap(i, largest);
        }
        let lift = |[x, y, z]: [DVec3; 3]| {
            DMat4::from_cols(
                x.extend(0.),
                y.extend(0.),
                z.extend(0.),
                DMat4::IDENTITY.w_axis,
            )
        };
        return Ok((lift(u), DVec3::from_array(values), lift(v)));
    }
    Err("matrix SVD failed to converge".into())
}
