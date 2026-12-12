use crate::{
    Component, Frame, Theme,
    canvas::{Rect, Stroke, vec2},
};
use nori::split::Axis;
use panko::Color;
use std::hash::Hash;

/// A normalized range, increasing rightward or downward. The host owns capture and the value's unit.
pub struct Scale<'a, A> {
    pub label: &'a str,
    pub action: A,
    pub fraction: f32,
    pub axis: Axis,
}

/// Place a vertical popover beside the trigger, keeping the track on screen.
pub fn vertical_popover(anchor: Rect, viewport: Rect) -> Rect {
    let size = vec2(56., 280.).min(viewport.size());
    let left = if anchor.right() + size.x <= viewport.right() {
        anchor.right()
    } else {
        anchor.left() - size.x
    };
    let origin = vec2(left, anchor.center().y - size.y * 0.5);
    Rect::from_min_size(origin.max(viewport.min).min(viewport.max - size), size)
}

fn track(bounds: Rect, axis: Axis) -> Rect {
    let inset = -12.0_f32.min(axis.coordinate(bounds.size()) * 0.5);
    bounds.outset(match axis {
        Axis::Horizontal => vec2(inset, 0.),
        Axis::Vertical => vec2(0., inset),
    })
}

pub fn fraction_at(bounds: Rect, axis: Axis, position: f32) -> f32 {
    let track = track(bounds, axis);
    ((position - axis.coordinate(track.min)) / axis.coordinate(track.size()).max(1.0))
        .clamp(0.0, 1.0)
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for Scale<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let state = frame.control_state(self.action, bounds, false, false);
        let palette = frame.theme.palette();
        let axis = self.axis;
        let track = track(bounds, axis);
        let length = axis.coordinate(track.size());
        let extent = length * self.fraction.clamp(0.0, 1.0);
        let point = |t| match axis {
            Axis::Horizontal => vec2(track.left() + t, track.center().y),
            Axis::Vertical => vec2(track.center().x, track.top() + t),
        };
        let bar = |size| {
            Rect::from_center_size(
                point(size * 0.5),
                match axis {
                    Axis::Horizontal => vec2(size, 4.),
                    Axis::Vertical => vec2(4., size),
                },
            )
        };
        let painter = &frame.painter;
        painter.rect_filled(bar(length), 2.0, palette.foreground.alpha_multiply(0.15));
        painter.rect_filled(bar(extent), 2.0, palette.primary);
        let center = point(extent);
        let radius = if state.hovered || state.pressed {
            11.0
        } else {
            10.0
        };
        painter.circle_filled(
            center + vec2(0.0, 1.0),
            radius + 1.0,
            Color::<f32>::BLACK.alpha_multiply(0.12),
        );
        painter.circle_filled(center, radius, Color::WHITE);
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                1.0,
                if state.focused {
                    palette.primary
                } else {
                    palette.border
                },
            ),
        );
        frame.register_control(self.action, self.label, bounds, state, crate::Role::Slider);
    }
}
