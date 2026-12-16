use panko_geometry::{ResolvedTransform2D, Transform2D};
use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, DragPreview, DragProvider, Modifiers, PointerDrag, PointerInput, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditSink, PreviewProvider, PreviewTarget, Rect,
    Resizable, TransformHandle,
    math::{angle_delta_degrees, inverse_point, resize_scale, uniform_factor},
    target_mut,
};
use shrimply_property_model::timeline_value::*;

#[cfg(feature = "preview")]
use super::preview;

type AnimatedTransform2D = Transform2D<TimelineValue<panko::Vec2>, TimelineValue<f32>>;

/// A complete, animated 2D transform applied after the visual source's transform.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransformModifier {
    pub transform: AnimatedTransform2D,
}

impl Default for TransformModifier {
    fn default() -> Self {
        Self {
            transform: AnimatedTransform2D::from_resolved(ResolvedTransform2D::IDENTITY),
        }
    }
}

impl TransformModifier {
    pub fn centered_at(center: panko::Vec2) -> Self {
        Self {
            transform: AnimatedTransform2D::from_resolved(ResolvedTransform2D {
                position: center,
                anchor: center,
                ..ResolvedTransform2D::IDENTITY
            }),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    TransformModifier,
    "Transform",
    fields: [transform],
);

#[cfg(feature = "preview")]
struct TransformPreview {
    screen_map: panko::Mat3,
    size: panko::Vec2,
    resolved: ResolvedTransform2D,
    editable: [bool; 4],
}

#[cfg(feature = "preview")]
impl TransformModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        let (screen_map, size) = preview::screen_map(target, builder)?;
        Some(Box::new(DragProvider::new(
            target,
            TransformPreview {
                screen_map,
                size,
                resolved: builder.resolve_transform(&self.transform),
                editable: [
                    preview::editable(&self.transform.position),
                    preview::editable(&self.transform.anchor),
                    preview::editable(&self.transform.scale),
                    preview::editable(&self.transform.rotation_degrees),
                ],
            },
        )))
    }
}

#[cfg(feature = "preview")]
impl TransformPreview {
    fn bounds(&self) -> Rect {
        Rect::from_min_size(panko::Vec2::ZERO, self.size)
    }

    fn rotation_points(&self, visible_rect: Rect) -> (panko::Vec2, panko::Vec2) {
        preview::rotation_handle_segment(self.screen_map, self.bounds(), visible_rect)
    }
}

#[cfg(feature = "preview")]
impl DragPreview for TransformPreview {
    type Target = TransformModifier;
    type Drag = (TransformHandle, ResolvedTransform2D);

    fn draw(
        &mut self,
        painter: &PreviewCanvas,
        context: &dyn PreviewContext,
        _drag: Option<&Self::Drag>,
    ) {
        let color = preview::selection_color();
        let bounds = self.bounds();
        let (stem, rotation) = self.rotation_points(context.viewport().surface_rect);
        preview::draw_rect(painter, self.screen_map, bounds, color);
        preview::draw_line(painter, stem, rotation, color);
        preview::draw_bounds_handles(painter, self.screen_map, bounds, color);
        preview::draw_rotation_handle(painter, rotation);
        preview::draw_anchor(
            painter,
            context
                .viewport()
                .canvas_point_to_screen(self.resolved.position),
        );
    }

    fn hit(
        &self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> Option<(Self::Drag, Cursor)> {
        let point = input.sample.position;
        let visible_rect = context.viewport().surface_rect;
        let bounds = self.bounds();
        let kind = if self.editable[0]
            && self.editable[1]
            && preview::hit(
                point,
                context
                    .viewport()
                    .canvas_point_to_screen(self.resolved.position),
            ) {
            TransformHandle::Anchor
        } else if self.editable[3] && preview::hit(point, self.rotation_points(visible_rect).1) {
            TransformHandle::Rotate
        } else if self.editable[0]
            && self.editable[2]
            && let Some(handle) = Resizable::new(self.screen_map, bounds).hit(point)
        {
            TransformHandle::Resize(handle)
        } else {
            let local = inverse_point(self.screen_map, point)?;
            if self.editable[0] && bounds.contains(local) {
                TransformHandle::Move
            } else {
                return None;
            }
        };
        let cursor = match kind {
            TransformHandle::Resize(handle) => preview::resize_cursor(handle),
            TransformHandle::Rotate => Cursor::Grab,
            TransformHandle::Anchor | TransformHandle::Move => Cursor::Move,
        };
        Some(((kind, self.resolved), cursor))
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let time = edits.keyframe_time();
        let modifier = target_mut::<Self::Target>(edits, target);
        let viewport = context.viewport();
        let parent = viewport.screen_point_to_canvas(drag.position);
        let origin = viewport.screen_point_to_canvas(drag.origin);
        let (kind, start) = drag.state;
        let mut resolved = start;
        let changed = match kind {
            TransformHandle::Move => {
                resolved.position = start.position + parent - origin;
                preview::set_vec2(&mut modifier.transform.position, time, resolved.position)
            }
            TransformHandle::Anchor => {
                let Some(inverse) = panko_geometry::try_inverse(start.matrix()) else {
                    return false;
                };
                resolved.position = parent;
                resolved.anchor = start.anchor + inverse.transform_vector2(parent - start.position);
                preview::set_vec2(&mut modifier.transform.position, time, parent)
                    | preview::set_vec2(&mut modifier.transform.anchor, time, resolved.anchor)
            }
            TransformHandle::Rotate => {
                resolved.rotation_degrees =
                    start.rotation_degrees + angle_delta_degrees(start.position, origin, parent);
                preview::set_scalar(
                    &mut modifier.transform.rotation_degrees,
                    time,
                    resolved.rotation_degrees,
                )
            }
            TransformHandle::Resize(handle) => {
                let bounds = Rect::from_min_size(panko::Vec2::ZERO, self.size);
                let handle_local = preview::handle_point(handle, bounds);
                let fixed_local = preview::handle_point(handle.opposite(), bounds);
                let centered = modifiers.alt;
                let (base_local, base_parent) = if centered {
                    (start.anchor, start.position)
                } else {
                    (fixed_local, start.matrix().transform_point2(fixed_local))
                };
                let (x, y) = handle.axes();
                let axes = panko::Vec2::new(f32::from(x), f32::from(y));
                let mut scale =
                    resize_scale(start, axes, handle_local - base_local, parent - base_parent);
                if modifiers.shift {
                    scale = start.scale * uniform_factor(start.scale, scale, axes);
                }
                let position = if centered {
                    start.position
                } else {
                    base_parent
                        - ResolvedTransform2D { scale, ..start }
                            .matrix()
                            .transform_vector2(fixed_local - start.anchor)
                };
                resolved.position = position;
                resolved.scale = scale;
                (position != self.resolved.position
                    && preview::set_vec2(&mut modifier.transform.position, time, position))
                    | (scale != self.resolved.scale
                        && preview::set_vec2(&mut modifier.transform.scale, time, scale))
            }
        };
        if changed {
            self.resolved = resolved;
        }
        changed
    }
}
