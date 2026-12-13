pub const CONTROL_ROW_LABEL_COLUMNS: usize = 13;
pub const CONTROL_ROW_GAP: i32 = 6;

/// Application settings, project settings and keyboard shortcuts share
/// the same navigation split. Sidebar limits and breakpoint are in sp.
pub mod category_dialog {
    pub const WIDTH: i32 = 880;
    pub const HEIGHT: i32 = 620;
    pub const SIDEBAR_MIN: f32 = 210.;
    pub const SIDEBAR_MAX: f32 = 244.;
    pub const SIDEBAR_FRACTION: f32 = 0.25;
    pub const COLLAPSE_WIDTH: f32 = 550.;
}

/// Shared panel timing; GTK uses AdwTimedAnimation with its ease-out-cubic default.
pub const PANEL_ANIMATION_DURATION_MS: u32 = 250;

const COMPACT_CONTROLS_WIDTH: f32 = 600.0;
const COMPACT_CONTROLS_HEIGHT: f32 = 480.0;
pub const INSPECTOR_MIN_WIDTH: f32 = 320.0;
pub const MIN_PREVIEW_WIDTH: f32 = 360.0;
pub const PANEL_DIVIDER_WIDTH: f32 = 1.0;
pub const INSPECTOR_OVERLAY_WIDTH: f32 =
    INSPECTOR_MIN_WIDTH + MIN_PREVIEW_WIDTH + PANEL_DIVIDER_WIDTH;
pub const TRANSPORT_ROW_MIN_WIDTH: f32 = 520.0;
pub const TRANSPORT_TIME_COLUMNS: i32 = 34;
const SCOPES_WIDTH: f32 = 320.0;
const SCOPES_HEIGHT: f32 = 180.0;
pub const SCOPES_MIN_EXTENT: f32 = 80.0;
pub const SCOPES_STACK_WIDTH: f32 = scopes_stack_width(PANEL_DIVIDER_WIDTH);

const fn scopes_stack_width(divider: f32) -> f32 {
    MIN_PREVIEW_WIDTH + SCOPES_WIDTH + divider
}

pub fn scopes_stacked(width: f32) -> bool {
    scopes_stacked_with_divider(width, PANEL_DIVIDER_WIDTH)
}

pub fn scopes_stacked_with_divider(width: f32, divider: f32) -> bool {
    width < scopes_stack_width(divider)
}

pub fn scopes_extent(total: f32, stacked: bool, preferred: f32) -> f32 {
    scopes_extent_with_divider(total, stacked, preferred, PANEL_DIVIDER_WIDTH)
}

pub fn scopes_extent_with_divider(total: f32, stacked: bool, preferred: f32, divider: f32) -> f32 {
    let (default, limit) = if stacked {
        (SCOPES_HEIGHT, total / 2.0 - divider)
    } else {
        (SCOPES_WIDTH, total - MIN_PREVIEW_WIDTH - divider)
    };
    let limit = limit.max(0.0);
    let desired = if preferred > 0.0 { preferred } else { default };
    desired.clamp(SCOPES_MIN_EXTENT.min(limit), limit)
}

pub fn inspector_overlay(window_width: f32) -> bool {
    window_width < INSPECTOR_OVERLAY_WIDTH
}

pub fn inspector_max_width(window_width: f32) -> f32 {
    if inspector_overlay(window_width) {
        window_width.max(0.0)
    } else {
        (window_width - MIN_PREVIEW_WIDTH - PANEL_DIVIDER_WIDTH).max(0.0)
    }
}

pub fn transport_stacked(width: f32) -> bool {
    width < TRANSPORT_ROW_MIN_WIDTH
}

pub fn compact_controls(width: f32, height: f32) -> bool {
    width < COMPACT_CONTROLS_WIDTH || height < COMPACT_CONTROLS_HEIGHT
}

pub fn menu_uses_bottom_sheet(input_source: &str) -> bool {
    match input_source {
        "touch" | "pen" => true,
        "pointer" | "keyboard" => false,
        _ => panic!("unknown menu input source: {input_source}"),
    }
}
