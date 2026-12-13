use core::f32::consts::{FRAC_PI_2, PI, TAU};

use panko::Vec2;

#[derive(Clone, Copy, Debug)]
pub struct EllipseSegment {
    pub center: Vec2,
    pub radius: Vec2,
    pub start_radians: f32,
    pub sweep_radians: f32,
}

pub fn ellipse_segment(size: Vec2, completion_degrees: f32) -> Option<EllipseSegment> {
    let sweep_radians = completion_degrees.clamp(0.0, 360.0).to_radians();
    if sweep_radians <= f32::EPSILON {
        return None;
    }
    let start_radians = TAU - sweep_radians;
    let (mut min, mut max) = (Vec2::ZERO, Vec2::ZERO);
    for angle in [start_radians, FRAC_PI_2, PI, PI + FRAC_PI_2, TAU] {
        if angle + f32::EPSILON >= start_radians {
            let point = Vec2::from_angle(angle);
            min = min.min(point);
            max = max.max(point);
        }
    }
    let radius = size / (max - min).max(Vec2::splat(f32::EPSILON));
    Some(EllipseSegment {
        center: -min * radius,
        radius,
        start_radians,
        sweep_radians,
    })
}
