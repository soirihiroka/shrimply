#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Cursor, PointerInput, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewProvider,
    PreviewTarget,
};
#[cfg(feature = "preview")]
use shrimply_property_model::Time;
use shrimply_property_model::timeline_value::deserialize_timeline_value;

#[cfg(feature = "preview")]
use super::preview::{self, DragController};

step_enum! {
    pub enum RepeatOffsetAxis {
        #[default]
        X => ("x", "X"),
        Y => ("y", "Y"),
    }
}

shrimply_property_model::define_modifier! {
    #[serde(default)]
    pub struct RepeatModifier("Repeat", ["copies", "duplicate", "clone", "tile", "array"]) {
        number copies_x = 2.0,
        number copies_y = 1.0,
        number2 step = panko::Vec2::new(100.0, 100.0),
        number row_offset = 0.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        other row_offset_axis: RepeatOffsetAxis = RepeatOffsetAxis::X,
    }
}

#[cfg(feature = "preview")]
struct RepeatPreview {
    map: panko::Mat3,
    size: panko::Vec2,
    step: panko::Vec2,
    row_offset: f32,
    axis: RepeatOffsetAxis,
    editable: [bool; 2],
}

#[derive(Clone, Copy)]
#[cfg(feature = "preview")]
enum RepeatHandle {
    Step,
    Row,
}

#[cfg(feature = "preview")]
impl RepeatModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        if !preview::is_target(target) {
            return None;
        }
        let (map, size) = preview::screen_map(target, builder)?;
        preview::drag_preview(
            self,
            target,
            RepeatPreview {
                map,
                size,
                step: builder.resolve(&self.step),
                row_offset: builder.resolve(&self.row_offset),
                axis: builder.resolve(&self.row_offset_axis),
                editable: [
                    preview::editable(&self.step),
                    preview::editable(&self.row_offset),
                ],
            },
        )
    }
}

#[cfg(feature = "preview")]
impl RepeatPreview {
    fn center(&self) -> panko::Vec2 {
        self.size * 0.5
    }

    fn handle_point(&self, handle: RepeatHandle) -> panko::Vec2 {
        self.center()
            + match handle {
                RepeatHandle::Step => self.step,
                RepeatHandle::Row => match self.axis {
                    RepeatOffsetAxis::X => panko::Vec2::X * self.row_offset,
                    RepeatOffsetAxis::Y => panko::Vec2::Y * self.row_offset,
                },
            }
    }
}

#[cfg(feature = "preview")]
impl DragController<RepeatModifier> for RepeatPreview {
    type Drag = RepeatHandle;

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let center = self.map.transform_point2(self.center());
        for (handle, color) in [
            (RepeatHandle::Step, preview::selection_color()),
            (RepeatHandle::Row, preview::SECONDARY_COLOR),
        ] {
            preview::draw_spoke(
                painter,
                center,
                self.map.transform_point2(self.handle_point(handle)),
                color,
            );
        }
    }

    fn hit(
        &self,
        point: panko::Vec2,
        _context: &dyn PreviewContext,
    ) -> Option<(RepeatHandle, Cursor)> {
        [(0, RepeatHandle::Step), (1, RepeatHandle::Row)]
            .into_iter()
            .find(|&(i, handle)| {
                self.editable[i]
                    && preview::hit(point, self.map.transform_point2(self.handle_point(handle)))
            })
            .map(|(_, handle)| (handle, Cursor::Move))
    }

    fn drag(
        &mut self,
        handle: RepeatHandle,
        input: &PointerInput,
        modifier: &mut RepeatModifier,
        time: Time,
    ) -> Option<bool> {
        let delta = preview::inverse_point(self.map, input.sample.position)? - self.center();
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
        Some(changed)
    }
}
