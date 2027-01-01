//! Convert placements without expanding their shared geometry.
use super::{super::mesh_shader, *};
use crate::List;

// The affine fourth column is in scene units. Keep its original
// fractions even when a point is moved independently of its model.
pub(super) fn position(matrix: &Value) -> Result<Value, String> {
    let xyz = matrix.list()?[3]
        .list()?
        .iter()
        .map(|v| v.number().map(|x| Value::length(x.value)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(List::typed(LEN, xyz)))
}

pub(super) fn to_points(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (batches, n) = instances::batches(a.req("object")?, &mut reserve)?;
    let positions = guides::column(a, "positions", n)?;
    let radius = a.opt("radius");
    let radii = guides::column(a, "radii", n)?;
    if radius.is_some() && radii.is_some() {
        return Err("choose either radius or radii".into());
    }
    reserve(NativeCost {
        work: n * 24,
        bytes: n * size_of::<bool>(),
        output_bytes: 0,
    })?;
    for point in positions.into_iter().flatten() {
        read_vector::<3>(point, Unit::Length)?;
    }
    // Instances to Points preserves signed radius fields, including zero.
    for value in radius.into_iter().chain(radii.into_iter().flatten()) {
        let r = value.number()?;
        if r.unit != Unit::Length || !super::super::finite(&r.value) {
            return Err("expected a finite instance radius".into());
        }
    }

    let selected = topology::mask(a, n)?;
    let count = selected.iter().filter(|&&on| on).count();
    reserve(NativeCost {
        bytes: count * size_of::<[usize; 2]>(),
        ..point_cost(3 * count)
    })?;
    let white = Value::Color(crate::Color::parse("white")?);
    let default_radius = Value::length(network::default_radius());
    let radius = radius.unwrap_or(&default_radius);
    let mut rows = Vec::with_capacity(count);
    let mut batch_indices = Vec::with_capacity(count);
    let mut points = Vec::with_capacity(count);
    let mut sizes = Vec::with_capacity(count);
    let mut matrices = Vec::with_capacity(count);
    let mut colors = Vec::with_capacity(count);
    let mut start = 0;
    for (index, batch) in batches.iter().enumerate() {
        for j in 0..batch.len() {
            let i = start + j;
            let matrix = batch.matrix(j);
            mesh_shader::model(Some(matrix))?;
            if !selected[i] {
                continue;
            }
            points.push(if let Some(values) = positions {
                values[i].clone()
            } else {
                position(matrix)?
            });
            rows.push(i);
            batch_indices.push(index);
            sizes.push(radii.map_or(radius, |values| &values[i]).clone());
            matrices.push(matrix.clone());
            colors.push(match batch.color(j) {
                Some(value) => instances::tint(value)?,
                None => white.clone(),
            });
        }
        start += batch.len();
    }

    let mut output = vec![
        (
            "points",
            Value::List(List::typed(Type::vec(LEN, 3), points)),
        ),
        ("radii", Value::List(List::typed(LEN, sizes))),
        ("batch_indices", topology::indices(batch_indices)),
        (
            "matrices",
            Value::List(List::typed(Type::vec(Type::vec(NUM, 3), 4), matrices)),
        ),
        ("colors", Value::List(List::typed(Type::Color, colors))),
    ];
    propagate::gather(&mut output, a, n, rows, &mut reserve)?;
    Ok(Value::record(output))
}
