//! Restore segment lengths or redistribute controls along polyline strands.
use super::*;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let curves = Type::list(points_type(3, Unit::Length));
    let mut inputs = vec![
        ("curves", curves.clone(), true),
        ("cyclic", selection_type(), false),
        ("factor", strands::field_type(NUM), false),
    ];
    if op == Op::RestoreLengths {
        inputs.extend([
            ("selection", selection_type(), false),
            ("reference_positions", points_type(3, Unit::Length), false),
            ("rest_positions", points_type(3, Unit::Length), false),
            ("pin_at_parameter", strands::field_type(NUM), false),
        ]);
    } else {
        inputs.push(("feature_awareness", selection_type(), false));
    }
    (inputs, curves)
}

/// Accumulate along the original directions before writing selected controls.
/// Empty masks and factors mean the whole strand at full strength.
pub(super) fn lengths(
    reference: &[DVec3],
    deformed: &mut [DVec3],
    cyclic: bool,
    selection: &[bool],
    factor: &[f64],
) {
    // Avoid accumulating large opposite steps on an unchanged strand.
    // A cyclic root with partial influence still contributes its closing edge.
    if deformed.is_empty()
        || (!cyclic || factor.first().is_none_or(|&x| x >= 1.)) && reference == deformed
    {
        return;
    }
    let mut position = deformed[0];
    let mut previous = if cyclic {
        deformed[deformed.len() - 1]
    } else {
        position
    };
    for (i, point) in deformed.iter_mut().enumerate() {
        let step = *point - previous;
        previous = *point;
        let blend = factor.get(i).copied().unwrap_or(1.).clamp(0., 1.);
        // The reference has no incoming length at the root even on a loop.
        let rest = reference[i].distance(reference[i.saturating_sub(1)]);
        let actual = step.length();
        position += if actual == rest || blend == 0. {
            step
        } else {
            step.normalize_or_zero() * ((1. - blend) * actual + blend * rest)
        };
        if blend > 0. && (selection.is_empty() || selection[i]) {
            *point = position;
        }
    }
}

fn distances(points: &[DVec3], cyclic: bool) -> Vec<f64> {
    let (mut arc, length) = curves::measure(points, cyclic);
    if cyclic {
        arc.push(length);
    }
    arc
}

fn redistribute(
    points: &[DVec3],
    result: &mut [DVec3],
    cyclic: bool,
    factor: &[f64],
    features: &[bool],
) -> Result<(), String> {
    let n = points.len();
    if n < 3 {
        return Ok(());
    }
    let arc = distances(points, cyclic);
    let length = *arc.last().unwrap();
    let mut blurred = Vec::new();
    if features.contains(&true) {
        // Keep both ends fixed while smoothing the distance field. Using
        // the incoming direction to weight diffusion preserves sharp turns.
        let tangents = curves::point_tangents(points, false);
        blurred.extend(arc[..n].iter().map(|&d| [d, 0., 0., 0.]));
        let mut edges = Vec::with_capacity(n - 1);
        topology::curve_edges(&mut edges, 0, n, false);
        topology::weighted_blur(&mut blurred, &edges, 10, None, vec![true; n], false, |i| {
            if i == 0 || i == n - 1 {
                return Ok(0.);
            }
            let incoming = (points[i] - points[i - 1]).normalize_or_zero();
            let x = tangents[i].dot(incoming).abs().min(1.);
            Ok(x * x * (3. - 2. * x))
        })?;
    }
    for i in 1..n - 1 {
        if factor[i] <= 0. {
            continue;
        }
        let target = if features[i] {
            blurred[i][0]
        } else {
            length * i as f64 / (n - 1) as f64
        };
        let at = arc[i] + factor[i].min(1.) * (target - arc[i]);
        let (l, r, t) = guides::at_distance(&arc, at);
        result[i] = points[l % n].lerp(points[r % n], t);
    }
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let curves = a.list("curves")?;
    let total = topology::curve_point_count(curves)?;
    reserve(NativeCost {
        work: total * if op == Op::Redistribute { 128 } else { 40 },
        bytes: total * size_of::<[DVec3; 12]>(),
        ..point_cost(total + curves.len())
    })?;
    let counts = curves::control_counts(curves)?;
    let cyclic = topology::bool_field(a, "cyclic", curves.len(), false)?;
    let factor = strands::field(a, "factor", &counts, 1., guides::scalar)?;
    let restore = op == Op::RestoreLengths;
    let mask = if restore {
        strands::field(a, "selection", &counts, true, Value::boolean)?
    } else {
        strands::field(a, "feature_awareness", &counts, false, Value::boolean)?
    };
    let mut reference = None;
    for name in ["reference_positions", "rest_positions"] {
        if guides::column(a, name, total)?.is_some() && reference.is_none() {
            reference = Some(curves::controls(a.opt(name).unwrap())?);
        }
    }
    let pins = if restore {
        strands::field(a, "pin_at_parameter", &counts, 0., guides::scalar)?
    } else {
        Vec::new()
    };
    let ranges = counts.iter().scan(0, |at, &n| {
        let start = *at;
        *at += n;
        Some(start..*at)
    });
    // The asset tests its pin mask in the curve domain before performing
    // the offset on selected points. A partial mask alone cannot enable it.
    let pin = reference.is_some()
        && ranges
            .clone()
            .any(|r| mask[r.clone()].iter().all(|&b| b) && pins[r].iter().sum::<f64>() != 0.);
    let mut rows = Vec::with_capacity(curves.len());
    for ((curve, r), closed) in curves.iter().zip(ranges).zip(cyclic) {
        let points = curves::controls(curve)?;
        let mut changed = points.clone();
        let selected = &mask[r.clone()];
        let factors = &factor[r.clone()];
        if restore {
            let rest = reference
                .as_ref()
                .map_or(points.as_slice(), |v| &v[r.clone()]);
            lengths(rest, &mut changed, closed, selected, factors);
            if pin {
                let parameters = &pins[r];
                let n = parameters.len();
                let parameter = (parameters.iter().sum::<f64>() / n as f64).clamp(0., 1.);
                let arc = distances(&changed, closed);
                let (l, r, t) = guides::at_distance(&arc, parameter * arc.last().unwrap());
                let offset = |i: usize| rest[i % n] - changed[i % n];
                let delta = offset(l).lerp(offset(r), t);
                for i in 0..n {
                    if selected[i] && parameters[i] != 0. {
                        changed[i] += delta;
                    }
                }
            }
        } else {
            redistribute(&points, &mut changed, closed, factors, selected)?;
        }
        rows.push(curves::changed_controls(curve, &points, &changed)?);
    }
    Ok(Value::List(crate::List::typed(
        points_type(3, Unit::Length),
        rows,
    )))
}
