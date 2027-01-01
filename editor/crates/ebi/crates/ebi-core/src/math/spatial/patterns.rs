//! Geometry Nodes texture fields sampled in linear light.
use super::*;
use panko::{Vec3, Vec4};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut args = texture::inputs();
    match op {
        Op::GradientTexture => args.push((
            "mode",
            Type::string_choices([
                "linear",
                "quadratic",
                "easing",
                "diagonal",
                "radial",
                "spherical",
                "quadratic_sphere",
            ]),
            false,
        )),
        Op::MagicTexture => args.extend([
            ("depth", NUM, false),
            ("distortion", strands::field_type(NUM), false),
        ]),
        Op::CheckerTexture | Op::BrickTexture => {
            args.extend(["color1", "color2"].map(|k| (k, strands::field_type(Type::Color), false)));
            if op == Op::BrickTexture {
                args.push(("mortar", strands::field_type(Type::Color), false));
                args.extend(
                    [
                        "mortar_size",
                        "mortar_smooth",
                        "bias",
                        "brick_width",
                        "row_height",
                    ]
                    .map(|k| (k, strands::field_type(NUM), false)),
                );
                args.extend(
                    ["offset", "offset_frequency", "squash", "squash_frequency"]
                        .map(|k| (k, NUM, false)),
                );
            }
        }
        _ => unreachable!(),
    }
    (
        args,
        Type::record([
            ("factors", Type::list(NUM)),
            ("colors", Type::list(Type::Color)),
            ("rgb", points_type(3, Unit::Number)),
        ]),
    )
}

// A row and column address a brick independently of scale, offset and squash.
// Wrap each step to the 32-bit polynomial used for the GN brick tint.
fn tint(row: i32, column: i32) -> f32 {
    use std::num::Wrapping;
    let address = ((row as u32) << 16) | (column as u32 & 0xffff);
    let k = address.wrapping_add(1013) & 0x7fff_ffff;
    let n = Wrapping(k ^ (k >> 13));
    let polynomial = n * (n * n * Wrapping(60493) + Wrapping(19990303)) + Wrapping(1376312589);
    (polynomial.0 & 0x7fff_ffff) as f32 / 2147483648.
}

// Each depth changes just one channel. Retain the previous channels as
// phase inputs, including at zero depth where distortion only sets gain.
fn magic([a, b, c]: [f32; 3], depth: usize, d: f32) -> Vec3 {
    let gain = if depth == 0 { 1. } else { d };
    let mut x = ((a + b + c) * 5.).sin() * gain;
    let mut y = ((a - b + c) * 5.).cos() * gain;
    let mut z = -((a + b - c) * 5.).cos() * gain;
    for step in 0..depth {
        match step {
            0 => y = -(x - y + z).cos() * d,
            1 => x = (x - y - z).cos() * d,
            2 => z = -(x + y + z).sin() * d,
            3 => x = -(x - y + z).cos() * d,
            4 => y = (x - y - z).sin() * d,
            5 => y = -(x - y - z).cos() * d,
            6 => x = (x + y + z).cos() * d,
            7 => z = (x + y - z).sin() * d,
            8 => x = -(x + y - z).cos() * d,
            9 => y = -(x - y + z).sin() * d,
            _ => unreachable!(),
        }
    }
    let divisor = if d == 0. { 1. } else { 2. * d };
    Vec3::splat(0.5) - Vec3::new(x, y, z) / divisor
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = a.list("points")?.len();
    let brick = op == Op::BrickTexture;
    reserve(NativeCost {
        work: n * if op == Op::MagicTexture { 128 } else { 64 },
        bytes: n
            * (2 * size_of::<Vec3>()
                + size_of::<f32>()
                + if brick {
                    3 * size_of::<Vec4>() + 5 * size_of::<f32>()
                } else if op == Op::CheckerTexture {
                    2 * size_of::<Vec4>()
                } else {
                    size_of::<f32>()
                }),
        output_bytes: n * 6 * size_of::<Value>(),
    })?;
    let points = texture::points(&a, if op == Op::GradientTexture { 1. } else { 5. })?;
    let mut factors = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n);
    let mut rgb = Vec::with_capacity(n);
    let mut push = |factor: f32, rgba: Vec4| -> Result<(), String> {
        factors.push(Value::scalar(super::super::from_visual_f64(f64::from(
            factor,
        ))?));
        colors.push(texture::rgba(rgba.to_array())?);
        rgb.push(rgba.truncate().to_array());
        Ok(())
    };
    let field = |name, default| texture::field(&a, name, n, default);
    match op {
        Op::GradientTexture => {
            let mode = a.str_or("mode", "linear")?;
            let sample: fn([f32; 3]) -> f32 = match mode {
                "linear" => |p| p[0],
                "quadratic" => |p| p[0].max(0.).powi(2),
                "easing" => |p| texture::smooth(p[0]),
                "diagonal" => |[x, y, _]| (x + y) * 0.5,
                "radial" => |[x, y, _]| y.atan2(x) / std::f32::consts::TAU + 0.5,
                "spherical" | "quadratic_sphere" => |p| 0.999999 - Vec3::from_array(p).length(),
                _ => return Err("unknown texture gradient mode".into()),
            };
            let squared = mode == "quadratic_sphere";
            for p in points {
                let s = sample(p).clamp(0., 1.);
                let v = if squared { s * s } else { s };
                push(v, Vec4::new(v, v, v, 1.))?;
            }
        }
        Op::MagicTexture => {
            let depth = a.usize_in("depth", 0, 10, 2)?;
            for (p, d) in points.into_iter().zip(field("distortion", 1.)?) {
                let c = magic(p, depth, d);
                push((c.x + c.y + c.z) / 3., c.extend(1.))?;
            }
        }
        Op::CheckerTexture | Op::BrickTexture => {
            let color = |name, v| {
                strands::profile_field(a, (n, n), name, Vec4::new(v, v, v, 1.), |c| {
                    Ok(Vec4::from_array(
                        attributes::Kind::Color.channels(c)?.map(|x| x as f32),
                    ))
                })
            };
            let first = color("color1", 0.8)?;
            let second = color("color2", 0.2)?;
            if brick {
                let mortar = color("mortar", 0.)?;
                let size = field("mortar_size", 0.02)?;
                let fade = field("mortar_smooth", 0.1)?;
                let bias = field("bias", 0.)?;
                let width = field("brick_width", 0.5)?;
                let height = field("row_height", 0.25)?;
                let shift = a.f64_in("offset", 0., 1., 0.5)? as f32;
                let offset_every = a.usize_in("offset_frequency", 1, 99, 2)? as i32;
                let squash = a.f64_in("squash", 0., 99., 1.)? as f32;
                let squash_every = a.usize_in("squash_frequency", 1, 99, 2)? as i32;
                // A collapsed cell has no repeats on that axis. Its signed
                // edge distance still distinguishes the seam from the mortar.
                let cell = |x: f32, step: f32| {
                    if step == 0. {
                        0
                    } else {
                        (x / step).floor() as i32
                    }
                };
                for (i, [x, y, _]) in points.into_iter().enumerate() {
                    let h = height[i];
                    let row = cell(y, h);
                    let w = if row % squash_every == 0 {
                        width[i] * squash
                    } else {
                        width[i]
                    };
                    let x = if row % offset_every == 0 {
                        x + w * shift
                    } else {
                        x
                    };
                    let col = cell(x, w);
                    let u = x - col as f32 * w;
                    let v = y - row as f32 * h;
                    let edge = u.min(w - u).min(v.min(h - v));
                    let f = if edge >= size[i] {
                        0.
                    } else if fade[i] <= 0. || size[i] <= 0. {
                        1.
                    } else {
                        texture::smooth((1. - edge / size[i]) / fade[i])
                    };
                    let t = (tint(row, col) + bias[i]).clamp(0., 1.);
                    let c = first(i, i).lerp(second(i, i), t);
                    push(f, c.lerp(mortar(i, i), f))?;
                }
            } else {
                for (i, p) in points.into_iter().enumerate() {
                    // Nudge before flooring to make boundary ownership stable.
                    let [x, y, z] = p.map(|x| ((x + 1.0e-6) * 0.999999).floor() as i32);
                    let odd = (x ^ y ^ z) & 1 != 0;
                    push(
                        if odd { 1. } else { 0. },
                        if odd { first(i, i) } else { second(i, i) },
                    )?;
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(Value::record([
        ("factors", Value::List(crate::List::typed(NUM, factors))),
        (
            "colors",
            Value::List(crate::List::typed(Type::Color, colors)),
        ),
        ("rgb", texture::rgb(&rgb)?),
    ]))
}
