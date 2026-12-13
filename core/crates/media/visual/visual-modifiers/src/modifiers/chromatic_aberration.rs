#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{
    Color, Cursor, PreviewBuilder, PreviewProvider, PreviewTarget,
};

#[cfg(feature = "preview")]
use super::preview::{self, Spoke};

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
impl ChromaticAberrationModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        let offsets = [
            panko::Vec2::new(
                builder.resolve(&self.red_offset_x),
                builder.resolve(&self.red_offset_y),
            ),
            panko::Vec2::new(
                builder.resolve(&self.blue_offset_x),
                builder.resolve(&self.blue_offset_y),
            ),
        ];
        let editable = [
            preview::editable(&self.red_offset_x) || preview::editable(&self.red_offset_y),
            preview::editable(&self.blue_offset_x) || preview::editable(&self.blue_offset_y),
        ];
        preview::spokes_preview(
            self,
            target,
            builder,
            (offsets, editable),
            |&(offsets, editable), _| {
                [
                    Spoke {
                        offset: offsets[0],
                        color: Color::new(1.0, 0.27, 0.27, 1.0),
                        cursor: Cursor::Move,
                        editable: editable[0],
                    },
                    Spoke {
                        offset: offsets[1],
                        color: Color::new(0.31, 0.51, 1.0, 1.0),
                        cursor: Cursor::Move,
                        editable: editable[1],
                    },
                ]
            },
            |(offsets, _), i, delta, _, modifier, time| {
                let (x, y) = if i == 0 {
                    (&mut modifier.red_offset_x, &mut modifier.red_offset_y)
                } else {
                    (&mut modifier.blue_offset_x, &mut modifier.blue_offset_y)
                };
                let changed =
                    preview::set_scalar(x, time, delta.x) | preview::set_scalar(y, time, delta.y);
                if changed {
                    offsets[i] = delta;
                }
                changed
            },
        )
    }
}
