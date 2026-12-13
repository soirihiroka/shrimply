use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, Paint, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewProvider, PreviewResponse, PreviewTarget, Stroke, drawing,
};

#[cfg(feature = "preview")]
use super::preview;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CornerPinModifier {
    pub top_left: TimelineValue<panko::Vec2>,
    pub top_right: TimelineValue<panko::Vec2>,
    pub bottom_right: TimelineValue<panko::Vec2>,
    pub bottom_left: TimelineValue<panko::Vec2>,
    pub perspective: TimelineValue<f32>,
}

impl Default for CornerPinModifier {
    fn default() -> Self {
        Self {
            top_left: TimelineValue::new_const(panko::Vec2::ZERO),
            top_right: TimelineValue::new_const(panko::Vec2::X),
            bottom_right: TimelineValue::new_const(panko::Vec2::ONE),
            bottom_left: TimelineValue::new_const(panko::Vec2::Y),
            perspective: TimelineValue::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    CornerPinModifier,
    "Corner Pin",
    keywords: ["perspective", "keystone", "four point", "4 point"],
    number: [perspective],
    number2: [top_left, top_right, bottom_right, bottom_left],
);

#[derive(Clone)]
#[cfg(feature = "preview")]
struct CornerPinPreview {
    target: PreviewTarget,
    snapshot: CornerPinModifier,
    map: panko::Mat3,
    size: panko::Vec2,
    corners: [panko::Vec2; 4],
    editable: [bool; 5],
    perspective: f32,
    active: Option<CornerPinDrag>,
    changed: bool,
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum CornerPinDrag {
    Corner(usize),
    Perspective {
        start: panko::Vec2,
        value: f32,
        radius: f32,
    },
}

impl CornerPinModifier {
    #[cfg(feature = "preview")]
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        if !preview::is_target(target) {
            return None;
        }
        let (map, size) = preview::screen_map(target, builder)?;
        Some(Box::new(CornerPinPreview {
            target,
            snapshot: self.clone(),
            map,
            size,
            corners: [
                builder.resolve(&self.top_left),
                builder.resolve(&self.top_right),
                builder.resolve(&self.bottom_right),
                builder.resolve(&self.bottom_left),
            ],
            editable: [
                preview::editable(&self.top_left),
                preview::editable(&self.top_right),
                preview::editable(&self.bottom_right),
                preview::editable(&self.bottom_left),
                preview::editable(&self.perspective),
            ],
            perspective: builder.resolve(&self.perspective),
            active: None,
            changed: false,
        }))
    }
}

#[cfg(feature = "preview")]
impl CornerPinPreview {
    fn local_corners(&self) -> [panko::Vec2; 4] {
        self.corners.map(|corner| corner * self.size)
    }

    fn center(&self) -> panko::Vec2 {
        self.local_corners().into_iter().sum::<panko::Vec2>() * 0.25
    }

    fn hit(&self, point: panko::Vec2) -> Option<CornerPinDrag> {
        for (index, corner) in self.local_corners().into_iter().enumerate() {
            if self.editable[index] && preview::hit(point, self.map.transform_point2(corner)) {
                return Some(CornerPinDrag::Corner(index));
            }
        }
        let center = self.map.transform_point2(self.center());
        (self.editable[4] && preview::hit(point, center)).then(|| CornerPinDrag::Perspective {
            start: preview::inverse_point(self.map, point).expect("corner pin map is singular"),
            value: self.perspective,
            radius: self.size.min_element().max(1.0) * 0.45,
        })
    }
}

#[cfg(feature = "preview")]
impl PreviewProvider for CornerPinPreview {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let color = preview::selection_color();
        let points = self
            .local_corners()
            .map(|point| self.map.transform_point2(point));
        drawing::polyline(
            painter,
            &points,
            true,
            Paint::stroke(Stroke::new(color, preview::LINE_WIDTH)),
        );
        for point in points {
            preview::draw_handle(painter, point, color);
        }
        preview::draw_handle(painter, self.map.transform_point2(self.center()), color);
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) => self
                .hit(input.sample.position)
                .map_or(PreviewResponse::IGNORED, |drag| {
                    preview::hover_cursor(if matches!(drag, CornerPinDrag::Perspective { .. }) {
                        Cursor::ResizeHorizontal
                    } else {
                        Cursor::Move
                    })
                }),
            PointerEvent::Begin(input) => {
                self.active = self.hit(input.sample.position);
                if self.active.is_some() {
                    PreviewResponse::handled()
                } else {
                    PreviewResponse::IGNORED
                }
            }
            PointerEvent::Samples { input, .. } => {
                let Some(drag) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let modifier = preview::target_mut::<CornerPinModifier>(edits, self.target);
                let changed = match drag {
                    CornerPinDrag::Corner(index) => {
                        let Some(value) =
                            preview::normalized_point(self.map, self.size, input.sample.position)
                        else {
                            return PreviewResponse::IGNORED;
                        };
                        let field = [
                            &mut modifier.top_left,
                            &mut modifier.top_right,
                            &mut modifier.bottom_right,
                            &mut modifier.bottom_left,
                        ][index];
                        let changed = preview::set_vec2(field, time, value);
                        if changed {
                            self.corners[index] = value;
                        }
                        changed
                    }
                    CornerPinDrag::Perspective {
                        start,
                        value,
                        radius,
                    } => {
                        let Some(local) = preview::inverse_point(self.map, input.sample.position)
                        else {
                            return PreviewResponse::IGNORED;
                        };
                        let value = (value + (local.x - start.x) / radius).clamp(0.0, 1.0);
                        let changed = preview::set_scalar(&mut modifier.perspective, time, value);
                        if changed {
                            self.perspective = value;
                        }
                        changed
                    }
                };
                self.changed |= changed;
                preview::edit_response(changed, false)
            }
            PointerEvent::End(_) if self.active.take().is_some() => {
                preview::edit_response(std::mem::take(&mut self.changed), true)
            }
            PointerEvent::Cancel => {
                self.active = None;
                preview::cancel(edits, self.target, &self.snapshot, &mut self.changed)
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}
