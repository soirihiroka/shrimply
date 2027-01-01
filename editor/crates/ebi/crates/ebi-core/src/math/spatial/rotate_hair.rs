//! Hair deformation in control space, with arc-length sampling on the guide.
use super::{
    strands::{field, field_type},
    *,
};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let curves = Type::list(points_type(3, Unit::Length));
    let mut params = vec![
        ("curves", curves.clone(), true),
        ("factor", field_type(NUM), false),
    ];
    if op == Op::RotateHair {
        params.extend([
            ("axis", Type::vec(NUM, 3), false),
            ("angle", field_type(Type::angle()), false),
            ("random_offset", field_type(Type::angle()), false),
            ("lock_ends", field_type(Type::Bool), false),
            ("axes", points_type(3, Unit::Number), false),
        ]);
    } else {
        params.extend([
            ("subdivision", NUM, false),
            ("variation_level", NUM, false),
            ("roll_length", field_type(LEN), false),
            ("roll_radius", field_type(LEN), false),
            ("roll_depth", field_type(LEN), false),
            ("roll_taper", field_type(NUM), false),
            ("retain_overall_shape", field_type(NUM), false),
            ("roll_direction", Type::vec(NUM, 3), false),
            ("random_orientation", field_type(NUM), false),
            ("preserve_length", field_type(Type::Bool), false),
            ("roll_directions", points_type(3, Unit::Number), false),
        ]);
    }
    params.extend([("seed", NUM, false), ("ids", Type::list(NUM), false)]);
    (params, curves)
}

// A nonzero variation level smooths the guide and switches its interpolation
// from polyline to Catmull-Rom. The same weights subdivide captured fields.
struct Span([usize; 4], [f64; 4]);

impl Span {
    fn sample<T>(&self, src: &[T]) -> T
    where
        T: Copy + std::ops::Mul<f64, Output = T> + std::iter::Sum,
    {
        self.0
            .into_iter()
            .zip(self.1)
            .map(|(i, w)| src[i] * w)
            .sum()
    }
}

fn spans(n: usize, steps: usize, smooth: bool) -> impl Iterator<Item = Span> {
    (0..=(n - 1) * steps).map(move |k| {
        let i = k / steps;
        let j = (i + 1).min(n - 1);
        let t = (k % steps) as f64 / steps as f64;
        if smooth && t != 0. {
            let (ids, weights) = splines::catmull(n, i, j, t, false);
            Span(ids, weights)
        } else {
            Span([i, j, i, j], [1. - t, t, 0., 0.])
        }
    })
}

const RESOLUTION: usize = 12;

fn evaluated(points: &[DVec3]) -> Vec<DVec3> {
    spans(points.len(), RESOLUTION, true)
        .map(|s| s.sample(points))
        .collect()
}

enum Deformation {
    Rotate {
        angles: Vec<f64>,
        variation: Vec<f64>,
        lock: Vec<bool>,
    },
    Roll(Roll),
}

struct Roll {
    length: Vec<f64>,
    radius: Vec<f64>,
    depth: Vec<f64>,
    taper: Vec<f64>,
    retain: Vec<f64>,
    orientation: Vec<f64>,
    preserve: Vec<bool>,
    variation: usize,
    steps: usize,
}

impl Roll {
    fn deform(
        &self,
        original: &[DVec3],
        offset: usize,
        directions: &[DVec3],
        factors: &[f64],
        random: f64,
    ) -> Result<Vec<DVec3>, String> {
        let n = original.len();
        let range = offset..offset + n;
        let smooth = self.variation > 0;
        let mut guide = original.to_vec();
        if smooth {
            let mut temp = guide.clone();
            for _ in 0..self.variation {
                for (v, window) in temp[1..n - 1].iter_mut().zip(guide.windows(3)) {
                    *v = (window[0] + window[1] + window[2]) / 3.;
                }
                std::mem::swap(&mut guide, &mut temp);
            }
        }
        let mut shape = Vec::new();
        // Preserve the original variation in the moving normal frame.
        let sampled;
        let path = if smooth {
            sampled = evaluated(&guide);
            sampled.as_slice()
        } else {
            &guide
        };
        let arc = curves::arc_lengths(path);
        let frames = curves::point_frames(path, false)?;
        if smooth {
            shape.extend(
                frames
                    .iter()
                    .step_by(RESOLUTION)
                    .enumerate()
                    .map(|(i, &(t, u))| {
                        let d = original[i] - guide[i];
                        DVec3::new(d.dot(u), d.dot(t.cross(u)), d.dot(t))
                    }),
            );
        }
        let length = range
            .clone()
            .map(|i| self.length[i] * factors[i])
            .sum::<f64>()
            / n as f64;
        let start = (arc[path.len() - 1] - length).max(0.);
        let (i, j, t) = guides::at_distance(&arc, start);
        let pivot = path[i].lerp(path[j], t);
        let axis = frames[i].0.lerp(frames[j].0, t).normalize_or_zero();
        let normal = frames[i].1.lerp(frames[j].1, t).normalize_or_zero();
        let weights = spans(n, self.steps, smooth).collect::<Vec<_>>();
        let mut result = weights.iter().map(|w| w.sample(&guide)).collect::<Vec<_>>();
        let count = result.len();
        let lengths = if smooth {
            curves::arc_lengths(&evaluated(&result))
                .into_iter()
                .step_by(RESOLUTION)
                .collect()
        } else {
            curves::arc_lengths(&result)
        };
        let total = lengths[count - 1];
        let avg = |field: &[f64]| {
            weights
                .iter()
                .map(|w| w.sample(&field[offset..]))
                .sum::<f64>()
                / count as f64
        };
        let radius = avg(&self.radius);
        let roll_start = (total
            - weights
                .iter()
                .map(|w| w.sample(&self.length[offset..]) * w.sample(&factors[offset..]))
                .sum::<f64>()
                / count as f64)
            .max(0.);
        let direction = weights
            .iter()
            .map(|w| w.sample(&directions[offset..]))
            .sum::<DVec3>();
        let side = if direction == DVec3::ZERO {
            normal
        } else {
            (direction - axis * direction.dot(axis)).normalize_or_zero()
        };
        let side = DQuat::from_axis_angle(
            axis.try_normalize().unwrap_or(DVec3::Z),
            TAU * random * avg(&self.orientation),
        ) * side;
        let binormal = axis.cross(side);
        let mut angle = 0.;
        let mut prev = result[0];
        for (k, (point, w)) in result.iter_mut().zip(&weights).enumerate() {
            let distance = lengths[k] - roll_start;
            let segment = prev.distance(*point);
            prev = *point;
            if distance <= 0. {
                continue;
            }
            let sample = |field: &[f64]| w.sample(&field[offset..]);
            let taper = sample(&self.taper).clamp(0., 1.);
            let r = radius * (1. - taper * distance / total);
            if r != 0. {
                angle += segment / r;
            }
            if sample(factors) <= 0. {
                continue;
            }
            let a = if taper == 0. && r != 0. {
                distance / r
            } else {
                angle
            };
            let (sin, cos) = a.sin_cos();
            *point = pivot.lerp(*point, sample(&self.retain).clamp(0., 1.))
                + axis * (r * sin)
                + side * (radius - r * cos)
                + binormal * (distance * sample(&self.depth) / TAU);
        }
        if smooth {
            let frames = curves::point_frames(&evaluated(&result), false)?
                .into_iter()
                .step_by(RESOLUTION);
            for ((point, w), (t, u)) in result.iter_mut().zip(&weights).zip(frames) {
                let d = w.sample(&shape);
                *point += u * d.x + t.cross(u) * d.y + t * d.z;
            }
        }
        let preserve = &self.preserve[range];
        if preserve.iter().any(|&v| v) {
            let reference = weights
                .iter()
                .map(|w| w.sample(original))
                .collect::<Vec<_>>();
            let selected = weights
                .iter()
                .map(|w| {
                    w.0.into_iter()
                        .zip(w.1)
                        .filter(|(i, _)| preserve[*i])
                        .map(|(_, x)| x)
                        .sum::<f64>()
                        >= 0.5
                })
                .collect::<Vec<_>>();
            restore::lengths(&reference, &mut result, false, &selected, &[]);
        }
        Ok(result)
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let curves = a.list("curves")?;
    let total = topology::curve_point_count(curves)?;
    let roll = op == Op::RollHair;
    let steps = if roll {
        1 << a.usize_in("subdivision", 0, 6, 1)?
    } else {
        1
    };
    let variation = if roll {
        a.usize_in("variation_level", 0, 100, 10)?
    } else {
        0
    };
    let output = (total - curves.len()) * steps + curves.len();
    if output > MAX_POINTS {
        return Err("subdivided hair exceeds the point budget".into());
    }
    let samples = if variation > 0 {
        output * RESOLUTION
    } else {
        output
    };
    reserve(NativeCost {
        work: total * variation * 4 + samples * 72,
        bytes: total * size_of::<[DVec3; 8]>() + samples * size_of::<[DVec3; 10]>(),
        ..point_cost(output + curves.len())
    })?;
    let counts = curves::control_counts(curves)?;
    let seed = a
        .opt("seed")
        .map(elements::signed)
        .transpose()?
        .unwrap_or(0);
    let hash = elements::seed_hash(seed, if roll { -615487 } else { -87614 });
    let ids = guides::column(a, "ids", curves.len())?;
    let (one, many) = if roll {
        ("roll_direction", "roll_directions")
    } else {
        ("axis", "axes")
    };
    let vector = |v: &Value| read_vector(v, Unit::Number).map(DVec3::from_array);
    let direction = a.opt(one).map(vector).transpose()?;
    if direction.is_some() && a.opt(many).is_some() {
        return Err(format!("choose {one} or {many}"));
    }
    let directions = field(a, many, &counts, direction.unwrap_or_default(), vector)?;
    let numeric = |name: &str, default: f64, min: f64, max: f64| {
        field(a, name, &counts, default, |v| {
            let x = guides::scalar(v)?;
            if !(min..=max).contains(&x) {
                return Err(format!("invalid {name}"));
            }
            Ok(x)
        })
    };
    let ratio = |name: &str, default| numeric(name, default, 0., 1.);
    let factor = ratio("factor", 1.)?;
    let settings = if roll {
        Deformation::Roll(Roll {
            length: numeric("roll_length", 0.1, 0., f64::MAX)?,
            radius: numeric("roll_radius", 0.05, 0., f64::MAX)?,
            depth: field(a, "roll_depth", &counts, 0., guides::scalar)?,
            taper: ratio("roll_taper", 0.)?,
            retain: ratio("retain_overall_shape", 0.)?,
            orientation: ratio("random_orientation", 0.5)?,
            preserve: field(a, "preserve_length", &counts, false, Value::boolean)?,
            variation,
            steps,
        })
    } else {
        Deformation::Rotate {
            angles: field(a, "angle", &counts, 0., guides::scalar)?,
            variation: numeric("random_offset", 20., 0., f64::MAX)?,
            lock: field(a, "lock_ends", &counts, false, Value::boolean)?,
        }
    };
    let mut result = Vec::with_capacity(curves.len());
    let mut offset = 0;
    let mut root_index = 0;
    for (i, curve) in curves.iter().enumerate() {
        let points = curves::controls(curve)?;
        let n = points.len();
        let id = ids.map_or(Ok(root_index), |values| elements::signed(&values[i]))?;
        let random = f64::from(elements::hash_pair(hash, id) as u32 as f32 / u32::MAX as f32) - 0.5;
        let row = match &settings {
            _ if n == 1 => curve.clone(),
            Deformation::Roll(roll) => {
                let rolled = roll.deform(&points, offset, &directions, &factor, random)?;
                let values = rolled
                    .into_iter()
                    .map(|point| numbers(point.to_array(), Unit::Length))
                    .collect::<Result<crate::List, _>>()?;
                Value::List(values)
            }
            Deformation::Rotate {
                angles,
                variation,
                lock,
            } => {
                let Value::List(mut row) = curve.clone() else {
                    unreachable!()
                };
                let root = points[0];
                let locked = lock[offset..offset + n].iter().all(|&b| b);
                let through = points[n - 1] - root;
                let tangent = points
                    .iter()
                    .skip(1)
                    .find_map(|&p| (p - root).try_normalize())
                    .unwrap_or(DVec3::Z);
                // Leave the root, pinned tip and zero-factor controls exact.
                let end = n - usize::from(locked);
                for (j, &p) in points[..end].iter().enumerate().skip(1) {
                    let k = offset + j;
                    let angle = factor[k] * (angles[k] + variation[k] * random).to_radians();
                    if angle == 0. {
                        continue;
                    }
                    let axis = if locked { through } else { directions[k] };
                    let rotation =
                        DQuat::from_axis_angle(axis.try_normalize().unwrap_or(tangent), angle);
                    row.values[j] =
                        numbers((root + rotation * (p - root)).to_array(), Unit::Length)?;
                }
                Value::List(row)
            }
        };
        // The roll graph reads the default ID after subdivision.
        root_index += row.list()?.len() as i32;
        offset += n;
        result.push(row);
    }
    Ok(Value::List(crate::List::typed(
        points_type(3, Unit::Length),
        result,
    )))
}
