//! RGBA color matrix coefficients for straight-color filter operations.

pub type RgbaMatrix = [[f32; 5]; 4];

pub const LUMINANCE_TO_ALPHA: RgbaMatrix =
    [[0.; 5], [0.; 5], [0.; 5], [0.2125, 0.7154, 0.0721, 0., 0.]];

const IDENTITY: RgbaMatrix = [
    [1., 0., 0., 0., 0.],
    [0., 1., 0., 0., 0.],
    [0., 0., 1., 0., 0.],
    [0., 0., 0., 1., 0.],
];
const LUMINANCE: [f32; 3] = [0.213, 0.715, 0.072];

/// The SVG feColorMatrix saturation mapping.
pub fn saturation(amount: f32) -> RgbaMatrix {
    let mut rows = IDENTITY;
    for row in &mut rows[..3] {
        for (coefficient, luma) in row[..3].iter_mut().zip(LUMINANCE) {
            *coefficient = luma * (1. - amount) + *coefficient * amount;
        }
    }
    rows
}

/// The SVG feColorMatrix hue rotation mapping.
/// https://www.w3.org/TR/filter-effects-1/#feColorMatrixElement
pub fn hue_rotation(angle_radians: f32) -> RgbaMatrix {
    let sine = [
        [-0.213, -0.715, 0.928],
        [0.143, 0.140, -0.283],
        [-0.787, 0.715, 0.072],
    ];
    let (sin_angle, cos_angle) = angle_radians.sin_cos();
    let mut rows = IDENTITY;
    for (row, sine) in rows[..3].iter_mut().zip(sine) {
        for ((coefficient, luma), sine) in row[..3].iter_mut().zip(LUMINANCE).zip(sine) {
            *coefficient = luma + cos_angle * (*coefficient - luma) + sin_angle * sine;
        }
    }
    rows
}
