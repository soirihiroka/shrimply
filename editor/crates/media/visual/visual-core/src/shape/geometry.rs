use ika::draw::{self, Corners, Path, PathBuilder, Point};
use panko::{Color, Vec2};
use panko_geometry::{self as geometry, ShapeKind, ShapeRoundingStrategy};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, TAU};

#[derive(Clone, Copy)]
pub struct ShapeDraw {
    pub shape: ShapeKind,
    pub size: Vec2,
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
    pub shadow_offset: Vec2,
    pub shadow_width: f32,
    pub shadow_blur: f32,
}

#[derive(Clone, Copy)]
pub(super) enum Primitive {
    Box(Corners),
    Ellipse,
}

impl ShapeDraw {
    fn rect_corners(&self) -> Option<Corners> {
        let radius = self.corner_radius.min(self.size.min_element() * 0.5);
        if radius <= f32::EPSILON {
            return Some(Corners::SQUARE);
        }
        match self.rounding_strategy {
            ShapeRoundingStrategy::Circular => Some(Corners::Round(radius)),
            ShapeRoundingStrategy::Continuous => Some(Corners::Continuous(radius)),
            ShapeRoundingStrategy::Chamfer => None,
        }
    }

    pub(super) fn primitive(&self) -> Option<Primitive> {
        match self.shape {
            ShapeKind::Rect => self.rect_corners().map(Primitive::Box),
            ShapeKind::Ellipse
                if self.ellipse_inner_radius <= f32::EPSILON
                    && self.ellipse_completion_degrees >= 360. =>
            {
                if self.size.x == self.size.y {
                    Some(Primitive::Box(Corners::Round(self.size.x * 0.5)))
                } else {
                    Some(Primitive::Ellipse)
                }
            }
            _ => None,
        }
    }
}

fn pt(p: Vec2) -> Point {
    Point::from(p.to_array())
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
            if let Some(corners) = shape.rect_corners() {
                return draw::box_path(bounds, corners);
            }
            return polygon(
                &[
                    Vec2::ZERO,
                    Vec2::new(size.x, 0.),
                    size,
                    Vec2::new(0., size.y),
                ],
                radius.min(size.min_element() * 0.5),
                style,
            );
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
            let p = |x, y| Point::new(x * size.x, y * size.y);
            let mut path = Path::builder();
            path.begin(p(0.5, 1.));
            for [(x1, y1), (x2, y2), (x3, y3)] in [
                [(0.45, 0.88), (0., 0.62), (0., 0.32)],
                [(0., 0.08), (0.28, 0.), (0.5, 0.22)],
                [(0.72, 0.), (1., 0.08), (1., 0.32)],
                [(1., 0.62), (0.55, 0.88), (0.5, 1.)],
            ] {
                path.cubic_bezier_to(p(x1, y1), p(x2, y2), p(x3, y3));
            }
            path.close();
            return path.build();
        }
        ShapeKind::Octagon => regular(8, FRAC_PI_8),
        ShapeKind::Cross => geometry::cross_vertices(size, shape.cross_arm_thickness),
    };
    polygon(&vertices, radius, style)
}

fn polygon(vertices: &[Vec2], radius: f32, style: ShapeRoundingStrategy) -> Path {
    let mut path = Path::builder();
    if radius > f32::EPSILON
        && let Some(corners) =
            geometry::polygon_corners(vertices, radius, style == ShapeRoundingStrategy::Circular)
    {
        path.begin(pt(corners[0].exit));
        for index in (1..corners.len()).chain(std::iter::once(0)) {
            let corner = &corners[index];
            path.line_to(pt(corner.entry));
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
        path.begin(pt(first));
        for &vertex in rest {
            path.line_to(pt(vertex));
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
    let (center, radius, inner) = (segment.center, segment.radius, shape.ellipse_inner_radius);
    let (start, end) = (
        segment.start_radians,
        segment.start_radians + segment.sweep_radians,
    );
    let point = |angle: f32, scale: f32| {
        let (sin, cos) = angle.sin_cos();
        center + Vec2::new(cos, sin) * radius * scale
    };
    let angle_speed = |angle: f32| {
        let (sin, cos) = angle.sin_cos();
        (Vec2::new(sin, cos) * radius).length()
    };
    if segment.sweep_radians >= TAU - f32::EPSILON {
        path.begin(pt(point(0., 1.)));
        ellipse_arc(&mut path, center, radius, 0., TAU);
        path.close();
        if inner > f32::EPSILON {
            path.begin(pt(point(0., inner)));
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
    let rounded = trim > f32::EPSILON;
    let speed = (angle_speed(start) + angle_speed(end)) * 0.5;
    let angular = (trim / speed.max(f32::EPSILON)).min(segment.sweep_radians * 0.45);
    let start_trim = trim / start_dist.max(f32::EPSILON);
    let end_trim = trim / end_dist.max(f32::EPSILON);
    let corner = |path: &mut PathBuilder, entry: Vec2, vertex: Vec2, exit: Vec2| {
        if rounded {
            join(
                path,
                entry,
                vertex,
                exit,
                shape.rounding_strategy,
                geometry::corner_conic_weight(entry - vertex, exit - vertex),
            );
        }
    };

    path.begin(pt(point(start + angular, 1.)));
    ellipse_arc(
        &mut path,
        center,
        radius,
        start + angular,
        segment.sweep_radians - 2. * angular,
    );
    corner(
        &mut path,
        point(end - angular, 1.),
        point(end, 1.),
        point(end, 1. - end_trim),
    );

    if inner > f32::EPSILON {
        let inner_trim = trim.min(radius.length() * inner * segment.sweep_radians * 0.45);
        let inner_angle =
            (inner_trim / (speed * inner).max(f32::EPSILON)).min(segment.sweep_radians * 0.45);
        path.line_to(pt(point(end, inner + end_trim)));
        corner(
            &mut path,
            point(end, inner + end_trim),
            point(end, inner),
            point(end - inner_angle, inner),
        );
        ellipse_arc(
            &mut path,
            center,
            radius * inner,
            end - inner_angle,
            -segment.sweep_radians + 2. * inner_angle,
        );
        corner(
            &mut path,
            point(start + inner_angle, inner),
            point(start, inner),
            point(start, inner + start_trim),
        );
    } else if rounded {
        path.line_to(pt(point(end, end_trim)));
        corner(
            &mut path,
            point(end, end_trim),
            center,
            point(start, start_trim),
        );
    } else {
        path.line_to(pt(center));
    }
    if rounded {
        path.line_to(pt(point(start, 1. - start_trim)));
        corner(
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
            pt(at + tangent * handle),
            pt(next - next_tangent * handle),
            pt(next),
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
        ShapeRoundingStrategy::Continuous => path.quadratic_bezier_to(pt(corner), pt(to)),
        ShapeRoundingStrategy::Circular => {
            // Match the conic's midpoint while keeping its endpoint tangents.
            let scale = (4. / 3.) * weight / (1. + weight);
            path.cubic_bezier_to(
                pt(from.lerp(corner, scale)),
                pt(to.lerp(corner, scale)),
                pt(to),
            )
        }
        ShapeRoundingStrategy::Chamfer => path.line_to(pt(to)),
    };
}
