use super::{
    activate_timeline_context_menu_item, clip_speed_dialog_values, finish_clip_speed_dialog,
    scope_menu, timeline_context_menu_text, timeline_key,
};

#[cxx::bridge(namespace = "shrimply")]
pub(crate) mod ffi {
    enum TimelineActionResult {
        Completed,
        CopyFrame,
        SaveFrame,
        Error,
        ShowInFolder,
        ConfirmDeleteTrack,
        SetClipboardMarker,
        PasteClipboard,
        AdjustClipSpeed,
        Unhandled,
    }

    #[derive(Default)]
    struct TimelineMenuText {
        label: String,
        icon: String,
    }

    struct ClipSpeedDialogValues {
        title: String,
        percentage: f64,
        minimum: f64,
        maximum: f64,
        step: f64,
    }

    struct ScopeMenuItem {
        label: String,
        tag: i32,
        checked: bool,
    }

    extern "Rust" {
        fn activate_timeline_context_menu_item(index: usize) -> TimelineActionResult;
        fn timeline_key(key: u32, flags: u32, cancel: bool) -> TimelineActionResult;
        fn timeline_context_menu_text(index: usize) -> TimelineMenuText;
        fn clip_speed_dialog_values() -> ClipSpeedDialogValues;
        fn finish_clip_speed_dialog(apply: bool, percentage: f64);
        fn scope_menu() -> Vec<ScopeMenuItem>;
    }
}
