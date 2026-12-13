#[cfg(feature = "preview")]
use shrimply_preview_provider_nori::{Cursor, PreviewBuilder, PreviewProvider, PreviewTarget};
use shrimply_property_model::timeline_value::deserialize_timeline_value;

#[cfg(feature = "preview")]
use super::preview::{self, Spoke};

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
impl RepeatModifier {
    pub(crate) fn preview_provider(
        &self,
        target: PreviewTarget,
        builder: &impl PreviewBuilder,
    ) -> Option<Box<dyn PreviewProvider>> {
        preview::spokes_preview(
            self,
            target,
            builder,
            (
                builder.resolve(&self.step),
                builder.resolve(&self.row_offset),
                builder.resolve(&self.row_offset_axis),
                [
                    preview::editable(&self.step),
                    preview::editable(&self.row_offset),
                ],
            ),
            |&(step, row_offset, axis, editable), _| {
                let row = match axis {
                    RepeatOffsetAxis::X => panko::Vec2::X * row_offset,
                    RepeatOffsetAxis::Y => panko::Vec2::Y * row_offset,
                };
                [
                    Spoke {
                        offset: step,
                        color: preview::selection_color(),
                        cursor: Cursor::Move,
                        editable: editable[0],
                    },
                    Spoke {
                        offset: row,
                        color: preview::SECONDARY_COLOR,
                        cursor: Cursor::Move,
                        editable: editable[1],
                    },
                ]
            },
            |(step, row_offset, axis, _), i, delta, _, modifier, time| {
                if i == 0 {
                    let changed = preview::set_vec2(&mut modifier.step, time, delta);
                    if changed {
                        *step = delta;
                    }
                    changed
                } else {
                    let v = if *axis == RepeatOffsetAxis::X {
                        delta.x
                    } else {
                        delta.y
                    };
                    let changed = preview::set_scalar(&mut modifier.row_offset, time, v);
                    if changed {
                        *row_offset = v;
                    }
                    changed
                }
            },
        )
    }
}
