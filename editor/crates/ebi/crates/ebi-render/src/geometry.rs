use ebi_core::{math::to_f64, *};
use ika::draw::{Corners, box_path};
pub(crate) use ika::draw::{Mesh, Rect, rect, rounded_rect};
use lyon_path::{
    Path, PathEvent, Winding,
    iterator::PathIterator,
    math::{Point, point},
};
use std::{
    rc::{Rc, Weak as PathWeak},
    sync::{Arc, Weak},
};

pub(super) const MAX_GEOMETRY_CACHE_BYTES: usize = 64 * 1024 * 1024;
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
            Self::Geometry(s) => GeometryIdentity::Geometry(s.as_ptr() as usize),
            Self::TextOutline(s) => GeometryIdentity::TextOutline(s.as_ptr() as usize),
        }
    }
    fn alive(&self) -> bool {
        match self {
            Self::Geometry(s) => s.strong_count() > 0,
            Self::TextOutline(s) => s.strong_count() > 0,
        }
    }
}

pub(crate) struct GeometryHint {
    source: GeometrySource,
    pub(super) key: String,
    pub(super) path: PathWeak<PreparedPath>,
    box_layout: Option<([Option<Number>; 2], CornerStyle)>,
}
impl GeometryHint {
    pub(super) fn alive(&self) -> bool {
        self.source.alive() && self.path.strong_count() > 0
    }
}

/// Prepare a leaf only when it survives drawing's visibility/reveal gates.
pub(crate) fn prepared_path(
    element: &Element,
    renderer: &mut crate::Renderer,
) -> Result<Rc<PreparedPath>, String> {
    if matches!(
        element.geometry.as_ref(),
        Geometry::Text { pending: true, .. }
    ) {
        return Err(
            "text shaping is unresolved; sample native layout before preparing drawing paths"
                .into(),
        );
    }
    let box_layout = matches!(element.geometry.as_ref(), Geometry::Box { .. }).then_some((
        [element.layout.width, element.layout.height],
        element.layout.corner_style,
    ));
    let source = match element.geometry.as_ref() {
        Geometry::Text { outline, .. } => GeometrySource::TextOutline(Arc::downgrade(outline)),
        _ => GeometrySource::Geometry(Arc::downgrade(&element.geometry)),
    };
    let identity = source.identity();
    if let Some(path) = renderer
        .geometry_hints
        .get(&identity)
        .filter(|hint| hint.box_layout == box_layout)
        .and_then(|hint| hint.path.upgrade())
    {
        renderer.geometry_key_hits += 1;
        renderer.geometry_cache_hits += 1;
        return Ok(path);
    }
    let box_corners = box_layout.map(|_| box_corners(element)).transpose()?;
    let json_err = |error: serde_json::Error| error.to_string();
    let key = digest(
        &match (element.geometry.as_ref(), box_corners) {
            (Geometry::Text { outline, .. }, _) => serde_json::to_vec(outline.as_ref()),
            (_, Some(corners)) => {
                serde_json::to_vec(&("Box", box_layout, corners.radius().to_bits()))
            }
            (geometry, None) => serde_json::to_vec(geometry),
        }
        .map_err(json_err)?,
    );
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
            Geometry::Path {
                start,
                segments,
                closed,
                ..
            } => math::path::build(*start, segments, *closed)?,
            Geometry::Box { .. } => box_path(
                rect(ebi_core::scrolling::viewport(element)?.map(|v| v as f32)),
                box_corners.expect("prepared Box corners"),
            ),
            Geometry::Line { end, .. } => points([[0., 0.], end.values], false),
            Geometry::Polyline { points: v, .. } => points(v.iter().map(|p| p.values), false),
            Geometry::Polygon { points: v } => points(v.iter().map(|p| p.values), true),
            Geometry::Text { outline, .. } | Geometry::Outline { outline, .. } => {
                ika::draw::outline(outline)
            }
            Geometry::Code { .. } | Geometry::Media { .. } => {
                unreachable!("groups handled before geometry preparation")
            }
        };
        let prepared = Rc::new(
            PreparedPath::new(path)
                .map_err(|error| format!("geometry '{}': {error}", element.id))?,
        );
        renderer.geometries_prepared += 1;
        let bytes = prepared.approximate_bytes_used().saturating_add(key.len());
        let (used_bytes, entries) = renderer.geometry_cache.usage();
        if entries < MAX_GEOMETRY_CACHE_ENTRIES
            && bytes <= MAX_GEOMETRY_CACHE_BYTES.saturating_sub(used_bytes)
        {
            renderer
                .geometry_cache
                .insert(key.clone(), prepared.clone(), bytes);
        }
        prepared
    };
    if renderer.geometry_hints.len() < MAX_GEOMETRY_HINT_ENTRIES
        || renderer.geometry_hints.contains_key(&identity)
    {
        renderer.geometry_hints.insert(
            identity,
            GeometryHint {
                source,
                key,
                path: Rc::downgrade(&prepared),
                box_layout,
            },
        );
    }
    Ok(prepared)
}

pub(crate) fn box_corners(element: &Element) -> Result<Corners, String> {
    let radius = to_f64(element.resolved_corner_radius()?)? as f32;
    Ok(match element.layout.corner_style {
        CornerStyle::Round => Corners::Round(radius),
        CornerStyle::Continuous => Corners::Continuous(radius),
    })
}

pub(crate) fn corners(bounds: Rect) -> [Point; 4] {
    [
        bounds.min,
        point(bounds.max.x, bounds.min.y),
        bounds.max,
        point(bounds.min.x, bounds.max.y),
    ]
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
        let (mut points, mut length, mut previous, mut first) =
            (0, 0.0, point(0., 0.), point(0., 0.));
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
            for pos in positions.into_iter().flatten() {
                if !pos.is_finite() {
                    return Err("path exceeds the renderer's numeric range".into());
                }
                length += (f64::from(pos.x) - f64::from(previous.x))
                    .hypot(f64::from(pos.y) - f64::from(previous.y));
                previous = pos;
                bounds.min = bounds.min.min(pos);
                bounds.max = bounds.max.max(pos);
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
        let (mut events, mut length) = (Vec::new(), 0.);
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
                PathEvent::Line { from, to }
                | PathEvent::End {
                    last: from,
                    first: to,
                    ..
                } if length > remaining => {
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
                }
                _ => unreachable!("flattened event"),
            }
            remaining -= length;
        }
        Some(path.build())
    }
}
