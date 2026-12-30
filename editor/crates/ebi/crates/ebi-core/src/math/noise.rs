//! Two-dimensional gradient noise with analytic derivatives.
use panko::{
    Vec2,
    math::noise::{GOLDEN_RATIO_32, MURMUR3_FIRST_MULTIPLIER, mix_bits},
};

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

fn hash_cell(x: u32, y: u32, channel: u32) -> u32 {
    // Channel stride from noise_bits.slang.
    mix_bits(
        x.wrapping_mul(GOLDEN_RATIO_32)
            ^ y.wrapping_mul(MURMUR3_FIRST_MULTIPLIER)
            ^ channel.wrapping_mul(0xc2b2_ae35),
    )
}

fn direction(x: u32, y: u32) -> Vec2 {
    let index = hash_cell(x, y, 0) >> 29;
    let sign = |mask| if index & mask == 0 { -1. } else { 1. };
    match index {
        0..=3 => Vec2::new(sign(1), sign(2)) * std::f32::consts::FRAC_1_SQRT_2,
        4 | 6 => Vec2::new(sign(2), 0.),
        _ => Vec2::new(0., sign(2)),
    }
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
        let influence = 0.5 - delta.length_squared();
        if influence <= 0. {
            continue;
        }
        let x = (cell.x as i32 as u32).wrapping_add(corner.x as u32);
        let y = (cell.y as i32 as u32).wrapping_add(corner.y as u32);
        let gradient = direction(x, y);
        let cubed = influence * influence * influence;
        let projection = gradient.dot(delta);
        value += cubed * influence * projection;
        slope += cubed * (influence * gradient - 8. * projection * delta);
    }
    [GAIN * value, GAIN * slope.x, GAIN * slope.y]
}

pub fn white(p: Vec2) -> [f32; 3] {
    let cell = p.floor();
    [0, 1, 2]
        .map(|k| (hash_cell(cell.x as i32 as u32, cell.y as i32 as u32, k) >> 8) as f32 / 16777216.)
}

// Examine the two surrounding rings. A cell outside them cannot supply F1 or F2.
fn impulses(p: Vec2) -> impl Iterator<Item = (Vec2, f32)> {
    let base = p.floor();
    (-2..=2).flat_map(move |y| {
        (-2..=2).map(move |x| {
            let cell = base + Vec2::new(x as f32, y as f32);
            let [u, v, h] = white(cell);
            (cell - p + Vec2::new(u, v), h)
        })
    })
}

pub fn voronoi(p: Vec2) -> [f32; 3] {
    let mut f = [f32::INFINITY; 3];
    for (delta, h) in impulses(p) {
        let d = delta.length_squared();
        if d < f[0] {
            f = [d, f[0], h];
        } else {
            f[1] = f[1].min(d);
        }
    }
    [f[0].sqrt(), f[1].sqrt(), f[2]]
}

pub fn gabor(p: Vec2) -> [f32; 3] {
    let mut sum = Vec2::ZERO;
    for (delta, h) in impulses(p) {
        let r = delta.length_squared();
        if r >= 4. {
            continue;
        }
        let phase = std::f32::consts::TAU * (delta.x * 2. + h);
        let (s, c) = phase.sin_cos();
        sum += Vec2::new(c, s) * (-std::f32::consts::PI * r).exp();
    }
    [sum.x, sum.y, sum.length()]
}
