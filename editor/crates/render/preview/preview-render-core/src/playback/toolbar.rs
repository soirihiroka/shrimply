//! Preview status and completed-render throughput shared by native toolbars.
use std::time::Duration;

use panko_core::Fraction;
use shrimply_preview_provider_nori::playback::{
    LoadingIndicator, playback_speed_label, rendered_frame_rate_label,
};

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RailSlot {
    Status,
    FrameRate,
    Speed,
    Divider,
    Guides,
    TextSelection,
}

/// Shared preview rail structure and logical sizes. Profiles retain each
/// host's existing control footprint, including Android's touch targets.
#[derive(Clone, Copy, serde::Serialize)]
pub struct SideRail {
    pub width: i32,
    pub slot_size: i32,
    pub compact_slot_size: i32,
    pub padding: i32,
    pub spacing: i32,
    pub content_padding: i32,
    pub radius: i32,
    pub icon_size: i32,
    pub spinner_size: i32,
    pub fps_font_size: i32,
    pub slots: [RailSlot; 6],
}

impl SideRail {
    pub const GTK: Self = Self {
        width: 44,
        slot_size: 32,
        compact_slot_size: 32,
        padding: 2,
        spacing: 6,
        content_padding: 4,
        radius: 8,
        icon_size: 16,
        spinner_size: 16,
        fps_font_size: 10,
        slots: [
            RailSlot::Status,
            RailSlot::FrameRate,
            RailSlot::Speed,
            RailSlot::Divider,
            RailSlot::Guides,
            RailSlot::TextSelection,
        ],
    };
    pub const QT: Self = Self {
        padding: 4,
        spacing: 5,
        content_padding: 0,
        ..Self::GTK
    };
    pub const APPKIT: Self = Self {
        slot_size: 28,
        compact_slot_size: 28,
        padding: 6,
        content_padding: 0,
        radius: 7,
        ..Self::GTK
    };
    pub const ANDROID: Self = Self {
        width: 48,
        slot_size: 48,
        compact_slot_size: 40,
        padding: 0,
        spacing: 0,
        ..Self::GTK
    };

    pub const fn content_size(self) -> i32 {
        self.slot_size - 2 * self.content_padding
    }
}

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
pub const COPY_TEXT_LABEL: &str = "Copy";
pub const CREATE_SELECTION_LABEL: &str = "Create Selection";
pub const RECOGNIZING_TEXT_LABEL: &str = "Recognizing preview text…";

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct TextSelection {
    pub available: bool,
    pub enabled: bool,
    pub recognizing: bool,
}

#[derive(Default)]
pub(super) struct Toolbar {
    indicator: LoadingIndicator,
    pub(super) render_loading: bool,
    loading: bool,
    frame_rate: Option<String>,
}

pub struct Presentation {
    pub loading: bool,
    pub loading_status: String,
    pub status: String,
    pub frame_rate: String,
    pub frame_rate_tooltip: String,
    pub speed: String,
    pub speed_tooltip: String,
    pub guides: String,
}

impl Toolbar {
    pub(super) fn update(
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

    pub(super) fn presentation(&self, speed: Fraction) -> Presentation {
        let loading_status = shrimply_i18n::text("Loading preview").into_owned();
        Presentation {
            loading: self.loading,
            status: if self.loading {
                loading_status.clone()
            } else {
                shrimply_i18n::text("Preview ready").into_owned()
            },
            loading_status,
            frame_rate: self
                .frame_rate
                .clone()
                .unwrap_or_else(|| shrimply_i18n::text("--").into_owned()),
            frame_rate_tooltip: shrimply_i18n::text("Frame rate").into_owned(),
            speed: playback_speed_label(speed),
            speed_tooltip: shrimply_i18n::text("Playback speed").into_owned(),
            guides: shrimply_i18n::text("Guide").into_owned(),
        }
    }
}

impl Default for Presentation {
    fn default() -> Self {
        Self::idle(Fraction::from(1_u64))
    }
}

impl Presentation {
    pub fn idle(speed: Fraction) -> Self {
        Toolbar::default().presentation(speed)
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

/// Image services are advertised only by hosts that can actually provide them.
pub fn context_menu(
    preferences: &shrimply_preferences_core::SharedPreferences,
    image_services: bool,
) -> Vec<ContextItem> {
    let mut items = Vec::new();
    if image_services {
        items.extend([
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
        ]);
    }
    items.push(ContextItem {
        action: ContextAction::ShowPreviewControls,
        label: shrimply_i18n::text(
            shrimply_preferences_core::PreferenceId::PreviewControlsVisible
                .presentation()
                .label,
        )
        .into_owned(),
        checked: Some(shrimply_preferences_core::snapshot(preferences).preview_controls_visible),
    });
    items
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
