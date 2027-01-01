//! Scale selected islands in world space, counting each selected element once.
use super::{super::mesh_shader, *};

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    (
        vec![
            ("geometry", Type::Unknown, true),
            ("domain", Type::string_choices(["face", "edge"]), false),
            ("selection", selection_type(), false),
            ("scale", strands::field_type(NUM), false),
            ("centers", strands::field_type(Type::vec(LEN, 3)), false),
            ("axes", strands::field_type(Type::vec(NUM, 3)), false),
        ],
        Type::Unknown,
    )
}

#[derive(Clone, Default)]
struct Island {
    center: DVec3,
    axis: DVec3,
    scale: f64,
    count: usize,
}

fn scale<const N: usize>(
    a: Args<'_>,
    points: &mut [[f64; 3]],
    elements: &[[usize; N]],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<bool>, String> {
    let n = elements.len();
    let p = points.len();
    reserve(NativeCost {
        work: (n + p) * 32,
        bytes: p * (size_of::<Island>() + size_of::<Vec<usize>>() + 2 * size_of::<usize>())
            + n * (size_of::<[DVec3; 3]>() + 4 * (N - 1) * size_of::<usize>()),
        ..point_cost(p)
    })?;
    let mask = topology::mask(a, n)?;
    let scales = sockets::read(a, "scale", n, 1., sockets::Shape::Scalar, guides::scalar)?;
    let centers = a
        .opt("centers")
        .map(|_| {
            sockets::read(a, "centers", n, DVec3::ZERO, sockets::Shape::Tuple, |v| {
                read_vector(v, Unit::Length).map(DVec3::from_array)
            })
        })
        .transpose()?;
    let axes = a
        .opt("axes")
        .map(|_| sockets::directions(a, "axes", n, DVec3::X))
        .transpose()?;
    let selected = elements.iter().enumerate().filter(|(i, _)| mask[*i]);
    if selected.clone().all(|(i, _)| scales[i] == 1.) {
        return Ok(Vec::new());
    }

    // A shared vertex joins two selected faces even if they share no edge.
    let mut neighbors = vec![Vec::new(); p];
    for (_, vertices) in selected.clone() {
        for &v in &vertices[1..] {
            neighbors[vertices[0]].push(v);
            neighbors[v].push(vertices[0]);
        }
    }
    let (labels, count) = topology::components(&neighbors);
    drop(neighbors);
    let mut islands = vec![Island::default(); count];
    for (i, vertices) in selected {
        let group = &mut islands[labels[vertices[0]]];
        group.center += match &centers {
            Some(values) => values[i],
            None => {
                vertices
                    .iter()
                    .map(|&j| DVec3::from_array(points[j]))
                    .sum::<DVec3>()
                    / N as f64
            }
        };
        group.scale += scales[i];
        group.count += 1;
        if let Some(axes) = &axes {
            group.axis += axes[i];
        }
    }
    for group in &mut islands {
        if group.count != 0 {
            group.center /= group.count as f64;
            group.scale /= group.count as f64;
            if axes.is_some() {
                group.axis = group.axis.try_normalize().unwrap_or(DVec3::X);
            }
        }
    }
    let mut changed = vec![false; p];
    for (i, (point, label)) in points.iter_mut().zip(labels).enumerate() {
        let group = &islands[label];
        if group.count == 0 || group.scale == 1. {
            continue;
        }
        let position = DVec3::from_array(*point);
        let mut offset = position - group.center;
        if axes.is_some() {
            offset = group.axis * offset.dot(group.axis);
        }
        let updated = position + offset * (group.scale - 1.);
        changed[i] = updated != position;
        *point = updated.to_array();
    }
    Ok(changed)
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut out = elements::carrier(a)?;
    let g = Args::new(&out);
    let key = elements::source(|k| out.contains_key(k))?;
    let edges = match a.str_or("domain", "face")? {
        "face" => false,
        "edge" => true,
        _ => return Err("expected face or edge domain".into()),
    };
    let Some(input) = g.opt(key) else {
        context::validate(g, &mut reserve)?;
        scale::<2>(a, &mut [], &[], &mut reserve)?;
        return Ok(Value::Record(out));
    };
    let (mut mesh, graph, _) = context::mesh(g, edges, &mut reserve)?;
    let changed = if edges {
        scale(a, &mut mesh.points, &graph.unwrap().edges, &mut reserve)?
    } else {
        scale(a, &mut mesh.points, &mesh.faces, &mut reserve)?
    };
    if changed.contains(&true) {
        let mut fields = input.fields()?.clone();
        fields.insert("points".into(), vector_list(&mesh.points, Unit::Length)?);
        if key == "mesh" {
            // Mesh::read applies the model transform. Preserve authored normals
            // in world space outside the faces incident to a moved vertex.
            let src = Args::new(input.fields()?);
            fields.insert("model".into(), mesh_shader::model_value(&DMat4::IDENTITY)?);
            let original = src.list("normals")?;
            if !original.is_empty() {
                let n = mesh.points.len();
                if original.len() != n {
                    return Err("expected one normal per vertex".into());
                }
                reserve(NativeCost {
                    work: (n + mesh.faces.len()) * 6,
                    bytes: n * (2 * size_of::<DVec3>() + size_of::<bool>()),
                    ..point_cost(n)
                })?;
                let mut affected = vec![false; n];
                for face in &mesh.faces {
                    if face.iter().any(|&i| changed[i]) {
                        for &i in face {
                            affected[i] = true;
                        }
                    }
                }
                let mut normals = modeling::area_normals(&mesh);
                let model = mesh_shader::model(src.get("model"))?;
                let inverse = model.inverse().transpose();
                if inverse.is_finite() {
                    for (i, normal) in normals.iter_mut().enumerate() {
                        if !affected[i] {
                            *normal = geometry::transform_normal(
                                inverse,
                                read_vector(&original[i], Unit::Number)?,
                            );
                        }
                    }
                }
                fields.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
        }
        let value = Value::Record(fields);
        let optional = matches!(g.get(key), Some(Value::Some(_)));
        out.insert(
            key.into(),
            if optional { Value::some(value) } else { value },
        );
    }
    Ok(Value::Record(out))
}
