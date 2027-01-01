//! A batch retains one prototype. Its first transform is the ordinary mesh model.
use super::{super::mesh_shader, *};

// Mesh batches store the first placement separately. Strand batches
// store all matrices together and share their analytic profiles.
pub(super) struct Batch<'a> {
    pub(super) object: &'a Value,
    first: Option<&'a Value>,
    matrices: &'a crate::Values,
    colors: Option<&'a crate::Values>,
}

impl<'a> Batch<'a> {
    pub(super) fn read(object: &'a Value) -> Result<Self, String> {
        let a = Args::new(object.fields()?);
        let (first, matrices, colors) = if a.opt("profiles").is_some() {
            (None, a.list("matrices")?, a.opt_list("colors")?)
        } else {
            if !matches!(a.str("kind")?, "mesh" | "model") {
                return Err("instances require a mesh or model batch".into());
            }
            (
                Some(a.req("model")?),
                a.list("instance_models")?,
                a.opt_list("instance_colors")?,
            )
        };
        let batch = Self {
            object,
            first,
            matrices,
            colors: colors.filter(|v| !v.is_empty()),
        };
        if batch.len() > MAX_POINTS {
            return Err("too many instance placements".into());
        }
        if batch.colors.is_some_and(|v| v.len() != batch.len()) {
            return Err("mismatched instance colors".into());
        }
        Ok(batch)
    }

    pub(super) fn len(&self) -> usize {
        self.matrices.len() + usize::from(self.first.is_some())
    }

    pub(super) fn is_strands(&self) -> bool {
        self.first.is_none()
    }

    pub(super) fn matrix(&self, i: usize) -> &'a Value {
        match self.first {
            Some(first) if i == 0 => first,
            Some(_) => &self.matrices[i - 1],
            None => &self.matrices[i],
        }
    }

    pub(super) fn models(&self) -> impl Iterator<Item = Result<DMat4, String>> + '_ {
        (0..self.len()).map(|i| mesh_shader::model(Some(self.matrix(i))))
    }

    pub(super) fn replace(&self, matrices: Value, colors: Option<Value>) -> Result<Value, String> {
        let mut fields = self.object.fields()?.clone();
        if self.is_strands() {
            fields.insert("matrices".into(), matrices);
        } else {
            let Value::List(mut all) = matrices else {
                unreachable!()
            };
            let first = all.values.pop_front().ok_or("empty mesh placement batch")?;
            fields.insert("model".into(), first);
            fields.insert("instance_models".into(), Value::List(all));
        }
        if let Some(colors) = colors {
            let name = if self.is_strands() {
                "colors"
            } else {
                "instance_colors"
            };
            fields.insert(name.into(), colors);
        }
        Ok(Value::Record(fields))
    }

    pub(super) fn color(&self, i: usize) -> Option<&'a Value> {
        self.colors.and_then(|v| v.get(i))
    }
}

pub(super) fn batches<'a>(
    object: &'a Value,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(Vec<Batch<'a>>, usize), String> {
    let count = match object {
        Value::List(rows) => rows.len(),
        _ => 1,
    };
    if count > MAX_POINTS {
        return Err("too many instance batches".into());
    }
    reserve(NativeCost {
        work: count,
        bytes: count * size_of::<Batch>(),
        output_bytes: 0,
    })?;
    let rows = match object {
        Value::List(rows) => rows
            .iter()
            .map(Batch::read)
            .collect::<Result<Vec<_>, _>>()?,
        _ => vec![Batch::read(object)?],
    };
    let mut total = 0;
    for row in &rows {
        if row.is_strands() != rows[0].is_strands() {
            return Err("use separate lists for strand and mesh instances".into());
        }
        total += row.len();
        if total > MAX_POINTS {
            return Err("too many instance placements".into());
        }
    }
    Ok((rows, total))
}

pub(super) fn tint(value: &Value) -> Result<Value, String> {
    if value.color()?.srgba()?[3] != 1. {
        return Err("instance tints must be opaque".into());
    }
    Ok(value.clone())
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mesh = Series::ty();
    let strands = if matches!(op, Op::InstancePoints | Op::InstanceInfo) {
        Type::union_of([StrandInstances::ty(true), StrandInstances::ty(false)])
    } else {
        StrandInstances::ty(true)
    };
    let object = Type::union_of([
        mesh.clone(),
        strands.clone(),
        Type::list(mesh),
        Type::list(strands),
    ]);
    let mut params = vec![("object", object.clone(), false)];
    let positions = points_type(3, Unit::Length);
    let rotations = points_type(3, Unit::Angle);
    let scales = points_type(3, Unit::Number);
    let matrices = instance_matrices_type();
    let colors = Type::list(Type::Color);
    let xyz = Type::vec(LEN, 3);
    let mask = ("selection", selection_type(), false);
    let local = ("local", selection_type(), false);
    let euler = ("rotation_order", Type::String, false);
    match op {
        Op::InstancePoints => {
            params.extend([
                mask,
                ("positions", positions.clone(), false),
                ("radius", LEN, false),
                ("radii", Type::list(LEN), false),
                ("fields", Type::Unknown, false),
            ]);
            params.push(("geometry", Type::Unknown, false));
            return (
                params,
                Type::record([
                    ("points", positions),
                    ("radii", Type::list(LEN)),
                    ("indices", Type::list(NUM)),
                    ("batch_indices", Type::list(NUM)),
                    ("matrices", matrices),
                    ("colors", colors),
                ]),
            );
        }
        Op::InstanceInfo => {
            params.push(euler);
            params.push(("geometry", Type::Unknown, false));
            return (
                params,
                Type::record([
                    ("points", positions),
                    ("rotations", rotations),
                    ("scales", scales),
                    ("matrices", matrices),
                ]),
            );
        }
        Op::SetInstances => params.extend([
            ("matrices", matrices, true),
            ("colors", colors, false),
            mask,
        ]),
        Op::EditInstances => params.extend([
            ("translations", positions, false),
            ("rotations", rotations, false),
            ("scales", scales, false),
            mask,
            local,
            ("colors", colors, false),
            euler,
        ]),
        Op::RandomInstances => params.extend([
            ("translation", xyz, false),
            ("rotation", Type::vec(Type::angle(), 3), false),
            ("scale_range", Type::vec(NUM, 2), false),
            mask,
            ("seed", NUM, false),
            euler,
        ]),
        Op::TranslateInstances => params.extend([
            ("translations", positions, false),
            mask,
            local,
            ("translation", xyz, false),
        ]),
        Op::RotateInstances => params.extend([
            ("rotations", rotations, false),
            ("pivots", positions, false),
            mask,
            local,
            ("rotation", Type::vec(Type::angle(), 3), false),
            ("pivot", xyz, false),
        ]),
        Op::ScaleInstances => params.extend([
            ("scales", Type::union_of([scales, Type::list(NUM)]), false),
            ("centers", positions, false),
            mask,
            local,
            ("scale", Type::union_of([NUM, Type::vec(NUM, 3)]), false),
            ("center", xyz, false),
        ]),
        _ => unreachable!(),
    }
    params.push(("geometry", Type::Unknown, false));
    (params, object)
}

// Ebi angle vectors always contain [X, Y, Z]. A fixed-axis sequence
// applies its first rotation on the right of the quaternion product.
pub(super) type Order = (EulerRot, [usize; 3]);
const LEGACY: Order = (EulerRot::XYZ, [0, 1, 2]);

pub(super) fn order(a: Args<'_>) -> Result<Order, String> {
    rotation_order(a.str_or("rotation_order", "ZYX")?)
}

pub(super) fn rotation_order(name: &str) -> Result<Order, String> {
    match name {
        "ZYX" => Ok(LEGACY),
        "ZXY" => Ok((EulerRot::YXZ, [1, 0, 2])),
        "YZX" => Ok((EulerRot::XZY, [0, 2, 1])),
        "YXZ" => Ok((EulerRot::ZXY, [2, 0, 1])),
        "XZY" => Ok((EulerRot::YZX, [1, 2, 0])),
        "XYZ" => Ok((EulerRot::ZYX, [2, 1, 0])),
        _ => Err("rotation_order must be a permutation of XYZ".into()),
    }
}

pub(super) fn rotation(angles: [f64; 3]) -> DQuat {
    from_angles(LEGACY, angles)
}

pub(super) fn from_angles((order, indices): Order, angles: [f64; 3]) -> DQuat {
    let [a, b, c] = indices.map(|i| angles[i].to_radians());
    DQuat::from_euler(order, a, b, c)
}

pub(super) fn to_angles((order, indices): Order, q: DQuat) -> [f64; 3] {
    let (a, b, c) = q.to_euler(order);
    let mut angles = [0.; 3];
    for (i, angle) in indices.into_iter().zip([a, b, c]) {
        angles[i] = angle.to_degrees();
    }
    angles
}

pub(super) fn decompose(m: &DMat4) -> Result<(DVec3, DQuat, DVec3), String> {
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.truncate().try_normalize());
    let [Some(x), Some(y), Some(z)] = [x, y, z] else {
        return Err("cannot decompose singular transform".into());
    };
    if x.dot(y).abs().max(y.dot(z).abs()).max(z.dot(x).abs()) > 1e-6 {
        return Err("cannot separate shear into rotation and scale".into());
    }
    Ok(m.to_scale_rotation_translation())
}

fn info(models: &[DMat4], order: Order) -> Result<Value, String> {
    let mut points = Vec::new();
    let mut scales = Vec::new();
    let mut rotations = Vec::new();
    for m in models {
        let (s, r, p) = decompose(m)?;
        points.push(p.to_array());
        scales.push(s.to_array());
        rotations.push(to_angles(order, r));
    }
    Ok(Value::record([
        ("points", vector_list(&points, Unit::Length)?),
        ("scales", vector_list(&scales, Unit::Number)?),
        ("rotations", vector_list(&rotations, Unit::Angle)?),
        ("matrices", mesh_shader::models_value(models)?),
    ]))
}

fn matrix_mode(a: Args<'_>) -> Result<bool, String> {
    let matrices = a.opt("matrices").is_some();
    if matrices == a.opt("points").is_some() {
        return Err("expected exactly one of points or matrices".into());
    }
    if matrices
        && ["normals", "rotations", "scales", "rotation_order"]
            .iter()
            .any(|key| a.opt(key).is_some())
    {
        return Err("normals, rotations, rotation_order and scales require points".into());
    }
    Ok(matrices)
}

pub(super) fn pick(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let prototypes = a.list("prototypes")?;
    let indices = a.list("indices")?;
    if prototypes.is_empty() || prototypes.len() > MAX_POINTS || indices.len() > MAX_POINTS {
        return Err(format!(
            "expected 1 to {MAX_POINTS} prototypes and at most {MAX_POINTS} indices"
        ));
    }
    matrix_mode(a)?;
    order(a)?;
    let mut fields = Vec::new();
    for name in [
        "points",
        "normals",
        "rotations",
        "scales",
        "matrices",
        "colors",
    ] {
        if let Some(values) = a.opt(name) {
            if values.list()?.len() != indices.len() {
                return Err(format!("expected one {name} value per index"));
            }
            fields.push((name, values));
        }
    }
    reserve(NativeCost {
        work: prototypes.len() + indices.len() * (fields.len() + 1),
        bytes: prototypes.len() * size_of::<Vec<usize>>()
            + indices.len()
                * (size_of::<usize>() + size_of::<bool>() + fields.len() * size_of::<Value>()),
        output_bytes: prototypes.len().min(indices.len()) * size_of::<Value>(),
    })?;
    let mut groups = vec![Vec::new(); prototypes.len()];
    for (i, active) in topology::mask(a, indices.len())?.into_iter().enumerate() {
        if active {
            let index = crate::math::slice::integer(indices[i].number()?)
                .ok_or("expected an integer prototype index")?;
            groups[index.rem_euclid(prototypes.len() as i128) as usize].push(i);
        }
    }
    let strands = matches!(op, Op::PickStrandInstances | Op::PickStrandInfo);
    let info = matches!(op, Op::PickInfo | Op::PickStrandInfo);
    let mut picked = Vec::new();
    let mut slots = Vec::new();
    let mut offsets = Vec::new();
    let (batch, key) = if strands {
        (Op::StrandInstances, "profiles")
    } else {
        (Op::Instances, "object")
    };
    let mut remaining = MAX_POINTS;
    let mut controls = MAX_POINTS;
    let mut result = Vec::new();
    for (slot, (prototype, rows)) in prototypes.iter().zip(groups).enumerate() {
        if rows.is_empty() {
            continue;
        }
        let copies = if strands {
            let profiles = prototype.list()?;
            reserve(NativeCost {
                work: profiles.len(),
                bytes: 0,
                output_bytes: 0,
            })?;
            for profile in profiles {
                let radii = Args::new(profile.fields()?).list("radii")?;
                controls = controls
                    .checked_sub(radii.len())
                    .ok_or("too many strand controls across picked prototypes")?;
            }
            1
        } else {
            Batch::read(prototype)?.len()
        };
        remaining = remaining
            .checked_sub(rows.len().saturating_mul(copies))
            .ok_or("too many placements across picked prototypes")?;
        if info {
            let mut cost = point_cost(rows.len() * copies);
            cost.bytes = (MAX_POINTS - remaining) * size_of::<[usize; 3]>();
            reserve(cost)?;
            for &i in &rows {
                picked.extend(std::iter::repeat_n(i, copies));
                slots.extend(std::iter::repeat_n(slot, copies));
                offsets.extend(0..copies);
            }
        }
        // Gather only the selected point fields. Nested vectors, profiles and meshes stay shared.
        let mut args = OrdMap::new();
        args.insert(key.into(), prototype.clone());
        if let Some(order) = a.opt("rotation_order") {
            args.insert("rotation_order".into(), order.clone());
        }
        for &(name, values) in &fields {
            args.insert(
                name.into(),
                elements::gather(values, indices.len(), rows.iter().copied())?,
            );
        }
        result.push(evaluate(batch, Args::new(&args), &mut reserve)?);
    }
    let ty = if strands {
        StrandInstances::ty(true)
    } else {
        Series::ty()
    };
    let batches = Value::List(crate::List::typed(ty, result));
    if !info {
        return Ok(batches);
    }
    let mut output = vec![
        ("batches", batches),
        ("prototype_indices", topology::indices(slots)),
        ("copy_indices", topology::indices(offsets)),
    ];
    propagate::gather(&mut output, a, indices.len(), picked, &mut reserve)?;
    Ok(Value::record(output))
}

pub(super) fn prototype_bounds(
    object: &Value,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(DVec3, DVec3), String> {
    let source = Args::new(object.fields()?);
    if source.str("kind")? == "model" {
        let series = Series::read(object)?;
        points::bounds(
            &series
                .model_instance
                .ok_or("missing model")?
                .local_bounds_corners(),
        )
    } else {
        if source.opt("vertex_shader").is_some() || source.opt("generator").is_some() {
            return Err("cannot bound GPU-generated or deformed vertices".into());
        }
        let vertices = source.req("points")?;
        reserve(point_cost(vertices.list()?.len()))?;
        points::bounds(&read_points(vertices, Unit::Length)?)
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let strands = op == Op::StrandInstances;
    let matrices = matches!(op, Op::StrandInstances | Op::Instances) && matrix_mode(a)?;
    let batch = a.opt("object").map(Batch::read).transpose()?;
    if op == Op::Prototype {
        let mut fields = a.req("object")?.fields()?.clone();
        fields.insert("model".into(), mesh_shader::model_value(&DMat4::IDENTITY)?);
        fields.insert("instance_models".into(), mesh_shader::models_value(&[])?);
        fields.insert(
            "instance_colors".into(),
            Value::List(crate::List::typed(Type::Color, Vec::new())),
        );
        return Ok(Value::Record(fields));
    }
    let count = if op == Op::Array {
        a.usize_in("count", 1, MAX_POINTS, 0)?
    } else if op == Op::InstanceBounds {
        1
    } else if matrices {
        a.list("matrices")?.len()
    } else {
        a.list("points")?.len()
    };
    let copies = batch.as_ref().map_or(1, Batch::len);
    let total = count.saturating_mul(copies);
    if !(1..=MAX_POINTS).contains(&total) {
        return Err(format!("expected 1 to {MAX_POINTS} placements"));
    }
    reserve(point_cost(total * 5))?;
    let bases = if let Some(batch) = &batch {
        batch.models().collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    if op == Op::InstanceBounds {
        let (lo, hi) = prototype_bounds(a.req("object")?, &mut reserve)?;
        let half = (hi - lo) * 0.5;
        let center = (lo + hi) * 0.5;
        let mut min = Vec::with_capacity(total);
        let mut max = Vec::with_capacity(total);
        for m in bases {
            let c = m.transform_point3(center);
            let radius =
                (m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z)
                    .truncate();
            min.push((c - radius).to_array());
            max.push((c + radius).to_array());
        }
        return Ok(Value::record([
            ("min", vector_list(&min, Unit::Length)?),
            ("max", vector_list(&max, Unit::Length)?),
        ]));
    }
    let order = order(a)?;
    let field = |name| guides::column(a, name, count);
    let tints = field("colors")?;
    let mut colors = Vec::new();
    if tints.is_some() || batch.as_ref().is_some_and(|b| b.colors.is_some()) {
        colors.reserve(total);
        for i in 0..count {
            for j in 0..copies {
                let source = tints
                    .map(|t| &t[i])
                    .or_else(|| batch.as_ref()?.color(j))
                    .unwrap();
                colors.push(tint(source)?);
            }
        }
    }
    let rotations = field("rotations")?;
    let scales = field("scales")?;
    let angles = |i: usize| {
        rotations.map_or(Ok(DQuat::IDENTITY), |values| {
            read_vector(&values[i], Unit::Angle).map(|v| from_angles(order, v))
        })
    };
    // Explicit strand transforms can retain the immutable input after validation.
    let shared = a.opt("matrices").filter(|_| strands);
    let mut result = Vec::with_capacity(if shared.is_some() { 0 } else { total });
    let mut place = |transform: DMat4| {
        if !strands {
            result.extend(bases.iter().map(|&base| transform * base));
        } else if shared.is_none() {
            result.push(transform);
        }
    };
    if let Some(matrices) = a.opt_list("matrices")? {
        for row in matrices {
            place(invertible(row)?);
        }
    } else {
        let normals = field("normals")?;
        let positions = field("points")?;
        let offset = a
            .get("offset")
            .map(|v| read_vector(v, Unit::Length))
            .transpose()?
            .map(DVec3::from_array)
            .unwrap_or_default();
        for i in 0..count {
            let p = positions.map_or(Ok(offset * i as f64), |v| {
                read_vector(&v[i], Unit::Length).map(DVec3::from_array)
            })?;
            let scale = scale_vec3(scales.map(|values| &values[i]), "instance")?;
            let mut r = angles(i)?;
            if let Some(n) = normals {
                let direction = DVec3::from_array(read_vector(&n[i], Unit::Number)?)
                    .try_normalize()
                    .ok_or("zero instance normal")?;
                r = DQuat::from_rotation_arc(DVec3::Z, direction) * r;
            }
            place(DMat4::from_scale_rotation_translation(scale, r, p));
        }
    }
    if strands {
        let matrices = match shared {
            Some(values) => values.clone(),
            None => mesh_shader::models_value(&result)?,
        };
        return Ok(Value::record([
            ("profiles", a.req("profiles")?.clone()),
            ("matrices", matrices),
            (
                "colors",
                Value::List(crate::List::typed(Type::Color, colors)),
            ),
        ]));
    }
    batch.unwrap().replace(
        mesh_shader::models_value(&result)?,
        (!colors.is_empty()).then(|| Value::List(crate::List::typed(Type::Color, colors))),
    )
}

fn invertible(row: &Value) -> Result<DMat4, String> {
    let m = mesh_shader::model(Some(row))?;
    if !m
        .inverse()
        .to_affine_rows()
        .iter()
        .flatten()
        .all(|v| v.is_finite())
    {
        return Err("instance matrices must be invertible".into());
    }
    Ok(m)
}

// Local rotate uses the signed axes of the incoming basis. Euler triples
// representing the same rigid orientation can rotate a shear differently.
// Choose the shorter XYZ decomposition, with a fixed roll at gimbal lock.
fn local_rotation(base: DMat4, rotation: DQuat) -> Result<DQuat, String> {
    let m = DMat4::from_quat(rotation);
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis];
    let cy = x.x.hypot(x.y);
    let solution = |sign: f64| {
        DVec3::new(
            (sign * y.z).atan2(sign * z.z),
            (-x.z).atan2(sign * cy),
            (sign * x.y).atan2(sign * x.x),
        )
    };
    let angles = if cy < 1e-6 {
        DVec3::new((-z.y).atan2(y.y), (-x.z).atan2(cy), 0.)
    } else {
        let a = solution(1.);
        let b = solution(-1.);
        if a.abs().dot(DVec3::ONE) <= b.abs().dot(DVec3::ONE) {
            a
        } else {
            b
        }
    };
    let mut r = DQuat::IDENTITY;
    for (axis, angle) in [base.x_axis, base.y_axis, base.z_axis]
        .into_iter()
        .zip(angles.to_array())
    {
        let unit = axis
            .truncate()
            .try_normalize()
            .ok_or("zero local rotation axis")?;
        r = DQuat::from_axis_angle(unit, angle) * r;
    }
    Ok(r)
}

pub(super) fn edit(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let object = a.req("object")?;
    let (batches, mut n) = batches(object, &mut reserve)?;
    let list = matches!(object, Value::List(_));
    // Preserve the original single-prototype resize operation. A selection
    // or multiple batches fixes the domain of every supplied column.
    if op == Op::SetInstances && !list && a.opt("selection").is_none() {
        n = a.list("matrices")?.len();
        if !(1..=MAX_POINTS).contains(&n) {
            return Err(format!("expected 1 to {MAX_POINTS} placements"));
        }
    }
    let mut cost = point_cost(n * 8 + batches.len());
    cost.bytes = n * size_of::<[DMat4; 2]>();
    reserve(cost)?;
    let order = order(a)?;
    if op == Op::InstanceInfo {
        let models = batches
            .iter()
            .flat_map(Batch::models)
            .collect::<Result<Vec<_>, _>>()?;
        return info(&models, order);
    }
    let selected = topology::mask(a, n)?;
    let edits = (op == Op::SetPosition)
        .then(|| topology::position_edits(a, n, &selected))
        .transpose()?;
    let local = topology::bool_field(
        a,
        "local",
        n,
        !matches!(op, Op::EditInstances | Op::RandomInstances),
    )?;
    let column = |one, many| {
        let shared = a.opt(one);
        let rows = guides::column(a, many, n)?;
        if shared.is_some() && rows.is_some() {
            return Err(format!("choose {one} or {many}"));
        }
        Ok(move |i: usize| rows.map(|v| &v[i]).or(shared))
    };
    let translations = column("translation", "translations")?;
    let rotations = column("rotation", "rotations")?;
    let scales = column("scale", "scales")?;
    let centers = if op == Op::RotateInstances {
        column("pivot", "pivots")?
    } else {
        column("center", "centers")?
    };
    let matrices = guides::column(a, "matrices", n)?;
    let tints = guides::column(a, "colors", n)?;
    let vector = |v: Option<&Value>, unit| {
        v.map(|v| read_vector::<3>(v, unit))
            .transpose()
            .map(|v| DVec3::from_array(v.unwrap_or_default()))
    };
    let [lo, hi] = a
        .opt("scale_range")
        .map(|v| read_vector(v, Unit::Number))
        .transpose()?
        .unwrap_or([1.; 2]);
    if lo <= 0. || hi < lo {
        return Err("expected a positive ordered scale range".into());
    }
    let mut random = scatter::random_stream(a)?;
    let mut offset = 0;
    let mut result = Vec::with_capacity(batches.len());
    for batch in &batches {
        let count = if list { batch.len() } else { n };
        if let Some(edits) = &edits {
            let mut rows = Vec::with_capacity(count);
            for j in 0..count {
                let original = batch.matrix(j);
                mesh_shader::model(Some(original))?;
                let Value::List(mut columns) = original.clone() else {
                    unreachable!()
                };
                let (position, delta) = edits(offset + j);
                columns.values[3] =
                    topology::position_value(&columns[3], position, delta, Unit::Number)?;
                rows.push(Value::List(columns));
            }
            let changed = Value::List(crate::List::typed(Type::vec(Type::vec(NUM, 3), 4), rows));
            result.push(batch.replace(changed, None)?);
            offset += count;
            continue;
        }
        let mut models = Vec::with_capacity(count);
        let mut colors = Vec::new();
        for j in 0..count {
            let i = offset + j;
            if tints.is_some() || batch.colors.is_some() {
                let color = if selected[i]
                    && let Some(t) = tints
                {
                    tint(&t[i])?
                } else if let Some(v) = batch.color(j) {
                    tint(v)?
                } else if batch.colors.is_some() {
                    return Err("provide new colors when changing tinted batch size".into());
                } else {
                    Value::Color(crate::Color::parse("white")?)
                };
                colors.push(color);
            }
            if !selected[i] {
                continue;
            }
            if let Some(values) = matrices {
                invertible(&values[i])?;
                continue;
            }
            let base = mesh_shader::model(Some(batch.matrix(j)))?;
            let mut t = vector(translations(i), Unit::Length)?;
            let mut angles = vector(rotations(i), Unit::Angle)?.to_array();
            let mut scale = if op == Op::ScaleInstances {
                let s = match scales(i) {
                    Some(v @ Value::List(_)) => DVec3::from_array(read_vector(v, Unit::Number)?),
                    Some(v) => DVec3::splat(super::super::to_f64(v.number()?.value)?),
                    None => DVec3::ONE,
                };
                if !s.is_finite() || s.to_array().contains(&0.) {
                    return Err("instance scales must be finite and nonzero".into());
                }
                s
            } else {
                scale_vec3(scales(i), "instance")?
            };
            if op == Op::RandomInstances {
                scale = DVec3::splat(lo + random() * (hi - lo));
                let mut vary = |v: f64| v * (random() * 2. - 1.);
                angles = angles.map(&mut vary);
                t = DVec3::from_array(t.to_array().map(vary));
            }
            let mut pivot = vector(centers(i), Unit::Length)?;
            let mut r = if op == Op::RotateInstances {
                from_angles((EulerRot::ZYX, [2, 1, 0]), angles)
            } else {
                from_angles(order, angles)
            };
            let mut right = local[i];
            if right && op == Op::RotateInstances {
                pivot = base.transform_point3(pivot);
                r = local_rotation(base, r)?;
                right = false;
            }
            let mut change = DMat4::from_scale_rotation_translation(scale, r, t);
            // Apply the transform to the offset from the pivot. Subtracting
            // two rotated world positions can move a root at the pivot.
            let updated = if right {
                change.w_axis += (pivot - r * (scale * pivot)).extend(0.);
                base * change
            } else {
                let mut result = change * base;
                let origin = base.w_axis.truncate();
                if matches!(op, Op::EditInstances | Op::RandomInstances) {
                    pivot = origin;
                }
                result.w_axis = (pivot + r * (scale * (origin - pivot)) + t).extend(1.);
                result
            };
            models.push(updated);
        }
        // Only calculated transforms need conversion. Explicit matrices and
        // masked rows retain their exact Ebi coordinates and shared storage.
        let mut changed = mesh_shader::models_value(&models)?;
        if models.len() != count {
            let mut it = changed.list()?.iter();
            let rows = (0..count)
                .map(|j| {
                    let i = offset + j;
                    if !selected[i] {
                        batch.matrix(j)
                    } else if let Some(values) = matrices {
                        &values[i]
                    } else {
                        it.next().unwrap()
                    }
                })
                .cloned()
                .collect();
            changed = Value::List(crate::List::typed(Type::vec(Type::vec(NUM, 3), 4), rows));
        }
        let colors =
            (!colors.is_empty()).then(|| Value::List(crate::List::typed(Type::Color, colors)));
        result.push(batch.replace(changed, colors)?);
        offset += count;
    }
    if let Value::List(items) = object {
        let Some(first) = batches.first() else {
            return Ok(Value::List(items.clone()));
        };
        let ty = if first.is_strands() {
            StrandInstances::ty(true)
        } else {
            Series::ty()
        };
        Ok(Value::List(crate::List::typed(ty, result)))
    } else {
        Ok(result.pop().unwrap())
    }
}
