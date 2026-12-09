pub fn percentile(values: &[u128], percentile: usize) -> u128 {
    if values.is_empty() {
        0
    } else {
        values[(values.len() - 1) * percentile / 100]
    }
}

/// Returns the zero-based index for a nearest-rank percentile.
pub fn nearest_rank_index(samples: usize, percentile: usize) -> Option<usize> {
    assert!((1..=100).contains(&percentile));
    (samples * percentile).div_ceil(100).checked_sub(1)
}
