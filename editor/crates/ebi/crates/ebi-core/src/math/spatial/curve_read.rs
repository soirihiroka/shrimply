//! Curve field inputs read a single geometry carrier without resampling controls.
use super::*;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    if matches!(
        op,
        Op::CurveTopology | Op::CurveOfPoint | Op::OffsetPoint | Op::PointsOfCurve
    ) {
        let mut params = vec![("curves", Type::list(points_type(3, Unit::Length)), false)];
        let field = strands::field_type(NUM);
        if op != Op::CurveTopology {
            params.push(("indices", field.clone(), false));
        }
        if matches!(op, Op::CurveTopology | Op::OffsetPoint) {
            params.push(("cyclic", selection_type(), false));
        }
        let names: &[&str] = match op {
            Op::CurveTopology => &["curves", "offsets", "counts", "starts", "next", "previous"],
            Op::CurveOfPoint => &["curves", "offsets"],
            Op::PointsOfCurve => {
                params.extend([
                    ("sort_indices", field.clone(), false),
                    ("weights", field, false),
                ]);
                &["indices", "totals"]
            }
            Op::OffsetPoint => {
                params.push(("offsets", field, false));
                &["indices", "valid"]
            }
            _ => unreachable!(),
        };
        params.push(("geometry", Type::Unknown, false));
        return (
            params,
            Type::record(
                names
                    .iter()
                    .map(|&k| (k, Type::list(if k == "valid" { Type::Bool } else { NUM }))),
            ),
        );
    }
    let all = op == Op::CurvesInfo;
    let mut params = if all {
        vec![
            ("curves", Type::list(points_type(3, Unit::Length)), false),
            ("cyclic", selection_type(), false),
        ]
    } else {
        vec![("geometry", Type::Unknown, true)]
    };
    if matches!(op, Op::CurvesInfo | Op::EndpointSelection) {
        let sizes = strands::field_type(NUM);
        params.extend([
            ("start_size", sizes.clone(), false),
            ("end_size", sizes, false),
        ]);
    }
    if all {
        params.push(("geometry", Type::Unknown, false));
    } else if op != Op::CurveLength {
        params.push(("domain", Type::string_choices(["point", "curve"]), false));
    }
    let lengths = [("lengths", Type::list(LEN)), ("counts", Type::list(NUM))];
    let parameters = [
        ("distances", Type::list(LEN)),
        ("factors", Type::list(NUM)),
        ("indices", Type::list(NUM)),
    ];
    let directions = points_type(3, Unit::Number);
    let flags = Type::list(Type::Bool);
    let ty = match op {
        Op::InputTangent => directions,
        Op::CurveLength => LEN,
        Op::SplineLength => Type::record(lengths),
        Op::EndpointSelection => flags,
        Op::SplineParameter => Type::record(parameters),
        Op::CurvesInfo => Type::record(lengths.into_iter().chain(parameters).chain([
            ("length", LEN),
            ("cyclic", flags.clone()),
            ("curve_distances", Type::list(LEN)),
            ("curve_factors", Type::list(NUM)),
            ("curve_indices", Type::list(NUM)),
            ("tangents", directions.clone()),
            ("normals", directions),
            ("endpoints", flags),
        ])),
        _ => unreachable!(),
    };
    (params, ty)
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if args.contains_key("curves") && !args.contains_key("geometry") {
        if op == Op::OffsetPoint && !args.contains_key("offsets") {
            return Err("expected offsets".into());
        }
        return Ok(result);
    }
    if args.contains_key("curves") || !args.contains_key("geometry") {
        return Err("supply exactly one of curves or geometry".into());
    }
    let g = elements::carrier_types(args)?;
    if !g.contains_key("curves") {
        return Err("expected curve geometry".into());
    }
    if args.contains_key("cyclic") && g.contains_key("cyclic") {
        return Err("geometry already provides cyclic".into());
    }
    Ok(result)
}

pub(super) fn frames(
    points: &[DVec3],
    cyclic: bool,
    tilts: Option<&crate::Values>,
    offset: usize,
) -> Result<Vec<(DVec3, DVec3)>, String> {
    let mut frames = curve_info::frames(points, cyclic)?;
    if let Some(values) = tilts {
        for (i, (t, normal)) in frames.iter_mut().enumerate() {
            let angle = guides::scalar(&values[offset + i])?.to_radians();
            *normal = DQuat::from_axis_angle(*t, angle) * *normal;
        }
    }
    Ok(frames)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut g;
    let (args, n) = if a.get("geometry").is_some() {
        g = elements::carrier(a)?;
        let [n, _] = context::validate(Args::new(&g), &mut reserve)?;
        for key in ["domain", "cyclic", "start_size", "end_size"] {
            if let Some(v) = a.get(key) {
                g.insert(key.into(), v.clone());
            }
        }
        (Args::new(&g), n)
    } else {
        let curves = a.list("curves")?;
        reserve(NativeCost {
            work: curves.len(),
            ..point_cost(0)
        })?;
        (a, topology::curve_point_count(curves)?)
    };
    if matches!(
        op,
        Op::CurveTopology | Op::CurveOfPoint | Op::OffsetPoint | Op::PointsOfCurve
    ) {
        return guides::curve_topology(op, a, args, n, reserve);
    }
    curve_info::evaluate(op, args, n, reserve)
}
