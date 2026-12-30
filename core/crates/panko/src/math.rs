//! Linear algebra and geometry shared by the renderers.

macro_rules! impl_identity_array {
    ($name:ident, $scalar:ty, $len:literal, |$v:ident| $from:expr, $to:ident) => {
        impl Default for $name {
            fn default() -> Self {
                Self::IDENTITY
            }
        }

        impl From<[$scalar; $len]> for $name {
            fn from($v: [$scalar; $len]) -> Self {
                $from
            }
        }

        impl From<$name> for [$scalar; $len] {
            fn from(value: $name) -> Self {
                value.$to()
            }
        }
    };
}

pub(crate) mod aabb;
pub(crate) mod affine;
pub mod atlas;
pub mod camera;
pub mod color_matrix;
pub mod gradient;
pub mod graph;
pub mod landscape;
pub(crate) mod matrix;
pub mod noise;
pub(crate) mod quaternion;
pub(crate) mod vector;

/// In-place Gauss-Jordan elimination with partial pivoting over `ROWS` pivot columns.
pub fn gauss_jordan<T: num_traits::Float, const ROWS: usize, const COLS: usize>(
    matrix: &mut [[T; COLS]; ROWS],
    epsilon: T,
) -> bool {
    for col in 0..ROWS {
        let mut pivot = col;
        for row in col + 1..ROWS {
            if matrix[row][col].abs() > matrix[pivot][col].abs() {
                pivot = row;
            }
        }
        let divisor = matrix[pivot][col];
        if !divisor.is_finite() || divisor.abs() <= epsilon {
            return false;
        }
        matrix.swap(col, pivot);
        for value in &mut matrix[col][col..] {
            *value = *value / divisor;
        }
        let pivot_row = matrix[col];
        for row in 0..ROWS {
            if row != col {
                let factor = matrix[row][col];
                for c in col..COLS {
                    matrix[row][c] = matrix[row][c] - factor * pivot_row[c];
                }
            }
        }
    }
    true
}

/// Resolve missing natural dimensions using a source aspect ratio.
pub fn intrinsic_size(
    dimensions: [Option<f32>; 2],
    view_box: Option<crate::Vec2>,
    fallback: crate::Vec2,
) -> crate::Vec2 {
    match (dimensions, view_box) {
        ([Some(width), Some(height)], _) => crate::Vec2::new(width, height),
        ([Some(width), None], Some(size)) if size.x > 0.0 => {
            crate::Vec2::new(width, width * size.y / size.x)
        }
        ([None, Some(height)], Some(size)) if size.y > 0.0 => {
            crate::Vec2::new(height * size.x / size.y, height)
        }
        ([None, None], Some(size)) => size,
        _ => fallback,
    }
}
