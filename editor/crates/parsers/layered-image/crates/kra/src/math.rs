use panko::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3};

pub(super) enum Interpolation {
    Constant,
    Linear,
    Bezier,
}

pub(super) struct ScalarKey {
    pub value: f32,
    pub interpolation: Interpolation,
    pub left: Vec2,
    pub right: Vec2,
}

pub(super) fn opacity(percent: f32) -> u8 {
    (percent * f32::from(u8::MAX) / 100.) as u8
}

impl ScalarKey {
    pub fn interpolate(&self, next: &Self, elapsed: u32, span: u32) -> f32 {
        let span = span as f32;
        let x = elapsed as f32;
        match self.interpolation {
            Interpolation::Constant => self.value,
            Interpolation::Linear => self.value + (next.value - self.value) * x / span,
            Interpolation::Bezier => {
                // Krita stores relative handles. Shorten them to keep time monotone.
                let tangent = |v: Vec2| {
                    if v.x < 0. {
                        Vec2::ZERO
                    } else if v.x > span {
                        v * (span / v.x)
                    } else {
                        v
                    }
                };
                let a = Vec2::new(0., self.value);
                let b = a + tangent(self.right);
                let d = Vec2::new(span, next.value);
                let c = d - tangent(-next.left);
                let (mut lo, mut hi) = (0., 1.);
                loop {
                    let t = (lo + hi) * 0.5;
                    let u = 1. - t;
                    let point = a * (u * u * u)
                        + b * (3. * u * u * t)
                        + c * (3. * u * t * t)
                        + d * (t * t * t);
                    // Match KisScalarKeyframeChannel's 0.05-frame tolerance.
                    if (point.x - x).abs() <= 0.05 || t == lo || t == hi {
                        return point.y;
                    }
                    if point.x < x { lo = t } else { hi = t }
                }
            }
        }
    }
}

// KisTransformUtils::MatricesPack, in column-vector order.
pub(super) fn transform(
    [x, y, sx, sy, hx, hy, rx, ry, rz]: [f32; 9],
    original: Vec2,
    pivot: Vec2,
    camera_z: f32,
    perspective: Option<Mat3>,
) -> Mat3 {
    let projection = perspective.unwrap_or_else(|| {
        let rotation =
            Mat3::from_mat4(Mat4::from_quat(Quat::from_euler(EulerRot::XYZ, rx, ry, rz)));
        let depth = if camera_z == 0. {
            0.
        } else {
            -camera_z.recip()
        };
        let project = |axis: Vec3| axis.truncate().extend(axis.z * depth);
        Mat3::from_cols(project(rotation.x_axis), project(rotation.y_axis), Vec3::Z)
    });
    // Krita applies horizontal and vertical shear in two successive steps.
    let shear = Mat3::from_cols(
        Vec3::new(1., hy, 0.),
        Vec3::new(hx, 1. + hx * hy, 0.),
        Vec3::Z,
    );
    let linear = projection * shear * Mat3::from_scale(Vec2::new(sx, sy));
    let mut center = Vec2::new(x, y);
    if pivot != Vec2::ZERO {
        // Animated positions have the untransformed pivot offset subtracted on disk.
        let mapped = linear * pivot.extend(1.);
        center += pivot - mapped.truncate() / mapped.z;
    }
    // Krita's runPartialDst maps integer pixel centers. Ika uses half-integers.
    let half = Vec2::splat(0.5);
    Mat3::from_translation(center + half) * linear * Mat3::from_translation(-original - half)
}
