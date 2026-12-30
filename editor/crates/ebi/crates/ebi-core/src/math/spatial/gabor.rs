//! Sparse Gabor convolution with a complex carrier. The two components
//! retain phase and amplitude even when the signed noise crosses zero.
use super::*;
use panko::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2, TAU};

pub(super) fn signature(_: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut inputs = texture::inputs();
    inputs.extend([
        ("dimensions", NUM, false),
        ("frequency", strands::field_type(NUM), false),
        ("anisotropy", strands::field_type(NUM), false),
        ("angle", strands::field_type(Type::angle()), false),
        ("direction", strands::field_type(Type::vec(NUM, 3)), false),
    ]);
    (
        inputs,
        Type::record(["values", "phases", "intensities"].map(|key| (key, Type::list(NUM)))),
    )
}

const IMPULSES: usize = 8;

#[derive(Clone, Copy)]
enum Axis {
    Fixed(Vec3),
    Plane(f32),
    Sphere(f32, f32),
}

impl Axis {
    fn plane(angle: f32, spread: f32) -> Self {
        if spread == 0. {
            Self::Fixed(Vec2::from_angle(angle).extend(0.))
        } else {
            Self::Plane(angle)
        }
    }

    fn spatial(direction: Vec3, spread: f32) -> Self {
        let v = direction.normalize_or_zero();
        if spread == 0. {
            return Self::Fixed(v);
        }
        // Resolve the otherwise undefined azimuth at the poles to zero.
        let azimuth = if v.y == 0. {
            0.
        } else {
            v.y.signum() * (v.x / Vec2::new(v.x, v.y).length()).clamp(-1., 1.).acos()
        };
        Self::Sphere(v.z.clamp(-1., 1.).acos(), azimuth)
    }

    fn wave(self, spread: f32, seed: &[f32]) -> Vec3 {
        match self {
            Self::Fixed(v) => v,
            Self::Plane(angle) => {
                Vec2::from_angle(angle + (texture::random(seed) - 0.5) * PI * spread).extend(0.)
            }
            Self::Sphere(polar, azimuth) => {
                let [u, v] = texture::random2(seed);
                let (r, z) = (polar + u * PI * spread).sin_cos();
                (Vec2::from_angle(azimuth + v * PI * spread) * r).extend(z)
            }
        }
    }
}

fn sample<const D: usize>(p: Vec3, frequency: f32, spread: f32, axis: Axis) -> [f64; 3] {
    let home = p.floor();
    let local = p - home;
    let mut sum = Vec2::ZERO;
    let layers = if D == 3 { 1 } else { 0 };
    let frequency = frequency.max(0.001);
    // Only neighboring cells can have a center inside the unit support.
    for z in -layers..=layers {
        for y in -1..=1 {
            for x in -1..=1 {
                let offset = Vec3::new(x as f32, y as f32, z as f32);
                let cell = home + offset;
                let sample = local - offset;
                // Reject the entire cell before hashing any impulse centers.
                if (sample - sample.clamp(Vec3::ZERO, Vec3::ONE)).length_squared() >= 1. {
                    continue;
                }
                let mut seed = [cell.x, cell.y, cell.z, 0.];
                let mut contribution = Vec2::ZERO;
                for i in 0..IMPULSES {
                    // The last lane selects independent direction, center and sign streams.
                    let stream = (i * 3) as f32;
                    seed[D] = stream + 1.;
                    let center = if D == 2 {
                        let [x, y] = texture::random2(&seed[..3]);
                        Vec3::new(x, y, 0.)
                    } else {
                        Vec3::from_array(texture::random3(&seed))
                    };
                    let delta = sample - center;
                    let distance = delta.length_squared();
                    if distance >= 1. {
                        continue;
                    }
                    let envelope = PI * distance;
                    let window = (-envelope).exp() * (0.5 + 0.5 * envelope.cos());
                    seed[D] = stream;
                    let wave = axis.wave(spread, &seed[..=D]) * frequency;
                    let phase = TAU * delta.dot(wave);
                    seed[D] = stream + 2.;
                    let weight = if texture::random(&seed[..=D]) < 0.5 {
                        -window
                    } else {
                        window
                    };
                    contribution += Vec2::from_angle(phase) * weight;
                }
                sum += contribution;
            }
        }
    }
    // The squared Gaussian integrates to 2^(-D/2). Each extra axis
    // reduces variance by sqrt(2); the planar variance is one at eight impulses.
    let norm = 6. * (if D == 2 { 1. } else { 1. / SQRT_2 }).sqrt();
    [
        f64::from(0.5 + 0.5 * (sum.y / norm)),
        f64::from((sum.y.atan2(sum.x) + PI) / TAU),
        f64::from(sum.length() / norm),
    ]
}

pub(super) fn evaluate(
    _: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let dim = a.usize_in("dimensions", 2, 3, 3)?;
    let n = a.list("points")?.len();
    let unused = if dim == 2 { "direction" } else { "angle" };
    if a.opt(unused).is_some() {
        return Err(format!("{unused} is unavailable in {dim}D mode"));
    }
    reserve(NativeCost {
        work: n * IMPULSES * if dim == 2 { 9 } else { 27 } * 16,
        bytes: n * size_of::<[f64; 8]>(),
        ..point_cost(n)
    })?;
    let positions = texture::points(&a, 5.)?;
    let frequencies = texture::field(&a, "frequency", n, 2.)?;
    let anisotropy = texture::field(&a, "anisotropy", n, 1.)?;
    let angle = strands::profile_field(a, (n, n), "angle", FRAC_PI_4, |v| {
        Ok(guides::scalar(v)?.to_radians() as f32)
    })?;
    let directions = if dim == 3 {
        texture::vectors(a, "direction", n, [SQRT_2, SQRT_2, 0.])?
    } else {
        Vec::new()
    };
    let mut columns = [(); 3].map(|_| Vec::with_capacity(n));
    for (i, [x, y, z]) in positions.into_iter().enumerate() {
        let spread = 1. - anisotropy[i].clamp(0., 1.);
        let values = if dim == 2 {
            sample::<2>(
                Vec3::new(x, y, 0.),
                frequencies[i],
                spread,
                Axis::plane(angle(i, i), spread),
            )
        } else {
            sample::<3>(
                Vec3::new(x, y, z),
                frequencies[i],
                spread,
                Axis::spatial(Vec3::from_array(directions[i]), spread),
            )
        };
        for (col, val) in columns.iter_mut().zip(values) {
            col.push(val);
        }
    }
    let [values, phases, intensities] = columns;
    Ok(Value::record([
        ("values", numbers(values, Unit::Number)?),
        ("phases", numbers(phases, Unit::Number)?),
        ("intensities", numbers(intensities, Unit::Number)?),
    ]))
}
