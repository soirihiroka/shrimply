use ika::draw::{self, Corners, Path, PathBuilder, Point};
use panko::{Color, Vec2};
use panko_geometry::{self as geometry, ShapeKind, ShapeRoundingStrategy};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, TAU};

#[derive(Clone, Copy)]
pub struct ShapeDraw {
    pub shape: ShapeKind,
    pub size: panko::Vec2,
    pub star_points: u32,
    pub star_inner_radius: f32,
    pub arrow_shaft_width: f32,
    pub arrow_head_length: f32,
    pub cross_arm_thickness: f32,
    pub ellipse_inner_radius: f32,
    pub ellipse_completion_degrees: f32,
    pub fill: Color<u8>,
    pub outline_color: Color<u8>,
    pub outline_width: f32,
    pub corner_radius: f32,
    pub rounding_strategy: ShapeRoundingStrategy,
    pub shadow_color: Color<u8>,
    pub shadow_offset: panko::Vec2,
    pub shadow_width: f32,
    pub shadow_blur: f32,
}

pub(super) fn path(shape: &ShapeDraw) -> Path {
    let size = shape.size;
    let bounds = draw::rect([0., 0., size.x, size.y]);
    let radius = shape.corner_radius;
    let style = shape.rounding_strategy;
    let regular = |sides, angle| {
        geometry::fit_vertices(
            geometry::regular_polygon_vertices(sides, angle),
            Vec2::ZERO,
            size,
        )
    };
    let vertices = match shape.shape {
        ShapeKind::Rect => {
            let radius = radius.min(size.min_element() * 0.5);
            if radius <= f32::EPSILON {
                return draw::box_path(bounds, Corners::Round(0.));
            }
            match style {
                ShapeRoundingStrategy::Circular => {
                    return draw::box_path(bounds, Corners::Round(radius));
                }
                ShapeRoundingStrategy::Continuous => {
                    return draw::box_path(bounds, Corners::Continuous(radius));
                }
                ShapeRoundingStrategy::Chamfer => {
                    return polygon(
                        &[
                            Vec2::new(radius, 0.),
                            Vec2::new(size.x - radius, 0.),
                            Vec2::new(size.x, radius),
                            Vec2::new(size.x, size.y - radius),
                            Vec2::new(size.x - radius, size.y),
                            Vec2::new(radius, size.y),
                            Vec2::new(0., size.y - radius),
                            Vec2::new(0., radius),
                        ],
                        0.,
                        style,
                    );
                }
            }
        }
        ShapeKind::Ellipse => return ellipse(shape),
        ShapeKind::Triangle => vec![Vec2::new(size.x * 0.5, 0.), size, Vec2::new(0., size.y)],
        ShapeKind::Star => geometry::fit_vertices(
            geometry::star_vertices(shape.star_points, shape.star_inner_radius, -FRAC_PI_2),
            Vec2::ZERO,
            size,
        ),
        ShapeKind::Arrow => {
            geometry::arrow_vertices(size, shape.arrow_shaft_width, shape.arrow_head_length)
        }
        ShapeKind::Diamond => regular(4, -FRAC_PI_2),
        ShapeKind::Pentagon => regular(5, -FRAC_PI_2),
        ShapeKind::Hexagon => regular(6, 0.),
        ShapeKind::Heart => {
            let point = |x, y| Point::new(x * size.x, y * size.y);
            let mut path = Path::builder();
            path.begin(point(0.5, 1.));
            path.cubic_bezier_to(point(0.45, 0.88), point(0., 0.62), point(0., 0.32));
            path.cubic_bezier_to(point(0., 0.08), point(0.28, 0.), point(0.5, 0.22));
            path.cubic_bezier_to(point(0.72, 0.), point(1., 0.08), point(1., 0.32));
            path.cubic_bezier_to(point(1., 0.62), point(0.55, 0.88), point(0.5, 1.));
            path.close();
            return path.build();
        }
        ShapeKind::Octagon => regular(8, FRAC_PI_8),
        ShapeKind::Cross => geometry::cross_vertices(size, shape.cross_arm_thickness),
    };
    polygon(&vertices, radius, style)
}

fn polygon(vertices: &[Vec2], radius: f32, style: ShapeRoundingStrategy) -> Path {
    let point = |p: Vec2| Point::from(p.to_array());
    let mut path = Path::builder();
    if radius > f32::EPSILON
        && let Some(corners) =
            geometry::polygon_corners(vertices, radius, style == ShapeRoundingStrategy::Circular)
    {
        path.begin(point(corners[0].exit));
        for index in (1..corners.len()).chain(std::iter::once(0)) {
            let corner = &corners[index];
            path.line_to(point(corner.entry));
            join(
                &mut path,
                corner.entry,
                vertices[index],
                corner.exit,
                style,
                corner.conic_weight,
            );
        }
        path.close();
    } else if let Some((&first, rest)) = vertices.split_first() {
        path.begin(point(first));
        for &vertex in rest {
            path.line_to(point(vertex));
        }
        path.close();
    }
    path.build()
}

fn ellipse(shape: &ShapeDraw) -> Path {
    let mut path = Path::builder();
    let Some(segment) = geometry::ellipse_segment(shape.size, shape.ellipse_completion_degrees)
    else {
        return path.build();
    };
    let center = segment.center;
    let radius = segment.radius;
    let inner = shape.ellipse_inner_radius;
    let start = segment.start_radians;
    let end = start + segment.sweep_radians;
    let point =
        |angle: f32, scale: f32| center + Vec2::new(angle.cos(), angle.sin()) * radius * scale;
    let angle_speed = |angle: f32| (Vec2::new(angle.sin(), angle.cos()) * radius).length();
    let join_at = |path: &mut PathBuilder, entry, corner, exit| {
        join(
            path,
            entry,
            corner,
            exit,
            shape.rounding_strategy,
            geometry::corner_conic_weight(entry - corner, exit - corner),
        );
    };
    if segment.sweep_radians >= TAU - f32::EPSILON {
        path.begin(point(0., 1.).to_array().into());
        ellipse_arc(&mut path, center, radius, 0., TAU);
        path.close();
        if inner > f32::EPSILON {
            path.begin(point(0., inner).to_array().into());
            ellipse_arc(&mut path, center, radius * inner, 0., -TAU);
            path.close();
        }
        return path.build();
    }

    let start_dist = point(start, 1.).distance(center);
    let end_dist = point(end, 1.).distance(center);
    let trim = shape
        .corner_radius
        .min(start_dist.min(end_dist) * (1. - inner) * 0.45);
    let speed = (angle_speed(start) + angle_speed(end)) * 0.5;
    let angular = (trim / speed.max(f32::EPSILON)).min(segment.sweep_radians * 0.45);
    let start_trim = trim / start_dist.max(f32::EPSILON);
    let end_trim = trim / end_dist.max(f32::EPSILON);
    path.begin(point(start + angular, 1.).to_array().into());
    ellipse_arc(
        &mut path,
        center,
        radius,
        start + angular,
        segment.sweep_radians - 2. * angular,
    );
    if trim > f32::EPSILON {
        join_at(
            &mut path,
            point(end - angular, 1.),
            point(end, 1.),
            point(end, 1. - end_trim),
        );
    }

    if inner > f32::EPSILON {
        let inner_trim = trim.min(radius.length() * inner * segment.sweep_radians * 0.45);
        let inner_angle =
            (inner_trim / (speed * inner).max(f32::EPSILON)).min(segment.sweep_radians * 0.45);
        path.line_to(point(end, inner + end_trim).to_array().into());
        if trim > f32::EPSILON {
            join_at(
                &mut path,
                point(end, inner + end_trim),
                point(end, inner),
                point(end - inner_angle, inner),
            );
        }
        ellipse_arc(
            &mut path,
            center,
            radius * inner,
            end - inner_angle,
            -segment.sweep_radians + 2. * inner_angle,
        );
        if trim > f32::EPSILON {
            join_at(
                &mut path,
                point(start + inner_angle, inner),
                point(start, inner),
                point(start, inner + start_trim),
            );
        }
    } else if trim > f32::EPSILON {
        path.line_to(point(end, end_trim).to_array().into());
        join_at(
            &mut path,
            point(end, end_trim),
            center,
            point(start, start_trim),
        );
    } else {
        path.line_to(center.to_array().into());
    }
    if trim > f32::EPSILON {
        path.line_to(point(start, 1. - start_trim).to_array().into());
        join_at(
            &mut path,
            point(start, 1. - start_trim),
            point(start, 1.),
            point(start + angular, 1.),
        );
    }
    path.close();
    path.build()
}

fn ellipse_arc(path: &mut PathBuilder, center: Vec2, radius: Vec2, start: f32, sweep: f32) {
    let segments = (sweep.abs() / FRAC_PI_2).ceil().max(1.) as u32;
    let step = sweep / segments as f32;
    let handle = (step * 0.25).tan() * (4. / 3.);
    let sample = |angle: f32| {
        let (sin, cos) = angle.sin_cos();
        (
            center + Vec2::new(cos, sin) * radius,
            Vec2::new(-sin, cos) * radius,
        )
    };
    let (mut at, mut tangent) = sample(start);
    for index in 1..=segments {
        let (next, next_tangent) = sample(start + index as f32 * step);
        path.cubic_bezier_to(
            (at + tangent * handle).to_array().into(),
            (next - next_tangent * handle).to_array().into(),
            next.to_array().into(),
        );
        at = next;
        tangent = next_tangent;
    }
}

fn join(
    path: &mut PathBuilder,
    from: Vec2,
    corner: Vec2,
    to: Vec2,
    style: ShapeRoundingStrategy,
    weight: f32,
) {
    match style {
        ShapeRoundingStrategy::Continuous => {
            path.quadratic_bezier_to(corner.to_array().into(), to.to_array().into());
        }
        ShapeRoundingStrategy::Circular => {
            // Match the conic's midpoint while keeping its endpoint tangents.
            let scale = (4. / 3.) * weight / (1. + weight);
            path.cubic_bezier_to(
                from.lerp(corner, scale).to_array().into(),
                to.lerp(corner, scale).to_array().into(),
                to.to_array().into(),
            );
        }
        ShapeRoundingStrategy::Chamfer => {
            path.line_to(to.to_array().into());
        }
    }
}
