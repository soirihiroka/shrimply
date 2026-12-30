//! Path geometry and tessellation for 2D drawing.

use lyon_path::{Winding, builder::BorderRadii, iterator::PathIterator, math::point};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, StrokeTessellator, StrokeVertex,
    VertexBuffers,
};
use std::cell::RefCell;

/// Projected circle in local points, with straight sRGB color and source index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub center: [f32; 2],
    pub radius: f32,
    pub color: [f32; 4],
    pub index: usize,
}

thread_local! {
    static FILL_TESSELLATOR: RefCell<FillTessellator> = RefCell::new(FillTessellator::new());
    static STROKE_TESSELLATOR: RefCell<StrokeTessellator> = RefCell::new(StrokeTessellator::new());
    static STROKE_MESH: RefCell<Mesh> = RefCell::new(VertexBuffers::new());
    static HALF_EDGES: RefCell<Vec<((u64, u64), i32)>> = const { RefCell::new(Vec::new()) };
}

const THREAD_SCRATCH_CAP: usize = 8192;

struct BudgetFlattened<'a, I> {
    iter: I,
    count: &'a mut usize,
    limit: usize,
    exceeded: &'a mut bool,
    subpath: Option<(Point, Point)>,
}

impl<I: Iterator<Item = lyon_path::Event<Point, Point>>> Iterator for BudgetFlattened<'_, I> {
    type Item = lyon_path::PathEvent;

    fn next(&mut self) -> Option<Self::Item> {
        if *self.exceeded {
            return None;
        }
        let event = self.iter.next()?;
        *self.count += 1;
        if *self.count > self.limit {
            *self.exceeded = true;
            // Close any open subpath cleanly so Lyon's debug validator never panics.
            return self
                .subpath
                .take()
                .map(|(first, last)| lyon_path::PathEvent::End {
                    last,
                    first,
                    close: false,
                });
        }
        Some(match event {
            lyon_path::Event::Begin { at } => {
                self.subpath = Some((at, at));
                lyon_path::PathEvent::Begin { at }
            }
            lyon_path::Event::Line { from, to } => {
                if let Some((_, last)) = &mut self.subpath {
                    *last = to;
                }
                lyon_path::PathEvent::Line { from, to }
            }
            lyon_path::Event::End { last, first, close } => {
                self.subpath = None;
                lyon_path::PathEvent::End { last, first, close }
            }
            lyon_path::Event::Quadratic { .. } | lyon_path::Event::Cubic { .. } => {
                unreachable!("flattened iterator only emits linear events")
            }
        })
    }
}

fn flattened_cost(path: &Path, tolerance: f32, limit: usize) -> Result<usize, ()> {
    let mut count = 0usize;
    let mut has_curves = false;
    for event in path.iter() {
        match event {
            lyon_path::PathEvent::Quadratic { .. } | lyon_path::PathEvent::Cubic { .. } => {
                has_curves = true;
                break;
            }
            _ => {
                count += 1;
                if count > limit {
                    return Err(());
                }
            }
        }
    }
    if !has_curves {
        return Ok(count);
    }
    count = 0;
    for _ in path.iter().flattened(tolerance) {
        count += 1;
        if count > limit {
            return Err(());
        }
    }
    Ok(count)
}

mod circular_arc;
mod corners;
mod loading_circle;
mod path_measure;
mod shaky;
pub use circular_arc::{append_circular_arc, circular_arc};
pub use corners::{Corners, box_contains, box_path};
pub use loading_circle::LoadingCircle;
pub use lyon_path::math::Point;
pub use lyon_path::{FillRule, LineCap, LineJoin, Path, path::Builder as PathBuilder};
pub use lyon_tessellation::StrokeOptions;
pub use path_measure::{PathMeasure, bounds, contours, sample_closed, transform_path, trim};
pub use shaky::{ResolvedShakyPath, shake};

pub fn outline(segments: &[ika_fonts::TextSegment]) -> Path {
    use ika_fonts::TextSegment::{Close, Curve, Line, Move};

    let mut path = Path::builder().with_svg();
    let position = |[x, y]: [f64; 2]| point(x as f32, y as f32);
    for segment in segments {
        match *segment {
            Move(p) => _ = path.move_to(position(p)),
            Line(p) => _ = path.line_to(position(p)),
            Curve(a, b, c) => _ = path.cubic_bezier_to(position(a), position(b), position(c)),
            Close => path.close(),
        }
    }
    path.build()
}

pub type Rect = lyon_path::math::Box2D;

pub fn rect([x0, y0, x1, y1]: [f32; 4]) -> Rect {
    Rect::new(point(x0, y0), point(x1, y1))
}

pub fn rect_corners(bounds: Rect) -> [[f32; 2]; 4] {
    let Rect { min, max } = bounds;
    [
        [min.x, min.y],
        [max.x, min.y],
        [max.x, max.y],
        [min.x, max.y],
    ]
}

pub fn rect_size([width, height]: [f32; 2]) -> Rect {
    rect([0., 0., width, height])
}

pub fn polyline(points: &[panko::Vec2], closed: bool) -> Path {
    let mut path = Path::builder();
    if let Some((first, rest)) = points.split_first() {
        path.begin(point(first.x, first.y));
        for p in rest {
            path.line_to(point(p.x, p.y));
        }
        path.end(closed);
    }
    path.build()
}

pub fn rounded_rect(bounds: Rect, radius: f32) -> Path {
    let mut path = Path::builder();
    if radius > 0. {
        path.add_rounded_rectangle(&bounds, &BorderRadii::new(radius), Winding::Positive);
    } else {
        path.add_rectangle(&bounds, Winding::Positive);
    }
    path.build()
}

pub fn ellipse(center: panko::Vec2, radius: panko::Vec2) -> Path {
    let mut path = Path::builder();
    path.add_ellipse(
        center.to_array().into(),
        radius.to_array().into(),
        lyon_path::geom::Angle::zero(),
        Winding::Positive,
    );
    path.build()
}

/// Maximum device-space curve error for analytic pixel coverage.
const FILL_TOLERANCE_PX: f32 = 0.025;

pub fn fill_edges(path: &Path, scale: f32, limit: usize) -> Result<Vec<[f32; 4]>, String> {
    path_edges(path, scale, limit, true)
}

/// Flatten a path at drawing tolerance, optionally closing open contours for filling.
pub fn path_edges(
    path: &Path,
    scale: f32,
    limit: usize,
    close_open: bool,
) -> Result<Vec<[f32; 4]>, String> {
    use lyon_path::PathEvent;
    let mut edges = Vec::new();
    for event in path
        .iter()
        .flattened((FILL_TOLERANCE_PX / scale).max(0.001))
    {
        let (a, b) = match event {
            PathEvent::Line { from, to } => (from, to),
            PathEvent::End { last, first, close } if close || close_open => (last, first),
            _ => continue,
        };
        if a != b {
            if edges.len() >= limit || !a.is_finite() || !b.is_finite() {
                return Err("outline exceeds path rendering budget".into());
            }
            edges.push([a.x, a.y, b.x, b.y]);
        }
    }
    Ok(edges)
}

pub fn stroke_edges(
    path: &Path,
    stroke: StrokeOptions,
    scale: f32,
    limit: usize,
) -> Result<Vec<[f32; 4]>, String> {
    if !scale.is_finite() || scale <= 0. {
        return Err("outline scale must be finite and positive".into());
    }
    if !stroke.line_width.is_finite() {
        return Err("stroke width must be finite".into());
    }
    if stroke.line_width <= 0. {
        return Ok(Vec::new());
    }
    let tolerance = (FILL_TOLERANCE_PX / scale).max(0.001);
    if flattened_cost(path, tolerance, limit).is_err() {
        return Err("outline exceeds path rendering budget".into());
    }
    STROKE_MESH.with_borrow_mut(|mesh| {
        mesh.vertices.clear();
        mesh.indices.clear();
        let result = STROKE_TESSELLATOR.with_borrow_mut(|tessellator| {
            tessellator.tessellate_path(
                path,
                &stroke.with_tolerance(tolerance),
                &mut BuffersBuilder::new(mesh, |vertex: StrokeVertex| vertex.position().to_array()),
            )
        });
        result.map_err(|error| format!("path tessellation: {error:?}"))?;
        if mesh
            .vertices
            .iter()
            .any(|&[x, y]| !x.is_finite() || !y.is_finite())
        {
            return Err("outline exceeds path rendering budget".into());
        }
        let pack = |[x, y]: [f32; 2]| -> u64 {
            let xb = if x == 0. { 0 } else { x.to_bits() };
            let yb = if y == 0. { 0 } else { y.to_bits() };
            (u64::from(xb) << 32) | u64::from(yb)
        };
        HALF_EDGES.with_borrow_mut(|half_edges| {
            half_edges.clear();
            half_edges.reserve(mesh.indices.len());
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let p0 = mesh.vertices[triangle[0] as usize];
                let mut p1 = mesh.vertices[triangle[1] as usize];
                let mut p2 = mesh.vertices[triangle[2] as usize];
                let cross = (f64::from(p1[0]) - f64::from(p0[0]))
                    * (f64::from(p2[1]) - f64::from(p0[1]))
                    - (f64::from(p1[1]) - f64::from(p0[1])) * (f64::from(p2[0]) - f64::from(p0[0]));
                if cross == 0. {
                    continue;
                }
                if cross < 0. {
                    std::mem::swap(&mut p1, &mut p2);
                }
                for (a, b) in [(p0, p1), (p1, p2), (p2, p0)] {
                    let ka = pack(a);
                    let kb = pack(b);
                    if ka < kb {
                        half_edges.push(((ka, kb), 1));
                    } else if kb < ka {
                        half_edges.push(((kb, ka), -1));
                    }
                }
            }
            half_edges.sort_unstable_by_key(|&(key, _)| key);
            let mut edges = Vec::new();
            let mut i = 0;
            while i < half_edges.len() {
                let key = half_edges[i].0;
                let mut count = half_edges[i].1;
                i += 1;
                while i < half_edges.len() && half_edges[i].0 == key {
                    count += half_edges[i].1;
                    i += 1;
                }
                if count == 0 {
                    continue;
                }
                let (a, b) = if count > 0 { key } else { (key.1, key.0) };
                let edge = [
                    f32::from_bits((a >> 32) as u32),
                    f32::from_bits(a as u32),
                    f32::from_bits((b >> 32) as u32),
                    f32::from_bits(b as u32),
                ];
                let repeat = count.unsigned_abs() as usize;
                if edges.len().saturating_add(repeat) > limit {
                    return Err("outline exceeds path rendering budget".into());
                }
                for _ in 0..repeat {
                    edges.push(edge);
                }
            }
            if half_edges.capacity() > THREAD_SCRATCH_CAP {
                half_edges.clear();
                half_edges.shrink_to(THREAD_SCRATCH_CAP);
            }
            if mesh.vertices.capacity() > THREAD_SCRATCH_CAP {
                mesh.vertices.clear();
                mesh.vertices.shrink_to(THREAD_SCRATCH_CAP);
            }
            if mesh.indices.capacity() > THREAD_SCRATCH_CAP {
                mesh.indices.clear();
                mesh.indices.shrink_to(THREAD_SCRATCH_CAP);
            }
            Ok(edges)
        })
    })
}

pub type Mesh = VertexBuffers<[f32; 2], u32>;

pub fn mesh_bytes(mesh: &Mesh) -> usize {
    mesh.vertices.capacity() * size_of::<[f32; 2]>() + mesh.indices.capacity() * size_of::<u32>()
}

/// The butt-capped stroke of one straight segment.
pub fn segment_stroke(start: panko::Vec2, end: panko::Vec2, width: f32) -> Option<Mesh> {
    let offset = (end - start).try_normalize()?.perp() * (width * 0.5);
    let corners = [start + offset, start - offset, end - offset, end + offset];
    if corners.iter().any(|point| !point.is_finite()) {
        return None;
    }
    Some(Mesh {
        vertices: corners.map(|point| point.to_array()).to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
    })
}

pub fn tessellate(
    path: &Path,
    stroke: Option<f32>,
    fill: lyon_path::FillRule,
    tolerance: f32,
    work: &mut usize,
) -> Result<Mesh, String> {
    tessellate_path(path, stroke.map(stroke_options), fill, tolerance, work)
}

pub fn stroke_options(width: f32) -> StrokeOptions {
    StrokeOptions::default()
        .with_line_width(width)
        .with_line_join(LineJoin::Round)
}

pub fn tessellate_path(
    path: &Path,
    stroke: Option<StrokeOptions>,
    fill: FillRule,
    tolerance: f32,
    work: &mut usize,
) -> Result<Mesh, String> {
    tessellate_vertices(
        path,
        stroke,
        fill,
        tolerance,
        work,
        |vertex| vertex.position().to_array(),
        |vertex| vertex.position().to_array(),
    )
}

fn tessellate_vertices<T>(
    path: &Path,
    stroke: Option<StrokeOptions>,
    fill: FillRule,
    tolerance: f32,
    work: &mut usize,
    fill_vertex: impl Fn(FillVertex) -> T,
    stroke_vertex: impl Fn(StrokeVertex) -> T,
) -> Result<VertexBuffers<T, u32>, String> {
    let mut mesh = VertexBuffers::new();
    // Refuse unbounded subdivision before admitting a tessellated path to the frame.
    let mut path_cost = 0usize;
    let result = if let Some(stroke) = stroke {
        path_cost = flattened_cost(path, tolerance, *work)
            .map_err(|()| "path rendering exceeds render work budget")?;
        STROKE_TESSELLATOR.with_borrow_mut(|tessellator| {
            tessellator.tessellate_path(
                path,
                &stroke.with_tolerance(tolerance),
                &mut BuffersBuilder::new(&mut mesh, stroke_vertex),
            )
        })
    } else {
        let mut exceeded = false;
        let events = BudgetFlattened {
            iter: path.iter().flattened(tolerance),
            count: &mut path_cost,
            limit: *work,
            exceeded: &mut exceeded,
            subpath: None,
        };
        let res = FILL_TESSELLATOR.with_borrow_mut(|tessellator| {
            tessellator.tessellate(
                events,
                &FillOptions::default()
                    .with_fill_rule(fill)
                    .with_tolerance(tolerance),
                &mut BuffersBuilder::new(&mut mesh, fill_vertex),
            )
        });
        if exceeded {
            return Err("path rendering exceeds render work budget".into());
        }
        res
    };
    *work = work
        .checked_sub(path_cost)
        .ok_or("path rendering exceeds render work budget")?;
    result.map_err(|error| format!("path tessellation: {error:?}"))?;
    *work = work
        .checked_sub(mesh.indices.len())
        .ok_or("path triangles exceed render work budget")?;
    Ok(mesh)
}

/// Tessellate a joined screen-space stroke, interpolating normalized depth
/// with the path so separate parts can cross in the same WebGPU depth pass.
pub fn depth_stroke(
    points: &[[f32; 3]],
    gradient: [f32; 2],
    pressure: Option<&[f32]>,
    width: f32,
    progress: f32,
    tolerance: f32,
    work: &mut usize,
) -> Result<VertexBuffers<[f32; 3], u32>, String> {
    let Some((&first, rest)) = points.split_first() else {
        return Ok(VertexBuffers::new());
    };
    let measure = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let mut remaining = if progress < 1. {
        progress
            * points
                .windows(2)
                .map(|pair| measure(pair[0], pair[1]))
                .sum::<f32>()
    } else {
        f32::INFINITY
    };
    if let Some(levels) = pressure
        && (levels.len() != points.len() || levels.iter().any(|x| !(0. ..=1.).contains(x)))
    {
        return Err("invalid stroke pressure".into());
    }
    let level = |i: usize| pressure.map_or(1., |v| v[i].max(0.0001));
    let mut path = Path::builder_with_attributes(2);
    path.begin(point(first[0], first[1]), &[first[2], level(0)]);
    let mut previous = first;
    for (i, &next) in rest.iter().enumerate() {
        let length = measure(previous, next);
        if remaining < length {
            let amount = remaining / length;
            let [x, y, depth] =
                std::array::from_fn(|i| previous[i] + (next[i] - previous[i]) * amount);
            path.line_to(
                point(x, y),
                &[depth, level(i) + (level(i + 1) - level(i)) * amount],
            );
            break;
        }
        path.line_to(point(next[0], next[1]), &[next[2], level(i + 1)]);
        remaining -= length;
        previous = next;
    }
    path.end(progress >= 1. && points.len() > 2 && points.last() == points.first());
    let mut style = StrokeOptions::default()
        .with_line_width(width)
        .with_line_join(LineJoin::Round)
        .with_line_cap(LineCap::Round);
    if pressure.is_some() {
        style = style.with_variable_line_width(1);
    }
    tessellate_vertices(
        &path.build(),
        Some(style),
        FillRule::NonZero,
        tolerance,
        work,
        |_| unreachable!("depth strokes only tessellate a stroke"),
        |mut vertex| {
            let position = vertex.position();
            let delta = position - vertex.position_on_path();
            let z =
                vertex.interpolated_attributes()[0] + delta.x * gradient[0] + delta.y * gradient[1];
            [position.x, position.y, z.clamp(0., 1.)]
        },
    )
}

#[cfg(feature = "svg")]
pub mod svg;
