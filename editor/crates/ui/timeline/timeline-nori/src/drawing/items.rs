#[path = "audio_items.rs"]
mod audio;
#[path = "item_decoration.rs"]
mod decoration;
use crate::paint::visual_items as visual;

pub(super) use audio::*;
pub use decoration::*;
pub use decoration::{row_screen_y, row_y};
pub(super) use visual::*;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn draw_live_playback_lock(
    painter: &crate::TimelinePainter,
    item: &crate::project::VideoItem,
    bounds: crate::Rect,
) {
    if item.is_live() && shrimply_project_service::live::playback_owned_remotely(item.id) {
        super::draw_item_lock(painter, bounds, crate::Color::BLUE1);
    }
}
