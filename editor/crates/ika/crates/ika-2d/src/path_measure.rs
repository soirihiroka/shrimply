use crate::{Path, Point};
use lyon_path::{PathEvent, iterator::PathIterator};
use std::ops::Range;

const MAX_LINES: usize = 1_048_576;

struct Edge {
    from: Point,
    to: Point,
    start: f32,
    end: f32,
    new_contour: bool,
    closes: bool,
}

impl Edge {
    fn point(&self, distance: f32) -> Point {
        self.from
            .lerp(self.to, (distance - self.start) / (self.end - self.start))
    }
}

fn measure(path: &Path, tolerance: f32, close_open: bool) -> Result<(Vec<Edge>, f32), String> {
    let mut edges = Vec::new();
    let mut length = 0.;
    let mut new_contour = true;
    for event in path.iter().flattened(tolerance.max(0.001)) {
        let (from, to, closes) = match event {
            PathEvent::Begin { .. } => {
                new_contour = true;
                continue;
            }
            PathEvent::Line { from, to } => (from, to, false),
            PathEvent::End { last, first, close } if close || close_open => (last, first, true),
            _ => continue,
        };
        let distance = (to - from).length();
        if edges.len() == MAX_LINES || !(length + distance).is_finite() {
            return Err("path measurement exceeds its geometry budget".into());
        }
        if distance > 0. || closes {
            edges.push(Edge {
                from,
                to,
                start: length,
                end: length + distance,
                new_contour,
                closes,
            });
            new_contour = false;
            length += distance;
        }
    }
    Ok((edges, length))
}

fn to_vec2(point: Point) -> panko::Vec2 {
    panko::Vec2::from_array(point.to_array())
}

fn measured_edges(
    path: &Path,
    tolerance: f32,
    close_open: bool,
) -> Result<(Vec<Edge>, f32), String> {
    let (mut edges, length) = measure(path, tolerance, close_open)?;
    edges.retain(|edge| edge.end > edge.start);
    Ok((edges, length))
}

/// A measured open or closed vector path, with constant-time length and indexed distance lookup.
pub struct PathMeasure {
    edges: Vec<Edge>,
    length: f32,
}

impl PathMeasure {
    pub fn new(path: &Path, tolerance: f32) -> Result<Self, String> {
        let (edges, length) = measured_edges(path, tolerance, false)?;
        Ok(Self { edges, length })
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    /// Return the point and unit tangent at an absolute distance along the path.
    pub fn sample(&self, distance: f32) -> Option<(panko::Vec2, panko::Vec2)> {
        if !(0. ..=self.length).contains(&distance) {
            return None;
        }
        let edge = self
            .edges
            .get(self.edges.partition_point(|edge| edge.end < distance))?;
        let tangent = panko::Vec2::from_array((edge.to - edge.from).to_array()).normalize();
        Some((to_vec2(edge.point(distance)), tangent))
    }
}

/// Select a length interval along a path. The interval is normalized over all contours.
pub fn trim(path: &Path, range: Range<f32>, tolerance: f32) -> Result<Path, String> {
    let range = range.start.clamp(0., 1.)..range.end.clamp(0., 1.);
    if range == (0. ..1.) {
        return Ok(path.clone());
    }
    let mut output = Path::builder();
    if range.is_empty() {
        return Ok(output.build());
    }
    let (edges, length) = measure(path, tolerance, false)?;
    let start = range.start * length;
    let end = range.end * length;
    let mut open = false;
    let mut from_contour_start = false;
    for edge in edges {
        if edge.new_contour {
            if open {
                output.end(false);
                open = false;
            }
            from_contour_start = start <= edge.start;
        }
        let left = start.max(edge.start);
        let right = end.min(edge.end);
        if left < right {
            if !open {
                output.begin(edge.point(left));
                open = true;
            }
            output.line_to(edge.point(right));
        }
        if open && edge.closes {
            output.end(from_contour_start && edge.end <= end);
            open = false;
        }
    }
    if open {
        output.end(false);
    }
    Ok(output.build())
}

pub fn bounds(path: &Path) -> crate::Rect {
    use lyon_path::geom::{CubicBezierSegment, QuadraticBezierSegment};

    path.iter()
        .filter_map(|event| match event {
            PathEvent::Line { from, to } => Some(crate::Rect::from_points([from, to])),
            PathEvent::Quadratic { from, ctrl, to } => {
                Some(QuadraticBezierSegment { from, ctrl, to }.bounding_box())
            }
            PathEvent::Cubic {
                from,
                ctrl1,
                ctrl2,
                to,
            } => Some(
                CubicBezierSegment {
                    from,
                    ctrl1,
                    ctrl2,
                    to,
                }
                .bounding_box(),
            ),
            _ => None,
        })
        // A horizontal or vertical segment can supply an extreme despite having zero area.
        .reduce(|a, b| crate::Rect::new(a.min.min(b.min), a.max.max(b.max)))
        .unwrap_or_else(|| crate::rect([0.; 4]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_include_extrema_on_axis_aligned_edges() {
        let mut path = Path::builder();
        for (start, corner, tip) in [
            ([-10., -7.], [10., -7.], [0., 8.]),
            ([-7., -10.], [-7., 10.], [8., 0.]),
        ] {
            path.begin(start.into());
            path.line_to(corner.into());
            path.line_to(tip.into());
            path.end(true);
        }

        assert_eq!(bounds(&path.build()), crate::rect([-10., -10., 10., 10.]));
    }
}

pub fn contours(path: &Path) -> Vec<Path> {
    let mut contours = Vec::new();
    let mut active = Path::builder();
    let mut has_geometry = false;
    for event in path.iter() {
        active.path_event(event);
        match event {
            PathEvent::End { .. } => {
                let path = std::mem::replace(&mut active, Path::builder()).build();
                if has_geometry {
                    contours.push(path);
                }
                has_geometry = false;
            }
            PathEvent::Begin { .. } => {}
            _ => has_geometry = true,
        }
    }
    contours
}

pub fn transform_path(path: Path, transform: panko::Affine2) -> Path {
    let [a, b, c, d, tx, ty] = transform.to_cols_array();
    path.transformed(&lyon_path::math::Transform::new(a, b, c, d, tx, ty))
}

/// Sample a closed contour at equal distances, retaining its drawing direction.
pub fn sample_closed(
    path: &Path,
    samples: usize,
    tolerance: f32,
) -> Result<Vec<panko::Vec2>, String> {
    let (edges, length) = measured_edges(path, tolerance, true)?;
    if edges.is_empty() {
        return Ok(vec![to_vec2(bounds(path).center()); samples]);
    }
    let mut segment = 0;
    Ok((0..samples)
        .map(|index| {
            let distance = length * index as f32 / samples as f32;
            while edges[segment].end < distance && segment + 1 < edges.len() {
                segment += 1;
            }
            to_vec2(edges[segment].point(distance))
        })
        .collect())
}
