#[cfg(feature = "preview")]
use super::preview;
use serde::{Deserialize, Serialize};
#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, Cursor, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewProvider, PreviewResponse, PreviewTarget,
};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChromaticAberrationModifier {
    pub red_offset_x: TimelineValue<f32>,
    pub red_offset_y: TimelineValue<f32>,
    pub blue_offset_x: TimelineValue<f32>,
    pub blue_offset_y: TimelineValue<f32>,
}

#[derive(Clone)]
#[cfg(feature = "preview")]
struct ChromaticPreview {
    target: PreviewTarget,
    snapshot: ChromaticAberrationModifier,
    map: panko::Mat3,
    center: panko::Vec2,
    offsets: [panko::Vec2; 2],
    editable: [bool; 2],
    active: Option<usize>,
    changed: bool,
}

impl ChromaticAberrationModifier {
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
        Some(Box::new(ChromaticPreview {
            target,
            snapshot: self.clone(),
            map,
            center: size * 0.5,
            offsets: [
                panko::Vec2::new(
                    builder.resolve(&self.red_offset_x),
                    builder.resolve(&self.red_offset_y),
                ),
                panko::Vec2::new(
                    builder.resolve(&self.blue_offset_x),
                    builder.resolve(&self.blue_offset_y),
                ),
            ],
            editable: [
                preview::editable(&self.red_offset_x) || preview::editable(&self.red_offset_y),
                preview::editable(&self.blue_offset_x) || preview::editable(&self.blue_offset_y),
            ],
            active: None,
            changed: false,
        }))
    }
}

#[cfg(feature = "preview")]
impl ChromaticPreview {
    fn hit(&self, point: panko::Vec2) -> Option<usize> {
        (0..2).find(|&i| {
            self.editable[i]
                && preview::hit(point, self.map.transform_point2(self.center + self.offsets[i]))
        })
    }
}

#[cfg(feature = "preview")]
impl PreviewProvider for ChromaticPreview {
    fn on_draw(&mut self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let center = self.map.transform_point2(self.center);
        for (offset, color) in [
            (self.offsets[0], Color::new(1.0, 0.27, 0.27, 1.0)),
            (self.offsets[1], Color::new(0.31, 0.51, 1.0, 1.0)),
        ] {
            let endpoint = self.map.transform_point2(self.center + offset);
            preview::draw_line(painter, center, endpoint, color);
            preview::draw_handle(painter, endpoint, color);
        }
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
                let Some(index) = self.active else {
                    return PreviewResponse::IGNORED;
                };
                let Some(local) = preview::inverse_point(self.map, input.sample.position) else {
                    return PreviewResponse::IGNORED;
                };
                let value = local - self.center;
                let modifier = preview::target_mut::<ChromaticAberrationModifier>(edits, self.target);
                let (x, y) = if index == 0 {
                    (&mut modifier.red_offset_x, &mut modifier.red_offset_y)
                } else {
                    (&mut modifier.blue_offset_x, &mut modifier.blue_offset_y)
                };
                let changed = preview::set_scalar(x, time, value.x)
                    | preview::set_scalar(y, time, value.y);
                if changed {
                    self.offsets[index] = value;
                }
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

impl Default for ChromaticAberrationModifier {
    fn default() -> Self {
        Self {
            red_offset_x: TimelineValue::<f32>::new_const(-2.0),
            red_offset_y: TimelineValue::<f32>::new_const(0.0),
            blue_offset_x: TimelineValue::<f32>::new_const(2.0),
            blue_offset_y: TimelineValue::<f32>::new_const(0.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    ChromaticAberrationModifier,
    "Chromatic aberration",
    keywords: ["RGB split", "color fringe", "colour fringe", "glitch"],
    number: [red_offset_x, red_offset_y, blue_offset_x, blue_offset_y],
);
