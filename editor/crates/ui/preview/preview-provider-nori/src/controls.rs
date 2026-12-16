use panko::{Color, Vec2};
use std::cell::Cell;

use crate::PreviewCanvas;

pub use ika::overlay::{
    BOUNDS_HANDLES, BoundsHandle, CONTROL_LINE_WIDTH, KEYPOINT_RADIUS, ROTATION_HANDLE_OFFSET,
    bounds_handle_position, draw_bounds_handles, draw_control_line, draw_control_polyline,
    draw_control_rect, draw_keypoint, draw_keypoints, rotation_handle_segment,
};

pub use nori::canvas::{
    KEYPOINT_HIT_RADIUS, bounds_handle_cursor, hit_bounds_handle, hit_keypoint,
};

#[derive(Clone, Copy)]
pub enum TransformHandle {
    Move,
    Anchor,
    Rotate,
    Resize(BoundsHandle),
}

// Provider callbacks only receive an Ika canvas. Keep their two ink colors
// local to the current draw, including nested previews and early unwinding.
thread_local! {
    static INK: Cell<(Color, Color)> = const {
        let colors = nori_theme::Colors::new(false);
        Cell::new((colors.accent_bg, colors.accent_fg))
    };
}

pub fn with_colors(colors: &nori_theme::Colors, draw: impl FnOnce()) {
    struct Restore((Color, Color));
    impl Drop for Restore {
        fn drop(&mut self) {
            INK.set(self.0);
        }
    }
    let _restore = Restore(INK.replace((colors.accent_bg, colors.accent_fg)));
    draw();
}

pub fn selection_color() -> Color {
    INK.get().0
}

pub fn with_control_outline(canvas: &PreviewCanvas, draw: impl FnOnce(&PreviewCanvas)) {
    ika::overlay::with_control_outline(canvas, selection_color(), draw);
}

pub fn draw_rotation_handle(canvas: &PreviewCanvas, position: Vec2) {
    let (accent, foreground) = INK.get();
    ika::overlay::draw_rotation_handle(canvas, position, accent, foreground);
}

pub fn draw_anchor(canvas: &PreviewCanvas, position: Vec2) {
    ika::overlay::draw_anchor(canvas, position, selection_color());
}
