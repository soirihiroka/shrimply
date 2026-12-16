use panko::{Mat3, Vec2};
use shrimply_preview_provider_nori::{
    Cursor, DragPreview, DragProvider, Modifiers, Paint, PointerDrag, PointerInput, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditSink, PreviewFacetKey, PreviewItemGeometry,
    PreviewProvider, PreviewTarget, Rect, Stroke, draw_anchor, draw_control_line,
    draw_control_polyline, draw_keypoints, draw_rotation_handle, hit_keypoint,
    rotation_handle_segment, selection_color, target_mut,
};

use super::super::{AlphaMaskShape, VisualAlphaMask};
use super::{UNIT_SQUARE_CORNERS, angle_delta_degrees, editable, screen_map, set_value};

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
        Box::new(DragProvider::new(
            target,
            AlphaMaskHandler {
                geometry,
                shape: mask.shape,
                center: builder.resolve(&mask.center),
                size: builder.resolve(&mask.size).max(Vec2::ZERO),
                rotation_degrees: builder.resolve(&mask.rotation_degrees),
                center_editable: editable(&mask.center),
                size_editable: editable(&mask.size),
                rotation_editable: editable(&mask.rotation_degrees),
                vertices: mask.vertices.clone(),
            },
        )) as Box<dyn PreviewProvider>
    })
}

#[derive(Clone, Copy)]
enum DragKind {
    Center(Vec2),
    Size(usize, Vec2),
    Rotation(f32),
}

struct AlphaMaskHandler {
    geometry: PreviewItemGeometry,
    shape: AlphaMaskShape,
    center: Vec2,
    size: Vec2,
    rotation_degrees: f32,
    center_editable: bool,
    size_editable: bool,
    rotation_editable: bool,
    vertices: Vec<Vec2>,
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

    fn corners(&self, context: &dyn PreviewContext) -> [Vec2; 4] {
        let map = self.map(context);
        UNIT_SQUARE_CORNERS.map(|point| map.transform_point2(point))
    }

    fn rotation_segment(&self, context: &dyn PreviewContext) -> (Vec2, Vec2) {
        rotation_handle_segment(
            self.map(context),
            UNIT_MASK_BOUNDS,
            context.viewport().surface_rect,
        )
    }
}

impl DragPreview for AlphaMaskHandler {
    type Target = VisualAlphaMask;
    type Drag = DragKind;

    fn hit(&self, input: PointerInput, context: &dyn PreviewContext) -> Option<(DragKind, Cursor)> {
        let point = input.sample.position;
        if self.center_editable
            && hit_keypoint(point, self.map(context).transform_point2(Vec2::ZERO))
        {
            return Some((DragKind::Center(self.center), Cursor::Move));
        }
        if self.rotation_editable && hit_keypoint(point, self.rotation_segment(context).1) {
            return Some((DragKind::Rotation(self.rotation_degrees), Cursor::Grab));
        }
        if !self.size_editable {
            return None;
        }
        self.corners(context)
            .into_iter()
            .enumerate()
            .find(|(_, corner)| hit_keypoint(point, *corner))
            .map(|(index, _)| (DragKind::Size(index, self.size), Cursor::ResizeDiagonalDown))
    }

    fn draw(
        &mut self,
        painter: &PreviewCanvas,
        context: &dyn PreviewContext,
        _drag: Option<&Self::Drag>,
    ) {
        let color = selection_color();
        let map = self.map(context);
        let center = map.transform_point2(Vec2::ZERO);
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
                    .map(|p| map.transform_point2(*p))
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

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let item_map = screen_map(self.geometry, context);
        let Some(inv) = panko_geometry::try_inverse(item_map) else {
            return false;
        };
        let delta = inv.transform_vector2(drag.delta()) / self.geometry.source_size.max(Vec2::ONE);
        let time = edits.keyframe_time();
        let mask = target_mut::<Self::Target>(edits, target);
        match drag.state {
            DragKind::Center(start) => {
                self.center = start + delta;
                set_value(&mut mask.center, time, self.center)
            }
            DragKind::Size(index, start) => {
                self.size = (start + delta * UNIT_SQUARE_CORNERS[index] * 4.0).max(Vec2::ZERO);
                set_value(&mut mask.size, time, self.size)
            }
            DragKind::Rotation(start) => {
                let center = item_map.transform_point2(self.geometry.source_size * self.center);
                self.rotation_degrees =
                    start + angle_delta_degrees(center, drag.origin, drag.position);
                set_value(&mut mask.rotation_degrees, time, self.rotation_degrees)
            }
        }
    }
}
