//! Explicit indexed geometry for topology, placement and curve operations.
use super::*;

#[derive(Clone, Default)]
pub(super) struct Mesh {
    pub points: Vec<[f64; 3]>,
    pub faces: Vec<[usize; 3]>,
    pub uvs: Vec<[f64; 2]>,
}

pub(super) fn transform_normal(inverse_transpose: DMat4, v: [f64; 3]) -> [f64; 3] {
    inverse_transpose
        .transform_point3(DVec3::from_array(v))
        .normalize_or_zero()
        .to_array()
}

pub(super) const MATERIAL_FIELDS: [&str; 13] = [
    "fill",
    "lit",
    "texture",
    "repeat_x",
    "repeat_y",
    "opaque",
    "ray_triplanar",
    "ray_grain",
    "ray_pbr",
    "ray_ior",
    "ray_transmission",
    "ray_subsurface",
    "fragment_shader",
];

impl Mesh {
    pub fn read(value: &Value) -> Result<Self, String> {
        let a = Args::new(value.fields()?);
        if a.opt_list("instance_models")?
            .is_some_and(|v| !v.is_empty())
        {
            return Err("realize instances before editing mesh topology".into());
        }
        Self::read_local(a, super::super::mesh_shader::model(a.get("model"))?)
    }

    fn read_local(a: Args<'_>, model: DMat4) -> Result<Self, String> {
        if a.str("kind")? != "mesh"
            || a.opt("generator").is_some()
            || a.opt("vertex_shader").is_some()
        {
            return Err("expected an explicit triangle mesh with final vertex positions".into());
        }
        let mut points = read_points(a.req("points")?, Unit::Length)?;
        let faces = mesh_triangles(a.req("triangles")?, points.len())?;

        for p in &mut points {
            *p = model.transform_point3(DVec3::from_array(*p)).to_array();
        }
        if faces.is_empty() {
            return Err("expected a nonempty triangle mesh".into());
        }
        let uvs = read_points(a.req("uvs")?, Unit::Number)?;
        if !uvs.is_empty() && uvs.len() != points.len() {
            return Err("one UV required per vertex".into());
        }
        Ok(Self { points, faces, uvs })
    }

    pub fn face_normals(&self) -> Result<Vec<DVec3>, String> {
        self.faces
            .iter()
            .map(|face| {
                let [p, q, r] = face.map(|i| self.point(i));
                (q - p)
                    .cross(r - p)
                    .try_normalize()
                    .ok_or_else(|| "degenerate triangle".to_string())
            })
            .collect()
    }

    pub fn point(&self, i: usize) -> DVec3 {
        DVec3::from_array(self.points[i])
    }

    pub fn duplicate(&mut self, i: usize) -> usize {
        let index = self.points.len();
        self.points.push(self.points[i]);
        if !self.uvs.is_empty() {
            self.uvs.push(self.uvs[i]);
        }
        index
    }

    pub fn compact(&mut self) {
        let mut ids = vec![usize::MAX; self.points.len()];
        for &i in self.faces.iter().flatten() {
            ids[i] = 0;
        }
        let mut n = 0;
        for (i, id) in ids.iter_mut().enumerate() {
            if *id == 0 {
                *id = n;
                self.points[n] = self.points[i];
                if !self.uvs.is_empty() {
                    self.uvs[n] = self.uvs[i];
                }
                n += 1;
            }
        }
        self.points.truncate(n);
        self.uvs.truncate(n);
        for i in self.faces.iter_mut().flatten() {
            *i = ids[*i];
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if self.points.len() > MAX_POINTS || self.faces.len() > MAX_POINTS {
            Err(format!("mesh exceeds {MAX_POINTS} vertices or triangles"))
        } else {
            Ok(())
        }
    }

    pub fn finish(self, args: &ArgMap) -> Result<Value, String> {
        self.check()?;
        if self.faces.is_empty() {
            return Err("operation produced no mesh faces".into());
        }
        let mut output = args.clone();
        let source = match args.get("instances") {
            Some(item @ Value::Record(_)) => Some(item),
            Some(list) => list.list()?.iter().next(),
            None => args.get("mesh"),
        };
        if let Some(src) = source {
            let src = Args::new(src.fields()?);
            for key in MATERIAL_FIELDS {
                if let Some(v) = src.opt(key) {
                    if key == "fragment_shader" {
                        output.insert("fragment".into(), v.clone());
                    } else {
                        output.entry(key.into()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        if !self.uvs.is_empty() {
            output.insert("uvs".into(), vector_list(&self.uvs, Unit::Number)?);
        }
        object(&self.points, &self.faces, &output)
    }

    pub fn subdivide(&mut self, smooth: bool) -> Result<topology::Topology, String> {
        let n = self.points.len();
        let graph = topology::Topology::new(self);
        if n + graph.edges.len() > MAX_POINTS || self.faces.len() * 4 > MAX_POINTS {
            return Err("subdivision exceeds the mesh limit".into());
        }
        let mut boundary = vec![Vec::new(); if smooth { n } else { 0 }];
        for (i, &[a, b]) in graph.edges.iter().enumerate() {
            let sum = self.point(a) + self.point(b);
            let p = if smooth {
                match graph.corners[i].as_slice() {
                    &[u, v] => {
                        let opposite = |k: usize| self.point(self.faces[k / 3][(k + 2) % 3]);
                        sum * 0.375 + (opposite(u) + opposite(v)) * 0.125
                    }
                    [_] => {
                        boundary[a].push(b);
                        boundary[b].push(a);
                        sum * 0.5
                    }
                    _ => return Err("Loop subdivision requires manifold edges".into()),
                }
            } else {
                sum * 0.5
            };
            self.points.push(p.to_array());
            if !self.uvs.is_empty() {
                self.uvs
                    .push([0, 1].map(|k| 0.5 * (self.uvs[a][k] + self.uvs[b][k])));
            }
        }
        if smooth {
            let mut adjusted = Vec::with_capacity(n);
            for (i, edges) in graph.neighbors.iter().enumerate() {
                let p = self.point(i);
                let v = match boundary[i].as_slice() {
                    &[a, b] => p * 0.75 + (self.point(a) + self.point(b)) * 0.125,
                    [] if edges.is_empty() => p,
                    [] => {
                        let k = edges.len() as f64;
                        let w = (0.625 - (0.375 + 0.25 * (TAU / k).cos()).powi(2)) / k;
                        p * (1. - k * w) + edges.iter().map(|&j| self.point(j)).sum::<DVec3>() * w
                    }
                    _ => return Err("non-manifold boundary vertex".into()),
                };
                adjusted.push(v.to_array());
            }
            self.points[..n].copy_from_slice(&adjusted);
        }
        for ([a, b, c], edges) in std::mem::take(&mut self.faces)
            .into_iter()
            .zip(graph.face_edges.iter().copied())
        {
            let [u, v, w] = edges.map(|i| n + i);
            self.faces
                .extend([[a, u, w], [u, b, v], [w, v, c], [u, v, w]]);
        }
        Ok(graph)
    }

    fn extrude(&mut self, offset: DVec3) -> Result<topology::Topology, String> {
        if offset == DVec3::ZERO {
            return Err("extrusion offset must be nonzero".into());
        }
        let graph = topology::Topology::new(self);
        let n = self.points.len();
        self.uvs.extend_from_within(..);
        for i in 0..n {
            self.points.push((self.point(i) + offset).to_array());
        }
        let input = std::mem::take(&mut self.faces);
        for &[a, b, c] in &input {
            self.faces.extend([[a, c, b], [a + n, b + n, c + n]]);
        }
        let mut open = false;
        let vertex = |corner: usize| input[corner / 3][corner % 3];
        for corners in &graph.corners {
            match *corners.as_slice() {
                [k] => {
                    let (a, b) = (vertex(k), input[k / 3][(k + 1) % 3]);
                    self.faces.extend([[a, b, b + n], [a, b + n, a + n]]);
                    open = true;
                }
                [a, b] if vertex(a) != vertex(b) => {}
                _ => return Err("extrusion requires a consistently oriented manifold".into()),
            }
        }
        if !open {
            return Err("extrusion requires an open boundary".into());
        }
        self.check()?;
        Ok(graph)
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut mesh = Mesh::default();
    match op {
        Op::Grid => {
            let cols = a.usize_in("columns", 2, MAX_POINTS, 0)?;
            let rows = a.usize_in("rows", 2, MAX_POINTS, 0)?;
            let [w, h] = read_vector(a.req("size")?, Unit::Length)?;
            if w <= 0. || h <= 0. {
                return Err("grid size must be positive".into());
            }
            let n = cols * rows;
            let faces = (cols - 1) * (rows - 1) * 2;
            if n > MAX_POINTS || faces > MAX_POINTS {
                return Err("grid exceeds the mesh limit".into());
            }
            reserve(point_cost(n + faces))?;
            let heights = a.opt_list("heights")?;
            if heights.is_some_and(|v| v.len() != n) {
                return Err("grid needs one height per vertex".into());
            }
            for i in 0..n {
                let (x, y) = (i % cols, i / cols);
                let z = heights.map_or(Ok(0.), |v| super::super::to_f64(v[i].number()?.value))?;
                mesh.points.push([
                    w * (x as f64 / (cols - 1) as f64 - 0.5),
                    h * (y as f64 / (rows - 1) as f64 - 0.5),
                    z,
                ]);
                if x + 1 < cols && y + 1 < rows {
                    mesh.faces
                        .extend([[i, i + 1, i + cols], [i + 1, i + 1 + cols, i + cols]]);
                }
            }
        }
        Op::Subdivide | Op::Extrude => {
            mesh = Mesh::read(a.req("mesh")?)?;
            reserve(point_cost(2 * mesh.points.len() + 8 * mesh.faces.len()))?;
            let graph = if op == Op::Subdivide {
                mesh.subdivide(false)?
            } else {
                mesh.extrude(DVec3::from_array(read_vector(
                    a.req("offset")?,
                    Unit::Length,
                )?))?
            };
            let mut style = a.map.clone();
            attributes::refine(&mut style, &graph, &mesh, op == Op::Extrude, reserve)?;
            return mesh.finish(&style);
        }
        Op::Realize => {
            use std::collections::BTreeMap;
            // Resolve domains across every prototype first. Later batches can
            // promote earlier attributes or introduce an entirely new column.
            const DOMAINS: [&str; 4] = ["face", "edge", "point", "corner"];
            let mut attrs = BTreeMap::new();
            let mut normals = Vec::new();
            let items = match a.req("instances")? {
                item @ Value::Record(_) => vec![item],
                list => list.list()?.iter().collect(),
            };
            let mut batches = Vec::with_capacity(items.len());
            for item in items {
                let root = Args::new(item.fields()?);
                let mut columns = BTreeMap::new();
                if let Some(fields) = root.opt_list("attributes")? {
                    reserve(point_cost(fields.len()))?;
                    for attr in fields {
                        let attr = Args::new(attr.fields()?);
                        let name = attr.str("name")?;
                        let domain = attr.str("domain")?;
                        let field = attr.req("values")?;
                        if name.is_empty() || columns.insert(name, (domain, field)).is_some() {
                            return Err("expected unique nonempty mesh attribute names".into());
                        }
                        let rank = DOMAINS
                            .iter()
                            .position(|&d| d == domain)
                            .ok_or("invalid attribute domain")?;
                        let kind = attributes::Kind::read(field)?;
                        let (highest, expected, _) =
                            attrs.entry(name).or_insert((rank, kind, Vec::new()));
                        if *expected != kind {
                            return Err(format!(
                                "incompatible types for realized attribute '{name}'"
                            ));
                        }
                        *highest = (*highest).max(rank);
                    }
                }
                batches.push((root, columns));
            }
            for (root, columns) in batches {
                let part = Mesh::read_local(root, DMat4::IDENTITY)?;
                let base = mesh.points.len();
                if base > 0 && part.uvs.is_empty() != mesh.uvs.is_empty() {
                    return Err("realized meshes must agree on UV presence".into());
                }

                let values = read_points::<3>(root.req("normals")?, Unit::Number)?;
                if !values.is_empty() && values.len() != part.points.len() {
                    return Err("invalid normal count".into());
                }
                if base > 0 && normals.is_empty() != values.is_empty() {
                    return Err("realized meshes must agree on normal presence".into());
                }
                let model = super::super::mesh_shader::model(root.get("model"))?;
                let instances = super::super::mesh_shader::instance_models(root.map)?;
                if root
                    .opt_list("instance_colors")?
                    .is_some_and(|v| !v.is_empty())
                {
                    return Err("a single realized material cannot preserve instance tints".into());
                }
                let count = 1 + instances.len();
                if part.points.len() * count + base > MAX_POINTS
                    || part.faces.len() * count + mesh.faces.len() > MAX_POINTS
                {
                    return Err("realized geometry exceeds the mesh limit".into());
                }
                reserve(point_cost(
                    count * (part.points.len() + part.faces.len() + part.uvs.len() + values.len()),
                ))?;
                let topology = std::cell::LazyCell::new(|| topology::Topology::new(&part));
                for (&name, (rank, kind, dst)) in &mut attrs {
                    let target = DOMAINS[*rank];
                    let len = attributes::size(&part, &topology, target)? * count;
                    reserve(point_cost(len))?;
                    if let Some(&(domain, field)) = columns.get(name) {
                        let adapted = attributes::adapt(&part, &topology, field, domain, target)?;
                        let src = adapted.list()?;
                        for _ in 0..count {
                            dst.extend(src.iter().cloned());
                        }
                    } else {
                        dst.resize(dst.len() + len, kind.zero());
                    }
                }
                for matrix in std::iter::once(model).chain(instances) {
                    if !values.is_empty() {
                        let normal_matrix = matrix.inverse().transpose();
                        normals.extend(values.iter().map(|&v| transform_normal(normal_matrix, v)));
                    }
                    let start = mesh.points.len();
                    mesh.uvs.extend_from_slice(&part.uvs);
                    mesh.points.extend(
                        part.points
                            .iter()
                            .map(|&v| matrix.transform_point3(DVec3::from_array(v)).to_array()),
                    );
                    mesh.faces
                        .extend(part.faces.iter().map(|face| face.map(|i| i + start)));
                }
            }
            let mut args = a.map.clone();
            if !attrs.is_empty() {
                args.insert(
                    "attributes".into(),
                    attributes::columns(
                        attrs
                            .into_iter()
                            .map(|(name, (rank, _, values))| {
                                Value::record([
                                    ("name", Value::String(name.into())),
                                    ("domain", Value::String(DOMAINS[rank].into())),
                                    ("values", Value::List(values.into())),
                                ])
                            })
                            .collect(),
                    ),
                );
            }
            if !normals.is_empty() {
                args.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
            return mesh.finish(&args);
        }
        Op::Sweep => {
            let (points, lengths, directions) = curves::polyline(a)?;
            let mut profile = if let Some(profile) = a.get("profile") {
                if a.get("sides").is_some() {
                    return Err("use sides or a custom profile".into());
                }
                read_points::<2>(profile, Unit::Number)?
            } else {
                let sides = a.usize_in("sides", 3, MAX_RESOLUTION, 8)?;
                (0..sides)
                    .map(|i| {
                        let (s, c) = (TAU * i as f64 / sides as f64).sin_cos();
                        [c, s]
                    })
                    .collect()
            };
            if profile.first() == profile.last() {
                profile.pop();
            }
            let sides = profile.len();
            if !(3..=MAX_RESOLUTION).contains(&sides) {
                return Err("invalid profile size".into());
            }
            let custom = a.get("profile").is_some();
            let caps = if custom {
                // Use the same tessellator as FillCurve3D, then map its vertices
                // back to the original ring to avoid duplicated cap boundaries.
                let area = profile
                    .iter()
                    .zip(profile.iter().cycle().skip(1))
                    .map(|([x, y], [u, v])| x * v - y * u)
                    .sum::<f64>();
                if area < 0. {
                    profile[1..].reverse();
                }
                let polygon = profile.iter().map(|&[x, y]| [x, y, 0.]).collect::<Vec<_>>();
                let fill = modeling::fill(std::slice::from_ref(&polygon))?;
                if fill.points.len() != sides || fill.faces.len() != sides - 2 {
                    return Err("profile must be a simple polygon".into());
                }
                let mut ids = Vec::with_capacity(sides);
                let mut used = vec![false; sides];
                let scale = polygon
                    .iter()
                    .map(|&p| DVec3::from_array(p).distance(DVec3::from_array(polygon[0])))
                    .fold(0., f64::max);
                for &v in &fill.points {
                    let p = DVec3::from_array(v);
                    let (id, d) = polygon
                        .iter()
                        .enumerate()
                        .map(|(i, &q)| (i, p.distance(DVec3::from_array(q))))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap();
                    if used[id] || d > scale * 1e-6 {
                        return Err("invalid or self-intersecting sweep profile".into());
                    }
                    used[id] = true;
                    ids.push(id);
                }
                fill.faces
                    .into_iter()
                    .map(|f| f.map(|i| ids[i]))
                    .collect::<Vec<_>>()
            } else {
                (1..sides - 1).map(|i| [0, i, i + 1]).collect()
            };
            let tilts = a.opt_list("tilts")?;
            if tilts.is_some_and(|v| v.len() != points.len()) {
                return Err("expected one tilt per point".into());
            }
            let radius = a.positive_f64("radius", 0.)?;
            let radii = a.opt_list("radii")?;
            if radii.is_some_and(|v| v.len() != points.len()) {
                return Err("radii must match curve point count".into());
            }
            let cyclic = points.first() == points.last();
            if cyclic
                && [radii, tilts]
                    .into_iter()
                    .flatten()
                    .any(|v| v[0] != v[points.len() - 1])
            {
                return Err("cyclic sweep radii and tilts must repeat the first sample".into());
            }
            let rings = points.len() - usize::from(cyclic);
            let n = rings * sides;
            if n * 2 > MAX_POINTS {
                return Err("sweep exceeds mesh limit".into());
            }
            reserve(point_cost(n * 3))?;
            let frames = curves::frames(a, &directions, &lengths, cyclic)?;
            let mut start_tip = false;
            let mut end_tip = false;
            for (i, p) in points[..rings].iter().enumerate() {
                let r = radii.map_or(Ok(radius), |v| super::super::to_f64(v[i].number()?.value))?;
                if r < 0. || r == 0. && (cyclic || i != 0 && i + 1 != rings) {
                    return Err("only open sweep endpoints may have zero radius".into());
                }
                let base = mesh.points.len();
                if r == 0. {
                    mesh.points.push(p.to_array());
                    if i == 0 {
                        start_tip = true
                    } else {
                        if base < sides {
                            return Err("a sweep requires a nonzero ring".into());
                        }
                        end_tip = true;
                        for j in 0..sides {
                            mesh.faces.push([
                                base - sides + j,
                                base - sides + (j + 1) % sides,
                                base,
                            ]);
                        }
                    }
                    continue;
                }
                let (tangent, u) = frames[i];
                let v = tangent.cross(u);
                let angle = tilts.map_or(Ok(0.), |v| super::super::to_f64(v[i].number()?.value))?;
                let (s, c) = angle.to_radians().sin_cos();
                for &[x, y] in &profile {
                    mesh.points
                        .push((*p + (u * (x * c - y * s) + v * (x * s + y * c)) * r).to_array());
                }
                if i == 1 && start_tip {
                    for j in 0..sides {
                        mesh.faces.push([0, base + (j + 1) % sides, base + j]);
                    }
                } else if i > 0 {
                    push_quad_ring(&mut mesh.faces, base - sides, base, sides);
                }
            }
            if cyclic {
                push_quad_ring(&mut mesh.faces, n - sides, 0, sides);
            } else if a.bool_or("caps", true)? {
                for [a, b, c] in caps {
                    if !start_tip {
                        mesh.faces.push([a, c, b]);
                    }
                    if !end_tip {
                        let base = mesh.points.len() - sides;
                        mesh.faces.push([base + a, base + b, base + c]);
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    mesh.finish(a.map)
}
