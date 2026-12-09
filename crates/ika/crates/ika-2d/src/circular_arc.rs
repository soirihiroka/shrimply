use lyon_path::{
    Path, Winding,
    geom::Arc,
    math::{Angle, Point, vector},
    path::Builder,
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
        let arc = arc(center, radius, start, sweep);
        path.begin(arc.from());
        append(&mut path, arc, arc.from());
        path.end(false);
    }
    path.build()
}

/// Extend an open subpath by sweeping around a center from its current point.
pub fn append_circular_arc(
    path: &mut Builder,
    from: Point,
    center: Point,
    sweep: f32,
) -> Result<Point, String> {
    if sweep == 0. {
        return Ok(from);
    }
    let radial = from - center;
    let radius = radial.x.hypot(radial.y);
    if !radius.is_finite() || radius == 0. {
        return Err("a circular path segment needs a finite nonzero radius".into());
    }
    let arc = arc(center, radius, radial.y.atan2(radial.x), sweep);
    Ok(append(path, arc, from))
}

fn arc(center: Point, radius: f32, start: f32, sweep: f32) -> Arc<f32> {
    Arc {
        center,
        radii: vector(radius, radius),
        start_angle: Angle::radians(start),
        sweep_angle: Angle::radians(sweep),
        x_rotation: Angle::zero(),
    }
}

fn append(path: &mut Builder, arc: Arc<f32>, from: Point) -> Point {
    let mut end = from;
    let full_turn = arc.sweep_angle.radians.abs() >= std::f32::consts::TAU;
    arc.for_each_quadratic_bezier_with_t(&mut |segment, range| {
        end = if full_turn && range.end >= 1. {
            from
        } else {
            segment.to
        };
        path.quadratic_bezier_to(segment.ctrl, end);
    });
    end
}
