use nori_signals::{Memo, ReadSignal, Runtime};
use shrimply_preferences_core::{self as preferences, PreferencesSnapshot, SharedPreferences};

mod menu;
pub use menu::*;
pub mod audio_selection;
pub mod caption_speech;
mod cues;
pub mod import;
#[cfg(not(target_arch = "wasm32"))]
pub mod recording;
pub mod video_selection;
pub use scene::TrackAddOutcome;
pub use shrimply_timeline_edit::{
    TrackAddAction, TrackAddMenuEntry, TrackAddSettings, track_add_menu,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CursorTool {
    #[default]
    Pointer,
    Cut,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DragCollisionMode {
    #[default]
    Overwrite,
    Block,
    NewTrack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ToolState {
    pub snap_radius_px: Option<u32>,
    pub beat_grid: bool,
    pub cursor: CursorTool,
    pub drag_collision: DragCollisionMode,
}

impl ToolState {
    pub fn from_preferences(preferences: &PreferencesSnapshot) -> Self {
        Self {
            snap_radius_px: preferences.snap_radius_px(),
            beat_grid: preferences.timeline_beat_grid == "true",
            cursor: if preferences.timeline_cursor == "cut" {
                CursorTool::Cut
            } else {
                CursorTool::Pointer
            },
            drag_collision: match preferences.timeline_drag_collision_mode.as_str() {
                "block" => DragCollisionMode::Block,
                "new_track" => DragCollisionMode::NewTrack,
                _ => DragCollisionMode::Overwrite,
            },
        }
    }
}

pub struct TimelinePreferences {
    pub store: SharedPreferences,
    pub snapshot: ReadSignal<PreferencesSnapshot>,
    pub tools: Memo<ToolState>,
    pub runtime: Runtime,
}

/// Tools in timeline rail order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimelineTool {
    Magnet,
    Pointer,
    Cut,
    Overwrite,
    Block,
    NewTrack,
}

pub struct ToolDescription {
    pub id: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    pub section: u8,
}

impl TimelineTool {
    pub const ALL: [Self; 6] = [
        Self::Magnet,
        Self::Pointer,
        Self::Cut,
        Self::Overwrite,
        Self::Block,
        Self::NewTrack,
    ];

    pub const fn description(self) -> ToolDescription {
        let (id, icon, label, section) = match self {
            Self::Magnet => ("magnet", "magnet-45-symbolic", "Magnet", 0),
            Self::Pointer => ("pointer", "pointer-left-symbolic", "Pointer", 1),
            Self::Cut => ("cut", "edit-cut-symbolic", "Cut", 1),
            Self::Overwrite => ("overwrite", "track-insert-symbolic", "Overwrite/Insert", 2),
            Self::Block => ("block", "track-block-symbolic", "Block", 2),
            Self::NewTrack => ("new-track", "track-move-above-symbolic", "New Track", 2),
        };
        ToolDescription {
            id,
            icon,
            label,
            section,
        }
    }

    pub fn active(self, state: ToolState) -> bool {
        match self {
            Self::Magnet => state.snap_radius_px.is_some(),
            Self::Pointer => state.cursor == CursorTool::Pointer,
            Self::Cut => state.cursor == CursorTool::Cut,
            Self::Overwrite => state.drag_collision == DragCollisionMode::Overwrite,
            Self::Block => state.drag_collision == DragCollisionMode::Block,
            Self::NewTrack => state.drag_collision == DragCollisionMode::NewTrack,
        }
    }

    fn activate(self, store: &SharedPreferences, selected: bool) {
        match self {
            Self::Magnet => preferences::set_timeline_magnet(store, !selected),
            Self::Pointer => preferences::set_timeline_cursor(store, "pointer"),
            Self::Cut => preferences::set_timeline_cursor(store, "cut"),
            Self::Overwrite => preferences::set_timeline_drag_collision_mode(store, "overwrite"),
            Self::Block => preferences::set_timeline_drag_collision_mode(store, "block"),
            Self::NewTrack => preferences::set_timeline_drag_collision_mode(store, "new_track"),
        }
    }
}

use hashbrown::HashMap;
use nori::animation::Instant;
pub use panko::Color;
pub use panko_core::Fraction;
pub use shrimply_audio_engine as audio;
pub use shrimply_components_nori::{canvas as renderer, cursor};
pub use shrimply_project_document::{caption, project, time_format, timeline_search};
pub use shrimply_timeline_edit::{edit, selection_state};
pub mod math;
pub mod scene;
pub mod selection;
pub mod tools;
use audio::beat::BeatMap;
use audio::waveform::{self, WaveformMap};
use project::{AudioItem, Project, Time, TransitionSide, VideoItemContent};
use renderer::{FontId, Painter, Rect, Stroke, Vec2, vec2};
use shrimply_playback_performance as playback_performance;
use shrimply_timeline_edit::TrackGap;
pub use shrimply_timeline_edit::TrackKey;
pub mod beat_grid;
pub mod dragging;
pub mod draw_state;
pub mod drawing;
pub mod drop_area;
#[cfg(not(target_arch = "wasm32"))]
pub mod external_content;
pub mod folded_sequence;
pub mod geometry;
mod import_placement;
pub mod items;
pub mod metrics;
mod performance;
mod rows;
pub use drawing::ruler;
pub mod timeline_operation;
pub mod track_controls;
pub mod view;
use draw_state::*;
use geometry::*;
use items::{
    DragIndicator, DragPreviewStatus, DraggedGroup, ItemKey, ResizeDrag, TrackKind,
    fitted_transition_durations, is_item_dragged, is_item_selected, resize_item_times,
    row_for_track, target_item_times, target_track_index, transition_durations,
};
use math::{row_screen_y, row_y};
use metrics::*;
use track_controls::*;
use view::*;

pub mod import_queue;

pub mod transitions;

pub mod caption_creation;
pub mod cutting;
pub mod snapping;
