use ebi_core::{math::to_f64, *};
use lyon_path::{
    Path, PathEvent, Winding,
    builder::BorderRadii,
    iterator::PathIterator,
    math::{Point, point},
};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, StrokeOptions, StrokeTessellator,
    StrokeVertex, VertexBuffers,
};
pub(crate) type Rect = lyon_path::math::Box2D;
use std::{
    rc::{Rc, Weak as PathWeak},
    sync::{Arc, Weak},
};

pub(super) const MAX_GEOMETRY_CACHE_BYTES: usize = 64 * 1024 * 1024;
// Many elements share a small number of paths (for example chart dots).
// Weak identity hints therefore have a separate, still bounded entry budget.
pub(super) const MAX_GEOMETRY_CACHE_ENTRIES: usize = 1024;
const MAX_GEOMETRY_HINT_ENTRIES: usize = 8192;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GeometryIdentity {
    Geometry(usize),
    TextOutline(usize),
}

enum GeometrySource {
    Geometry(Weak<Geometry>),
    TextOutline(Weak<Vec<TextSegment>>),
}
impl GeometrySource {
    fn identity(&self) -> GeometryIdentity {
        match self {
            Self::Geometry(source) => GeometryIdentity::Geometry(source.as_ptr() as usize),
            Self::TextOutline(source) => GeometryIdentity::TextOutline(source.as_ptr() as usize),
        }
    }
    fn alive(&self) -> bool {
        match self {
            Self::Geometry(source) => source.strong_count() > 0,
            Self::TextOutline(source) => source.strong_count() > 0,
        }
    }
}

pub(crate) struct GeometryHint {
    // The weak source keeps pointer identities safe without retaining scene payloads.
    source: GeometrySource,
    pub(super) key: String,
    pub(super) path: PathWeak<PreparedPath>,
    box_dimensions: Option<[Option<Number>; 2]>,
}
impl GeometryHint {
    pub(super) fn alive(&self) -> bool {
        self.source.alive() && self.path.strong_count() > 0
    }
}

/// Prepare a leaf only when it survives drawing's visibility/reveal gates.
/// The bounded weak hint avoids rehashing immutable text outlines each frame.
pub(crate) fn prepared_path(
    element: &Element,
    renderer: &mut crate::Renderer,
) -> Result<Rc<PreparedPath>, String> {
    if matches!(element.geometry.as_ref(), Geometry::Voxel(_)) {
        return Err("VoxelScene uses the independent voxel renderer; use ebi voxel render, inspect, or video".into());
    }
    if matches!(
        element.geometry.as_ref(),
        Geometry::Text { pending: true, .. }
    ) {
        return Err(
            "text shaping is unresolved; sample native layout before preparing drawing paths"
                .into(),
        );
    }
    let box_dimensions = matches!(element.geometry.as_ref(), Geometry::Box { .. })
        .then_some([element.layout.width, element.layout.height]);
    // Layout can rebuild Text's presentation while preserving its immutable outline.
    let source = match element.geometry.as_ref() {
        Geometry::Text { outline, .. } => GeometrySource::TextOutline(Arc::downgrade(outline)),
        _ => GeometrySource::Geometry(Arc::downgrade(&element.geometry)),
    };
    let identity = source.identity();
    if let Some(path) = renderer
        .geometry_hints
        .get(&identity)
        .filter(|hint| hint.box_dimensions == box_dimensions)
        .and_then(|hint| hint.path.upgrade())
    {
        renderer.geometry_key_hits += 1;
        renderer.geometry_cache_hits += 1;
        return Ok(path);
    }
    // Child state does not change a Box surface; resolved layout dimensions do.
    let key = if let Geometry::Text { outline, .. } = element.geometry.as_ref() {
        digest(&serde_json::to_vec(outline.as_ref()).map_err(|error| error.to_string())?)
    } else if let Geometry::Box { radius, .. } = element.geometry.as_ref() {
        digest(
            &serde_json::to_vec(&("Box", box_dimensions, radius))
                .map_err(|error| error.to_string())?,
        )
    } else {
        digest(&serde_json::to_vec(element.geometry.as_ref()).map_err(|error| error.to_string())?)
    };
    let prepared = if let Some(path) = renderer.geometry_cache.get(&key) {
        renderer.geometry_cache_hits += 1;
        path
    } else {
        let path = match element.geometry.as_ref() {
            Geometry::Circle { radius } => {
                let mut path = Path::builder();
                path.add_circle(point(0., 0.), to_f64(*radius)? as f32, Winding::Positive);
                path.build()
            }
            Geometry::Box { radius, .. } => {
                let edges = ebi_core::scrolling::viewport(element)?;
                let width = element.layout.width.expect("validated Box width").value;
                let height = element.layout.height.expect("validated Box height").value;
                rounded_rect(
                    rect(edges.map(|value| value as f32)),
                    to_f64(radius.resolve(width, height))? as f32,
                )
            }
            Geometry::Line { end, .. } => points([[0., 0.], end.values], false),
            Geometry::Polyline {
                points: vertices, ..
            } => points(vertices.iter().map(|p| p.values), false),
            Geometry::Polygon { points: vertices } => {
                points(vertices.iter().map(|p| p.values), true)
            }
            Geometry::Text { outline, .. } => {
                let mut path = Path::builder().with_svg();
                let position = |p: [f64; 2]| point(p[0] as f32, p[1] as f32);
                for segment in outline.iter() {
                    match *segment {
                        TextSegment::Move(p) => {
                            path.move_to(position(p));
                        }
                        TextSegment::Line(p) => {
                            path.line_to(position(p));
                        }
                        TextSegment::Curve(a, b, c) => {
                            path.cubic_bezier_to(position(a), position(b), position(c));
                        }
                        TextSegment::Close => path.close(),
                    }
                }
                path.build()
            }
            Geometry::Code { .. } | Geometry::Media { .. } | Geometry::Voxel(_) => {
                unreachable!("groups handled before geometry preparation")
            }
        };
        let prepared = PreparedPath::new(path)
            .map_err(|error| format!("geometry '{}': {error}", element.id))?;
        renderer.geometries_prepared += 1;
        let prepared = Rc::new(prepared);
        let bytes = prepared.approximate_bytes_used();
        let (used_bytes, entries) = renderer.geometry_cache.usage();
        // Keep the admitted hot working set when one frame exceeds capacity.
        // Evicting or clearing on each new path makes cyclic scans miss everything.
        let bytes = bytes.saturating_add(key.len());
        if entries < MAX_GEOMETRY_CACHE_ENTRIES
            && bytes <= MAX_GEOMETRY_CACHE_BYTES.saturating_sub(used_bytes)
        {
            renderer
                .geometry_cache
                .insert(key.clone(), prepared.clone(), bytes);
        }
        prepared
    };
    // Keep admitted hot identities when a larger scene exceeds the hint budget.
    // Clearing everything here makes every subsequent frame rehash every leaf.
    if renderer.geometry_hints.len() < MAX_GEOMETRY_HINT_ENTRIES
        || renderer.geometry_hints.contains_key(&identity)
    {
        renderer.geometry_hints.insert(
            identity,
            GeometryHint {
                source,
                key,
                path: Rc::downgrade(&prepared),
                box_dimensions,
            },
        );
    }
    Ok(prepared)
}

pub(crate) fn rect([x0, y0, x1, y1]: [f32; 4]) -> Rect {
    Rect::new(point(x0, y0), point(x1, y1))
}

pub(crate) fn corners(bounds: Rect) -> [Point; 4] {
    [
        bounds.min,
        point(bounds.max.x, bounds.min.y),
        bounds.max,
        point(bounds.min.x, bounds.max.y),
    ]
}

pub(crate) fn rounded_rect(bounds: Rect, radius: f32) -> Path {
    let mut path = Path::builder();
    if radius > 0. {
        path.add_rounded_rectangle(&bounds, &BorderRadii::new(radius), Winding::Positive);
    } else {
        path.add_rectangle(&bounds, Winding::Positive);
    }
    path.build()
}

fn points(vertices: impl IntoIterator<Item = [f64; 2]>, close: bool) -> Path {
    let mut path = Path::builder();
    let mut vertices = vertices.into_iter().map(|[x, y]| point(x as f32, y as f32));
    if let Some(first) = vertices.next() {
        path.begin(first);
        for vertex in vertices {
            path.line_to(vertex);
        }
        path.end(close);
    }
    path.build()
}

pub(crate) struct PreparedPath {
    pub(crate) path: Path,
    pub(crate) bounds: Rect,
    points: usize,
}

impl PreparedPath {
    pub(crate) fn new(path: Path) -> Result<Self, String> {
        let mut bounds = Rect::new(
            point(f32::INFINITY, f32::INFINITY),
            point(f32::NEG_INFINITY, f32::NEG_INFINITY),
        );
        let mut points = 0;
        let mut length = 0.0;
        let mut previous = point(0., 0.);
        let mut first = previous;
        for event in path.iter() {
            let positions = match event {
                PathEvent::Begin { at } => {
                    first = at;
                    previous = at;
                    [Some(at), None, None]
                }
                PathEvent::Line { to, .. } => [Some(to), None, None],
                PathEvent::Quadratic { ctrl, to, .. } => [Some(ctrl), Some(to), None],
                PathEvent::Cubic {
                    ctrl1, ctrl2, to, ..
                } => [Some(ctrl1), Some(ctrl2), Some(to)],
                PathEvent::End { close: true, .. } => [Some(first), None, None],
                PathEvent::End { .. } => [None; 3],
            };
            for position in positions.into_iter().flatten() {
                if !position.is_finite() {
                    return Err("path exceeds the renderer's numeric range".into());
                }
                let dx = f64::from(position.x) - f64::from(previous.x);
                let dy = f64::from(position.y) - f64::from(previous.y);
                length += dx.hypot(dy);
                previous = position;
                bounds.min = bounds.min.min(position);
                bounds.max = bounds.max.max(position);
                points += 1;
            }
        }
        if length > f64::from(f32::MAX) {
            return Err("path contour length exceeds the renderer's numeric range".into());
        }
        if points == 0 {
            bounds = rect([0.; 4]);
        }
        Ok(Self {
            path,
            bounds,
            points,
        })
    }

    fn approximate_bytes_used(&self) -> usize {
        std::mem::size_of::<Self>() + self.points * std::mem::size_of::<Point>()
    }
}

pub(crate) struct Contours {
    events: Vec<(PathEvent, f32)>,
    length: f32,
}

impl Contours {
    pub(crate) fn new(path: &Path, tolerance: f32, work: &mut usize) -> Result<Self, String> {
        let mut events = Vec::new();
        let mut length = 0.;
        for event in path.iter().flattened(tolerance) {
            *work = work
                .checked_sub(1)
                .ok_or("path reveal exceeds render work budget")?;
            let step = match event {
                PathEvent::Line { from, to }
                | PathEvent::End {
                    last: from,
                    first: to,
                    close: true,
                } => (to.x - from.x).hypot(to.y - from.y),
                _ => 0.,
            };
            length += step;
            events.push((event, step));
        }
        if !length.is_finite() {
            return Err("path contour length exceeds the renderer's numeric range".into());
        }
        Ok(Self { events, length })
    }

    pub(crate) fn partial(&self, progress: f32) -> Option<Path> {
        if progress >= 1. {
            return None;
        }
        let mut remaining = self.length * progress;
        let mut path = Path::builder();
        for &(event, length) in &self.events {
            match event {
                PathEvent::Begin { at } => path.begin(at),
                _ if length > remaining => {
                    let (from, to) = match event {
                        PathEvent::Line { from, to }
                        | PathEvent::End {
                            last: from,
                            first: to,
                            ..
                        } => (from, to),
                        _ => unreachable!("length-bearing event"),
                    };
                    path.line_to(from.lerp(to, remaining / length));
                    path.end(false);
                    break;
                }
                PathEvent::Line { to, .. } => path.line_to(to),
                PathEvent::End { close, .. } => {
                    path.end(close);
                    if remaining <= length {
                        break;
                    }
                    remaining -= length;
                    continue;
                }
                _ => unreachable!("flattened event"),
            };
            remaining -= length;
        }
        Some(path.build())
    }
}

pub(crate) type Mesh = VertexBuffers<[f32; 2], u32>;

pub(crate) fn tessellate(
    path: &Path,
    stroke: Option<f32>,
    fill: lyon_path::FillRule,
    tolerance: f32,
    work: &mut usize,
) -> Result<Mesh, String> {
    let mut mesh = Mesh::new();
    // Refuse unbounded subdivision before admitting a tessellated path to the frame.
    let mut path_cost = 0;
    for _ in path.iter().flattened(tolerance) {
        path_cost += 1;
        if path_cost > *work {
            return Err("path rendering exceeds render work budget".into());
        }
    }
    *work -= path_cost;
    if let Some(width) = stroke {
        StrokeTessellator::new().tessellate_path(
            path,
            &StrokeOptions::default()
                .with_line_width(width)
                .with_tolerance(tolerance)
                .with_line_join(lyon_path::LineJoin::Round),
            &mut BuffersBuilder::new(&mut mesh, |vertex: StrokeVertex| {
                vertex.position().to_array()
            }),
        )
    } else {
        FillTessellator::new().tessellate_path(
            path,
            &FillOptions::default()
                .with_fill_rule(fill)
                .with_tolerance(tolerance),
            &mut BuffersBuilder::new(&mut mesh, |vertex: FillVertex| vertex.position().to_array()),
        )
    }
    .map_err(|error| format!("path tessellation: {error:?}"))?;
    *work = work
        .checked_sub(mesh.indices.len())
        .ok_or("path triangles exceed render work budget")?;
    Ok(mesh)
}
