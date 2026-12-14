//! Common descriptions consumed by Nori UI components.

/// Longer property values are displayed as a selectable subtitle.
pub const INLINE_VALUE_MAX_CHARS: usize = 24;

pub fn format_bytes(bytes: u64) -> String {
    for (index, unit) in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"]
        .into_iter()
        .enumerate()
        .skip(1)
        .rev()
    {
        let scale = 1_u64 << (index * 10);
        if bytes >= scale {
            return format!("{}.{} {unit}", bytes / scale, bytes % scale * 10 / scale);
        }
    }
    format!("{bytes} B")
}

/// Exact numeric constraints shared by native configuration rows.
pub struct NumberField {
    pub key: &'static str,
    pub label: &'static str,
    pub minimum: &'static str,
    pub maximum: &'static str,
    pub step: &'static str,
    pub digits: usize,
}
