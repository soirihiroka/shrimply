/// Application settings, project settings and keyboard shortcuts share
/// the same navigation split. Sidebar limits and breakpoint are in sp.
pub mod category_dialog {
    pub const WIDTH: i32 = 880;
    pub const HEIGHT: i32 = 620;
    pub use nori_ui::split_view::settings::*;
}

pub const PANEL_ANIMATION_DURATION_MS: u32 = 250;
pub const INSPECTOR_MIN_WIDTH: f32 = 320.0;
pub const MIN_PREVIEW_WIDTH: f32 = 360.0;

const TRANSPORT_ROW_MIN_WIDTH: f32 = 520.0;
const SCOPES_WIDTH: f32 = 320.0;
const SCOPES_MIN_WIDTH: f32 = 200.;

pub fn scopes_width(available: f32, preferred: f32) -> f32 {
    let desired = if preferred > 0. {
        preferred
    } else {
        SCOPES_WIDTH
    };
    let minimum = SCOPES_MIN_WIDTH.min(available * 0.5);
    desired.clamp(minimum, (available - MIN_PREVIEW_WIDTH).max(minimum))
}

pub fn transport_stacked(width: f32) -> bool {
    width < TRANSPORT_ROW_MIN_WIDTH
}

pub fn menu_uses_bottom_sheet(input_source: &str) -> bool {
    match input_source {
        "touch" | "pen" => true,
        "pointer" | "keyboard" => false,
        _ => panic!("unknown menu input source: {input_source}"),
    }
}
