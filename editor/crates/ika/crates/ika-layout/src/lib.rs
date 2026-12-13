//! Retained scene and UI layout in logical coordinates.

pub mod flow;
pub mod graph;
pub mod scroll;
pub mod tree;

pub(crate) fn inset(len: f64, pad: f64) -> f64 {
    (len - 2. * pad).max(0.)
}

pub(crate) fn union_bounds(dst: &mut [f64; 4], src: [f64; 4]) {
    for axis in 0..2 {
        dst[axis] = dst[axis].min(src[axis]);
        dst[axis + 2] = dst[axis + 2].max(src[axis + 2]);
    }
}

pub(crate) fn resolve_len(dim: Option<impl tree::Dimension>) -> Result<Option<f64>, String> {
    dim.map(|d| ika_animation::math::to_f64(d.value()))
        .transpose()
}
