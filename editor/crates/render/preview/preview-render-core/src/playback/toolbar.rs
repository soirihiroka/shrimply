//! Preview status and completed-render throughput shared by native toolbars.
use std::time::Duration;

use shrimply_preview_provider_nori::playback::{LoadingIndicator, rendered_frame_rate_label};
pub use shrimply_preview_provider_nori::playback::{STEP_REPEAT_TICK, playback_speed_label};

#[derive(Clone, Copy)]
pub enum RailSlot {
    Status,
    FrameRate,
    Speed,
    Divider,
    Guides,
    TextSelection,
}

pub const RAIL_SLOTS: [RailSlot; 6] = [
    RailSlot::Status,
    RailSlot::FrameRate,
    RailSlot::Speed,
    RailSlot::Divider,
    RailSlot::Guides,
    RailSlot::TextSelection,
];

pub const READY_ICON: &str = "object-select-symbolic";
pub const GUIDE_ICON: &str = "ruler-angled-symbolic";
pub const PLAY_ICON: &str = "media-playback-start-symbolic";
pub const PAUSE_ICON: &str = "media-playback-pause-symbolic";
pub const STEP_BACK_ICON: &str = "media-seek-backward-symbolic";
pub const STEP_FORWARD_ICON: &str = "media-seek-forward-symbolic";
pub const FULLSCREEN_ICON: &str = "view-fullscreen-symbolic";
pub const RESTORE_ICON: &str = "view-restore-symbolic";
pub const TEXT_SELECTION_ICON: &str = "scanner-symbolic";
pub const TEXT_SELECTION_LABEL: &str = "Text Selection";

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct TextSelection {
    pub available: bool,
    pub enabled: bool,
    pub recognizing: bool,
}

#[derive(Default)]
pub struct Toolbar {
    indicator: LoadingIndicator,
    render_loading: bool,
    loading: bool,
    frame_rate: Option<String>,
}

impl Toolbar {
    pub fn update(
        &mut self,
        loading: Option<bool>,
        render_elapsed: Option<Duration>,
        lagging: bool,
    ) -> bool {
        if let Some(loading) = loading {
            self.render_loading = loading;
        }
        let loading = self.indicator.update(self.render_loading || lagging);
        let mut changed = std::mem::replace(&mut self.loading, loading) != loading;
        if let Some(rate) = render_elapsed.and_then(rendered_frame_rate_label)
            && self.frame_rate.as_ref() != Some(&rate)
        {
            self.frame_rate = Some(rate);
            changed = true;
        }
        changed
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn frame_rate(&self) -> std::borrow::Cow<'_, str> {
        self.frame_rate
            .as_deref()
            .map_or_else(|| shrimply_i18n::text("--"), std::borrow::Cow::Borrowed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextAction {
    CopyImage,
    SaveImage,
    ShowPreviewControls,
}

pub struct ContextItem {
    pub action: ContextAction,
    pub label: String,
    pub checked: Option<bool>,
}

pub enum ContextRequest {
    CopyImage,
    SaveImage,
}

impl ContextAction {
    pub fn id(self) -> &'static str {
        match self {
            Self::CopyImage => "copy-image",
            Self::SaveImage => "save-image",
            Self::ShowPreviewControls => "show-preview-controls",
        }
    }

    pub fn activate(
        self,
        preferences: &shrimply_preferences_core::SharedPreferences,
    ) -> Option<ContextRequest> {
        match self {
            Self::CopyImage => Some(ContextRequest::CopyImage),
            Self::SaveImage => Some(ContextRequest::SaveImage),
            Self::ShowPreviewControls => {
                shrimply_preferences_core::set_preview_controls_visible(
                    preferences,
                    !shrimply_preferences_core::snapshot(preferences).preview_controls_visible,
                );
                None
            }
        }
    }
}

pub fn context_menu(
    preferences: &shrimply_preferences_core::SharedPreferences,
) -> [ContextItem; 3] {
    [
        ContextItem {
            action: ContextAction::CopyImage,
            label: shrimply_i18n::text("Copy Preview Image").into_owned(),
            checked: None,
        },
        ContextItem {
            action: ContextAction::SaveImage,
            label: shrimply_i18n::text("Save Preview Image…").into_owned(),
            checked: None,
        },
        ContextItem {
            action: ContextAction::ShowPreviewControls,
            label: shrimply_i18n::text(
                shrimply_preferences_core::PreferenceId::PreviewControlsVisible
                    .presentation()
                    .label,
            )
            .into_owned(),
            checked: Some(
                shrimply_preferences_core::snapshot(preferences).preview_controls_visible,
            ),
        },
    ]
}

#[cfg(test)]
mod playback_tests {
    use super::*;

    #[test]
    fn frame_rate_updates_from_each_render_and_persists_without_frames() {
        let mut toolbar = Toolbar::default();
        assert!(toolbar.update(None, Some(Duration::from_millis(20)), false));
        assert_eq!(toolbar.frame_rate.as_deref(), Some("50"));
        assert!(!toolbar.update(None, None, false));
        assert_eq!(toolbar.frame_rate.as_deref(), Some("50"));
        assert!(toolbar.update(None, Some(Duration::from_millis(40)), false));
        assert_eq!(toolbar.frame_rate.as_deref(), Some("25"));
    }
}
