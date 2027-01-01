//! Persistent typed fields with explicit domains. Edges follow MeshTopology3D order.
use super::{geometry::Mesh, topology::Topology, *};
use panko::DVec4;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) fn scalars(v: &Value) -> Result<Vec<f64>, String> {
    v.list()?
        .iter()
        .map(|x| super::super::to_f64(x.number()?.value))
        .collect()
}

// Ebi fields retain their public element type. Arithmetic runs on linear RGBA
// or unbounded numeric components. A vector never goes through a color transfer.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Scalar,
    Bool,
    Vector(usize),
    Color,
}

const TYPES: [(&str, Kind); 6] = [
    ("float", Kind::Scalar),
    ("vector", Kind::Vector(3)),
    ("float2", Kind::Vector(2)),
    ("float4", Kind::Vector(4)),
    ("bool", Kind::Bool),
    ("color", Kind::Color),
];

pub(super) type Channels = [f64; 4];

impl Kind {
    pub(super) fn width(self) -> usize {
        match self {
            Self::Scalar | Self::Bool => 1,
            Self::Vector(n) => n,
            Self::Color => 4,
        }
    }

    pub(super) fn ty(self) -> Type {
        match self {
            Self::Scalar => NUM,
            Self::Bool => Type::Bool,
            Self::Vector(n) => Type::vec(NUM, n),
            Self::Color => Type::Color,
        }
    }

    fn named(name: &str) -> Result<Self, String> {
        TYPES
            .iter()
            .find_map(|&(s, k)| (s == name).then_some(k))
            .ok_or_else(|| format!("invalid attribute type '{name}'"))
    }

    pub(super) fn infer(ty: &Type) -> Result<Self, String> {
        if *ty == Type::Unknown {
            return Ok(Self::Scalar);
        }
        TYPES
            .iter()
            .find_map(|&(_, k)| k.ty().accepts(ty).then_some(k))
            .ok_or_else(|| format!("unsupported field element {ty}"))
    }

    pub(super) fn domain(ty: &Type) -> Result<(Self, Option<Unit>), String> {
        if let Type::List(t, crate::ListLength::Exact(n @ 2..=4)) = ty
            && let Some(unit) = t.numeric_unit()
        {
            return Ok((Self::Vector(*n), (unit != Unit::Number).then_some(unit)));
        }
        let unit = ty.numeric_unit().filter(|u| *u != Unit::Number);
        Ok((
            if unit.is_some() {
                Self::Scalar
            } else {
                Self::infer(ty)?
            },
            unit,
        ))
    }

    pub(super) fn domain_ty(self, unit: Option<Unit>) -> Type {
        match unit {
            Some(u) => {
                if let Self::Vector(n) = self {
                    Type::vec(Type::Numeric(u), n)
                } else {
                    Type::Numeric(u)
                }
            }
            None => self.ty(),
        }
    }

    pub(super) fn domain_value(self, x: Channels, unit: Option<Unit>) -> Result<Value, String> {
        match unit {
            Some(u) => {
                if let Self::Vector(n) = self {
                    numbers(x[..n].iter().copied(), u)
                } else {
                    Value::approx(x[0], u)
                }
            }
            None => self.value(x),
        }
    }

    pub(super) fn convert(self, value: &Value, to: Self) -> Result<Value, String> {
        if self == to {
            return Ok(value.clone());
        }
        let mut x = self.channels(value)?;
        if self.width() == 1 {
            x = [x[0]; 4];
        }
        if to.width() == 1 {
            x[0] = match self {
                Self::Color => 0.2126 * x[0] + 0.7152 * x[1] + 0.0722 * x[2],
                Self::Vector(n) if to == Self::Bool => f64::from(x[..n].iter().any(|v| *v != 0.)),
                Self::Vector(n) => x[..n].iter().sum::<f64>() / n as f64,
                _ => x[0],
            };
            if to == Self::Bool {
                return Ok(Value::Bool(x[0] > 0.));
            }
        }
        if to == Self::Color {
            x[3] = 1.;
        }
        to.value(x)
    }

    pub(super) fn read(field: &Value) -> Result<Self, String> {
        let Value::List(list) = field else {
            return Err("expected attribute list".into());
        };
        Self::infer(&list.element_type)
    }

    pub(super) fn value(self, x: Channels) -> Result<Value, String> {
        match self {
            Self::Scalar => Ok(Value::scalar(super::super::from_visual_f64(x[0])?)),
            Self::Bool => Ok(Value::Bool(x[0] >= 0.5)),
            Self::Vector(n) => numbers(x[..n].iter().copied(), Unit::Number),
            Self::Color => {
                let rgba =
                    panko::Color::from(x.map(|v| v.clamp(0., 1.) as f32)).linear_to_srgb::<true>();
                let mut rgba = rgba.to_array();
                for (channel, linear) in rgba.iter_mut().zip(x) {
                    if linear >= 1. {
                        *channel = 1.;
                    }
                }
                Ok(Value::Color(super::super::color::from_rgba(rgba)?))
            }
        }
    }

    // Mesh point merges use any selected source, while curve-domain
    // selection requires every control. Numeric and linear color means agree.
    pub(super) fn reduce<'a>(
        self,
        values: impl Iterator<Item = &'a Value>,
        all: bool,
    ) -> Result<Value, String> {
        self.reduce_domain(values, all, None)
    }

    pub(super) fn reduce_domain<'a>(
        self,
        mut values: impl Iterator<Item = &'a Value>,
        all: bool,
        unit: Option<Unit>,
    ) -> Result<Value, String> {
        let first = values.next().ok_or("empty field group")?;
        let mut sum = DVec4::from_array(self.channels(first)?);
        let mut n = 1;
        for value in values {
            sum += DVec4::from_array(self.channels(value)?);
            n += 1;
        }
        if n == 1 {
            return Ok(first.clone());
        }
        let count = f64::from(n);
        if self == Self::Bool {
            return Ok(Value::Bool(if all { sum.x == count } else { sum.x > 0. }));
        }
        self.domain_value((sum / count).to_array(), unit)
    }

    pub(super) fn empty_mix(self) -> DVec4 {
        if self == Self::Color {
            DVec4::W
        } else {
            DVec4::ZERO
        }
    }

    pub(super) fn zero(self) -> Value {
        self.value([0.; 4])
            .expect("zero is valid for every attribute type")
    }

    pub(super) fn encode(self, rows: impl IntoIterator<Item = Channels>) -> Result<Value, String> {
        self.encode_domain(rows, None)
    }
    pub(super) fn encode_domain(
        self,
        rows: impl IntoIterator<Item = Channels>,
        unit: Option<Unit>,
    ) -> Result<Value, String> {
        let list = rows
            .into_iter()
            .map(|row| self.domain_value(row, unit))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Value::List(crate::List::typed(self.domain_ty(unit), list)))
    }
    pub(super) fn channels(self, value: &Value) -> Result<Channels, String> {
        let mut x = [0.; 4];
        match self {
            Kind::Scalar => x[0] = guides::scalar(value)?,
            Kind::Vector(n) => {
                let components = value.list()?;
                if components.len() != n {
                    return Err("inconsistent attribute vector size".into());
                }
                for (dst, v) in x.iter_mut().zip(components) {
                    *dst = guides::scalar(v)?;
                }
            }
            Kind::Bool => x[0] = f64::from(value.boolean()?),
            Kind::Color => {
                let Value::Color(c) = value else {
                    return Err("expected a color attribute".into());
                };
                x = panko::Color::from(c.srgba()?)
                    .to_linear()
                    .to_array()
                    .map(f64::from);
            }
        }
        Ok(x)
    }

    pub(super) fn decode_rows(self, column: &crate::List) -> Result<Vec<Channels>, String> {
        column.iter().map(|v| self.channels(v)).collect()
    }
}

fn field_type(cache: bool) -> Type {
    // JSON encodes both Color and float4 as four numbers. Keep the tag in
    // serialized caches so the reader can distinguish these two field types.
    let mut fields: Vec<_> = TYPES
        .into_iter()
        .map(|(_, k)| {
            if cache && k == Kind::Color {
                Type::record([("colors", Type::list(Type::Color))])
            } else {
                Type::list(k.ty())
            }
        })
        .collect();
    if cache {
        fields.push(Type::record([("empty", Type::String)]));
    }
    Type::Union(fields)
}

pub(super) fn cached_field(values: &Value, baking: bool) -> Result<Option<Value>, String> {
    if baking {
        let kind = Kind::read(values)?;
        if values.list()?.is_empty() {
            let name = TYPES.iter().find(|(_, k)| *k == kind).unwrap().0;
            return Ok(Some(Value::record([("empty", Value::String(name.into()))])));
        }
        if kind == Kind::Color {
            return Ok(Some(Value::record([("colors", values.clone())])));
        }
    } else if let Value::Record(row) = values {
        let args = Args::new(row);
        return Ok(Some(if let Some(colors) = args.get("colors") {
            colors.clone()
        } else {
            Kind::named(args.str("empty")?)?.encode([])?
        }));
    }
    Ok(None)
}

pub(crate) fn column_type(cache: bool) -> Type {
    let values = field_type(cache);
    Type::record([
        ("name", Type::String),
        ("domain", Type::String),
        ("values", values),
    ])
}

pub(super) fn columns(items: Vec<Value>) -> Value {
    Value::List(crate::List::typed(column_type(false), items))
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut params = vec![("mesh", Series::ty(), true)];
    let output = match op {
        Op::Names => Type::list(Type::String),
        Op::SampleAttribute | Op::Store => {
            params.extend([
                (
                    "values",
                    if op == Op::Store {
                        field_type(false)
                    } else {
                        Type::list(Type::Unknown)
                    },
                    true,
                ),
                ("domain", Type::String, false),
            ]);
            match op {
                Op::Store => {
                    params.extend([
                        ("name", Type::String, true),
                        ("selection", Type::list(Type::Bool), false),
                    ]);
                    Series::ty()
                }
                _ => {
                    params.extend([
                        ("faces", Type::list(NUM), true),
                        ("barycentric", points_type(3, Unit::Number), true),
                    ]);
                    Type::list(Type::Unknown)
                }
            }
        }
        _ => {
            params.push(("name", Type::String, true));
            match op {
                Op::HasAttribute => Type::Bool,
                Op::Rename => {
                    params.push(("new_name", Type::String, true));
                    Series::ty()
                }
                Op::Remove => Series::ty(),
                Op::Attribute => {
                    params.extend([
                        ("domain", Type::String, false),
                        (
                            "data_type",
                            Type::string_choices(TYPES.map(|(name, _)| name)),
                            false,
                        ),
                        (
                            "fallback",
                            Type::Union(TYPES.map(|(_, k)| k.ty()).into()),
                            false,
                        ),
                    ]);
                    Type::list(Type::Unknown)
                }
                _ => unreachable!(),
            }
        }
    };
    (params, output)
}

pub(super) fn requested(name: Option<&str>, fallback: Option<&Type>) -> Result<Kind, String> {
    let default = fallback.map(Kind::infer).transpose()?;
    let kind = name
        .map(Kind::named)
        .transpose()?
        .or(default)
        .unwrap_or(Kind::Scalar);
    if default.is_some_and(|d| d != kind) {
        return Err("attribute fallback and data_type must agree".into());
    }
    Ok(kind)
}

pub(super) fn sampled_type(ty: &Type) -> Result<Type, String> {
    let Type::List(item, _) = ty else {
        return Err("expected a homogeneous field list".into());
    };
    let (kind, unit) = Kind::domain(item)?;
    Ok(Type::list(kind.domain_ty(unit)))
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    match op {
        Op::SampleAttribute => sampled_type(&args["values"]),
        Op::Attribute => {
            let name = match args.get("data_type") {
                Some(Type::StringLiteral(s)) => Some(s.as_ref()),
                None => None,
                _ => return Err("expected a literal attribute data_type".into()),
            };
            Ok(Type::list(requested(name, args.get("fallback"))?.ty()))
        }
        _ => unreachable!(),
    }
}

pub(super) struct Sources<'a> {
    faces: &'a [[usize; 3]],
    pub(super) copy_normals: bool,
    edges: std::cell::OnceCell<BTreeMap<[usize; 2], usize>>,
}
impl<'a> Sources<'a> {
    pub fn new(faces: &'a [[usize; 3]]) -> Self {
        Self {
            faces,
            copy_normals: false,
            edges: Default::default(),
        }
    }
}

// Face edits preserve a map from each destination corner to its original corner.
// Derive the other domains lazily so unpainted meshes pay no connectivity cost.
pub(super) fn remap(
    a: Args<'_>,
    output: &Mesh,
    source: &Sources,
    corners: &[[usize; 3]],
    style: &mut ArgMap,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let input = Args::new(a.req("mesh")?.fields()?);
    let points = std::cell::LazyCell::new(|| {
        let mut ids: Vec<_> = (0..output.points.len()).collect();
        for (face, src) in output.faces.iter().zip(corners) {
            for (&i, &c) in face.iter().zip(src) {
                ids[i] = source.faces[c / 3][c % 3];
            }
        }
        ids
    });
    if source.copy_normals
        && let Some(normals) = input.opt_list("normals")?.filter(|v| !v.is_empty())
    {
        if normals.len() != input.list("points")?.len() {
            return Err("mesh normals must match its vertices".into());
        }
        let matrix = super::super::mesh_shader::model(input.get("model"))?
            .inverse()
            .transpose();
        let values = points
            .iter()
            .map(|&i| {
                read_vector(&normals[i], Unit::Number)
                    .map(|v| geometry::transform_normal(matrix, v))
            })
            .collect::<Result<Vec<_>, _>>()?;
        style.insert("normals".into(), vector_list(&values, Unit::Number)?);
    }
    let Some(attrs) = input.opt_list("attributes")?.filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    reserve(point_cost(
        attrs
            .len()
            .saturating_mul(output.points.len().max(corners.len() * 3)),
    ))?;
    let edges = std::cell::LazyCell::new(|| {
        let lookup = source.edges.get_or_init(|| {
            let mut lookup = BTreeMap::new();
            for face in source.faces {
                for j in 0..3 {
                    let (a, b) = (face[j], face[(j + 1) % 3]);
                    let index = lookup.len();
                    lookup.entry([a.min(b), a.max(b)]).or_insert(index);
                }
            }
            lookup
        });
        Topology::new(output)
            .edges
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (points[a], points[b]);
                lookup[&[a.min(b), a.max(b)]]
            })
            .collect::<Vec<_>>()
    });
    let mut out = Vec::new();
    for item in attrs {
        let mut fields = item.fields()?.clone();
        let attr = Args::new(&fields);
        let values = attr.list("values")?;
        let take = |i: usize| values.get(i).cloned().ok_or("invalid attribute length");
        let v: Result<Vec<_>, _> = match attr.str("domain")? {
            "point" => points.iter().copied().map(take).collect(),
            "edge" => edges.iter().copied().map(take).collect(),
            "face" => corners.iter().map(|c| take(c[0] / 3)).collect(),
            "corner" => corners.iter().flatten().copied().map(take).collect(),
            _ => return Err("invalid attribute domain".into()),
        };
        let kind = Kind::read(attr.req("values")?)?;
        fields.insert(
            "values".into(),
            Value::List(crate::List::typed(kind.ty(), v?)),
        );
        out.push(Value::Record(fields));
    }
    style.insert("attributes".into(), columns(out));
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Enable {
        return Ok(if a.req("enabled")?.boolean()? {
            Value::some(a.req("value")?.clone())
        } else {
            Value::None
        });
    }
    let mut fields = a.req("mesh")?.fields()?.clone();
    let mut attrs: Vec<_> = Args::new(&fields)
        .opt_list("attributes")?
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let name_of = |item: &Value| -> Result<Arc<str>, String> {
        Ok(Args::new(item.fields()?).str("name")?.into())
    };
    let names = attrs.iter().map(name_of).collect::<Result<Vec<_>, _>>()?;
    reserve(point_cost(names.len()))?;
    if op == Op::Names {
        return Ok(Value::List(names.into_iter().map(Value::String).collect()));
    }
    let name = a.str_or("name", "")?;
    let found = names.iter().position(|s| s.as_ref() == name);
    if matches!(
        op,
        Op::Store | Op::Remove | Op::Rename | Op::Attribute | Op::HasAttribute
    ) && name.is_empty()
    {
        return Err("attribute name is empty".into());
    }
    if op == Op::HasAttribute {
        return Ok(Value::Bool(found.is_some()));
    }
    if matches!(op, Op::Remove | Op::Rename) {
        let i = found.ok_or("attribute does not exist")?;
        if op == Op::Remove {
            attrs.remove(i);
        } else {
            let new = a.str("new_name")?;
            if new.is_empty() || names.iter().any(|s| s.as_ref() == new) {
                return Err("attribute name must be nonempty and unused".into());
            }
            let mut attr = attrs[i].fields()?.clone();
            attr.insert("name".into(), Value::String(new.into()));
            attrs[i] = Value::Record(attr);
        }
        fields.insert("attributes".into(), columns(attrs));
        return Ok(Value::Record(fields));
    }
    let (mesh, graph) = topology::mesh_or_network(a, &mut reserve)?;
    let edges = graph.as_ref().map_or(0, |g| g.edges.len());
    let mut budget = point_cost(mesh.points.len() + mesh.faces.len() * 3 + edges);
    budget.work *= 16;
    reserve(budget)?;
    let topology = std::cell::LazyCell::new(|| graph.unwrap_or_else(|| Topology::new(&mesh)));
    if op == Op::Attribute {
        let fallback = a.get("fallback");
        let kind = requested(a.opt_str("data_type")?, fallback.map(Value::ty).as_ref())?;
        let Some(i) = found else {
            let value = fallback.ok_or("attribute does not exist")?;
            let len = size(&mesh, &topology, a.str_or("domain", "point")?)?;
            return Ok(Value::List(crate::List::typed(
                kind.ty(),
                vec![value.clone(); len],
            )));
        };
        let source = Args::new(attrs[i].fields()?);
        let domain = source.str("domain")?;
        let field = source.req("values")?;
        let actual = Kind::read(field)?;
        if actual != kind {
            return Err(format!(
                "attribute '{name}' contains {}, requested {}",
                actual.ty(),
                kind.ty()
            ));
        }
        return adapt(&mesh, &topology, field, domain, a.str_or("domain", domain)?);
    }
    let domain = a.str_or("domain", "point")?;
    let field = a.req("values")?;
    if op == Op::Store {
        let count = size(&mesh, &topology, domain)?;
        if field.list()?.len() != count {
            return Err(format!("expected one value per {domain}"));
        }
        Kind::read(field)?;
        let values = named::selected_values(a, field, &mut reserve, |_| {
            found
                .map(|i| {
                    let prev = Args::new(attrs[i].fields()?);
                    adapt(
                        &mesh,
                        &topology,
                        prev.req("values")?,
                        prev.str("domain")?,
                        domain,
                    )
                })
                .transpose()
        })?;
        let item = Value::record([
            ("name", Value::String(name.into())),
            ("domain", Value::String(domain.into())),
            ("values", values),
        ]);
        if let Some(i) = found {
            attrs[i] = item
        } else {
            attrs.push(item)
        }
        fields.insert("attributes".into(), columns(attrs));
        return Ok(Value::Record(fields));
    }
    let faces = a.list("faces")?;
    let weights = read_points::<3>(a.req("barycentric")?, Unit::Number)?;
    if faces.len() != weights.len() {
        return Err("expected one weight triple per sample".into());
    }
    reserve(point_cost(faces.len()))?;
    let rows = faces
        .iter()
        .zip(weights)
        .map(|(face, w)| Ok(Some((face.number()?.usize()?, w))));
    sample(&mesh, &topology, field, domain, rows, None)
}

pub(super) fn sample(
    mesh: &Mesh,
    topology: &std::cell::LazyCell<Topology, impl FnOnce() -> Topology>,
    field: &Value,
    domain: &str,
    rows: impl Iterator<Item = Result<Option<(usize, [f64; 3])>, String>>,
    captured: Option<Op>,
) -> Result<Value, String> {
    let Value::List(values) = field else {
        return Err("expected an attribute list".into());
    };
    let (kind, unit) = Kind::domain(&values.element_type)?;
    if values.len() != size(mesh, topology, domain)? {
        return Err(format!("expected one value per {domain}"));
    }
    let read = |i: usize| kind.channels(&values[i]).map(DVec4::from_array);
    let mut result = Vec::with_capacity(rows.size_hint().0);
    'samples: for hit in rows {
        let Some((i, w)) = hit? else {
            result.push(kind.domain_value([0.; 4], unit)?);
            continue;
        };
        let face = mesh.faces.get(i).ok_or("sample face out of range")?;
        if domain == "face" {
            let weight = w.into_iter().sum::<f64>();
            result.push(if captured == Some(Op::UvSample) && weight != 1. {
                kind.domain_value((read(i)? * weight).to_array(), unit)?
            } else {
                values[i].clone()
            });
            continue;
        }
        let mut row = DVec4::ZERO;
        for (j, factor) in w.into_iter().enumerate() {
            if factor == 0. {
                continue;
            }
            let index = match domain {
                "point" => face[j],
                "corner" => 3 * i + j,
                "edge" => {
                    let edges = topology.face_edges[i];
                    let pair = read(edges[j])? + read(edges[(j + 2) % 3])?;
                    row += if kind == Kind::Bool {
                        DVec4::splat(f64::from(pair.x == 2.))
                    } else {
                        pair * 0.5
                    } * factor;
                    continue;
                }
                _ => unreachable!(),
            };
            if factor == 1. && w[(j + 1) % 3] == 0. && w[(j + 2) % 3] == 0. {
                result.push(values[index].clone());
                continue 'samples;
            }
            row += read(index)? * factor;
        }
        if matches!(captured, Some(Op::UvSample | Op::Distribute)) && kind == Kind::Bool {
            // Apply the Boolean threshold at the source socket's precision.
            row.x = f64::from(row.x as f32);
        }
        result.push(kind.domain_value(row.to_array(), unit)?);
    }
    Ok(Value::List(crate::List::typed(
        kind.domain_ty(unit),
        result,
    )))
}

pub(super) fn size(
    mesh: &Mesh,
    topology: &impl std::ops::Deref<Target = Topology>,
    domain: &str,
) -> Result<usize, String> {
    match domain {
        "point" => Ok(mesh.points.len()),
        "edge" => Ok(topology.edges.len()),
        "face" => Ok(mesh.faces.len()),
        "corner" => Ok(mesh.faces.len() * 3),
        _ => Err("expected point, edge, face or corner domain".into()),
    }
}

pub(super) fn broadcast_curves(
    curves: &crate::Values,
    field: &Value,
    total: usize,
) -> Result<Value, String> {
    let Value::List(values) = field else {
        return Err("expected curve attribute list".into());
    };
    if values.len() != curves.len() {
        return Err("expected one value per curve".into());
    }
    let mut output = Vec::with_capacity(total);
    for (curve, value) in curves.iter().zip(values.iter()) {
        output.extend(std::iter::repeat_n(value.clone(), curve.list()?.len()));
    }
    Ok(Value::List(crate::List::from_values(
        values.element_type.clone(),
        output.into(),
    )))
}

pub(super) fn adapt(
    mesh: &Mesh,
    topology: &impl std::ops::Deref<Target = Topology>,
    field: &Value,
    domain: &str,
    target: &str,
) -> Result<Value, String> {
    let Value::List(column) = field else {
        return Err("expected attribute list".into());
    };
    if column.len() != size(mesh, topology, domain)? {
        return Err(format!("expected one value per {domain}"));
    }
    if domain == target {
        return Ok(field.clone());
    }
    let (kind, unit) = Kind::domain(&column.element_type)?;
    let values = kind.decode_rows(column)?;
    let mut sums = vec![DVec4::ZERO; size(mesh, topology, target)?];
    let mut counts = vec![0usize; sums.len()];
    let mut add = |src: usize, dst: usize| {
        sums[dst] += DVec4::from_array(values[src]);
        counts[dst] += 1;
    };
    if matches!((domain, target), ("point", "edge") | ("edge", "point")) {
        for (e, ends) in topology.edges.iter().enumerate() {
            for &v in ends {
                if target == "edge" {
                    add(v, e);
                } else {
                    add(e, v);
                }
            }
        }
    } else {
        for (i, tri) in mesh.faces.iter().enumerate() {
            for j in 0..3 {
                let id = |d: &str| match d {
                    "point" => tri[j],
                    "edge" => topology.face_edges[i][j],
                    "face" => i,
                    _ => i * 3 + j,
                };
                add(id(domain), id(target));
                if domain == "corner" && target == "edge" {
                    add(id(domain), topology.face_edges[i][(j + 2) % 3]);
                }
                if domain == "edge" && target == "corner" {
                    add(topology.face_edges[i][(j + 2) % 3], id(target));
                }
            }
        }
    }
    // Face selections spread to any incident point or edge. A selected
    // edge also selects both endpoints. The remaining reductions need all
    // incident elements to be selected, and loose vertices remain clear.
    let any = matches!(
        (domain, target),
        ("face", "point" | "edge") | ("edge", "point")
    );
    // A loose edge endpoint has no corners to veto a nonempty corner
    // selection. Fully isolated vertices and an empty source stay clear.
    let corner_selection =
        kind == Kind::Bool && domain == "corner" && target == "point" && !values.is_empty();
    let rows = sums
        .into_iter()
        .zip(counts)
        .enumerate()
        .map(|(i, (sum, n))| {
            if n == 0 && corner_selection && !topology.neighbors[i].is_empty() {
                [1.; 4]
            } else if n == 0 {
                kind.empty_mix().to_array()
            } else if kind == Kind::Bool {
                let selected = if any { sum.x > 0. } else { sum.x == n as f64 };
                [f64::from(selected); 4]
            } else {
                (sum / n as f64).to_array()
            }
        });
    kind.encode_domain(rows, unit)
}

// Triangle refinement interpolates continuous values at edge midpoints. The two
// triangles of an extruded wall use the original boundary corner values.
pub(super) fn refine(
    style: &mut ArgMap,
    graph: &Topology,
    output: &Mesh,
    extrude: bool,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let Some(attrs) = style
        .get("attributes")
        .or_else(|| style.get("mesh")?.fields().ok()?.get("attributes"))
    else {
        return Ok(());
    };
    let attrs = attrs.list()?;
    if attrs.is_empty() {
        return Ok(());
    }
    let n = graph.neighbors.len();
    let faces = graph.face_edges.len();
    let limit = output.points.len().max(output.faces.len() * 3);
    reserve(point_cost(attrs.len().saturating_mul(limit)))?;
    let boundary = || {
        graph.corners.iter().filter_map(|c| match c.as_slice() {
            [i] => Some(*i),
            _ => None,
        })
    };
    let edges = std::cell::LazyCell::new(|| Topology::new(output).edges);
    let inherited = std::cell::LazyCell::new(|| {
        let lookup = graph
            .edges
            .iter()
            .enumerate()
            .map(|(i, &[a, b])| ([a.min(b), a.max(b)], i))
            .collect::<BTreeMap<_, _>>();
        edges
            .iter()
            .map(|&[u, v]| {
                let (a, b) = (u % n, v % n);
                if a == b {
                    Err(a)
                } else {
                    Ok(lookup[&[a.min(b), a.max(b)]])
                }
            })
            .collect::<Vec<_>>()
    });
    let mut result = Vec::with_capacity(attrs.len());
    for item in attrs {
        let mut fields = item.fields()?.clone();
        let field = Args::new(&fields);
        let original = field.req("values")?;
        let domain = field.str("domain")?;
        let size = match domain {
            "point" => n,
            "face" => faces,
            "edge" => graph.edges.len(),
            "corner" => 3 * faces,
            _ => return Err("invalid attribute domain".into()),
        };
        if size != original.list()?.len() {
            return Err("incorrect source attribute length".into());
        }
        let kind = Kind::read(original)?;
        let values = original.list()?;
        // Keep copied values exact. Decode and encode only new samples.
        let mut out = Vec::new();
        let midpoint = |a: &Value, b: &Value| {
            let a = kind.channels(a)?;
            let b = kind.channels(b)?;
            kind.value(std::array::from_fn(|i| (a[i] + b[i]) * 0.5))
        };
        match domain {
            "point" => {
                out.extend(values.iter().cloned());
                if extrude {
                    out.extend(values.iter().cloned())
                } else {
                    for &[a, b] in &graph.edges {
                        out.push(midpoint(&values[a], &values[b])?)
                    }
                }
            }
            "face" => {
                for v in values {
                    out.extend(std::iter::repeat_n(v.clone(), if extrude { 2 } else { 4 }))
                }
                if extrude {
                    for c in boundary() {
                        out.extend(std::iter::repeat_n(values[c / 3].clone(), 2))
                    }
                }
            }
            "corner" => {
                for i in (0..size).step_by(3) {
                    let (a, b, c) = (&values[i], &values[i + 1], &values[i + 2]);
                    if extrude {
                        out.extend([a, c, b, a, b, c].into_iter().cloned())
                    } else {
                        let (u, v, w) = (midpoint(a, b)?, midpoint(b, c)?, midpoint(c, a)?);
                        out.extend(
                            [a, &u, &w, &u, b, &v, &w, &v, c, &u, &v, &w]
                                .into_iter()
                                .cloned(),
                        );
                    }
                }
                if extrude {
                    for i in boundary() {
                        let (a, b) = (&values[i], &values[i / 3 * 3 + (i + 1) % 3]);
                        out.extend([a, b, b, a, b, a].into_iter().cloned());
                    }
                }
            }
            "edge" if extrude => {
                let mut incident = vec![DVec4::ZERO; n];
                for (&[a, b], v) in graph.edges.iter().zip(values) {
                    let v = DVec4::from_array(kind.channels(v)?);
                    incident[a] += v;
                    incident[b] += v;
                }
                for id in inherited.iter() {
                    out.push(match *id {
                        Ok(i) => values[i].clone(),
                        Err(v) => {
                            kind.value((incident[v] / graph.neighbors[v].len() as f64).to_array())?
                        }
                    })
                }
            }
            "edge" => {
                for &[a, b] in edges.iter() {
                    let (i, j) = (a.min(b), a.max(b));
                    out.push(if i < n {
                        values[j - n].clone()
                    } else {
                        midpoint(&values[i - n], &values[j - n])?
                    })
                }
            }
            _ => unreachable!(),
        }
        fields.insert(
            "values".into(),
            Value::List(crate::List::typed(kind.ty(), out)),
        );
        result.push(Value::Record(fields));
    }
    style.insert("attributes".into(), columns(result));
    Ok(())
}
