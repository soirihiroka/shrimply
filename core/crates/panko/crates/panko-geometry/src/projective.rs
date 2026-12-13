use panko::{Mat3, Vec2};

const PROJECTIVE_EPSILON: f32 = 0.000_001;
pub const UNIT_QUAD: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];

/// Returns the homography that maps a corner-pin destination back to the unit source rectangle.
/// Corners are ordered top-left, top-right, bottom-right, bottom-left.
pub fn corner_pin_inverse(corners: [Vec2; 4]) -> Option<Mat3> {
    if !is_convex(corners) {
        return None;
    }
    solve_projective(corners.into_iter().zip(UNIT_QUAD))
}

fn is_convex(points: [Vec2; 4]) -> bool {
    let mut winding: f32 = 0.0;
    for index in 0..4 {
        let (a, b, c) = (
            points[index],
            points[(index + 1) % 4],
            points[(index + 2) % 4],
        );
        let cross = (b - a).perp_dot(c - b);
        if cross.abs() <= PROJECTIVE_EPSILON
            || (winding != 0.0 && winding.signum() != cross.signum())
        {
            return false;
        }
        winding = cross;
    }
    true
}

fn solve_projective(correspondences: impl IntoIterator<Item = (Vec2, Vec2)>) -> Option<Mat3> {
    let mut matrix = [[0.0; 9]; 8];
    for (index, (src, dst)) in correspondences.into_iter().enumerate() {
        if index >= 4 {
            return None;
        }
        matrix[index * 2] = [
            src.x,
            src.y,
            1.0,
            0.0,
            0.0,
            0.0,
            -src.x * dst.x,
            -src.y * dst.x,
            dst.x,
        ];
        matrix[index * 2 + 1] = [
            0.0,
            0.0,
            0.0,
            src.x,
            src.y,
            1.0,
            -src.x * dst.y,
            -src.y * dst.y,
            dst.y,
        ];
    }
    if !panko::math::gauss_jordan(&mut matrix, PROJECTIVE_EPSILON) {
        return None;
    }
    let v: [f32; 8] = std::array::from_fn(|index| matrix[index][8]);
    Some(Mat3::from_cols_array(&[
        v[0], v[3], v[6], v[1], v[4], v[7], v[2], v[5], 1.0,
    ]))
}
