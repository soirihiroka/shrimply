use super::{Canvas, LayerEffect};
use panko::{Mat3, Vec2};
use std::sync::Arc;

/// Resolved draw operations, applied in authored order from the source outward.
#[derive(Clone, PartialEq)]
pub enum Operation {
    Transform(Mat3),
    MotionBlur(Arc<[Mat3]>),
    Opacity(f32),
    Hsv {
        hue_turns: f32,
        saturation: f32,
        value: f32,
    },
    Repeat {
        copies_x: u32,
        copies_y: u32,
        step: Vec2,
        row_offset: Vec2,
    },
}

pub fn repeat_offsets(
    copies_x: u32,
    copies_y: u32,
    step: Vec2,
    row_offset: Vec2,
) -> impl Iterator<Item = Vec2> {
    (0..copies_y).flat_map(move |row| {
        (0..copies_x).map(move |column| {
            step * Vec2::new(column as f32, row as f32) + row_offset * row as f32
        })
    })
}

impl Canvas {
    pub fn draw_operations(
        &self,
        operations: &[Operation],
        mut draw: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        self.replay(operations, &mut draw)
    }

    fn replay(
        &self,
        operations: &[Operation],
        draw: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        let Some((operation, preceding)) = operations.split_last() else {
            return draw();
        };
        let mut redraw = || {
            let result = self.replay(preceding, draw);
            self.restore();
            result
        };
        match operation {
            Operation::Transform(transform) => {
                self.save();
                self.concat(*transform);
                redraw()
            }
            Operation::MotionBlur(transforms) => {
                let weight = 1. / transforms.len().max(1) as f32;
                for &transform in transforms.iter() {
                    self.save_layer_with(weight, LayerEffect::Add);
                    self.concat(transform);
                    redraw()?;
                }
                Ok(())
            }
            Operation::Opacity(opacity) => {
                self.save_layer(*opacity);
                redraw()
            }
            Operation::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                self.save_layer_with(
                    1.,
                    LayerEffect::Hsv {
                        hue_turns: *hue_turns,
                        saturation: *saturation,
                        value: *value,
                    },
                );
                redraw()
            }
            Operation::Repeat {
                copies_x,
                copies_y,
                step,
                row_offset,
            } => {
                for offset in
                    repeat_offsets((*copies_x).max(1), (*copies_y).max(1), *step, *row_offset)
                {
                    self.save();
                    self.translate(offset);
                    redraw()?;
                }
                Ok(())
            }
        }
    }
}
