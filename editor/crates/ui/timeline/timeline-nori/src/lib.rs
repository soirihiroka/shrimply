use shrimply_preferences_core::{self as preferences, PreferencesSnapshot, SharedPreferences};

mod menu;
pub use menu::*;
pub mod audio_selection;
#[cfg(not(target_arch = "wasm32"))]
pub mod caption_speech;
#[cfg(not(target_arch = "wasm32"))]
pub mod import;
#[cfg(not(target_arch = "wasm32"))]
pub mod recording;
#[cfg(not(target_arch = "wasm32"))]
pub mod silence;
mod track_add;
#[cfg(not(target_arch = "wasm32"))]
pub mod transcription;
pub mod video_selection;
pub use track_add::*;

pub use shrimply_timeline_edit::{TrackAddAction, TrackAddMenuEntry, track_add_menu};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum CursorTool {
    #[default]
    Pointer,
    Cut,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum DragCollisionMode {
    #[default]
    Overwrite,
    Block,
    NewTrack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ToolState {
    pub magnet: bool,
    pub beat_grid: bool,
    pub cursor: CursorTool,
    pub drag_collision: DragCollisionMode,
}

impl ToolState {
    pub fn from_preferences(preferences: &PreferencesSnapshot) -> Self {
        Self {
            magnet: preferences.timeline_magnet == "true",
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

#[derive(Clone)]
pub struct TimelineTools {
    preferences: SharedPreferences,
}

impl TimelineTools {
    pub fn new(preferences: SharedPreferences) -> Self {
        Self { preferences }
    }

    pub fn state(&self) -> ToolState {
        ToolState::from_preferences(&preferences::snapshot(&self.preferences))
    }

    pub fn set_magnet(&self, enabled: bool) {
        preferences::set_timeline_magnet(&self.preferences, enabled);
    }

    pub fn set_cursor(&self, cursor: CursorTool) {
        preferences::set_timeline_cursor(
            &self.preferences,
            match cursor {
                CursorTool::Pointer => "pointer",
                CursorTool::Cut => "cut",
            },
        );
    }

    pub fn set_drag_collision(&self, mode: DragCollisionMode) {
        preferences::set_timeline_drag_collision_mode(
            &self.preferences,
            match mode {
                DragCollisionMode::Overwrite => "overwrite",
                DragCollisionMode::Block => "block",
                DragCollisionMode::NewTrack => "new_track",
            },
        );
    }
}

/// Ordered GTK sidebar tools, shared by native shells.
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

    pub fn description(self) -> ToolDescription {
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
            Self::Magnet => state.magnet,
            Self::Pointer => state.cursor == CursorTool::Pointer,
            Self::Cut => state.cursor == CursorTool::Cut,
            Self::Overwrite => state.drag_collision == DragCollisionMode::Overwrite,
            Self::Block => state.drag_collision == DragCollisionMode::Block,
            Self::NewTrack => state.drag_collision == DragCollisionMode::NewTrack,
        }
    }

    pub fn activate(self, tools: &TimelineTools) {
        match self {
            Self::Magnet => tools.set_magnet(!tools.state().magnet),
            Self::Pointer => tools.set_cursor(CursorTool::Pointer),
            Self::Cut => tools.set_cursor(CursorTool::Cut),
            Self::Overwrite => tools.set_drag_collision(DragCollisionMode::Overwrite),
            Self::Block => tools.set_drag_collision(DragCollisionMode::Block),
            Self::NewTrack => tools.set_drag_collision(DragCollisionMode::NewTrack),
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
#[cfg(not(target_arch = "wasm32"))]
use audio::beat::BeatMap;
use audio::waveform::{self, WaveformMap};
use project::{
    AudioItem, Project, Time, TransitionSide, VideoItemContent, media_item_natural_end_position,
    media_natural_end_interval, media_real_span,
};
use renderer::{FontId, Rect, Stroke, StrokeKind, TimelinePainter, Vec2, vec2};
pub use shrimply_cross_ui_theme as theme;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_playback_performance as playback_performance;
use shrimply_timeline_edit::TrackGap;
pub use shrimply_timeline_edit::TrackKey;
#[cfg(not(target_arch = "wasm32"))]
pub mod beat_grid;
pub mod dragging;
pub mod draw_state;
pub mod drawing;
pub mod drop_area;
#[cfg(not(target_arch = "wasm32"))]
pub mod external_content;
pub mod folded_sequence;
pub mod geometry;
#[cfg(not(target_arch = "wasm32"))]
mod import_placement;
pub mod items;
pub mod metrics;
mod paint;
#[cfg(not(target_arch = "wasm32"))]
mod performance;
pub use paint::ruler;
pub mod timeline_operation;
pub mod track_controls;
pub mod view;
use draw_state::*;
#[cfg(not(target_arch = "wasm32"))]
use drawing::row_screen_y;
use drawing::row_y;
use geometry::*;
use items::{
    DragIndicator, DragPreviewStatus, DraggedGroup, ItemKey, ResizeDrag, TrackKind,
    fitted_transition_durations, is_item_dragged, is_item_selected, resize_item_times,
    row_for_track, target_item_times, target_track_index, transition_durations,
};
use metrics::*;
#[cfg(not(target_arch = "wasm32"))]
use project::{CaptionItem, CommentItem};
use track_controls::*;
use view::*;

#[cfg(not(target_arch = "wasm32"))]
pub mod import_queue;

pub mod transitions;

pub mod caption_creation;
pub mod cutting;
pub mod snapping;
