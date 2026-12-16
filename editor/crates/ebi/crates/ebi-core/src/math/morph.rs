//! Single-contour transforms. All correspondence work happens at track creation.
use super::{path, to_f64, visual_lerp};
use crate::{Element, Fraction, Geometry, Value, Vec2, verify::Bounds};
use ika::draw;
use panko::DVec2;
use serde::{Deserialize, Serialize};
use std::{mem::size_of_val, sync::Arc};

type Pair = [[f64; 2]; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Morph {
    pairs: Box<[Pair]>,
    closed: bool,
    widths: Option<[Fraction; 2]>,
}

struct Contour {
    points: Vec<DVec2>,
    closed: bool,
}

impl Contour {
    fn new(element: &Element) -> Result<Self, String> {
        let (path, closed) = match element.geometry.as_ref() {
            Geometry::Path {
                start,
                segments,
                closed,
                ..
            } => (path::build(*start, segments, *closed)?, *closed),
            Geometry::Box { children, .. } if children.is_empty() => {
                let [_, _, w, h] = crate::scrolling::viewport(element)
                    .map_err(|_| "transform requires fixed Box dimensions in pt")?;
                // Box rotation is around its center, Path rotation is around the origin.
                let [x, y] = [w, h].map(|n| (n * 0.5) as f32);
                let bounds = draw::rect([-x, -y, x, y]);
                (draw::box_path(bounds, path::box_corners(element)?), true)
            }
            _ => return Err("transform requires Paths or empty Boxes".into()),
        };
        let edges = draw::path_edges(&path, 1., path::MAX_SEGMENTS, false)?;
        let mut points = Vec::with_capacity(edges.len() + 1);
        for [x, y, u, v] in edges {
            if points.is_empty() {
                points.push(DVec2::new(x.into(), y.into()));
            }
            points.push(DVec2::new(u.into(), v.into()));
        }
        if closed {
            points.pop();
        }
        if points.len() < 2 + usize::from(closed) {
            return Err("transform requires a nonempty contour with distinct points".into());
        }
        Ok(Self { points, closed })
    }

    // Canonical winding and landmark prevent reversed or cyclically shifted outlines
    // from collapsing. Preserve authored order on open strokes.
    fn align(&mut self) {
        if !self.closed {
            return;
        }
        let p = &mut self.points;
        let area = p
            .iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(&a, &b)| a.perp_dot(b))
            .sum::<f64>();
        if area < 0. {
            p.reverse();
        }
        let start = p
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)))
            .expect("nonempty contour")
            .0;
        p.rotate_left(start);
        p.push(p[0]);
    }

    fn distances(&self) -> Result<Vec<f64>, String> {
        let mut length = 0.;
        let mut distances = Vec::with_capacity(self.points.len());
        distances.push(0.);
        for edge in self.points.windows(2) {
            let next = length + edge[0].distance(edge[1]);
            if !next.is_finite() || next <= length {
                return Err("transform contour exceeds path precision".into());
            }
            length = next;
            distances.push(length);
        }
        for d in &mut distances {
            *d /= length;
        }
        Ok(distances)
    }
}

impl Morph {
    pub(crate) fn new(from: &Element, to: &Element) -> Result<Self, String> {
        let widths = match (from.geometry.stroke_width(), to.geometry.stroke_width()) {
            (Some(a), Some(b)) => Some([a, b]),
            (None, None) => None,
            _ => return Err("transform requires two filled shapes or two strokes".into()),
        };
        let mut a = Contour::new(from)?;
        let mut b = Contour::new(to)?;
        if a.closed != b.closed {
            return Err("transform cannot mix open and closed paths".into());
        }
        a.align();
        b.align();
        let (left, right) = (a.distances()?, b.distances()?);
        let (mut i, mut j) = (0, 0);
        // Merge arc-length breakpoints so every corner on either side survives.
        let mut pairs = vec![[a.points[0].to_array(), b.points[0].to_array()]];
        while i + 1 < left.len() && j + 1 < right.len() {
            let t = left[i + 1].min(right[j + 1]);
            if a.closed && t == 1. {
                break;
            }
            if pairs.len() > path::MAX_SEGMENTS {
                return Err("transform exceeds the Path segment limit".into());
            }
            let point = |points: &[DVec2], d: &[f64], k: &mut usize| {
                let n = *k;
                if d[n + 1] == t {
                    *k += 1;
                    points[n + 1]
                } else {
                    points[n].lerp(points[n + 1], (t - d[n]) / (d[n + 1] - d[n]))
                }
                .to_array()
            };
            pairs.push([
                point(&a.points, &left, &mut i),
                point(&b.points, &right, &mut j),
            ]);
        }
        Ok(Self {
            pairs: pairs.into_boxed_slice(),
            closed: a.closed,
            widths,
        })
    }

    pub fn retained_bytes(&self) -> usize {
        size_of::<Self>() + size_of_val(&*self.pairs)
    }

    pub(crate) fn sample(&self, source: &Element, progress: Fraction) -> Result<Value, String> {
        let t = to_f64(progress)?;
        let mut points = self.pairs.iter().map(|[a, b]| {
            let p = DVec2::from_array(*a).lerp(DVec2::from_array(*b), t);
            Vec2::length(p.x, p.y)
        });
        let start = points.next().ok_or("empty transform")?;
        let mut bounds = Bounds {
            min: start,
            max: start,
        };
        let segments = points
            .map(|p| {
                bounds = bounds.union(Bounds { min: p, max: p });
                path::Segment::Line(p)
            })
            .collect();
        let mut shape = source.clone();
        shape.layout.width = None;
        shape.layout.height = None;
        shape.geometry = Arc::new(Geometry::Path {
            start,
            segments: Arc::new(segments),
            closed: self.closed,
            bounds,
            width: self
                .widths
                .map(|[a, b]| visual_lerp(a, b, progress))
                .transpose()?,
        });
        Ok(Value::Element(Arc::new(shape)))
    }
}
