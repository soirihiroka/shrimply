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
    (0..copies_y.max(1)).flat_map(move |row| {
        (0..copies_x.max(1)).map(move |column| {
            step * Vec2::new(column as f32, row as f32) + row_offset * row as f32
        })
    })
}

/// Traverse outermost first. Each entered scope is closed even if drawing fails.
/// Targets can save canvas state or accumulate transforms and nested commands.
/// Layers carry opacity, effect and batch size for reserving motion samples.
pub fn replay_operations<S, Scope>(
    operations: &[Operation],
    state: &mut S,
    draw: &mut impl FnMut(&mut S) -> Result<(), String>,
    enter: &impl Fn(&mut S, Option<Mat3>, Option<(f32, LayerEffect, usize)>) -> Scope,
    leave: &impl Fn(&mut S, Scope),
) -> Result<(), String> {
    let Some((operation, preceding)) = operations.split_last() else {
        return draw(state);
    };
    let mut redraw = |transform, layer| {
        let scope = enter(state, transform, layer);
        let result = replay_operations(preceding, state, draw, enter, leave);
        leave(state, scope);
        result
    };
    match operation {
        Operation::Transform(transform) => redraw(Some(*transform), None),
        Operation::MotionBlur(transforms) => {
            let weight = 1. / transforms.len().max(1) as f32;
            for &transform in transforms.iter() {
                redraw(
                    Some(transform),
                    Some((weight, LayerEffect::Add, transforms.len())),
                )?;
            }
            Ok(())
        }
        Operation::Opacity(opacity) => redraw(None, Some((*opacity, LayerEffect::Normal, 1))),
        Operation::Hsv {
            hue_turns,
            saturation,
            value,
        } => redraw(
            None,
            Some((
                1.,
                LayerEffect::Hsv {
                    hue_turns: *hue_turns,
                    saturation: *saturation,
                    value: *value,
                },
                1,
            )),
        ),
        Operation::Repeat {
            copies_x,
            copies_y,
            step,
            row_offset,
        } => {
            for offset in repeat_offsets(*copies_x, *copies_y, *step, *row_offset) {
                redraw(Some(Mat3::from_translation(offset)), None)?;
            }
            Ok(())
        }
    }
}

impl Canvas {
    pub fn draw_operations(
        &self,
        operations: &[Operation],
        mut draw: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        replay_operations(
            operations,
            &mut (),
            &mut |_| draw(),
            &|_, transform, layer| {
                if let Some((opacity, effect, _)) = layer {
                    self.save_layer_with(opacity, effect);
                } else {
                    self.save();
                }
                if let Some(transform) = transform {
                    self.concat(transform);
                }
            },
            &|_, ()| self.restore(),
        )
    }
}
