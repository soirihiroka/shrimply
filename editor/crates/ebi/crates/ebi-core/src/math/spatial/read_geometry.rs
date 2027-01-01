//! Position and normal fields in scene coordinates, preserving each domain's row order.
use super::{super::mesh_shader, *};
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut args = vec![
        ("geometry", Type::Unknown, true),
        ("domain", Type::string_choices(context::DOMAINS), false),
    ];
    let unit = if op == Op::InputNormal {
        args.push(("true_normal", Type::Bool, false));
        Unit::Number
    } else {
        Unit::Length
    };
    (args, points_type(3, unit))
}

pub(super) fn checked_result(
    _op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let geometry = elements::carrier_types(args)?;
    if let Some(points) = geometry.get("elements")
        && !points_type(3, Unit::Length).accepts(points)
    {
        return Err("expected 3D positions in geometry.elements".into());
    }
    Ok(result)
}

fn curve_field(g: Args<'_>, domain: &str, normal: bool, n: usize) -> Result<Value, String> {
    let lines = g.list("curves")?;
    let cyclic = topology::bool_field(g, "cyclic", lines.len(), false)?;
    let tilts = g.opt_list("tilts")?;
    let mut rows = Vec::with_capacity(n);
    let mut offset = 0;
    let unit = if normal { Unit::Number } else { Unit::Length };
    for (i, line) in lines.iter().enumerate() {
        if !normal && domain == "point" {
            rows.extend(line.list()?.iter().cloned());
            continue;
        }
        let mut points = curves::controls(line)?;
        if normal {
            let frames = curve_read::frames(&points, cyclic[i], tilts, offset)?;
            for (point, (_, direction)) in points.iter_mut().zip(frames) {
                *point = direction;
            }
        }
        offset += points.len();
        if domain == "curve" {
            // Averaging preserves cancellation between opposing normals.
            let mean = points.iter().copied().sum::<DVec3>() / points.len() as f64;
            rows.push(numbers(mean.to_array(), unit)?);
        } else {
            for v in points {
                rows.push(numbers(v.to_array(), unit)?);
            }
        }
    }
    Ok(Value::List(crate::List::typed(
        Type::vec(if normal { NUM } else { LEN }, 3),
        rows,
    )))
}

fn mesh_normals(
    g: Args<'_>,
    mesh: &geometry::Mesh,
    edges: &[[usize; 2]],
    domain: &str,
    true_normal: bool,
) -> Result<Value, String> {
    let vertex_field = matches!(domain, "point" | "edge");
    let network = g.opt("network").is_some();
    let (vertices, faces) = if vertex_field || network {
        topology::surface_normals(mesh, network, topology::angle, |_, _, _| {})?
    } else {
        (Vec::new(), mesh.face_normals()?)
    };
    if vertex_field {
        if domain == "edge" {
            return sockets::vectors(
                edges
                    .iter()
                    .map(|&[a, b]| (vertices[a] + vertices[b]).normalize_or_zero().to_array()),
                Unit::Number,
            );
        }
        return sockets::vectors(vertices.into_iter().map(DVec3::to_array), Unit::Number);
    }
    if domain == "face" {
        return sockets::vectors(faces.into_iter().map(DVec3::to_array), Unit::Number);
    }
    // Smooth corners read the explicit shading normals. Nonuniform scaling
    // requires the inverse transpose, while geometric normals use world faces.
    let mut smooth = Vec::new();
    if !true_normal && let Some(input) = g.opt("mesh") {
        let src = Args::new(input.fields()?);
        smooth = read_points::<3>(src.req("normals")?, Unit::Number)?;
        if !smooth.is_empty() {
            if smooth.len() != mesh.points.len() {
                return Err("incorrect normal count".into());
            }
            let transform = mesh_shader::model(src.get("model"))?.inverse().transpose();
            if !transform.is_finite() {
                return Err("singular normal transform".into());
            }
            for v in &mut smooth {
                *v = geometry::transform_normal(transform, *v);
            }
        }
    }
    let corners = mesh.faces.iter().zip(faces).flat_map(|(f, n)| {
        if !smooth.is_empty() && f.iter().all(|&v| smooth[v] != [0.; 3]) {
            f.map(|v| smooth[v])
        } else {
            [n.to_array(); 3]
        }
    });
    sockets::vectors(corners, Unit::Number)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let carrier = elements::carrier(a)?;
    let g = Args::new(&carrier);
    let key = elements::source(|k| carrier.contains_key(k))?;
    let normal = op == Op::InputNormal;
    let domain = a.str_or("domain", context::default_domain(key))?;
    let mut mesh = None;
    let mut batches = Vec::new();
    let sizes = match (key, g.opt(key)) {
        ("mesh" | "network", Some(_)) => {
            let (data, graph, sizes) = context::mesh(g, domain == "edge", &mut reserve)?;
            mesh = Some((data, graph));
            sizes
        }
        ("batches" | "strands" | "instances", Some(input)) => {
            let n;
            (batches, n) = instances::batches(input, &mut reserve)?;
            let sizes = [0, 0, 0, 0, 0, n];
            context::validate_columns(g, n, sizes, &mut reserve)?;
            sizes
        }
        _ => context::inspect(g, key, false, &mut reserve)?,
    };
    let n = context::domain_size(domain, sizes)?;
    let bound = sizes[0] + sizes[2] + n;
    reserve(NativeCost {
        work: bound * 24,
        bytes: bound * size_of::<[DVec3; 4]>(),
        ..point_cost(n)
    })?;
    if n == 0 {
        return Ok(Value::List(crate::List::typed(
            Type::vec(if normal { NUM } else { LEN }, 3),
            Vec::new(),
        )));
    }
    if let Some((mesh, graph)) = mesh {
        let edges = graph.as_ref().map_or(&[][..], |t| t.edges.as_slice());
        if normal {
            return mesh_normals(g, &mesh, edges, domain, a.bool_or("true_normal", false)?);
        }
        if domain == "point" {
            return network::positions(g, &mesh);
        }
        return network::domain_positions(g, &mesh, edges, domain, 0..n);
    }
    if key == "curves" {
        return curve_field(g, domain, normal, n);
    }
    if normal {
        return sockets::vectors(std::iter::repeat_n([0.; 3], n), Unit::Number);
    }
    if domain == "instance" {
        let mut rows = Vec::with_capacity(n);
        for batch in batches {
            for i in 0..batch.len() {
                let matrix = batch.matrix(i);
                mesh_shader::model(Some(matrix))?;
                rows.push(placements::position(matrix)?);
            }
        }
        return Ok(Value::List(crate::List::typed(Type::vec(LEN, 3), rows)));
    }
    Ok(g.req(key)?.clone())
}
