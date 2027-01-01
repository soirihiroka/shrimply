//! Element order is shared by geometry, all attached columns and the index outputs.
use super::{guides::column, topology::indices, *};
use crate::{List, math::slice::integer};
use std::collections::BTreeMap;

const SOURCES: [&str; 8] = [
    "elements",
    "points",
    "batches",
    "curves",
    "mesh",
    "instances",
    "strands",
    "network",
];
type DomainNames = (&'static str, &'static str);
const POINT: DomainNames = ("point_fields", "point_indices");
const NETWORK_FIELDS: [DomainNames; 3] = [
    ("edge_fields", "edge_indices"),
    ("face_fields", "face_indices"),
    ("corner_fields", "corner_indices"),
];

pub(super) fn metadata() -> [(&'static str, Type, bool); 6] {
    [
        ("cyclic", Type::list(Type::Bool), false),
        ("ids", Type::list(NUM), false),
        ("point_ids", Type::list(NUM), false),
        ("radii", Type::list(LEN), false),
        ("tilts", Type::list(Type::angle()), false),
        ("colors", Type::list(Type::Color), false),
    ]
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let [cyclic, ids, point_ids, radii, tilts, colors] = metadata();
    let mut params = vec![
        ("geometry", Type::Unknown, false),
        ("elements", Type::list(Type::Unknown), false),
        ("curves", Type::list(points_type(3, Unit::Length)), false),
        ("domain", Type::String, false),
        cyclic,
        ("mesh", Series::ty(), false),
        ("instances", Series::ty(), false),
        ("strands", StrandInstances::ty(true), false),
        ("fields", Type::Unknown, false),
        ("point_fields", Type::Unknown, false),
        ids,
        point_ids,
        ("selection", selection_type(), false),
    ];
    match op {
        Op::DuplicateElements => {
            params.push(("amount", Type::union_of([NUM, Type::list(NUM)]), false))
        }
        Op::DeleteGeometry => params.push(("mode", Type::String, false)),
        Op::SortElements => params.extend([
            ("groups", Type::list(NUM), false),
            ("weights", Type::list(NUM), false),
            ("reverse", Type::Bool, false),
        ]),
        _ => {}
    }
    params.push(("network", network::ty(), false));
    params.extend(NETWORK_FIELDS.map(|(fields, _)| (fields, Type::Unknown, false)));
    params.extend([
        ("points", points_type(3, Unit::Length), false),
        (
            "batches",
            Type::union_of([
                Type::list(Series::ty()),
                Type::list(StrandInstances::ty(true)),
            ]),
            false,
        ),
        radii,
        tilts,
        colors,
    ]);
    (params, Type::Unknown)
}

pub(super) fn source(has: impl Fn(&str) -> bool) -> Result<&'static str, String> {
    let mut keys = SOURCES.into_iter().filter(|k| has(k));
    let (Some(key), None) = (keys.next(), keys.next()) else {
        return Err("supply exactly one geometry source".into());
    };
    if has("cyclic") && key != "curves" {
        return Err("cyclic requires curves".into());
    }
    if !matches!(key, "network" | "curves")
        && ["domain", "point_fields", "point_ids"]
            .into_iter()
            .any(&has)
    {
        return Err("domain, point_fields and point_ids require curves or a network".into());
    }
    if key != "network" && (has("mode") || NETWORK_FIELDS.iter().any(|&(name, _)| has(name))) {
        return Err("mode and edge, face or corner fields require a network".into());
    }
    if key == "network" && has("ids") {
        return Err("use point_ids for network point IDs".into());
    }
    if matches!(key, "mesh" | "network") && (has("radii") || has("tilts")) {
        return Err("radii and tilts require points, curves or placements".into());
    }
    if !matches!(key, "elements" | "points") && has("colors") {
        return Err("colors require points".into());
    }
    Ok(key)
}

fn variable(ty: &Type) -> Result<Type, String> {
    match ty {
        Type::List(item, _) => Ok(Type::list(*item.clone())),
        _ => Err("expected a list of elements or field values".into()),
    }
}

pub(super) fn field_record(name: &str, ty: &Type) -> Result<BTreeMap<String, Type>, String> {
    let Type::Record(fields) = ty else {
        return Err(format!("{name} requires a record of lists"));
    };
    fields
        .iter()
        .map(|(k, v)| Ok((k.clone(), variable(v)?)))
        .collect()
}

// Only persistent columns travel with geometry. Selections, source indices
// and duplicate indices describe a single operation, never the next edit.
fn columns() -> impl Iterator<Item = &'static str> {
    ["fields", POINT.0]
        .into_iter()
        .chain(NETWORK_FIELDS.map(|(k, _)| k))
}

pub(super) fn persistent(name: &str) -> bool {
    SOURCES.contains(&name)
        || matches!(
            name,
            "ids" | "point_ids" | "cyclic" | "radii" | "tilts" | "colors"
        )
        || columns().any(|k| k == name)
}

pub(super) fn carrier_types(
    args: &BTreeMap<String, Type>,
) -> Result<BTreeMap<String, Type>, String> {
    geometry_types(args.get("geometry").ok_or("expected geometry")?)
}

pub(super) fn geometry_types(ty: &Type) -> Result<BTreeMap<String, Type>, String> {
    let Type::Record(previous) = ty else {
        return Err("geometry requires an element result or a captured geometry record".into());
    };
    if previous.contains_key("curve_fields") {
        return Err(
            "use geometry on the curve operation to carry named curve and point fields".into(),
        );
    }
    let key = source(|k| previous.contains_key(k))?;
    if key == "network" && previous.contains_key("fields") {
        return Err("use explicit point_fields, edge_fields, face_fields or corner_fields when carrying network attributes".into());
    }
    let mut out = BTreeMap::new();
    for (k, expected, _) in signature(Op::CaptureAttribute).0 {
        if !persistent(k) {
            continue;
        }
        let Some(ty) = previous.get(k) else { continue };
        let actual = match (k, ty) {
            ("mesh" | "instances" | "strands", Type::Option(t)) => t.as_ref(),
            _ => ty,
        };
        if !expected.accepts(actual) {
            return Err(format!("invalid geometry.{k}, expected {expected}"));
        }
        if columns().any(|name| name == k) {
            field_record(k, ty)?;
        }
        out.insert(k.to_owned(), ty.clone());
    }
    Ok(out)
}

pub(super) fn carrier(a: Args<'_>) -> Result<ArgMap, String> {
    Ok(persistent_columns(a.fields("geometry")?))
}

pub(super) fn persistent_columns(source: &ArgMap) -> ArgMap {
    source
        .iter()
        .filter(|(k, _)| persistent(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub(super) fn merge_column_types(k: &str, ty: &Type, other: &Type) -> Result<Type, String> {
    let (Type::Record(mut old), Type::Record(extra)) = (ty.clone(), other) else {
        return Err(format!("{k} requires a record of lists"));
    };
    for (name, value) in extra {
        if old.insert(name.clone(), value.clone()).is_some() {
            return Err(format!("geometry already provides {k}.{name}"));
        }
    }
    Ok(Type::Record(old))
}

pub(super) fn merge_columns(k: &str, old: &Value, new: &Value) -> Result<Value, String> {
    let mut fields = old.fields()?.clone();
    for (name, value) in new.fields()? {
        if fields.insert(name.clone(), value.clone()).is_some() {
            return Err(format!("geometry already provides {k}.{name}"));
        }
    }
    Ok(Value::Record(fields))
}

pub(super) fn inherited_types(
    op: Op,
    args: &BTreeMap<String, Type>,
) -> Result<BTreeMap<String, Type>, String> {
    let mut merged = args.clone();
    merged.remove("geometry");
    for (key, ty) in &carrier_types(args)? {
        let k = key.as_str();
        if let Some(other) = merged.get(k) {
            if op != Op::CaptureAttribute || !columns().any(|name| name == k) {
                return Err(format!("geometry already provides {k}"));
            }
            merged.insert(k.into(), merge_column_types(k, ty, other)?);
        } else {
            merged.insert(k.into(), ty.clone());
        }
    }
    Ok(merged)
}

pub(super) fn inherited_values(a: Args<'_>) -> Result<ArgMap, String> {
    let mut merged = a.map.clone();
    merged.remove("geometry");
    for (k, old) in a.fields("geometry")? {
        if !persistent(k) {
            continue;
        }
        let value = if let Some(new) = merged.get(k) {
            merge_columns(k, old, new)?
        } else {
            old.clone()
        };
        merged.insert(k.clone(), value);
    }
    Ok(merged)
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    if op == Op::CaptureAttribute {
        let mut supplied = columns().filter_map(|k| args.get(k));
        if !matches!(supplied.next(), Some(Type::Record(fields)) if !fields.is_empty())
            || supplied.next().is_some()
        {
            return Err("capture requires one nonempty field record on a single domain".into());
        }
        if args.contains_key("domain") {
            return Err("select the capture domain with the field record name".into());
        }
    }
    let expanded;
    let args = if args.contains_key("geometry") {
        expanded = inherited_types(op, args)?;
        &expanded
    } else {
        args
    };
    let key = source(|k| args.contains_key(k))?;
    if op == Op::CaptureAttribute {
        if key == "network" && args.contains_key("fields") {
            return Err(
                "network capture requires point_fields, edge_fields, face_fields or corner_fields"
                    .into(),
            );
        }
        for name in columns() {
            if let Some(fields) = args.get(name) {
                field_record(name, fields)?;
            }
        }
        let mut out = args.clone();
        out.remove("selection");
        return Ok(Type::Record(out));
    }
    let ty = match key {
        "network" => network::ty(),
        "curves" if args.contains_key("domain") => Type::list(points_type(3, Unit::Length)),
        "elements" | "points" | "batches" | "curves" => variable(&args[key])?,
        "strands" => Type::opt(StrandInstances::ty(true)),
        _ => Type::opt(Series::ty()),
    };
    let mut out = vec![(key, ty), ("indices", Type::list(NUM))];
    if op == Op::DuplicateElements {
        out.push(("duplicate_indices", Type::list(NUM)));
    }
    if args.contains_key("ids")
        && (op != Op::DuplicateElements || matches!(key, "elements" | "points"))
    {
        out.push(("ids", Type::list(NUM)));
    }
    for name in ["radii", "tilts", "colors"] {
        if let Some(ty) = args.get(name) {
            out.push((name, variable(ty)?));
        }
    }
    if args.contains_key("point_ids") {
        out.push(("point_ids", Type::list(NUM)));
    }
    if args.contains_key("cyclic") {
        out.push(("cyclic", Type::list(Type::Bool)));
    }
    if matches!(key, "curves" | "network") {
        out.push((POINT.1, Type::list(NUM)));
    }
    if key == "network" {
        out.extend(NETWORK_FIELDS.map(|(_, indices)| (indices, Type::list(NUM))));
    }
    for name in columns() {
        if let Some(ty) = args.get(name) {
            out.push((name, Type::Record(field_record(name, ty)?)));
        }
    }
    let result = Type::record(out);
    Ok(if op == Op::SeparateGeometry {
        Type::record([("selection", result.clone()), ("inverted", result)])
    } else {
        result
    })
}

// Blender's group ID is the primary key, not a restriction on the destination slots.
pub(super) fn sorted(a: Args<'_>, selection: &[bool]) -> Result<Vec<usize>, String> {
    let n = selection.len();
    let groups = column(a, "groups", n)?;
    let reverse = a.bool_or("reverse", false)?;
    let weights = column(a, "weights", n)?;
    // Blender's point sort leaves curve controls in their original order.
    let preserve = a.get("curves").is_some() && a.opt_str("domain")? == Some("point");
    let mut keys = Vec::with_capacity(if preserve { 0 } else { n });
    for (i, &active) in selection.iter().enumerate() {
        let group = match groups {
            Some(values) => signed(&values[i])?,
            None => 0,
        };
        if active && !preserve {
            let w = match weights {
                Some(values) => values[i].number()?.value,
                None => crate::Fraction::from(0),
            };
            keys.push((group, if reverse { -w } else { w }, i));
        }
    }
    keys.sort_unstable();
    let mut result: Vec<_> = (0..n).collect();
    let slots = result.iter_mut().filter(|i| selection[**i]);
    for (slot, (_, _, i)) in slots.zip(keys) {
        *slot = i;
    }
    Ok(result)
}

fn duplicate_id(id: i32, copy: usize) -> i32 {
    if copy == 0 {
        id
    } else {
        hash_pair(id, copy as i32)
    }
}

pub(super) fn hash_one(value: i32) -> i32 {
    texture::hash(&[value as u32]) as i32
}

pub(super) fn seed_hash(value: i32, salt: i32) -> i32 {
    hash_pair(hash_one(value), salt)
}

pub(super) fn hash_pair(a: i32, b: i32) -> i32 {
    // The same third word as a three-input mix with a zero payload,
    // but the length in the initial state is eight bytes.
    texture::hash(&[a as u32, b as u32]) as i32
}

pub(super) fn hash_triple(a: i32, b: i32, c: i32) -> i32 {
    texture::hash(&[a as u32, b as u32, c as u32]) as i32
}

pub(super) fn gather(
    value: &Value,
    n: usize,
    rows: impl Iterator<Item = usize>,
) -> Result<Value, String> {
    let Value::List(list) = value else {
        return Err("expected a field list".into());
    };
    if list.len() != n {
        return Err(format!("expected {n} values per field"));
    }
    Ok(Value::List(List::from_values(
        list.element_type.clone(),
        rows.map(|i| list[i].clone()).collect(),
    )))
}

pub(super) fn validate_columns<'a>(
    value: &'a Value,
    name: &str,
    len: usize,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<&'a ArgMap, String> {
    let fields = value.fields()?;
    reserve(point_cost(fields.len()))?;
    for (k, field) in fields {
        if field.list()?.len() != len {
            return Err(format!("expected {len} values for {name}.{k}"));
        }
    }
    Ok(fields)
}

pub(super) fn gather_fields(
    fields: &Value,
    count: usize,
    map: &[usize],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let fields = fields.fields()?;
    reserve(point_cost(fields.len().saturating_mul(map.len() + 1)))?;
    let mut result = OrdMap::new();
    for (name, col) in fields {
        result.insert(name.clone(), gather(col, count, map.iter().copied())?);
    }
    Ok(Value::Record(result))
}

// Point operations emit monotonically increasing source indices (with repeats).
// Keep the surviving controls together, except that each duplicate is a new curve.
fn point_curves(
    input: &Value,
    offsets: &[usize],
    mut rows: &[usize],
    duplicate: bool,
) -> Result<(Value, Vec<usize>), String> {
    let source = input.list()?;
    if !duplicate && offsets.last() == Some(&rows.len()) {
        return Ok((input.clone(), (0..source.len()).collect()));
    }
    let mut curves = Vec::new();
    let mut parents = Vec::new();
    for (i, bounds) in offsets.windows(2).enumerate() {
        let count = rows.iter().take_while(|&&j| j < bounds[1]).count();
        if count == 0 {
            continue;
        }
        let width = if duplicate { 1 } else { count };
        for group in rows[..count].chunks(width) {
            let local = group.iter().map(|&j| j - bounds[0]);
            curves.push(gather(&source[i], bounds[1] - bounds[0], local)?);
            parents.push(i);
        }
        rows = &rows[count..];
    }
    Ok((
        Value::List(List::typed(points_type(3, Unit::Length), curves)),
        parents,
    ))
}

pub(super) fn signed(value: &Value) -> Result<i32, String> {
    integer(value.number()?)
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| "expected a signed 32-bit integer".into())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let original = a;
    let inherited;
    let a = if a.get("geometry").is_some() {
        inherited = inherited_values(a)?;
        Args::new(&inherited)
    } else {
        a
    };
    let key = source(|k| a.get(k).is_some())?;
    let input = a.opt(key).unwrap_or(&Value::None);
    let empty = matches!(input, Value::None);
    let edit = (key == "network")
        .then(|| network::Edit::read(a, &mut reserve))
        .transpose()?;
    let mut mesh = (!empty && key == "mesh")
        .then(|| geometry::Mesh::read(input))
        .transpose()?;
    let batch = (!empty && matches!(key, "instances" | "strands"))
        .then(|| instances::Batch::read(input))
        .transpose()?;
    let batch_list = if key == "batches" {
        Some(instances::batches(input, &mut reserve)?)
    } else {
        None
    };
    let n = match key {
        "batches" => batch_list.as_ref().unwrap().1,
        _ if empty => 0,
        "network" => edit.as_ref().unwrap().size(),
        "mesh" => mesh.as_ref().unwrap().faces.len(),
        "instances" | "strands" => batch.as_ref().unwrap().len(),
        _ => input.list()?.len(),
    };
    // Networks validate separate limits for vertices, edges and faces on read.
    if edit.is_none() && n > MAX_POINTS {
        return Err("element input exceeds limit".into());
    }
    let by_point = match (key, a.opt_str("domain")?) {
        ("curves", Some("point")) => true,
        ("curves", Some("curve")) | ("network", _) | (_, None) => false,
        _ => return Err("expected curve or point domain on curves".into()),
    };
    let stride = edit.as_ref().map_or(1, network::Edit::stride);
    reserve(point_cost(n))?;
    let mut offsets = vec![0usize];
    if key == "curves" {
        for curve in input.list()? {
            let len = curve.list()?.len();
            if len == 0 {
                return Err("expected at least one point per curve".into());
            }
            let end = offsets.last().unwrap().saturating_add(len);
            if end > MAX_POINTS {
                return Err("too many curve controls".into());
            }
            offsets.push(end);
        }
    }
    let point_count = edit
        .as_ref()
        .map_or_else(|| *offsets.last().unwrap(), |e| e.counts()[0]);
    let attr_count = if key == "curves" { point_count } else { n };
    for name in ["radii", "tilts", "colors"] {
        column(a, name, attr_count)?;
    }
    let size = if by_point { point_count } else { n };
    if by_point || op == Op::SortElements {
        reserve(NativeCost {
            work: if by_point {
                size
            } else {
                size * (1 + size.max(1).ilog2() as usize)
            },
            bytes: size
                * (size_of::<bool>()
                    + size_of::<usize>()
                    + if by_point {
                        size_of::<[usize; 2]>()
                    } else {
                        size_of::<(i32, crate::Fraction, usize)>()
                    }),
            output_bytes: 0,
        })?;
    }
    let mut read_ids = |name, count, retain| -> Result<Option<Vec<i32>>, String> {
        let retain = retain && op != Op::CaptureAttribute;
        let Some(values) = column(a, name, count)? else {
            return Ok(None);
        };
        reserve(NativeCost {
            work: count,
            bytes: if retain { count * size_of::<i32>() } else { 0 },
            output_bytes: 0,
        })?;
        // Duplication drops IDs on non-point domains, but still validate inputs.
        if !retain {
            for value in values {
                signed(value)?;
            }
            return Ok(None);
        }
        values
            .iter()
            .map(signed)
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    };
    let mut ids = read_ids(
        "ids",
        n,
        op != Op::DuplicateElements || matches!(key, "elements" | "points"),
    )?;
    let mut point_ids = read_ids("point_ids", point_count, true)?;
    if op == Op::CaptureAttribute {
        column(a, "cyclic", n)?;
        let [_, edges, faces] = edit.as_ref().map_or([0; 3], network::Edit::counts);
        let mut out = a.map.clone();
        out.remove("selection");
        for (name, len) in columns().zip([n, point_count, edges, faces, 3 * faces]) {
            let Some(value) = a.get(name) else {
                continue;
            };
            let fields = validate_columns(value, name, len, &mut reserve)?;
            // An all-selected capture shares its input columns unchanged.
            // Mask just the newly authored columns on this domain.
            if a.get("selection").is_some()
                && let Some(new) = original.get(name)
            {
                reserve(point_cost(len))?;
                let mask = topology::mask(a, len)?;
                if mask.iter().all(|&b| b) {
                    continue;
                }
                let mut result = fields.clone();
                reserve(point_cost(len.saturating_mul(new.fields()?.len())))?;
                let rows: Vec<_> = mask
                    .iter()
                    .enumerate()
                    .map(|(i, &keep)| if keep { i } else { len })
                    .collect();
                for (k, field) in new.fields()? {
                    let Value::List(list) = field else {
                        return Err("capture expects lists".into());
                    };
                    result.insert(k.clone(), lookup::lookup(list, &rows, None)?);
                }
                out.insert(name.into(), Value::Record(result));
            }
        }
        return Ok(Value::Record(out));
    }
    let selected = topology::mask(a, size)?;
    let mut copies = Vec::new();
    let subset = |active| {
        selected
            .iter()
            .enumerate()
            .filter_map(move |(i, &b)| (b == active).then_some(i))
    };
    let rows = match op {
        Op::SeparateGeometry => subset(true).collect(),
        Op::DeleteGeometry => subset(false).collect(),
        Op::SortElements => sorted(a, &selected)?,
        Op::DuplicateElements => {
            let (constant, amounts) = match a.get("amount") {
                Some(Value::List(_)) => (0, column(a, "amount", size)?),
                Some(v) => (signed(v)?, None),
                None => (1, None),
            };
            let mut total = 0;
            let limit = MAX_POINTS / if key == "mesh" { 3 } else { stride };
            let mut counts = Vec::with_capacity(size);
            for i in subset(true) {
                let count = amounts.map_or(Ok(constant), |v| signed(&v[i]))?.max(0) as usize;
                if count > limit - total {
                    return Err("too many duplicated elements".into());
                }
                total += count;
                counts.push((i, count));
            }
            // The built-in point ID uses the selection ordinal, even for zero-copy rows.
            // Walk backwards since every selected index is at least its ordinal.
            let built_in = if by_point || (edit.is_some() && stride == 1) {
                &mut point_ids
            } else {
                &mut ids
            };
            if let Some(values) = built_in {
                for (rank, &(i, _)) in counts.iter().enumerate().rev() {
                    values[i] = values[rank];
                }
            }
            reserve(NativeCost {
                work: total,
                bytes: total * 2 * size_of::<usize>(),
                output_bytes: 0,
            })?;
            let mut rows = Vec::with_capacity(total);
            copies.reserve(total);
            for (i, count) in counts {
                rows.extend(std::iter::repeat_n(i, count));
                copies.extend(0..count);
            }
            rows
        }
        _ => unreachable!(),
    };
    let mut build = |domain_rows: &[usize], last: bool| -> Result<Value, String> {
        reserve(point_cost(domain_rows.len() * 3))?;
        let parents;
        let mut network_maps = None;
        let mut rows = domain_rows;
        let value = match key {
            "network" => {
                let edit = edit.as_ref().unwrap();
                let (value, maps) = edit.remap(op, a, domain_rows, &mut reserve)?;
                network_maps = Some(maps);
                value
            }
            "curves" if by_point => {
                let (curves, owners) =
                    point_curves(input, &offsets, domain_rows, op == Op::DuplicateElements)?;
                parents = owners;
                rows = &parents;
                curves
            }
            "mesh" | "instances" | "strands" if rows.is_empty() => Value::None,
            "mesh" => {
                let parsed = if last || rows.len() == n {
                    mesh.take().unwrap()
                } else {
                    let src = mesh.as_ref().unwrap();
                    reserve(point_cost(src.points.len() + src.faces.len()))?;
                    src.clone()
                };
                Value::some(topology::remap_faces(
                    input,
                    parsed,
                    rows,
                    op,
                    &mut reserve,
                )?)
            }
            "instances" | "strands" => {
                Value::some(batch_rows::placements(batch.as_ref().unwrap(), 0, rows)?)
            }
            "batches" => {
                let Value::List(list) = input else {
                    return Err("batches must be a list".into());
                };
                batch_rows::gather(
                    &batch_list.as_ref().unwrap().0,
                    rows,
                    list.element_type.clone(),
                    &mut reserve,
                )?
            }
            _ => gather(input, n, rows.iter().copied())?,
        };
        if let (Some(edit), Some(maps)) = (&edit, &network_maps) {
            // Deletion modes may retain vertices or edges outside the selection.
            rows = edit.active(maps);
        }
        let mut out = vec![(key, value)];
        if op == Op::DuplicateElements {
            out.push(("duplicate_indices", indices(copies.iter().copied())));
        }
        // The two endpoints or three face vertices share their element's copy index.
        let mapped_id = |id, j: usize| {
            Value::scalar(i64::from(duplicate_id(
                id,
                copies.get(j / stride).copied().unwrap_or(0),
            )))
        };
        let map_ids = |ids: &[i32], rows: &[usize]| {
            Value::List(
                rows.iter()
                    .enumerate()
                    .map(|(j, &i)| mapped_id(ids[i], j))
                    .collect(),
            )
        };
        if let Some(ids) = &ids {
            out.push(("ids", map_ids(ids, rows)));
        }
        if let Some(flags) = a.opt("cyclic") {
            out.push(("cyclic", gather(flags, n, rows.iter().copied())?));
        }
        let expanded;
        let points = if let Some(maps) = &network_maps {
            Some(maps.points.as_slice())
        } else if by_point {
            Some(domain_rows)
        } else if key == "curves" {
            let count = rows.iter().try_fold(0usize, |total, &i| {
                let count = total.saturating_add(offsets[i + 1] - offsets[i]);
                (count <= MAX_POINTS)
                    .then_some(count)
                    .ok_or("too many output curve controls")
            })?;
            reserve(point_cost(count))?;
            expanded = rows
                .iter()
                .flat_map(|&i| offsets[i]..offsets[i + 1])
                .collect::<Vec<_>>();
            Some(expanded.as_slice())
        } else {
            None
        };
        for name in ["radii", "tilts", "colors"] {
            if let Some(field) = a.opt(name) {
                let map = points.unwrap_or(rows);
                reserve(point_cost(map.len()))?;
                out.push((name, gather(field, attr_count, map.iter().copied())?));
            }
        }
        if let (Some(ids), Some(points)) = (&point_ids, points) {
            let values = if key == "curves" && !by_point && op == Op::DuplicateElements {
                // A whole-curve duplicate shares its copy number across all its controls.
                Value::List(
                    rows.iter()
                        .enumerate()
                        .flat_map(|(j, &i)| {
                            ids[offsets[i]..offsets[i + 1]]
                                .iter()
                                .map(move |&id| mapped_id(id, j))
                        })
                        .collect(),
                )
            } else {
                map_ids(ids, points)
            };
            out.push(("point_ids", values));
        }
        let active_indices = indices(rows.iter().copied());
        let mut columns =
            |(name, index_name): DomainNames, count, map: &[usize]| -> Result<(), String> {
                // The network's active domain aliases its main source map.
                let source_indices = if std::ptr::eq(rows, map) {
                    active_indices.clone()
                } else {
                    indices(map.iter().copied())
                };
                out.push((index_name, source_indices));
                if let Some(fields) = a.get(name) {
                    out.push((name, gather_fields(fields, count, map, &mut reserve)?));
                }
                Ok(())
            };
        columns(("fields", "indices"), n, rows)?;
        if let Some(points) = points {
            columns(POINT, point_count, points)?;
        }
        if let (Some(edit), Some(maps)) = (&edit, &network_maps) {
            let [_, e, f] = edit.counts();
            for (names, (count, map)) in NETWORK_FIELDS.into_iter().zip([
                (e, &maps.edges),
                (f, &maps.faces),
                (3 * f, &maps.corners),
            ]) {
                columns(names, count, map)?;
            }
        }
        Ok(Value::record(out))
    };
    let result = build(&rows, op != Op::SeparateGeometry)?;
    if op == Op::SeparateGeometry {
        let inverted: Vec<_> = subset(false).collect();
        Ok(Value::record([
            ("selection", result),
            ("inverted", build(&inverted, true)?),
        ]))
    } else {
        Ok(result)
    }
}
