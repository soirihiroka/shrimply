use serde::{Deserialize, Serialize};

use super::{
    Connection, SharedPreferences, notify_listeners, read_string_or_default, write_string,
};

const KEY: &str = "editor_layout";
const DEFAULT_INSPECTOR_WIDTH: f32 = shrimply_components_nori::layout::INSPECTOR_MIN_WIDTH;

/// Desired layout, independent of temporary viewport constraints and fullscreen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EditorLayout {
    pub inspector_visible: bool,
    pub timeline_visible: bool,
    pub inspector_width: f32,
    /// Share of pane content height, excluding the native divider.
    pub timeline_fraction: f32,
    pub timeline_tools_visible: bool,
    pub timeline_track_controls_visible: bool,
    pub timeline_audio_monitor_visible: bool,
}

impl Default for EditorLayout {
    fn default() -> Self {
        Self {
            inspector_visible: true,
            timeline_visible: true,
            inspector_width: DEFAULT_INSPECTOR_WIDTH,
            timeline_fraction: 0.4,
            timeline_tools_visible: true,
            timeline_track_controls_visible: true,
            timeline_audio_monitor_visible: true,
        }
    }
}

impl EditorLayout {
    fn validate(&mut self) -> Result<(), String> {
        if !self.inspector_width.is_finite() || !self.timeline_fraction.is_finite() {
            return Err("editor layout dimensions must be finite".into());
        }
        self.inspector_width = self.inspector_width.clamp(DEFAULT_INSPECTOR_WIDTH, 4096.0);
        self.timeline_fraction = self.timeline_fraction.clamp(0.05, 0.95);
        Ok(())
    }

    fn parse(text: &str) -> Option<Self> {
        let mut layout: Self = serde_json::from_str(text).ok()?;
        layout.validate().ok()?;
        Some(layout)
    }
}

pub(super) fn load(conn: Option<&Connection>) -> EditorLayout {
    conn.and_then(|conn| {
        EditorLayout::parse(&read_string_or_default(conn, KEY, "{}", |s| {
            EditorLayout::parse(s).is_some()
        }))
    })
    .unwrap_or_default()
}

/// Persist once at a user toggle or the end of native divider tracking.
pub fn update_editor_layout(
    store: &SharedPreferences,
    update: impl FnOnce(&mut EditorLayout),
) -> Result<EditorLayout, String> {
    let mut state = store.borrow_mut();
    let mut layout = state.snapshot.editor_layout;
    update(&mut layout);
    layout.validate()?;
    if layout == state.snapshot.editor_layout {
        return Ok(layout);
    }
    if let Some(conn) = &state.conn {
        let json = serde_json::to_string(&layout).expect("serialize editor layout");
        write_string(conn, KEY, &json).map_err(|error| error.to_string())?;
    }
    state.snapshot.editor_layout = layout;
    notify_listeners(state);
    Ok(layout)
}
