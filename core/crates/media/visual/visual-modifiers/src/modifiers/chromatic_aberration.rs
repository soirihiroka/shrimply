#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, Cursor, PointerInput, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewProvider,
    PreviewTarget,
};
#[cfg(feature = "preview")]
use shrimply_property_model::Time;

#[cfg(feature = "preview")]
use super::preview::{self, DragController};

shrimply_property_model::define_modifier! {
    pub struct ChromaticAberrationModifier(
        "Chromatic aberration",
        ["RGB split", "color fringe", "colour fringe", "glitch"]
    ) {
        number red_offset_x = -2.0,
        number red_offset_y = 0.0,
        number blue_offset_x = 2.0,
        number blue_offset_y = 0.0,
    }
}

#[cfg(feature = "preview")]
struct ChromaticPreview {
    map: panko::Mat3,
    center: panko::Vec2,
    offsets: [panko::Vec2; 2],
    editable: [bool; 2],
}

#[cfg(feature = "preview")]
impl ChromaticAberrationModifier {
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
            ChromaticPreview {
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
                    preview::editable(&self.blue_offset_x)
                        || preview::editable(&self.blue_offset_y),
                ],
            },
        )
    }
}

#[cfg(feature = "preview")]
impl DragController<ChromaticAberrationModifier> for ChromaticPreview {
    type Drag = usize;

    fn draw(&self, painter: &PreviewCanvas, _context: &dyn PreviewContext) {
        let center = self.map.transform_point2(self.center);
        for (offset, color) in [
            (self.offsets[0], Color::new(1.0, 0.27, 0.27, 1.0)),
            (self.offsets[1], Color::new(0.31, 0.51, 1.0, 1.0)),
        ] {
            preview::draw_spoke(
                painter,
                center,
                self.map.transform_point2(self.center + offset),
                color,
            );
        }
    }

    fn hit(&self, point: panko::Vec2, _context: &dyn PreviewContext) -> Option<(usize, Cursor)> {
        (0..2)
            .find(|&i| {
                self.editable[i]
                    && preview::hit(
                        point,
                        self.map.transform_point2(self.center + self.offsets[i]),
                    )
            })
            .map(|i| (i, Cursor::Move))
    }

    fn drag(
        &mut self,
        index: usize,
        input: &PointerInput,
        modifier: &mut ChromaticAberrationModifier,
        time: Time,
    ) -> Option<bool> {
        let value = preview::inverse_point(self.map, input.sample.position)? - self.center;
        let (x, y) = if index == 0 {
            (&mut modifier.red_offset_x, &mut modifier.red_offset_y)
        } else {
            (&mut modifier.blue_offset_x, &mut modifier.blue_offset_y)
        };
        let changed = preview::set_scalar(x, time, value.x) | preview::set_scalar(y, time, value.y);
        if changed {
            self.offsets[index] = value;
        }
        Some(changed)
    }
}
