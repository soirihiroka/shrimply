use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewProvider, PreviewResponse, PreviewTarget,
};
use shrimply_property_model::timeline_value::*;

#[cfg(feature = "preview")]
use super::preview;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatOffsetAxis {
    #[default]
    X,
    Y,
}

shrimply_property_model::timeline_value::timeline_step_type!(
    RepeatOffsetAxis,
    RepeatOffsetAxis::X,
    &[
        TimelineStepVariant {
            value: RepeatOffsetAxis::X,
            key: "x",
            label: "X",
            icon: None
        },
        TimelineStepVariant {
            value: RepeatOffsetAxis::Y,
            key: "y",
            label: "Y",
            icon: None
        },
    ]
);

fn default_copies_x() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(2.0)
}
fn default_copies_y() -> TimelineValue<f32> {
    TimelineValue::<f32>::new_const(1.0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepeatModifier {
    #[serde(default = "default_copies_x")]
    pub copies_x: TimelineValue<f32>,
    #[serde(default = "default_copies_y")]
    pub copies_y: TimelineValue<f32>,
    pub step: TimelineValue<panko::Vec2>,
    pub row_offset: TimelineValue<f32>,
    #[serde(default, deserialize_with = "deserialize_timeline_value")]
    pub row_offset_axis: TimelineValue<RepeatOffsetAxis>,
}

impl Default for RepeatModifier {
    fn default() -> Self {
        Self {
            copies_x: default_copies_x(),
            copies_y: default_copies_y(),
            step: TimelineValue::<panko::Vec2>::new_const(panko::Vec2::new(100.0, 100.0)),
            row_offset: TimelineValue::<f32>::new_const(0.0),
            row_offset_axis: TimelineValue::new_const(RepeatOffsetAxis::X),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    RepeatModifier,
    "Repeat",
    keywords: ["copies", "duplicate", "clone", "tile", "array"],
    number: [copies_x, copies_y, row_offset],
    number2: [step],
    other: [row_offset_axis],
);

#[derive(Clone)]
#[cfg(feature = "preview")]
struct RepeatPreview {
    target: PreviewTarget,
    snapshot: RepeatModifier,
    map: panko::Mat3,
    size: panko::Vec2,
    step: panko::Vec2,
    row_offset: f32,
    axis: RepeatOffsetAxis,
    editable: [bool; 2],
    active: Option<RepeatHandle>,
    changed: bool,
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum RepeatHandle {
    Step,
    Row,
}

impl RepeatModifier {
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
        Some(Box::new(RepeatPreview {
            target,
            snapshot: self.clone(),
            map,
            size,
            step: builder.resolve(&self.step),
            row_offset: builder.resolve(&self.row_offset),
            axis: builder.resolve(&self.row_offset_axis),
            editable: [
                preview::editable(&self.step),
                preview::editable(&self.row_offset),
            ],
            active: None,
            changed: false,
        }))
    }
}

#[cfg(feature = "preview")]
impl RepeatPreview {
    fn center(&self) -> panko::Vec2 {
        self.size * 0.5
    }

    fn step_point(&self) -> panko::Vec2 {
        self.center() + self.step
    }

    fn row_point(&self) -> panko::Vec2 {
        self.center()
            + match self.axis {
                RepeatOffsetAxis::X => panko::Vec2::X * self.row_offset,
                RepeatOffsetAxis::Y => panko::Vec2::Y * self.row_offset,
            }
    }

    fn hit(&self, point: panko::Vec2) -> Option<RepeatHandle> {
        if self.editable[0] && preview::hit(point, self.map.transform_point2(self.step_point())) {
            return Some(RepeatHandle::Step);
        }
        (self.editable[1] && preview::hit(point, self.map.transform_point2(self.row_point())))
            .then_some(RepeatHandle::Row)
    }
}

#[cfg(feature = "preview")]
impl PreviewProvider for RepeatPreview {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let color = preview::selection_color();
        let center = self.map.transform_point2(self.center());
        let step = self.map.transform_point2(self.step_point());
        let row = self.map.transform_point2(self.row_point());
        preview::draw_line(painter, center, step, color);
        preview::draw_handle(painter, step, color);
        preview::draw_line(painter, center, row, preview::SECONDARY_COLOR);
        preview::draw_handle(painter, row, preview::SECONDARY_COLOR);
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        _context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        let time = edits.keyframe_time();
        match event {
            PointerEvent::Hover(input) if self.hit(input.sample.position).is_some() => {
                preview::hover_cursor(Cursor::Move)
            }
            PointerEvent::Begin(input) => {
                self.active = self.hit(input.sample.position);
                if self.active.is_some() {
                    PreviewResponse::handled()
                } else {
                    PreviewResponse::IGNORED
                }
            }
            PointerEvent::Samples { input, .. } => {
                let Some(handle) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(local) = preview::inverse_point(self.map, input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let delta = local - self.center();
                let modifier = preview::target_mut::<RepeatModifier>(edits, self.target);
                let changed = match handle {
                    RepeatHandle::Step => {
                        let changed = preview::set_vec2(&mut modifier.step, time, delta);
                        if changed {
                            self.step = delta;
                        }
                        changed
                    }
                    RepeatHandle::Row => {
                        let value = if self.axis == RepeatOffsetAxis::X {
                            delta.x
                        } else {
                            delta.y
                        };
                        let changed = preview::set_scalar(&mut modifier.row_offset, time, value);
                        if changed {
                            self.row_offset = value;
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
