//! Two-dimensional gradient noise with analytic derivatives.
use panko::Vec2;

pub fn perlin(point: Vec2) -> [f32; 3] {
    let origin = point.floor();
    let local = point - origin;
    let mut value = [0.; 3];
    let blend =
        local * local * local * (local * (local * 6. - Vec2::splat(15.)) + Vec2::splat(10.));
    let edge = local * (local - Vec2::ONE);
    let derivative = 30. * edge * edge;
    for y in [0, 1] {
        for x in [0, 1] {
            let offset = Vec2::new(x as f32, y as f32);
            let sign = offset * 2. - Vec2::ONE;
            let weights = Vec2::ONE - (blend - offset).abs();
            let gradient = direction(
                (origin.x as i32 as u32).wrapping_add(x),
                (origin.y as i32 as u32).wrapping_add(y),
            );
            let contribution = gradient.dot(local - offset);
            let weight = weights.x * weights.y;
            let slope = gradient * weight
                + derivative * sign * Vec2::new(weights.y, weights.x) * contribution;
            value[0] += weight * contribution;
            value[1] += slope.x;
            value[2] += slope.y;
        }
    }
    value
}

fn direction(x: u32, y: u32) -> Vec2 {
    let index = hash(x, y) >> 29;
    let sign = |mask| if index & mask == 0 { -1. } else { 1. };
    match index {
        0..=3 => Vec2::new(sign(1), sign(2)) * std::f32::consts::FRAC_1_SQRT_2,
        4 | 6 => Vec2::new(sign(2), 0.),
        _ => Vec2::new(0., sign(2)),
    }
}

fn hash(x: u32, y: u32) -> u32 {
    let bits = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b);
    let bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb352d);
    let bits = (bits ^ (bits >> 15)).wrapping_mul(0x846ca68b);
    bits ^ (bits >> 16)
}

pub fn simplex(point: Vec2) -> [f32; 3] {
    // Skew into equilateral triangles, then measure distances in the original space.
    const SKEW: f32 = 0.366_025_4;
    const UNSKEW: f32 = 0.211_324_87;
    const GAIN: f32 = 50.;
    let cell = (point + Vec2::splat((point.x + point.y) * SKEW)).floor();
    let local = point - cell + Vec2::splat((cell.x + cell.y) * UNSKEW);
    let middle = if local.x > local.y { Vec2::X } else { Vec2::Y };
    let mut value = 0.;
    let mut slope = Vec2::ZERO;
    for (corner, delta) in [
        (Vec2::ZERO, local),
        (middle, local - middle + Vec2::splat(UNSKEW)),
        (Vec2::ONE, local - Vec2::splat(1. - 2. * UNSKEW)),
    ] {
        let x = (cell.x as i32 as u32).wrapping_add(corner.x as u32);
        let y = (cell.y as i32 as u32).wrapping_add(corner.y as u32);
        let angle = (hash(x, y) >> 8) as f32 * (std::f32::consts::TAU / 16_777_216.);
        let (sin, cos) = angle.sin_cos();
        let gradient = Vec2::new(cos, sin);
        let influence = (0.5 - delta.length_squared()).max(0.);
        let cubed = influence * influence * influence;
        let projection = gradient.dot(delta);
        value += cubed * influence * projection;
        slope += cubed * (influence * gradient - 8. * projection * delta);
    }
    [GAIN * value, GAIN * slope.x, GAIN * slope.y]
}
