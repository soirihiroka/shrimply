//! Surface construction and conversion using the shared triangle topology.
use super::{geometry::Mesh, topology::Topology, *};

pub(super) fn fill_cost(count: usize) -> NativeCost {
    let mut cost = point_cost(count * 4);
    cost.work = count.saturating_mul(count);
    cost
}

pub(super) fn fill(contours: &[Vec<[f64; 3]>]) -> Result<Mesh, String> {
    let points = contours.first().ok_or("expected at least one contour")?;
    use ika::draw::{FillRule, Path, Point, tessellate};
    if points.len() < 3 {
        return Err("a polygon requires at least three points".into());
    }
    let origin = DVec3::from_array(points[0]);
    let relative = |p| DVec3::from_array(p) - origin;
    let n = points
        .windows(2)
        .map(|pair| relative(pair[0]).cross(relative(pair[1])))
        .sum::<DVec3>()
        .try_normalize()
        .ok_or("zero polygon area")?;
    // A hole may appear first and have opposite winding. Keep the dominant
    // axis positive for compound paths, preserving winding on simple polygons.
    let n = if contours.len() > 1
        && n.to_array()
            .into_iter()
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap()
            < 0.
    {
        -n
    } else {
        n
    };
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let mut path = Path::builder();
    for contour in contours {
        if contour.len() < 3 {
            return Err("a contour requires at least three points".into());
        }
        for (i, &point) in contour.iter().enumerate() {
            let p = relative(point);
            if p.dot(n).abs() > 1e-6 * p.length().max(1.) {
                return Err("fill requires a planar curve".into());
            }
            let xy = Point::new(p.dot(u) as f32, p.dot(v) as f32);
            if i == 0 {
                path.begin(xy);
            } else {
                path.line_to(xy);
            }
        }
        path.close();
    }
    let mut budget = MAX_POINTS * 12;
    let result = tessellate(&path.build(), None, FillRule::EvenOdd, 0.01, &mut budget)?;
    let mut mesh = Mesh::default();
    for [x, y] in result.vertices {
        mesh.points
            .push((origin + u * f64::from(x) + v * f64::from(y)).to_array());
    }
    // A scanline tessellator can join collinear hole boundaries with zero-area
    // triangles. Replace each such bridge with a split of its longest edge.
    let mut splits = std::collections::BTreeMap::new();
    let edge = |a: usize, b: usize| [a.min(b), a.max(b)];
    for &tri in result.indices.as_chunks::<3>().0 {
        let mut face = tri.map(|i| i as usize);
        let [a, b, c] = face.map(|i| mesh.point(i));
        let area = (b - a).cross(c - a).dot(n);
        let lengths = [
            a.distance_squared(b),
            b.distance_squared(c),
            c.distance_squared(a),
        ];
        let longest = (0..3)
            .max_by(|&i, &j| lengths[i].total_cmp(&lengths[j]))
            .unwrap();
        if area.abs() <= lengths[longest] * 1e-12 {
            if lengths.contains(&0.) {
                continue;
            }
            let key = edge(face[longest], face[(longest + 1) % 3]);
            if splits.insert(key, face[(longest + 2) % 3]).is_some() {
                return Err("ambiguous collinear contour bridge".into());
            }
            continue;
        }
        if area < 0. {
            face.swap(1, 2)
        }
        mesh.faces.push(face);
    }
    if !splits.is_empty() {
        let mut pending = std::mem::take(&mut mesh.faces);
        while let Some(f) = pending.pop() {
            let split = (0..3).find_map(|i| {
                let (a, b, c) = (f[i], f[(i + 1) % 3], f[(i + 2) % 3]);
                splits.remove(&edge(a, b)).map(|v| [[a, v, c], [v, b, c]])
            });
            if let Some(parts) = split {
                pending.extend(parts)
            } else {
                mesh.faces.push(f)
            }
        }
        if !splits.is_empty() {
            return Err("unsupported collinear contour intersection".into());
        }
    }
    Ok(mesh)
}

pub(super) fn curves(
    points: &[[f64; 3]],
    links: &[[usize; 2]],
    a: Args<'_>,
) -> Result<Value, String> {
    let mut edges = topology::mask(a, links.len())?;
    let mut adj = vec![Vec::new(); points.len()];
    for (e, &[u, v]) in links.iter().enumerate() {
        if edges[e] {
            adj[u].push((v, e));
            adj[v].push((u, e));
        }
    }
    let mut result = Vec::new();
    // Start at branch points and endpoints. The remaining edges form cycles.
    for cycle in [false, true] {
        for (start, row) in adj.iter().enumerate() {
            if cycle != (row.len() == 2) {
                continue;
            }
            for &(mut v, mut e) in row {
                if !edges[e] {
                    continue;
                }
                let mut line = vec![points[start]];
                loop {
                    edges[e] = false;
                    line.push(points[v]);
                    if adj[v].len() != 2 {
                        break;
                    }
                    let Some(&next) = adj[v].iter().find(|&&(_, id)| edges[id]) else {
                        break;
                    };
                    (v, e) = next;
                }
                if line.len() > MAX_POINTS {
                    return Err("edge path exceeds curve point limit".into());
                }
                result.push(vector_list(&line, Unit::Length)?);
            }
        }
    }
    Ok(Value::List(result.into()))
}

fn dual(mesh: &Mesh) -> Result<Mesh, String> {
    let graph = Topology::new(mesh);
    let mut next = vec![0; mesh.faces.len() * 3];
    for pair in graph.corners {
        let &[a, b] = pair.as_slice() else {
            return Err("dual requires a closed manifold".into());
        };
        next[a] = b / 3 * 3 + (b + 1) % 3;
        next[b] = a / 3 * 3 + (a + 1) % 3;
    }
    let mut output = Mesh::default();
    for face in &mesh.faces {
        let [a, b, c] = face.map(|v| mesh.point(v));
        output.points.push(((a + b + c) / 3.).to_array());
    }
    let mut visited = vec![false; next.len()];
    for start in 0..next.len() {
        if visited[start] {
            continue;
        }
        let mut ring = Vec::new();
        let mut k = start;
        while !visited[k] {
            if mesh.faces[k / 3][k % 3] != mesh.faces[start / 3][start % 3] {
                return Err("inconsistent mesh winding".into());
            }
            visited[k] = true;
            ring.push(k / 3);
            k = next[k];
        }
        if k != start || ring.len() < 3 {
            return Err("invalid dual face".into());
        }
        for j in 2..ring.len() {
            output.faces.push([ring[0], ring[j], ring[j - 1]]);
        }
    }
    Ok(output)
}

pub(super) fn smooth_normals(mesh: &Mesh, style: &mut ArgMap) -> Result<(), String> {
    let mut normals = vec![DVec3::ZERO; mesh.points.len()];
    for face in &mesh.faces {
        let [p, q, r] = face.map(|v| mesh.point(v));
        let normal = (q - p).cross(r - p);
        for &i in face {
            normals[i] += normal;
        }
    }
    style.insert(
        "normals".into(),
        vector_list(
            &normals
                .iter()
                .map(|v| v.normalize_or_zero().to_array())
                .collect::<Vec<_>>(),
            Unit::Number,
        )?,
    );
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::GlyphCurves {
        use super::super::outline;
        let shaped = Args::new(a.fields("shaped")?);
        let glyphs = shaped.list("glyphs")?;
        let selection = topology::mask(a, glyphs.len())?;
        let tol = a.positive_f64("tolerance", 0.1)?;
        let mut output = Vec::new();
        let mut remaining = MAX_POINTS;
        for (glyph, selected) in glyphs.iter().zip(selection) {
            if !selected {
                continue;
            }
            let glyph = Args::new(glyph.fields()?);
            let [x, y] = read_vector(glyph.req("position")?, Unit::Length)?;
            let path = glyph.str("path")?;
            reserve(NativeCost {
                work: path.len(),
                bytes: path.len(),
                output_bytes: 0,
            })?;
            let segments = outline::parse_svg_path(path, remaining)?;
            for contour in outline::split_contours(&segments) {
                let edges = ika::draw::path_edges(
                    &ika::draw::outline(&contour),
                    (0.025 / tol) as f32,
                    remaining,
                    true,
                )?;
                let mut points = edges
                    .iter()
                    .map(|&[u, v, _, _]| [x + f64::from(u), -y - f64::from(v), 0.])
                    .collect::<Vec<_>>();
                points.dedup();
                if points.len() < 3 {
                    continue;
                }
                if points[0] != points[points.len() - 1] {
                    points.push(points[0]);
                }
                remaining = remaining
                    .checked_sub(points.len())
                    .ok_or("text exceeds curve limit")?;
                reserve(point_cost(points.len()))?;
                output.push(vector_list(&points, Unit::Length)?);
            }
        }
        return Ok(Value::List(output.into()));
    }
    if matches!(op, Op::FillCurve | Op::FillContours) {
        let mut count = 0;
        let mut contours = Vec::new();
        let mut append = |v: &Value| -> Result<(), String> {
            let points = read_points::<3>(v, Unit::Length)?;
            count += points.len();
            if points.len() < 3 || count > MAX_POINTS {
                return Err("invalid contour size or point limit exceeded".into());
            }
            contours.push(points);
            Ok(())
        };
        if op == Op::FillCurve {
            append(a.req("points")?)?
        } else {
            for curve in a.list("curves")? {
                append(curve)?
            }
        }
        reserve(fill_cost(count))?;
        return fill(&contours)?.finish(a.map);
    }
    let mut style = a.map.clone();
    if op == Op::Icosphere {
        let levels = a.usize_in("subdivisions", 0, 4, 1)?;
        let radius = a.positive_f64("radius", 60.)?;
        reserve(point_cost(60 * 4usize.pow(levels as u32)))?;
        let phi = (1. + 5f64.sqrt()) * 0.5;
        let mut points = Vec::new();
        for x in [-1., 1.] {
            for y in [-phi, phi] {
                points.extend([[0., x, y], [x, y, 0.], [y, 0., x]]);
            }
        }
        let mut mesh = surface::hull(&points)?;
        for level in 0..=levels {
            if level > 0 {
                mesh.subdivide(false)?;
            }
            for p in &mut mesh.points {
                *p = (DVec3::from_array(*p).normalize() * radius).to_array();
            }
        }
        if a.bool_or("smooth", true)? {
            let normals = mesh
                .points
                .iter()
                .map(|p| p.map(|v| v / radius))
                .collect::<Vec<_>>();
            style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
        }
        return mesh.finish(&style);
    }
    let mut mesh = Mesh::read(a.req("mesh")?)?;
    let count = mesh.points.len();
    let n = mesh.faces.len();
    let levels = a.usize_in("levels", 1, 6, 1)?;
    reserve(point_cost(
        count
            + if op == Op::LoopSurface {
                (n * 4usize.pow(levels as u32)).min(MAX_POINTS) * 3
            } else {
                n * 7
            },
    ))?;
    match op {
        Op::LoopSurface => {
            for _ in 0..levels {
                let graph = mesh.subdivide(true)?;
                attributes::refine(&mut style, &graph, &mesh, false, &mut reserve)?;
            }
        }
        Op::Dual => mesh = dual(&mesh)?,
        Op::EdgeCurves => return curves(&mesh.points, &Topology::new(&mesh).edges, a),
        Op::Normals => {
            if a.get("normals").is_some() {
                if a.get("smooth").is_some() || a.list("normals")?.len() != count {
                    return Err("provide smooth or one normal per point".into());
                }
            } else if a.bool_or("smooth", true)? {
                smooth_normals(&mesh, &mut style)?;
            }
            if let Some(v) = a.req("mesh")?.fields()?.get("attributes") {
                style.insert("attributes".into(), v.clone());
            }
        }
        Op::ScaleFaces | Op::Unwrap => {
            let mask = topology::mask(a, n)?;
            let scale = a.positive_f64("scale", 1.)?;
            let bounds = if op == Op::Unwrap {
                mesh.uvs = vec![[0.; 2]; count];
                Some(points::bounds(&mesh.points)?)
            } else {
                None
            };
            let input = mesh.faces.clone();
            for (i, enabled) in mask.into_iter().enumerate() {
                if !enabled {
                    continue;
                }
                let [a, b, c] = mesh.faces[i].map(|v| mesh.point(v));
                let center = (a + b + c) / 3.;
                let projection = bounds.map(|(lo, hi)| {
                    let normal = (b - a).cross(c - a).to_array().map(f64::abs);
                    let axis = (0..3)
                        .max_by(|&i, &j| normal[i].total_cmp(&normal[j]))
                        .unwrap();
                    (lo, hi, axis)
                });
                let face = mesh.faces[i].map(|v| {
                    let j = mesh.duplicate(v);
                    if let Some((lo, hi, axis)) = projection {
                        mesh.uvs[j] = [1, 2].map(|k| {
                            let dim = (axis + k) % 3;
                            (mesh.points[j][dim] - lo[dim]) / (hi[dim] - lo[dim]).max(f64::EPSILON)
                        });
                    } else {
                        mesh.points[j] = center.lerp(mesh.point(v), scale).to_array();
                    }
                    j
                });
                mesh.faces[i] = face;
            }
            mesh.compact();
            let corners: Vec<_> = (0..n).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
            attributes::remap(
                a,
                &mesh,
                &attributes::Sources::new(&input),
                &corners,
                &mut style,
                reserve,
            )?;
        }
        _ => unreachable!(),
    }
    mesh.finish(&style)
}
