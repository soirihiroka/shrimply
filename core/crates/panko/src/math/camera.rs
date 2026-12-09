//! Right-handed, Y-up camera projections with a depth range of zero to one.

use crate::Mat4;

pub fn perspective(vertical_fov: f32, aspect: f32, [near, far]: [f32; 2]) -> Mat4 {
    let (sin, cos) = (0.5 * vertical_fov).sin_cos();
    let height = cos / sin;
    let depth = (far - near).recip();
    Mat4::from_cols_array_2d(&[
        [height / aspect, 0.0, 0.0, 0.0],
        [0.0, height, 0.0, 0.0],
        [0.0, 0.0, -far * depth, -1.0],
        [0.0, 0.0, -near * far * depth, 0.0],
    ])
}

pub fn orthographic(
    [left, right]: [f32; 2],
    [bottom, top]: [f32; 2],
    [near, far]: [f32; 2],
) -> Mat4 {
    let width = (right - left).recip();
    let height = (top - bottom).recip();
    let depth = (far - near).recip();
    Mat4::from_cols_array_2d(&[
        [2.0 * width, 0.0, 0.0, 0.0],
        [0.0, 2.0 * height, 0.0, 0.0],
        [0.0, 0.0, -depth, 0.0],
        [
            -(left + right) * width,
            -(bottom + top) * height,
            -near * depth,
            1.0,
        ],
    ])
}
