//! Single- and multi-contour shape transforms. All correspondence work happens at track creation.
use super::{outline, path, to_f64, visual_lerp};
use crate::{Element, Fraction, Geometry, TextSegment, Value, Vec2, verify::Bounds};
use ika::draw;
use panko::DVec2;
use serde::{Deserialize, Serialize};
use std::{mem::size_of_val, sync::Arc};

type Pair = [[f64; 2]; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Morph {
    contours: Box<[Box<[Pair]>]>,
    closed: bool,
    widths: Option<[Fraction; 2]>,
    emit_outline: bool,
}

struct Contour {
    points: Vec<DVec2>,
    closed: bool,
    signed_area: f64,
    centroid: DVec2,
}

impl Contour {
    fn from_path(
        path: &draw::Path,
        closed: bool,
        max_edges: usize,
    ) -> Result<Option<Self>, String> {
        let edges = draw::path_edges(path, 1., max_edges, false)?;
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
            return Ok(None);
        }
        let signed_area = 0.5
            * points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(&a, &b)| a.perp_dot(b))
                .sum::<f64>();
        let centroid = points.iter().copied().sum::<DVec2>() / points.len() as f64;
        Ok(Some(Self {
            points,
            closed,
            signed_area,
            centroid,
        }))
    }

    fn require_from_path(path: &draw::Path, closed: bool) -> Result<Self, String> {
        Self::from_path(path, closed, path::MAX_SEGMENTS)?
            .ok_or_else(|| "transform requires a nonempty contour with distinct points".into())
    }

    fn extract(element: &Element) -> Result<(Vec<Self>, bool), String> {
        match element.geometry.as_ref() {
            Geometry::Path {
                start,
                segments,
                closed,
                ..
            } => Ok((
                vec![Self::require_from_path(
                    &path::build(*start, segments, *closed)?,
                    *closed,
                )?],
                false,
            )),
            Geometry::Box { children, .. } if children.is_empty() => {
                let [_, _, w, h] = crate::scrolling::viewport(element)
                    .map_err(|_| "transform requires fixed Box dimensions in pt")?;
                // Box rotation is around its center, Path/Outline rotation is around the origin.
                let [x, y] = [w, h].map(|n| (n * 0.5) as f32);
                let bounds = draw::rect([-x, -y, x, y]);
                let p = draw::box_path(bounds, path::box_corners(element)?);
                Ok((vec![Self::require_from_path(&p, true)?], false))
            }
            Geometry::Outline { outline: segs, .. } => {
                let mut contours = Vec::new();
                for sub in outline::split_contours(segs) {
                    if let Some(c) =
                        Self::from_path(&draw::outline(&sub), true, outline::MAX_OUTLINE_SEGMENTS)?
                        && c.signed_area.abs() > 1e-9
                    {
                        contours.push(c);
                    }
                }
                if contours.is_empty() {
                    return Err("transform requires a nonempty Outline".into());
                }
                Ok((contours, true))
            }
            _ => Err("transform requires Paths, Outlines, or empty Boxes".into()),
        }
    }

    // Canonical winding and landmark prevent reversed or cyclically shifted outlines
    // from collapsing. Preserve authored order on open strokes.
    fn align(&mut self, positive_winding: bool) {
        if !self.closed {
            return;
        }
        let p = &mut self.points;
        let flip = if positive_winding {
            self.signed_area < 0.
        } else {
            self.signed_area > 0.
        };
        if flip {
            p.reverse();
            self.signed_area = -self.signed_area;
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

    fn pair_with(
        mut self,
        mut other: Self,
        positive_winding: bool,
        max_segments: usize,
        limit_label: &str,
    ) -> Result<Box<[Pair]>, String> {
        self.align(positive_winding);
        other.align(positive_winding);
        let (left, right) = (self.distances()?, other.distances()?);
        let (mut i, mut j) = (0, 0);
        // Merge arc-length breakpoints so every corner on either side survives.
        let mut pairs = vec![[self.points[0].to_array(), other.points[0].to_array()]];
        while i + 1 < left.len() && j + 1 < right.len() {
            let t = left[i + 1].min(right[j + 1]);
            if self.closed && t == 1. {
                break;
            }
            if pairs.len() >= max_segments {
                return Err(format!("transform exceeds the {limit_label} segment limit"));
            }
            let sample = |points: &[DVec2], d: &[f64], k: &mut usize| {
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
                sample(&self.points, &left, &mut i),
                sample(&other.points, &right, &mut j),
            ]);
        }
        Ok(pairs.into_boxed_slice())
    }

    fn collapsed_pairs(mut self, positive_winding: bool, to_point: bool) -> Box<[Pair]> {
        self.align(positive_winding);
        let center = self.centroid.to_array();
        self.points[..self.points.len().saturating_sub(1)]
            .iter()
            .map(|p| {
                if to_point {
                    [p.to_array(), center]
                } else {
                    [center, p.to_array()]
                }
            })
            .collect()
    }
}

fn split_outers_and_holes(contours: Vec<Contour>) -> (Vec<Contour>, Vec<Contour>) {
    let dominant_sign = contours
        .iter()
        .max_by(|a, b| a.signed_area.abs().total_cmp(&b.signed_area.abs()))
        .map_or(1., |c| c.signed_area.signum());
    let (mut outers, mut holes): (Vec<_>, Vec<_>) = contours
        .into_iter()
        .partition(|c| c.signed_area.signum() == dominant_sign);
    outers.sort_by(|a, b| b.signed_area.abs().total_cmp(&a.signed_area.abs()));
    holes.sort_by(|a, b| {
        a.centroid
            .y
            .total_cmp(&b.centroid.y)
            .then_with(|| a.centroid.x.total_cmp(&b.centroid.x))
    });
    (outers, holes)
}

fn pair_contour_groups(
    left: Vec<Contour>,
    right: Vec<Contour>,
    positive_winding: bool,
    nearest: bool,
    out: &mut Vec<Box<[Pair]>>,
    budget: &mut usize,
) -> Result<(), String> {
    let mut used_right = vec![false; right.len()];
    let mut matches: Vec<Option<usize>> = Vec::with_capacity(left.len());
    for (i, a) in left.iter().enumerate() {
        let target = if nearest {
            right
                .iter()
                .enumerate()
                .filter(|(j, _)| !used_right[*j])
                .min_by(|(_, x), (_, y)| {
                    a.centroid
                        .distance_squared(x.centroid)
                        .total_cmp(&a.centroid.distance_squared(y.centroid))
                })
                .map(|(j, _)| j)
        } else {
            (i < right.len()).then_some(i)
        };
        if let Some(j) = target {
            used_right[j] = true;
        }
        matches.push(target);
    }

    let push = |out: &mut Vec<Box<[Pair]>>,
                budget: &mut usize,
                pairs: Box<[Pair]>|
     -> Result<(), String> {
        // Each closed outline contour emits Move + (n - 1) Line + Close = n + 1 segments.
        *budget = budget
            .checked_sub(pairs.len().saturating_add(1))
            .ok_or("transform exceeds the Outline segment limit")?;
        out.push(pairs);
        Ok(())
    };

    let mut right_slots: Vec<Option<Contour>> = right.into_iter().map(Some).collect();
    for (a, target) in left.into_iter().zip(matches) {
        let pairs = match target.and_then(|j| right_slots[j].take()) {
            Some(b) => a.pair_with(b, positive_winding, budget.saturating_sub(1), "Outline")?,
            None => a.collapsed_pairs(positive_winding, true),
        };
        push(out, budget, pairs)?;
    }
    for b in right_slots.into_iter().flatten() {
        push(out, budget, b.collapsed_pairs(positive_winding, false))?;
    }
    Ok(())
}

impl Morph {
    pub(crate) fn new(from: &Element, to: &Element) -> Result<Self, String> {
        let widths = match (from.geometry.stroke_width(), to.geometry.stroke_width()) {
            (Some(a), Some(b)) => Some([a, b]),
            (None, None) => None,
            _ => return Err("transform requires two filled shapes or two strokes".into()),
        };
        let (mut left, left_outline) = Contour::extract(from)?;
        let (mut right, right_outline) = Contour::extract(to)?;
        let closed = left[0].closed;
        if closed != right[0].closed {
            return Err("transform cannot mix open and closed paths".into());
        }
        let emit_outline = left_outline || right_outline;
        let contours = if left.len() == 1 && right.len() == 1 {
            let a = left.pop().expect("single source contour");
            let b = right.pop().expect("single target contour");
            let (limit, label) = if emit_outline {
                (outline::MAX_OUTLINE_SEGMENTS.saturating_sub(1), "Outline")
            } else {
                (path::MAX_SEGMENTS, "Path")
            };
            vec![a.pair_with(b, true, limit, label)?]
        } else {
            let (left_outers, left_holes) = split_outers_and_holes(left);
            let (right_outers, right_holes) = split_outers_and_holes(right);
            let mut out = Vec::new();
            let mut budget = outline::MAX_OUTLINE_SEGMENTS;
            pair_contour_groups(
                left_outers,
                right_outers,
                true,
                false,
                &mut out,
                &mut budget,
            )?;
            pair_contour_groups(left_holes, right_holes, false, true, &mut out, &mut budget)?;
            out
        };
        Ok(Self {
            contours: contours.into_boxed_slice(),
            closed,
            widths,
            emit_outline,
        })
    }

    pub fn retained_bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(&*self.contours)
            + self
                .contours
                .iter()
                .map(|c| size_of_val(&**c))
                .sum::<usize>()
    }

    pub(crate) fn sample(&self, source: &Element, progress: Fraction) -> Result<Value, String> {
        let t = to_f64(progress)?;
        let mut shape = source.clone();
        shape.layout.width = None;
        shape.layout.height = None;
        if !self.emit_outline {
            let pairs = self.contours.first().ok_or("empty transform")?;
            let mut points = pairs.iter().map(|[a, b]| {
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
            return Ok(Value::Element(Arc::new(shape)));
        }

        let mut segments = Vec::new();
        let mut active_bounds: Option<Bounds> = None;
        let mut fallback_bounds: Option<Bounds> = None;
        for contour in self.contours.iter() {
            let mut iter = contour.iter().map(|[a, b]| {
                let p = DVec2::from_array(*a).lerp(DVec2::from_array(*b), t);
                p.to_array()
            });
            let Some(first) = iter.next() else {
                continue;
            };
            let first_v = Vec2::length(first[0], first[1]);
            let mut b = Bounds {
                min: first_v,
                max: first_v,
            };
            let start_idx = segments.len();
            segments.push(TextSegment::Move(first));
            for p in iter {
                let v = Vec2::length(p[0], p[1]);
                b = b.union(Bounds { min: v, max: v });
                segments.push(TextSegment::Line(p));
            }
            if self.closed {
                segments.push(TextSegment::Close);
            }
            if b.min != b.max {
                active_bounds = Some(match active_bounds {
                    Some(acc) => acc.union(b),
                    None => b,
                });
            } else {
                // Keep degenerate collapsed contours from inflating bounds at t=0 / t=1.
                segments.truncate(start_idx);
                fallback_bounds = Some(match fallback_bounds {
                    Some(acc) => acc.union(b),
                    None => b,
                });
            }
        }
        let bounds = active_bounds.or(fallback_bounds).ok_or("empty transform")?;
        shape.geometry = Arc::new(Geometry::Outline {
            outline: Arc::new(segments),
            bounds,
        });
        Ok(Value::Element(Arc::new(shape)))
    }
}
