mod math;
mod preview;
pub mod toolbar;

use panko::{Mat3, Vec2};
use shrimply_paint_geometry::PreparedGeometry;
use shrimply_paint_model::{PaintDrawing, PaintFill, PaintPoint, PaintStroke};
use uuid::Uuid;

pub use preview::{
    DEFAULT_PAINT_ERASER_SCALE, PAINT_PREVIEW_FACET, PAINT_PREVIEW_STATE, PaintOnionFrame,
    PaintPointSelection, PaintPreviewMode, PaintPreviewRender, PaintPreviewState,
    ResolvedShakyPath, preview_provider, resolve_onion_frame,
};
pub use shrimply_paint_geometry::ResolvedPathOffset;

use PaintPointSelection as Sel;

/// Return the modified stroke so a live preview can consume only the new points.
pub(crate) fn append_points<'a>(
    drawing: &'a mut PaintDrawing,
    revision: &mut u64,
    active_stroke: Option<Uuid>,
    samples: impl Iterator<Item = PaintPoint>,
    width_scale: f32,
    color_index: usize,
) -> Option<&'a PaintStroke> {
    let mut samples = samples
        .filter(|p| p.position.is_finite())
        .map(|mut p| {
            p.pressure = p
                .pressure
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, 1.0));
            p
        })
        .peekable();
    samples.peek()?;
    let stroke = if let Some(id) = active_stroke {
        let s = drawing
            .strokes
            .iter_mut()
            .rev()
            .find(|s| s.id == id)
            .expect("active paint stroke is missing");
        if !append_distinct(&mut s.points, samples) {
            return None;
        }
        s
    } else {
        if !width_scale.is_finite() || width_scale < 0.0 {
            return None;
        }
        let mut points = Vec::new();
        append_distinct(&mut points, samples);
        drawing
            .strokes
            .push(PaintStroke::new(points, width_scale, color_index));
        drawing.strokes.last_mut().unwrap()
    };
    bump_revision(revision);
    Some(stroke)
}

/// Erases every raw centerline interval covered by a swept circular eraser.
pub(crate) fn erase_sweep(
    drawing: &mut PaintDrawing,
    revision: &mut u64,
    start: Vec2,
    end: Vec2,
    radius: f32,
) -> bool {
    if !start.is_finite() || !end.is_finite() || !radius.is_finite() || radius < 0.0 {
        return false;
    }
    let (mut changed, mut polyline) = (false, Vec::new());
    let mut strokes = Vec::with_capacity(drawing.strokes.len());
    for stroke in std::mem::take(&mut drawing.strokes) {
        let Some(frags) = math::erase_fragments(&stroke.points, start, end, radius, &mut polyline)
        else {
            strokes.push(stroke);
            continue;
        };
        changed = true;
        for (i, points) in frags.into_iter().enumerate() {
            strokes.push(PaintStroke {
                id: if i == 0 { stroke.id } else { Uuid::new_v4() },
                correspondence_id: stroke.correspondence_id,
                width_scale: stroke.width_scale,
                color_index: stroke.color_index,
                points,
            });
        }
    }
    drawing.strokes = strokes;
    if changed {
        bump_revision(revision);
    }
    changed
}

pub(crate) fn point_mut(drawing: &mut PaintDrawing, sel: Sel) -> Option<&mut Vec2> {
    match sel {
        Sel::Stroke {
            stroke_id,
            sample_index,
        } => Some(
            &mut drawing
                .strokes
                .iter_mut()
                .find(|s| s.id == stroke_id)?
                .points
                .get_mut(sample_index)?
                .position,
        ),
        Sel::Fill {
            fill_id,
            boundary_index,
            point_index,
        } => drawing
            .fills
            .iter_mut()
            .find(|f| f.id == fill_id)?
            .loops
            .get_mut(boundary_index)?
            .get_mut(point_index),
    }
}

/// Moves multiple stroke samples and captured fill vertices as one mutation batch.
pub(crate) fn move_samples(
    drawing: &mut PaintDrawing,
    revision: &mut u64,
    points: &[(Sel, Vec2)],
    delta: Vec2,
) -> bool {
    if !delta.is_finite() {
        return false;
    }
    let mut changed = false;
    for &(sel, base) in points {
        let target = base + delta;
        if target.is_finite()
            && let Some(pos) = point_mut(drawing, sel)
            && *pos != target
        {
            *pos = target;
            changed = true;
        }
    }
    if changed {
        bump_revision(revision);
    }
    changed
}

/// Removes multiple stroke samples and captured fill vertices as one mutation batch.
pub(crate) fn remove_samples(
    drawing: &mut PaintDrawing,
    revision: &mut u64,
    selected: &[Sel],
) -> bool {
    if selected.is_empty() {
        return false;
    }
    let (mut changed, mut indices) = (false, Vec::new());
    for s in &mut drawing.strokes {
        changed |= remove_indices(
            &mut s.points,
            &mut indices,
            selected.iter().filter_map(|&sel| match sel {
                Sel::Stroke {
                    stroke_id,
                    sample_index,
                } if stroke_id == s.id => Some(sample_index),
                _ => None,
            }),
        );
    }
    drawing.strokes.retain(|s| !s.points.is_empty());
    for f in &mut drawing.fills {
        for (bi, b) in f.loops.iter_mut().enumerate() {
            changed |= remove_indices(
                b,
                &mut indices,
                selected.iter().filter_map(|&sel| match sel {
                    Sel::Fill {
                        fill_id,
                        boundary_index,
                        point_index,
                    } if fill_id == f.id && boundary_index == bi => Some(point_index),
                    _ => None,
                }),
            );
        }
        f.loops.retain(|b| b.len() >= 3);
    }
    drawing.fills.retain(|f| {
        !f.loops.is_empty()
            || !selected
                .iter()
                .any(|sel| matches!(*sel, Sel::Fill { fill_id, .. } if fill_id == f.id))
    });
    if changed {
        bump_revision(revision);
    }
    changed
}

fn remove_indices<T>(
    items: &mut Vec<T>,
    buf: &mut Vec<usize>,
    iter: impl Iterator<Item = usize>,
) -> bool {
    buf.clear();
    buf.extend(iter);
    if buf.is_empty() {
        return false;
    }
    buf.sort_unstable();
    buf.dedup();
    let (before, mut cur, mut i) = (items.len(), 0, 0);
    items.retain(|_| {
        let rm = buf.get(cur) == Some(&i);
        cur += usize::from(rm);
        i += 1;
        !rm
    });
    items.len() != before
}

/// Removes complete fills and strokes in one mutation batch.
pub(crate) fn erase_objects(
    drawing: &mut PaintDrawing,
    revision: &mut u64,
    stroke_ids: &[Uuid],
    fill_ids: &[Uuid],
) -> bool {
    let before = (drawing.fills.len(), drawing.strokes.len());
    drawing.fills.retain(|f| !fill_ids.contains(&f.id));
    drawing.strokes.retain(|s| !stroke_ids.contains(&s.id));
    let changed = (drawing.fills.len(), drawing.strokes.len()) != before;
    if changed {
        bump_revision(revision);
    }
    changed
}

/// Captures the prepared face containing `raw_seed`, or removes a captured fill
/// under that point.
pub(crate) fn toggle_fill(
    drawing: &mut PaintDrawing,
    revision: &mut u64,
    geometry: &PreparedGeometry,
    raw_seed: Vec2,
    stroke_transform: Mat3,
    color_index: usize,
) -> bool {
    assert_eq!(
        geometry.key.centerlines.revision, *revision,
        "prepared paint geometry is stale"
    );
    if !raw_seed.is_finite() {
        return false;
    }
    let prepared_seed = stroke_transform.transform_point2(raw_seed);
    let represented: Vec<_> = geometry
        .fills
        .iter()
        .filter(|f| shrimply_paint_geometry::point_in_even_odd_loops(prepared_seed, &f.loops))
        .map(|f| f.fill_id)
        .collect();
    if represented.is_empty() {
        let Some(face) = geometry.topology.face_at(prepared_seed) else {
            return false;
        };
        let inv = stroke_transform.inverse();
        if !inv.is_finite() {
            return false;
        }
        let loops = face
            .loops()
            .iter()
            .map(|b| b.iter().map(|p| inv.transform_point2(*p)).collect())
            .collect();
        drawing
            .fills
            .push(PaintFill::new(raw_seed, loops, color_index));
    } else {
        drawing.fills.retain(|f| !represented.contains(&f.id));
    }
    bump_revision(revision);
    true
}

fn append_distinct(
    points: &mut Vec<PaintPoint>,
    samples: impl Iterator<Item = PaintPoint>,
) -> bool {
    let before = points.len();
    for s in samples {
        if points.last().is_none_or(|prev| *prev != s) {
            points.push(s);
        }
    }
    points.len() != before
}

pub(crate) fn bump_revision(revision: &mut u64) {
    *revision = revision.checked_add(1).expect("paint revision overflow");
}
