//! A deferred field declares the geometry inputs it needs in its parameter type.
use super::*;
use std::collections::BTreeMap;

pub fn signature<'a>(
    ty: &'a Type,
    grid: Option<(Op, &str)>,
) -> Result<(&'a Type, &'a Type, Option<Type>), String> {
    if let Type::Function(sig) = ty
        && sig.capabilities.is_pure()
        && !sig.mutates
        && sig.generics.is_empty()
        && sig.default_count == 0
        && let [parameter] = sig.parameters.as_slice()
        && parameter.kind == crate::BindingKind::Let
        && matches!(parameter.ty, Type::Record(_))
    {
        if sig.result.contains_function()
            || sig.result.contains_animation()
            || sig.result.contains_signal()
        {
            return Err("field callbacks cannot return functions, animations or signals".into());
        }
        let mut columns = row_request(&parameter.ty)?;
        if let (Some(Type::Record(inputs)), Some((op, socket))) = (&mut columns, grid)
            && op.active_rows()
        {
            inputs.insert("topology".into(), Type::list(Type::Bool));
            if op == Op::GridField && socket != "selection" {
                inputs.insert("exterior".into(), parameter.ty.clone());
            }
        }
        return Ok((&parameter.ty, &sig.result, columns));
    }
    Err("expected a pure, non-generic field function with one required record parameter".into())
}

pub(super) fn fields(ty: &Type) -> Result<&BTreeMap<String, Type>, String> {
    match ty {
        Type::Record(fields) => Ok(fields),
        _ => Err(format!("expected a field context record, got {ty}")),
    }
}

const INPUTS: [(&str, &str, Op); 9] = [
    ("index", "indices", Op::InputIndex),
    ("id", "ids", Op::InputId),
    ("position", "positions", Op::InputPosition),
    ("normal", "normals", Op::InputNormal),
    ("radius", "radii", Op::InputRadius),
    ("tilt", "tilts", Op::InputTilt),
    ("cyclic", "cyclic", Op::InputCyclic),
    ("tangent", "tangents", Op::InputTangent),
    ("endpoint", "endpoints", Op::EndpointSelection),
];

fn input(name: &str) -> Result<Op, String> {
    INPUTS
        .iter()
        .find_map(|&(_, k, op)| (k == name).then_some(op))
        .ok_or_else(|| format!("unknown field context input {name}"))
}

fn column_name(name: &str, ty: &Type) -> Option<&'static str> {
    match name {
        "attribute" => Some("attributes"),
        "voxel" => Some("voxels"),
        "value" => Some("values"),
        "active" => Some("activity"),
        "tile" => Some("tiles"),
        "extent" => Some("extents"),
        "cyclic" if *ty != Type::Bool => None,
        _ => INPUTS
            .iter()
            .find_map(|&(k, column, _)| (k == name).then_some(column)),
    }
}

// A row function requests one element of each projected column. Resolve these
// columns once on the original geometry, then gather just the selected rows.
pub fn row_request(request: &Type) -> Result<Option<Type>, String> {
    let requested = fields(request)?;
    if !requested
        .iter()
        .any(|(name, ty)| column_name(name, ty).is_some())
    {
        return Ok(None);
    }
    let mut columns = BTreeMap::from([("count".to_owned(), NUM)]);
    for (name, ty) in requested {
        match column_name(name, ty) {
            Some("attributes") => {
                let attrs = fields(ty)?
                    .iter()
                    .map(|(k, item)| (k.clone(), Type::list(item.clone())));
                columns.insert("attributes".into(), Type::record(attrs));
            }
            Some(column) => {
                columns.insert(column.into(), Type::list(ty.clone()));
            }
            None if matches!(
                name.as_str(),
                "geometry"
                    | "domain"
                    | "count"
                    | "exists"
                    | "origin"
                    | "spacing"
                    | "size"
                    | "basis"
            ) =>
            {
                columns.insert(name.clone(), ty.clone());
            }
            None => {
                return Err(format!(
                    "invalid row input {name}, use singular field names"
                ));
            }
        }
    }
    Ok(Some(Type::Record(columns)))
}

pub fn row_count(columns: &Value) -> Result<usize, String> {
    Args::new(columns.fields()?).req("count")?.number()?.usize()
}

pub fn row_input(columns: &Value, request: &Type, i: usize) -> Result<Value, String> {
    let source = Args::new(columns.fields()?);
    if let Some(exterior) = source.opt("exterior")
        && i == row_count(columns)?
    {
        return Ok(exterior.clone());
    }
    let at = |column: &Value| {
        column
            .list()?
            .get(i)
            .cloned()
            .ok_or_else(|| format!("field row {i} out of range"))
    };
    let mut row = ArgMap::new();
    for (name, ty) in fields(request)? {
        let value = match column_name(name, ty) {
            Some("attributes") => {
                let mut attrs = ArgMap::new();
                for (k, column) in source.fields("attributes")? {
                    attrs.insert(k.clone(), at(column)?);
                }
                Value::Record(attrs)
            }
            Some(column) => at(source.req(column)?)?,
            None => source.req(name)?.clone(),
        };
        row.insert(name.clone(), value);
    }
    Ok(Value::Record(row))
}

// NamedAttribute3D uses its fallback both as a neutral value and as the
// desired conversion type, including for dynamically stored mesh attributes.
fn fallback(column: &Type) -> Result<Value, String> {
    let Type::List(item, crate::ListLength::Unknown) = column else {
        return Err(format!(
            "expected an attribute column of variable length, got {column}"
        ));
    };
    let default = lookup::default_value(item)?;
    if !item.accepts(&default.ty()) {
        return Err(format!("unsupported attribute type {item}"));
    }
    Ok(default)
}

pub fn check(geometry: &Type, request: &Type) -> Result<(), String> {
    elements::geometry_types(geometry)?;
    let args = BTreeMap::from([("geometry".to_owned(), geometry.clone())]);
    for (key, ty) in fields(request)? {
        let actual = match key.as_str() {
            "count" => NUM,
            "domain" => Type::String,
            "geometry" => geometry.clone(),
            "attributes" | "exists" => {
                for (name, column) in fields(ty)? {
                    if name.is_empty() {
                        return Err("expected a nonempty attribute name".into());
                    }
                    if key == "exists" {
                        if *column != Type::Bool {
                            return Err(format!("expected Bool for exists.{name}"));
                        }
                    } else {
                        let mut read = args.clone();
                        read.insert("name".into(), Type::StringLiteral(name.as_str().into()));
                        read.insert("fallback".into(), fallback(column)?.ty());
                        named::checked_result(Op::Attribute, &read, Type::Unknown)?;
                    }
                }
                continue;
            }
            name => {
                let op = input(name)?;
                checked_result(op, &args, op.signature().1)?
            }
        };
        if !ty.accepts(&actual) {
            return Err(format!(
                "field context {key} supplies {actual}, requested {ty}"
            ));
        }
    }
    Ok(())
}

pub(super) fn project(
    geometry: &Value,
    domain: &str,
    request: &Type,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let requested = fields(request)?;
    let args = ArgMap::from_iter([
        ("geometry".to_owned(), geometry.clone()),
        ("domain".to_owned(), Value::String(domain.into())),
    ]);
    let mut out = ArgMap::new();
    let mut count = None;
    for (key, ty) in requested {
        let value = match key.as_str() {
            "count" | "indices" => continue,
            "domain" | "geometry" => args[key].clone(),
            "attributes" | "exists" => {
                let mut columns = ArgMap::new();
                for (name, column) in fields(ty)? {
                    let mut read = args.clone();
                    read.insert("name".into(), Value::String(name.as_str().into()));
                    let op = if key == "exists" {
                        Op::HasAttribute
                    } else {
                        read.insert("fallback".into(), fallback(column)?);
                        Op::Attribute
                    };
                    let value = named::evaluate(op, Args::new(&read), &mut reserve)?;
                    if op == Op::Attribute {
                        count = Some(value.list()?.len());
                    }
                    columns.insert(name.clone(), value);
                }
                Value::Record(columns)
            }
            name => {
                let values = input(name)?.evaluate(&args, &mut reserve)?;
                count = Some(values.list()?.len());
                values
            }
        };
        out.insert(key.clone(), value);
    }
    // Reuse a projected column's row count instead of decoding the mesh again.
    if requested.contains_key("count") || requested.contains_key("indices") {
        let n = match count {
            Some(n) => n,
            None => context::field_count(Args::new(&args), &mut reserve)?,
        };
        if requested.contains_key("count") {
            out.insert("count".into(), Value::scalar(n as u64));
        }
        if requested.contains_key("indices") {
            reserve(point_cost(n))?;
            out.insert("indices".into(), topology::indices(0..n));
        }
    }
    Ok(Value::Record(out))
}

pub fn row_result_type(result: &Type, record: bool, projection: &Type) -> Result<Type, String> {
    column_types(result, record, fields(projection)?.contains_key("exterior"))
}

fn column_types(result: &Type, record: bool, exterior: bool) -> Result<Type, String> {
    let column = |ty: &Type| {
        let item = ty.clone().widen_literals();
        let list = Type::list(item.clone());
        if exterior {
            Type::record([("samples", list), ("background", item)])
        } else {
            list
        }
    };
    if !record {
        return Ok(column(result));
    }
    let cols = fields(result)?;
    if cols.is_empty() {
        return Err("expected at least one field in a row result".into());
    }
    Ok(Type::record(
        cols.iter().map(|(k, v)| (k.clone(), column(v))),
    ))
}

// Reserve storage before collecting rows. The caller charges the individual
// results too, as their nested values can have data-dependent sizes.
pub fn row_cost(result: &Type, record: bool, input: &Value) -> Result<(usize, NativeCost), String> {
    let n = row_count(input)?;
    let exterior = input.fields()?.contains_key("exterior");
    let (width, keys) = match (result, record) {
        (Type::Record(cols), true) => (
            cols.len(),
            cols.keys().fold(0_usize, |total, k| {
                total
                    .saturating_add(k.len())
                    .saturating_add(size_of::<String>())
            }),
        ),
        _ => (1, 0),
    };
    let keys = if exterior {
        keys.saturating_add(
            width.saturating_mul(size_of::<String>() * 2 + "samples".len() + "background".len()),
        )
    } else {
        keys
    };
    let work = n
        .saturating_add(if exterior { 3 } else { 1 })
        .saturating_mul(width)
        .saturating_add(usize::from(record));
    let output_bytes = work.saturating_mul(size_of::<Value>()).saturating_add(keys);
    Ok((
        n,
        NativeCost {
            work,
            bytes: output_bytes
                .saturating_add(width.saturating_mul(size_of::<Vec<Value>>()))
                .saturating_add(keys),
            output_bytes,
        },
    ))
}

pub struct RowResults {
    mask: Option<Vec<bool>>,
    exterior: bool,
    ty: Type,
    columns: Vec<Vec<Value>>,
    n: usize,
}

fn masked_row(ty: &Type) -> Result<Value, String> {
    match ty {
        Type::Record(columns) => {
            let mut row = ArgMap::new();
            for (k, ty) in columns {
                row.insert(k.clone(), masked_row(ty)?);
            }
            Ok(Value::Record(row))
        }
        Type::List(item, _) if **item == matrices::matrix_type() => {
            vector_list(&DMat4::IDENTITY.to_cols_array_2d(), Unit::Number)
        }
        Type::List(..) if *ty == instance_matrices_type() => {
            super::super::mesh_shader::model_value(&DMat4::IDENTITY)
        }
        Type::List(item, _) => lookup::default_value(item),
        _ => unreachable!(),
    }
}

impl RowResults {
    pub fn new(
        result: &Type,
        record: bool,
        n: usize,
        input: &Value,
        selection: Option<&Value>,
    ) -> Result<Self, String> {
        if n > volume::MAX_VOXELS {
            return Err("field exceeds the row budget".into());
        }
        let source = input.fields()?;
        let exterior = source.contains_key("exterior");
        let mask = Op::row_mask(selection, source.get("topology"), n)?;
        let ty = column_types(result, record, false)?;
        let width = if let Type::Record(cols) = &ty {
            cols.len()
        } else {
            1
        };
        Ok(Self {
            ty,
            mask,
            exterior,
            columns: (0..width)
                .map(|_| Vec::with_capacity(n + usize::from(exterior)))
                .collect(),
            n,
        })
    }

    pub fn map<E>(
        mut self,
        max_iterations: usize,
        mut map: impl FnMut(usize) -> Result<Value, E>,
        err: impl Fn(String) -> E,
    ) -> Result<Value, E> {
        let mut visits = 0;
        let mut masked = None;
        for i in 0..self.n + usize::from(self.exterior) {
            let value = if i < self.n && self.mask.as_ref().is_some_and(|m| !m[i]) {
                if masked.is_none() {
                    masked = Some(masked_row(&self.ty).map_err(&err)?);
                }
                masked.as_ref().unwrap().clone()
            } else {
                if visits >= max_iterations {
                    return Err(err(format!(
                        "field exceeds the {max_iterations}-iteration limit at row {i}"
                    )));
                }
                visits += 1;
                map(i)?
            };
            self.push(value).map_err(&err)?;
        }
        Ok(self.finish())
    }

    fn push(&mut self, value: Value) -> Result<(), String> {
        if let Type::Record(names) = &self.ty {
            let Value::Record(row) = value else {
                return Err("expected a field record".into());
            };
            if !row.keys().eq(names.keys()) {
                return Err("field record keys differ from callback signature".into());
            }
            // Both the declared types and returned records are ordered by key.
            for (col, (_, v)) in self.columns.iter_mut().zip(row) {
                col.push(v);
            }
        } else {
            self.columns[0].push(value);
        }
        Ok(())
    }

    fn finish(self) -> Value {
        let mut values = self.columns.into_iter();
        let mut finish = |ty: Type| {
            let Type::List(item, _) = ty else {
                unreachable!()
            };
            let mut column = values.next().unwrap();
            let background = self.exterior.then(|| column.pop().unwrap());
            let samples = Value::List(crate::List::typed(*item, column));
            match background {
                None => samples,
                Some(bg) => Value::record([("samples", samples), ("background", bg)]),
            }
        };
        match self.ty {
            Type::Record(cols) => Value::record(cols.into_iter().map(|(k, ty)| (k, finish(ty)))),
            ty => finish(ty),
        }
    }
}
