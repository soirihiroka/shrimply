use panko_geometry::{ResolvedTransform2D, Transform2D};
use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, Modifiers, PointerInput, PreviewBuilder, PreviewCanvas, PreviewContext,
    PreviewProvider, PreviewTarget, Rect,
};
use shrimply_property_model::timeline_value::*;

#[cfg(feature = "preview")]
use super::preview::{self, DragController, Handle};

type AnimatedTransform2D = Transform2D<TimelineValue<panko::Vec2>, TimelineValue<f32>>;

/// A complete, animated 2D transform applied after the visual source's transform.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransformModifier {
    transform: AnimatedTransform2D,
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

    pub fn position(&self) -> &TimelineValue<panko::Vec2> {
        &self.transform.position
    }

    pub fn anchor(&self) -> &TimelineValue<panko::Vec2> {
        &self.transform.anchor
    }

    pub fn scale(&self) -> &TimelineValue<panko::Vec2> {
        &self.transform.scale
    }

    pub fn shear(&self) -> &TimelineValue<panko::Vec2> {
        &self.transform.shear
    }

    pub fn rotation_degrees(&self) -> &TimelineValue<f32> {
        &self.transform.rotation_degrees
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
    canvas_to_screen: panko::Mat3,
    size: panko::Vec2,
    resolved: ResolvedTransform2D,
    editable: [bool; 4],
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum TransformDragKind {
    Move,
    Anchor,
    Rotate,
    Resize(Handle),
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
struct TransformDrag {
    kind: TransformDragKind,
    start: ResolvedTransform2D,
    start_pointer_parent: panko::Vec2,
}

#[cfg(feature = "preview")]
impl TransformModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        if !preview::is_target(target) {
            return None;
        }
        let (screen_map, size) = preview::screen_map(target, builder)?;
        preview::drag_preview(
            self,
            target,
            TransformPreview {
                screen_map,
                canvas_to_screen: builder.viewport().canvas_to_screen,
                size,
                resolved: ResolvedTransform2D {
                    position: builder.resolve(&self.transform.position),
                    anchor: builder.resolve(&self.transform.anchor),
                    scale: builder.resolve(&self.transform.scale),
                    shear: builder.resolve(&self.transform.shear),
                    rotation_degrees: builder.resolve(&self.transform.rotation_degrees),
                },
                editable: [
                    preview::editable(&self.transform.position),
                    preview::editable(&self.transform.anchor),
                    preview::editable(&self.transform.scale),
                    preview::editable(&self.transform.rotation_degrees),
                ],
            },
        )
    }
}

#[cfg(feature = "preview")]
impl TransformPreview {
    fn bounds(&self) -> Rect {
        Rect::from_min_size(panko::Vec2::ZERO, self.size)
    }

    fn anchor_screen(&self) -> panko::Vec2 {
        self.canvas_to_screen
            .transform_point2(self.resolved.position)
    }

    fn rotation_points(&self, visible_rect: Rect) -> (panko::Vec2, panko::Vec2) {
        preview::rotation_handle_segment(self.screen_map, self.bounds(), visible_rect)
    }
}

#[cfg(feature = "preview")]
impl DragController<TransformModifier> for TransformPreview {
    type Drag = TransformDrag;

    fn draw(&self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let color = preview::selection_color();
        let bounds = self.bounds();
        let (stem, rotation) = self.rotation_points(context.viewport().surface_rect);
        preview::draw_rect(painter, self.screen_map, bounds, color);
        preview::draw_line(painter, stem, rotation, color);
        preview::draw_bounds_handles(painter, self.screen_map, bounds, color);
        preview::draw_rotation_handle(painter, rotation);
        preview::draw_anchor(painter, self.anchor_screen());
    }

    fn hit(
        &self,
        point: panko::Vec2,
        context: &dyn PreviewContext,
    ) -> Option<(TransformDrag, Cursor)> {
        let visible_rect = context.viewport().surface_rect;
        let bounds = self.bounds();
        let kind =
            if self.editable[0] && self.editable[1] && preview::hit(point, self.anchor_screen()) {
                TransformDragKind::Anchor
            } else if self.editable[3] && preview::hit(point, self.rotation_points(visible_rect).1)
            {
                TransformDragKind::Rotate
            } else if self.editable[0]
                && self.editable[2]
                && let Some(handle) = preview::hit_bounds_handle(point, self.screen_map, bounds)
            {
                TransformDragKind::Resize(handle)
            } else {
                let local = preview::inverse_point(self.screen_map, point)?;
                if self.editable[0] && bounds.contains(local) {
                    TransformDragKind::Move
                } else {
                    return None;
                }
            };
        let start_pointer_parent = preview::inverse_point(self.canvas_to_screen, point)?;
        let cursor = match kind {
            TransformDragKind::Resize(handle) => preview::resize_cursor(handle),
            TransformDragKind::Rotate => Cursor::Grab,
            TransformDragKind::Anchor | TransformDragKind::Move => Cursor::Move,
        };
        Some((
            TransformDrag {
                kind,
                start: self.resolved,
                start_pointer_parent,
            },
            cursor,
        ))
    }

    fn drag(
        &mut self,
        drag: TransformDrag,
        input: &PointerInput,
        modifier: &mut TransformModifier,
        time: shrimply_property_model::Time,
    ) -> Option<bool> {
        let parent = preview::inverse_point(self.canvas_to_screen, input.sample.position)?;
        let (changed, resolved) =
            update_transform(modifier, &drag, self.size, parent, input.modifiers, time)?;
        if changed {
            self.resolved = resolved;
        }
        Some(changed)
    }
}

#[cfg(feature = "preview")]
fn update_transform(
    modifier: &mut TransformModifier,
    drag: &TransformDrag,
    size: panko::Vec2,
    parent: panko::Vec2,
    modifiers: Modifiers,
    time: shrimply_property_model::Time,
) -> Option<(bool, ResolvedTransform2D)> {
    let start = drag.start;
    let mut resolved = start;
    let changed = match drag.kind {
        TransformDragKind::Move => {
            resolved.position = start.position + parent - drag.start_pointer_parent;
            preview::set_vec2(&mut modifier.transform.position, time, resolved.position)
        }
        TransformDragKind::Anchor => {
            let linear = panko::Mat2::from_cols(
                start.matrix().transform_vector2(panko::Vec2::X),
                start.matrix().transform_vector2(panko::Vec2::Y),
            );
            if linear.determinant().abs() <= f32::EPSILON {
                return None;
            }
            resolved.position = parent;
            resolved.anchor = start.anchor + linear.inverse() * (parent - start.position);
            preview::set_vec2(&mut modifier.transform.position, time, parent)
                | preview::set_vec2(&mut modifier.transform.anchor, time, resolved.anchor)
        }
        TransformDragKind::Rotate => {
            let start_vec = drag.start_pointer_parent - start.position;
            let cur_vec = parent - start.position;
            let delta = (cur_vec.y.atan2(cur_vec.x) - start_vec.y.atan2(start_vec.x)).to_degrees();
            resolved.rotation_degrees = start.rotation_degrees + delta;
            preview::set_scalar(
                &mut modifier.transform.rotation_degrees,
                time,
                resolved.rotation_degrees,
            )
        }
        TransformDragKind::Resize(handle) => {
            let bounds = Rect::from_min_size(panko::Vec2::ZERO, size);
            let handle_local = preview::handle_point(handle, bounds);
            let fixed_local = preview::handle_point(handle.opposite(), bounds);
            let centered = modifiers.contains(Modifiers::ALT);
            let (base_local, base_parent) = if centered {
                (start.anchor, start.position)
            } else {
                (fixed_local, start.matrix().transform_point2(fixed_local))
            };
            let rotation_shear = ResolvedTransform2D {
                scale: panko::Vec2::ONE,
                ..start
            }
            .matrix();
            let local_delta = rotation_shear
                .inverse()
                .transform_vector2(parent - base_parent);
            let denominator = handle_local - base_local;
            let (x, y) = handle.axes();
            let mut scale = start.scale;
            if x != 0 && denominator.x.abs() > f32::EPSILON {
                scale.x = (local_delta.x / denominator.x).max(0.001);
            }
            if y != 0 && denominator.y.abs() > f32::EPSILON {
                scale.y = (local_delta.y / denominator.y).max(0.001);
            }
            if modifiers.contains(Modifiers::SHIFT) {
                let factor = if x != 0 {
                    scale.x / start.scale.x
                } else {
                    scale.y / start.scale.y
                };
                scale = start.scale * factor;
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
            preview::set_vec2(&mut modifier.transform.position, time, position)
                | preview::set_vec2(&mut modifier.transform.scale, time, scale)
        }
    };
    Some((changed, resolved))
}
