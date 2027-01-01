//! Read polyline fields in spline order, without merging coincident controls.
use super::*;

/// The transport solver closes its frame on a repeated seam; fields have
/// one row per input point, even when two controls occupy the same position.
pub(super) fn frames(points: &[DVec3], cyclic: bool) -> Result<Vec<(DVec3, DVec3)>, String> {
    let mut result = curves::point_frames(points, cyclic && points.len() > 1)?;
    result.truncate(points.len());
    Ok(result)
}

// A collapsed spline still has a usable parameter ordered by control index.
// Blender uses the same convention across a set of zero-length splines.
pub(super) fn factors(distances: &[f64], length: f64) -> impl Iterator<Item = f64> + '_ {
    let last = distances.len().saturating_sub(1).max(1);
    distances.iter().enumerate().map(move |(i, d)| {
        if length > 0. {
            d / length
        } else {
            i as f64 / last as f64
        }
    })
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    n: usize,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let rows = a.list("curves")?;
    let m = rows.len();
    let default = if op == Op::SplineLength {
        "curve"
    } else {
        "point"
    };
    let by_curve = match a.str_or("domain", default)? {
        "curve" => true,
        "point" => false,
        _ => return Err("expected point or curve domain".into()),
    };
    let all = op == Op::CurvesInfo;
    // Single field reads avoid frame transport and the corresponding scratch space.
    let size = if by_curve { m } else { n };
    let (output, work, scratch) = match op {
        Op::CurvesInfo => (4 * n + 2 * m + 1, 48, 10),
        Op::InputTangent => (size, 24, 4),
        Op::EndpointSelection => (size, 2, 0),
        Op::CurveLength => (1, 8, 2),
        Op::SplineLength | Op::SplineParameter => (size, 10, 3),
        _ => unreachable!(),
    };
    reserve(NativeCost {
        bytes: n * scratch * size_of::<DVec3>() + m * size_of::<[usize; 6]>(),
        work: n * work + m * 8,
        ..point_cost(output)
    })?;
    let cyclic = topology::bool_field(a, "cyclic", m, false)?;
    let tilts = guides::column(a, "tilts", n)?;
    let counts = curves::control_counts(rows)?;
    let mut output = Vec::new();
    if all || op == Op::EndpointSelection {
        let sizes = |key| {
            strands::profile_field(a, (m, m), key, 1, |value| {
                elements::signed(value).map(|i| i.max(0) as usize)
            })
        };
        let start = sizes("start_size")?;
        let end = sizes("end_size")?;
        if by_curve {
            // Blender's endpoint field only selects individual controls.
            return Ok(topology::flags(std::iter::repeat_n(false, m)));
        }
        let endpoints = topology::flags(counts.iter().enumerate().flat_map(|(i, &count)| {
            let (head, tail) = (start(i, i), end(i, i));
            (0..count).map(move |j| j < head || count - j <= tail)
        }));
        if op == Op::EndpointSelection {
            return Ok(endpoints);
        }
        output.push(("endpoints", endpoints));
    }
    let mut total = 0.;
    let mut lengths = Vec::new();
    let mut offsets = Vec::new();
    let mut distances = Vec::new();
    let mut parameters = Vec::new();
    let mut tangents = Vec::new();
    let mut normals = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let points = curves::controls(row)?;
        if op == Op::InputTangent {
            let directions = curves::point_tangents(&points, cyclic[i]);
            if by_curve {
                // Averaging unit tangents preserves cancellation at reversals.
                tangents
                    .push((directions.into_iter().sum::<DVec3>() / counts[i] as f64).to_array());
            } else {
                tangents.extend(directions.into_iter().map(|v| v.to_array()));
            }
            continue;
        }
        let (arc, length) = curves::measure(&points, cyclic[i]);
        if all || op == Op::SplineLength {
            let repeat = if all || by_curve { 1 } else { counts[i] };
            lengths.extend(std::iter::repeat_n(length, repeat));
        }
        if all || op == Op::SplineParameter {
            offsets.push(total);
            if !by_curve {
                parameters.extend(factors(&arc, length));
                distances.extend(arc);
            }
        }
        total += length;
        if all {
            for (t, u) in curve_read::frames(&points, cyclic[i], tilts, tangents.len())? {
                tangents.push(t.to_array());
                normals.push(u.to_array());
            }
        }
    }
    if op == Op::InputTangent {
        return vector_list(&tangents, Unit::Number);
    }
    if op == Op::SplineLength {
        let sizes = if by_curve {
            topology::indices(counts)
        } else {
            topology::indices(counts.iter().flat_map(|&n| std::iter::repeat_n(n, n)))
        };
        return Ok(Value::record([
            ("lengths", numbers(lengths, Unit::Length)?),
            ("counts", sizes),
        ]));
    }
    if all || op == Op::CurveLength {
        let length = Value::length(super::super::from_visual_f64(total)?);
        if op == Op::CurveLength {
            return Ok(length);
        }
        output.push(("length", length));
    }
    if all || by_curve {
        let factors = numbers(factors(&offsets, total), Unit::Number)?;
        let distances = numbers(offsets, Unit::Length)?;
        if by_curve {
            // The index within each curve is zero at its start.
            return Ok(Value::record([
                ("factors", factors),
                ("distances", distances),
                ("indices", topology::indices(std::iter::repeat_n(0, m))),
            ]));
        }
        output.extend([("curve_factors", factors), ("curve_distances", distances)]);
    }
    let indices = topology::indices(counts.iter().flat_map(|&count| 0..count));
    output.extend([
        ("distances", numbers(distances, Unit::Length)?),
        ("factors", numbers(parameters, Unit::Number)?),
        ("indices", indices),
    ]);
    if all {
        let parents = topology::indices(
            counts
                .iter()
                .enumerate()
                .flat_map(|(i, &count)| std::iter::repeat_n(i, count)),
        );
        output.extend([
            ("lengths", numbers(lengths, Unit::Length)?),
            ("counts", topology::indices(counts)),
            ("cyclic", topology::flags(cyclic)),
            ("curve_indices", parents),
            ("tangents", vector_list(&tangents, Unit::Number)?),
            ("normals", vector_list(&normals, Unit::Number)?),
        ]);
    }
    Ok(Value::record(output))
}
