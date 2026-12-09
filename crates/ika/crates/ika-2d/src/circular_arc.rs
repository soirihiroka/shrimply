use lyon_path::{
    Path, Winding,
    geom::Arc,
    math::{Angle, Point, vector},
};

/// Build an open circular centerline in radians. A full revolution closes the path.
pub fn circular_arc(center: Point, radius: f32, start: f32, sweep: f32) -> Path {
    let mut path = Path::builder();
    if sweep.abs() >= std::f32::consts::TAU {
        let winding = if sweep < 0. {
            Winding::Negative
        } else {
            Winding::Positive
        };
        path.add_circle(center, radius, winding);
    } else if sweep != 0. {
        let arc = Arc {
            center,
            radii: vector(radius, radius),
            start_angle: Angle::radians(start),
            sweep_angle: Angle::radians(sweep),
            x_rotation: Angle::zero(),
        };
        path.begin(arc.from());
        arc.for_each_quadratic_bezier(&mut |segment| {
            path.quadratic_bezier_to(segment.ctrl, segment.to);
        });
        path.end(false);
    }
    path.build()
}
