use panko::{Mat3, Vec2};
use shrimply_preview_provider_nori::{
    Cursor, Modifiers, Paint, PointerButton, PointerEvent, PreviewBuilder, PreviewCanvas,
    PreviewContext, PreviewEditSink, PreviewFacetKey, PreviewItemGeometry, PreviewProvider,
    PreviewResponse, PreviewTarget, Rect, Stroke, draw_anchor, draw_control_line,
    draw_control_polyline, draw_keypoints, draw_rotation_handle, hit_keypoint,
    rotation_handle_segment, selection_color,
};

use super::super::{AlphaMaskShape, VisualAlphaMask};
use super::{
    DragPreview, dispatch_pointer, edit_outcome, editable, invert_mat3, screen_map, set_scalar,
    set_vec2, target_mut,
};

pub const COMPOSITING_FACET: PreviewFacetKey =
    PreviewFacetKey::new("visual-item.compositing-alpha-mask");
pub const MODIFIER_FACET: PreviewFacetKey = PreviewFacetKey::new("modifier.alpha-mask");

const UNIT_MASK_BOUNDS: Rect = Rect {
    min: Vec2::new(-0.5, -0.5),
    max: Vec2::new(0.5, 0.5),
};

pub fn provider(
    mask: &VisualAlphaMask,
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    builder: &impl PreviewBuilder,
) -> Option<Box<dyn PreviewProvider>> {
    mask.enabled.then(|| {
        Box::new(AlphaMaskHandler {
            target,
            snapshot: mask.clone(),
            geometry,
            shape: mask.shape,
            center: builder.resolve(&mask.center),
            size: builder.resolve(&mask.size).max(Vec2::ZERO),
            rotation_degrees: builder.resolve(&mask.rotation_degrees),
            center_editable: editable(&mask.center),
            size_editable: editable(&mask.size),
            rotation_editable: editable(&mask.rotation_degrees),
            vertices: mask.vertices.clone(),
            drag: None,
        }) as Box<dyn PreviewProvider>
    })
}

#[derive(Clone, Copy)]
enum DragKind {
    Center,
    Size(usize),
    Rotation,
}

#[derive(Clone, Copy)]
struct DragState {
    kind: DragKind,
    start_pointer: Vec2,
    center: Vec2,
    size: Vec2,
    rotation_degrees: f32,
    changed: bool,
}

struct AlphaMaskHandler {
    target: PreviewTarget,
    snapshot: VisualAlphaMask,
    geometry: PreviewItemGeometry,
    shape: AlphaMaskShape,
    center: Vec2,
    size: Vec2,
    rotation_degrees: f32,
    center_editable: bool,
    size_editable: bool,
    rotation_editable: bool,
    vertices: Vec<Vec2>,
    drag: Option<DragState>,
}

impl AlphaMaskHandler {
    fn map(&self, context: &dyn PreviewContext) -> Mat3 {
        screen_map(self.geometry, context)
            * Mat3::from_scale_angle_translation(
                self.geometry.source_size * self.size,
                self.rotation_degrees.to_radians(),
                self.geometry.source_size * self.center,
            )
    }

    fn center_screen(&self, context: &dyn PreviewContext) -> Vec2 {
        self.map(context).transform_point2(Vec2::ZERO)
    }

    fn corners(&self, context: &dyn PreviewContext) -> [Vec2; 4] {
        let map = self.map(context);
        [
            Vec2::new(-0.5, -0.5),
            Vec2::new(0.5, -0.5),
            Vec2::new(0.5, 0.5),
            Vec2::new(-0.5, 0.5),
        ]
        .map(|point| map.transform_point2(point))
    }

    fn rotation_segment(&self, context: &dyn PreviewContext) -> (Vec2, Vec2) {
        rotation_handle_segment(
            self.map(context),
            UNIT_MASK_BOUNDS,
            context.viewport().surface_rect,
        )
    }

    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> Option<(DragKind, Cursor)> {
        if self.center_editable && hit_keypoint(point, self.center_screen(context)) {
            return Some((DragKind::Center, Cursor::Move));
        }
        if self.rotation_editable && hit_keypoint(point, self.rotation_segment(context).1) {
            return Some((DragKind::Rotation, Cursor::Grab));
        }
        if !self.size_editable {
            return None;
        }
        self.corners(context)
            .into_iter()
            .enumerate()
            .find(|(_, corner)| hit_keypoint(point, *corner))
            .map(|(index, _)| (DragKind::Size(index), Cursor::ResizeDiagonalDown))
    }
}

impl DragPreview for AlphaMaskHandler {
    fn hover(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
    ) -> (Option<Cursor>, bool) {
        (self.hit(point, context).map(|(_, cursor)| cursor), false)
    }

    fn leave(&mut self) -> Option<PreviewResponse> {
        None
    }

    fn begin(
        &mut self,
        point: Vec2,
        _button: PointerButton,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        _edits: &mut dyn PreviewEditSink,
    ) -> Option<(Cursor, bool)> {
        let (kind, cursor) = self.hit(point, context)?;
        self.drag = Some(DragState {
            kind,
            start_pointer: point,
            center: self.center,
            size: self.size,
            rotation_degrees: self.rotation_degrees,
            changed: false,
        });
        Some((cursor, false))
    }

    fn drag(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let Some(drag) = self.drag else { return false };
        let item_map = screen_map(self.geometry, context);
        let Some(inv) = invert_mat3(item_map) else {
            return false;
        };
        let source_size = self.geometry.source_size.max(Vec2::ONE);
        let local_start = inv.transform_point2(drag.start_pointer) / source_size;
        let local = inv.transform_point2(point) / source_size;
        let (mut center, mut size, mut rotation) = (drag.center, drag.size, drag.rotation_degrees);
        match drag.kind {
            DragKind::Center => center += local - local_start,
            DragKind::Size(index) => {
                let axes = match index {
                    0 => Vec2::new(-1.0, -1.0),
                    1 => Vec2::new(1.0, -1.0),
                    2 => Vec2::ONE,
                    _ => Vec2::new(-1.0, 1.0),
                };
                size = (drag.size + (local - local_start) * axes * 2.0).max(Vec2::ZERO);
            }
            DragKind::Rotation => {
                let center_screen =
                    item_map.transform_point2(self.geometry.source_size * drag.center);
                let start_angle = (drag.start_pointer - center_screen)
                    .y
                    .atan2((drag.start_pointer - center_screen).x);
                let angle = (point - center_screen).y.atan2((point - center_screen).x);
                rotation += (angle - start_angle).to_degrees();
            }
        }
        let time = edits.keyframe_time();
        let mask = target_mut::<VisualAlphaMask>(edits, self.target);
        let changed = set_vec2(&mut mask.center, time, center)
            | set_vec2(&mut mask.size, time, size)
            | set_scalar(&mut mask.rotation_degrees, time, rotation);
        if changed {
            self.center = center;
            self.size = size;
            self.rotation_degrees = rotation;
            if let Some(drag) = &mut self.drag {
                drag.changed = true;
            }
        }
        changed
    }

    fn end(&mut self, _point: Vec2, _context: &dyn PreviewContext) -> PreviewResponse {
        PreviewResponse::edited(edit_outcome(
            self.drag.take().is_some_and(|drag| drag.changed),
            true,
        ))
    }

    fn cancel(&mut self, edits: &mut dyn PreviewEditSink) -> PreviewResponse {
        let changed = self.drag.take().is_some_and(|drag| drag.changed);
        if changed {
            *target_mut::<VisualAlphaMask>(edits, self.target) = self.snapshot.clone();
        }
        PreviewResponse::edited(edit_outcome(changed, false))
    }
}

impl PreviewProvider for AlphaMaskHandler {
    fn on_draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let color = selection_color();
        let map = self.map(context);
        let center = self.center_screen(context);
        let rotation = self
            .rotation_editable
            .then(|| self.rotation_segment(context));
        if let Some((top, knob)) = rotation {
            draw_control_line(painter, top, knob, color);
        }
        if self.shape == AlphaMaskShape::Ellipse {
            let radius = center.distance(map.transform_point2(Vec2::new(0.5, 0.0)));
            shrimply_preview_provider_nori::drawing::circle(
                painter,
                center,
                radius,
                Paint::stroke(Stroke::new(
                    color,
                    shrimply_preview_provider_nori::CONTROL_LINE_WIDTH,
                )),
            );
        } else {
            let points = if self.shape == AlphaMaskShape::Polygon {
                self.vertices
                    .iter()
                    .map(|point| map.transform_point2(*point))
                    .collect()
            } else {
                self.corners(context).to_vec()
            };
            draw_control_polyline(painter, &points, true, color);
        }
        if self.size_editable {
            draw_keypoints(painter, &self.corners(context), color);
        }
        if let Some((_, knob)) = rotation {
            draw_rotation_handle(painter, knob);
        }
        if self.center_editable {
            draw_anchor(painter, center);
        }
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        dispatch_pointer(self, event, context, edits)
    }
}
