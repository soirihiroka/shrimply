//! Point-domain texture coordinates and deterministic feature samples.
use super::*;

pub(super) fn inputs() -> Vec<(&'static str, Type, bool)> {
    vec![
        (
            "points",
            Type::union_of([points_type(3, Unit::Number), points_type(3, Unit::Length)]),
            true,
        ),
        ("scale", strands::field_type(NUM), false),
    ]
}

pub(super) fn dimension_inputs() -> Vec<(&'static str, Type, bool)> {
    let mut inputs = inputs();
    inputs.extend([
        ("dimensions", NUM, false),
        ("w", strands::field_type(NUM), false),
    ]);
    inputs
}

pub(super) fn field(a: &Args<'_>, name: &str, n: usize, default: f32) -> Result<Vec<f32>, String> {
    if n > MAX_POINTS {
        return Err(format!("texture fields support up to {MAX_POINTS} rows"));
    }
    sockets::read(*a, name, n, default, sockets::Shape::Scalar, |v| {
        let x = v.number()?;
        let f = super::super::to_f64(x.value)? as f32;
        if x.unit != Unit::Number || !f.is_finite() {
            return Err(format!("{name} requires finite numbers"));
        }
        Ok(f)
    })
}

pub(super) fn vectors(
    a: Args<'_>,
    name: &str,
    n: usize,
    default: [f32; 3],
) -> Result<Vec<[f32; 3]>, String> {
    sockets::xyz(a, name, n, default, Unit::Number, 1.)
}

fn scaled<const N: usize>(a: &Args<'_>, scales: &[f32]) -> Result<Vec<[f32; N]>, String> {
    let points = a.list("points")?;
    if points.len() > MAX_POINTS || scales.len() != points.len() {
        return Err(format!(
            "expected at most {MAX_POINTS} points with matching scales"
        ));
    }
    points
        .iter()
        .zip(scales)
        .map(|(point, &scale)| {
            let (v, unit) = point.fixed_vector::<3>()?;
            let mut p = [0.; N];
            for (out, x) in p.iter_mut().zip(v) {
                *out = x as f32 * scale;
            }
            if !matches!(unit, Unit::Length | Unit::Number) || p.iter().any(|x| !x.is_finite()) {
                return Err("expected finite texture coordinates in numbers or lengths".into());
            }
            Ok(p)
        })
        .collect()
}

pub(super) fn points(a: &Args<'_>, default_scale: f32) -> Result<Vec<[f32; 3]>, String> {
    scaled(
        a,
        &field(a, "scale", a.list("points")?.len(), default_scale)?,
    )
}

pub(super) fn coords(
    a: &Args<'_>,
    scales: &[f32],
    dimensions: usize,
) -> Result<Vec<[f32; 4]>, String> {
    let mut positions = scaled(a, scales)?;
    if dimensions == 1 || dimensions == 4 || a.get("w").is_some() {
        let w = field(a, "w", scales.len(), 0.)?;
        for ((p, x), &scale) in positions.iter_mut().zip(w).zip(scales) {
            p[3] = x * scale;
            if !p[3].is_finite() {
                return Err("non-finite texture W".into());
            }
            if dimensions == 1 {
                p[0] = p[3];
            }
        }
    }
    Ok(positions)
}

pub(super) fn rgba(channels: [f32; 4]) -> Result<Value, String> {
    attributes::Kind::Color.value(channels.map(f64::from))
}

pub(super) fn color([r, g, b]: [f32; 3]) -> Result<Value, String> {
    rgba([r, g, b, 1.])
}

// Jenkins lookup3, with the same length-dependent seed for IDs and coordinates.
pub(super) fn hash(words: &[u32]) -> u32 {
    debug_assert!((1..=4).contains(&words.len()));
    let mut state = [0xdead_beefu32 + 4 * words.len() as u32 + 13; 3];
    for (v, &word) in state.iter_mut().zip(words) {
        *v = v.wrapping_add(word);
    }
    if words.len() == 4 {
        for (step, shift) in [4, 6, 8, 16, 19, 4].into_iter().enumerate() {
            let i = step % 3;
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            state[i] = state[i].wrapping_sub(state[k]) ^ state[k].rotate_left(shift);
            state[k] = state[k].wrapping_add(state[j]);
        }
        state[0] = state[0].wrapping_add(words[3]);
    }
    for (step, shift) in [14, 11, 25, 16, 4, 14, 24].into_iter().enumerate() {
        let previous = state[(step + 1) % 3];
        let dest = &mut state[(step + 2) % 3];
        *dest = (*dest ^ previous).wrapping_sub(previous.rotate_left(shift));
    }
    state[2]
}

pub(super) fn float_hash(v: &[f32]) -> u32 {
    let mut bits = [0; 4];
    for (out, x) in bits.iter_mut().zip(v) {
        *out = x.to_bits();
    }
    hash(&bits[..v.len()])
}

pub(super) fn random(v: &[f32]) -> f32 {
    float_hash(v) as f32 / u32::MAX as f32
}

pub(super) fn random2(v: &[f32]) -> [f32; 2] {
    let second = match *v {
        [x, y] => random(&[x, y, 1.]),
        [x, y, z] => random(&[z, x, y]),
        [x, y, z, w] => random(&[z, x, w, y]),
        _ => unreachable!(),
    };
    [random(v), second]
}

pub(super) fn random3(v: &[f32]) -> [f32; 3] {
    if let [x, y, z, w] = *v {
        let [r, g] = random2(v);
        return [r, g, random(&[w, z, y, x])];
    }
    let mut input = [0.; 4];
    input[..v.len()].copy_from_slice(v);
    let mut channel = |i: f32| {
        input[v.len()] = i;
        random(&input[..=v.len()])
    };
    [random(v), channel(1.), channel(2.)]
}

pub(super) fn rgb(v: &[[f32; 3]]) -> Result<Value, String> {
    let values = v
        .iter()
        .map(|p| numbers(p.map(f64::from), Unit::Number))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(crate::List::typed(Type::vec(NUM, 3), values)))
}

pub(super) fn white_signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    (
        dimension_inputs(),
        Type::record([
            ("values", Type::list(NUM)),
            ("rgb", points_type(3, Unit::Number)),
            ("colors", Type::list(Type::Color)),
        ]),
    )
}

pub(super) fn white(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = a.list("points")?.len();
    let dimensions = a.usize_in("dimensions", 1, 4, 3)?;
    reserve(NativeCost {
        work: n * 128,
        bytes: n * 48,
        ..point_cost(2 * n)
    })?;
    let scales = field(&a, "scale", n, 1.)?;
    let samples = coords(&a, &scales, dimensions)?
        .into_iter()
        .map(|v| random3(&v[..dimensions]))
        .collect::<Vec<_>>();
    let colors = samples
        .iter()
        .copied()
        .map(color)
        .collect::<Result<crate::List, _>>()?;
    Ok(Value::record([
        (
            "values",
            numbers(samples.iter().map(|p| f64::from(p[0])), Unit::Number)?,
        ),
        ("colors", Value::List(colors)),
        ("rgb", rgb(&samples)?),
    ]))
}

pub(super) fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Color sockets share a scene-linear representation until the final conversion
// to an Ebi Color. Retain the numeric channels for subsequent HDR operations.
pub(super) fn color_type() -> Type {
    Type::union_of([Type::Color, Type::vec(NUM, 3), Type::vec(NUM, 4)].map(strands::field_type))
}

pub(super) fn color_field(
    a: Args<'_>,
    key: &str,
    n: usize,
    default: [f32; 4],
) -> Result<Vec<[f32; 4]>, String> {
    if n > MAX_POINTS {
        return Err(format!("expected at most {MAX_POINTS} colors"));
    }
    let read = |v: &Value| {
        let row = if matches!(v, Value::Color(_)) {
            attributes::Kind::Color.channels(v)?
        } else if v.list()?.len() == 3 {
            let [r, g, b] = read_vector(v, Unit::Number)?;
            [r, g, b, 1.]
        } else {
            read_vector(v, Unit::Number)?
        }
        .map(|x| x as f32);
        if !row.iter().all(|x| x.is_finite()) {
            return Err(format!("{key} requires finite channels"));
        }
        Ok(row)
    };
    sockets::read(a, key, n, default, sockets::Shape::Tuple, read)
}

pub(super) fn color_outputs() -> Type {
    Type::record([
        ("colors", Type::list(Type::Color)),
        ("rgba", points_type(4, Unit::Number)),
    ])
}

pub(super) fn color_result(samples: &[[f32; 4]]) -> Result<Value, String> {
    let rows = || samples.iter().map(|v| v.map(f64::from));
    Ok(Value::record([
        ("rgba", attributes::Kind::Vector(4).encode(rows())?),
        ("colors", attributes::Kind::Color.encode(rows())?),
    ]))
}
