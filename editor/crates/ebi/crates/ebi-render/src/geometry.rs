use ebi_core::{math::to_f64, *};
use ika::draw::{Corners, LineCap, LineJoin, Path, Point, StrokeOptions, box_path};
pub(crate) use ika::draw::{Mesh, Rect, rect, rect_corners as corners, rect_size};

pub(crate) fn f32_frac(v: Fraction) -> Result<f32, String> {
    to_f64(v).map(|x| x as f32)
}
use lyon_path::{PathEvent, iterator::PathIterator, math::point};
use std::{
    any::Any,
    cell::{OnceCell, RefCell},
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

pub(crate) struct GeometryHint {
    source: Weak<dyn Any>,
    pub(super) key: String,
    pub(super) path: PathWeak<PreparedPath>,
    box_layout: Option<([Option<Number>; 2], CornerStyle)>,
}
impl GeometryHint {
    pub(super) fn alive(&self) -> bool {
        self.source.strong_count() > 0 && self.path.strong_count() > 0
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
    let (identity, source): (GeometryIdentity, Weak<dyn Any>) = match element.geometry.as_ref() {
        Geometry::Text { outline, .. } => (
            GeometryIdentity::TextOutline(Arc::as_ptr(outline) as usize),
            Arc::downgrade(outline) as Weak<dyn Any>,
        ),
        _ => (
            GeometryIdentity::Geometry(Arc::as_ptr(&element.geometry) as usize),
            Arc::downgrade(&element.geometry) as Weak<dyn Any>,
        ),
    };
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
    let key = digest(
        &match (element.geometry.as_ref(), box_corners) {
            (Geometry::Text { outline, .. }, _) => serde_json::to_vec(outline.as_ref()),
            (_, Some(corners)) => {
                serde_json::to_vec(&("Box", box_layout, corners.radius().to_bits()))
            }
            (geometry, None) => serde_json::to_vec(geometry),
        }
        .map_err(|error| error.to_string())?,
    );
    let prepared = if let Some(path) = renderer.geometry_cache.get(&key) {
        renderer.geometry_cache_hits += 1;
        path
    } else {
        let geometry = match element.geometry.as_ref() {
            Geometry::Circle { radius } => {
                let r = f32_frac(*radius)?.max(0.);
                PreparedPath::analytic(rect([-r, -r, r, r]), Analytic::Circle(r))
            }
            Geometry::Box { .. } => PreparedPath::analytic(
                rect(ebi_core::scrolling::viewport(element)?.map(|v| v as f32)),
                Analytic::Box(box_corners.expect("prepared Box corners")),
            ),
            Geometry::Path {
                start,
                segments,
                closed,
                ..
            } => PreparedPath::new(math::path::build(*start, segments, *closed)?),
            Geometry::Line { end, .. } => PreparedPath::new(points([[0., 0.], end.values], false)),
            Geometry::Polyline { points: v, .. } => {
                PreparedPath::new(points(v.iter().map(|p| p.values), false))
            }
            Geometry::Polygon { points: v } => {
                PreparedPath::new(points(v.iter().map(|p| p.values), true))
            }
            Geometry::Text { outline, .. } | Geometry::Outline { outline, .. } => {
                PreparedPath::new(ika::draw::outline(outline))
            }
            Geometry::Code { .. } | Geometry::Media { .. } => {
                unreachable!("groups handled before geometry preparation")
            }
        };
        let prepared =
            Rc::new(geometry.map_err(|error| format!("geometry '{}': {error}", element.id))?);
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

pub(crate) use ebi_core::math::path::box_corners;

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

const MAX_CACHED_OUTLINE_BYTES: usize = 4 * 1024 * 1024;

fn fill_scale_bucket(scale: f32) -> (i32, f32) {
    let bucket = ((scale * 1.05).log2() * 4.0).ceil() as i32;
    (bucket, (bucket as f32 * 0.25).exp2().max(scale))
}

#[derive(Clone, Copy, PartialEq)]
struct StrokeKey {
    bucket: i32,
    width: u32,
    start_cap: LineCap,
    end_cap: LineCap,
    join: LineJoin,
    miter_limit: u32,
}

#[derive(Clone, Copy)]
enum Analytic {
    Box(Corners),
    Circle(f32),
}

pub(crate) struct PreparedPath {
    analytic: Option<Analytic>,
    path: OnceCell<Path>,
    pub(crate) bounds: Rect,
    points: usize,
    fill: RefCell<Option<(i32, ika::gpu::canvas::PreparedFill)>>,
    stroke: RefCell<Option<(StrokeKey, ika::gpu::canvas::PreparedFill)>>,
}

impl PreparedPath {
    fn analytic(bounds: Rect, shape: Analytic) -> Result<Self, String> {
        if !bounds.min.is_finite() || !bounds.max.is_finite() {
            return Err("shape exceeds the renderer's numeric range".into());
        }
        Ok(Self {
            analytic: Some(shape),
            path: OnceCell::new(),
            bounds,
            points: 0,
            fill: RefCell::new(None),
            stroke: RefCell::new(None),
        })
    }

    pub(crate) fn corners(&self) -> Option<Corners> {
        self.analytic.map(|shape| match shape {
            Analytic::Box(corners) => corners,
            Analytic::Circle(radius) => Corners::Round(radius),
        })
    }

    // Partial reveals and bevel joins need a contour. Full boxes and disks don't.
    pub(crate) fn path(&self) -> &Path {
        self.path
            .get_or_init(|| match self.analytic.expect("missing path geometry") {
                Analytic::Box(corners) => box_path(self.bounds, corners),
                Analytic::Circle(radius) => {
                    ika::draw::circular_arc(point(0., 0.), radius, 0., std::f32::consts::TAU)
                }
            })
    }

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
            analytic: None,
            path: path.into(),
            bounds,
            points,
            fill: RefCell::new(None),
            stroke: RefCell::new(None),
        })
    }

    pub(crate) fn prepared_fill(
        &self,
        scale: f32,
    ) -> Result<ika::gpu::canvas::PreparedFill, String> {
        if !scale.is_finite() || scale <= 0. {
            return ika::gpu::canvas::PreparedFill::new(
                self.path(),
                ika::draw::FillRule::NonZero,
                scale,
            );
        }
        let (bucket, bucket_scale) = fill_scale_bucket(scale);
        if let Some((cached, fill)) = self.fill.borrow().as_ref()
            && *cached == bucket
        {
            return Ok(fill.clone());
        }
        let fill = ika::gpu::canvas::PreparedFill::new(
            self.path(),
            ika::draw::FillRule::NonZero,
            bucket_scale,
        )?;
        if fill.retained_bytes() <= MAX_CACHED_OUTLINE_BYTES {
            *self.fill.borrow_mut() = Some((bucket, fill.clone()));
        }
        Ok(fill)
    }

    pub(crate) fn prepared_stroke(
        &self,
        stroke: StrokeOptions,
        scale: f32,
    ) -> Result<ika::gpu::canvas::PreparedFill, String> {
        if !scale.is_finite() || scale <= 0. {
            return ika::gpu::canvas::PreparedFill::stroke(self.path(), stroke, scale);
        }
        let (bucket, bucket_scale) = fill_scale_bucket(scale);
        let key = StrokeKey {
            bucket,
            width: stroke.line_width.to_bits(),
            start_cap: stroke.start_cap,
            end_cap: stroke.end_cap,
            join: stroke.line_join,
            miter_limit: stroke.miter_limit.to_bits(),
        };
        if let Some((cached, fill)) = self.stroke.borrow().as_ref()
            && *cached == key
        {
            return Ok(fill.clone());
        }
        let fill = ika::gpu::canvas::PreparedFill::stroke(self.path(), stroke, bucket_scale)?;
        if fill.retained_bytes() <= MAX_CACHED_OUTLINE_BYTES {
            *self.stroke.borrow_mut() = Some((key, fill.clone()));
        }
        Ok(fill)
    }

    fn approximate_bytes_used(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.points * std::mem::size_of::<Point>()
            + self
                .fill
                .borrow()
                .as_ref()
                .map_or(0, |(_, fill)| fill.retained_bytes())
            + self
                .stroke
                .borrow()
                .as_ref()
                .map_or(0, |(_, fill)| fill.retained_bytes())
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

    pub(crate) fn partial(&self, start: f32, progress: f32) -> Option<Path> {
        if start <= 0. && progress >= 1. {
            return None;
        }
        let mut remaining = self.length * progress;
        let mut skip = self.length * start;
        let trimmed = skip > 0.;
        let mut path = Path::builder();
        for &(event, length) in &self.events {
            // A nonzero start is only available on single-contour Path strokes.
            // Handle a closing edge like any other line when the tail is trimmed.
            let event = if trimmed {
                let (from, to) = match event {
                    PathEvent::Line { from, to }
                    | PathEvent::End {
                        last: from,
                        first: to,
                        close: true,
                    } => (from, to),
                    _ => continue,
                };
                if skip > length {
                    skip -= length;
                    remaining -= length;
                    continue;
                }
                if skip > 0. {
                    path.begin(from.lerp(to, skip / length));
                    skip = 0.;
                }
                PathEvent::Line { from, to }
            } else {
                event
            };
            match event {
                PathEvent::Begin { at } => {
                    path.begin(at);
                }
                PathEvent::Line { from, to }
                | PathEvent::End {
                    last: from,
                    first: to,
                    ..
                } if length > remaining => {
                    path.line_to(from.lerp(to, remaining / length));
                    path.end(false);
                    return Some(path.build());
                }
                PathEvent::Line { to, .. } => {
                    path.line_to(to);
                }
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
        if trimmed && skip == 0. {
            path.end(false);
        }
        Some(path.build())
    }
}
