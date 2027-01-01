//! Preserve flattened instance order without expanding prototype geometry.
use super::{instances::Batch, *};
use crate::List;

pub(super) fn placements(batch: &Batch<'_>, start: usize, rows: &[usize]) -> Result<Value, String> {
    if rows.iter().copied().eq(start..start + batch.len()) {
        return Ok(batch.object.clone());
    }
    let local = || rows.iter().map(|&i| i - start);
    let matrices = Value::List(List::typed(
        Type::vec(Type::vec(NUM, 3), 4),
        local().map(|i| batch.matrix(i).clone()).collect(),
    ));
    // Batch::read validated tint coverage for the entire prototype.
    let colors = batch.color(0).map(|_| {
        Value::List(List::typed(
            Type::Color,
            local().map(|i| batch.color(i).unwrap().clone()).collect(),
        ))
    });
    batch.replace(matrices, colors)
}

pub(super) fn gather(
    batches: &[Batch<'_>],
    mut rows: &[usize],
    ty: std::sync::Arc<Type>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    reserve(NativeCost {
        work: batches.len() + rows.len() * (1 + batches.len().max(1).ilog2() as usize),
        bytes: (batches.len() + 1) * size_of::<usize>(),
        output_bytes: rows.len() * size_of::<Value>(),
    })?;
    let mut offsets = Vec::with_capacity(batches.len() + 1);
    offsets.push(0);
    for (i, batch) in batches.iter().enumerate() {
        offsets.push(offsets[i] + batch.len());
    }
    // Sorting can interleave templates. Only coalesce consecutive rows
    // from the same source batch, even when a prototype recurs later.
    let mut result = Vec::new();
    while let Some(&first) = rows.first() {
        let index = offsets.partition_point(|&start| start <= first) - 1;
        let start = offsets[index];
        let end = offsets[index + 1];
        let len = rows.iter().take_while(|&&i| start <= i && i < end).count();
        result.push(placements(&batches[index], start, &rows[..len])?);
        rows = &rows[len..];
    }
    Ok(Value::List(List::from_values(ty, result.into())))
}
