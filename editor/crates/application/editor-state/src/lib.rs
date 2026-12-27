pub mod live_state;
pub use shrimply_playback as playback_state;
pub use shrimply_settings as app_settings;

use std::{cell::RefCell, rc::Rc};

pub mod manim_status {
    use super::{Rc, RefCell};
    pub use shrimply_manim_state::{Update, error, parameters, set_parameters};

    pub fn apply(
        project: &Rc<RefCell<shrimply_project_document::project::Project>>,
        player: &crate::playback_state::SharedPlaybackState,
        update: Update,
    ) {
        let result = shrimply_manim_state::apply(&mut project.borrow_mut(), update);
        if let Some(result) = result {
            crate::playback_state::refresh_project(
                player,
                crate::playback_state::ProjectChange {
                    duration: result.duration,
                    video: result.video,
                    inspector: result.inspector,
                    ..Default::default()
                },
            );
        }
    }
}

pub mod preview_focus {
    use super::{Rc, RefCell};

    pub use shrimply_preview_provider::{PreviewFacetKey, PreviewTarget};
    use shrimply_project_document::project::ItemAddress;

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct FocusedPreview {
        pub item: ItemAddress,
        pub card_key: String,
        pub target: PreviewTarget,
    }

    pub type SharedPreviewFocus = Rc<RefCell<PreviewFocusState>>;

    #[derive(Default)]
    pub struct PreviewFocusState(Option<FocusedPreview>);

    pub fn new() -> SharedPreviewFocus {
        Rc::default()
    }

    pub fn snapshot(state: &SharedPreviewFocus) -> Option<FocusedPreview> {
        state.borrow().0.clone()
    }

    pub fn set(state: &SharedPreviewFocus, focused: FocusedPreview) {
        state.borrow_mut().0 = Some(focused);
    }

    pub fn clear(state: &SharedPreviewFocus) {
        state.borrow_mut().0 = None;
    }
}

/// Resolve stable selection addresses against the restored document before
/// notifying the inspector, preview, or timeline of the history change.
pub fn change_history(
    project: &Rc<RefCell<shrimply_project_document::project::Project>>,
    player: &playback_state::SharedPlaybackState,
    selection: &shrimply_timeline_edit::selection_state::SharedSelectionState,
    redo: bool,
) {
    use playback_state::{ProjectChange, refresh_project};
    use shrimply_project_document::project::{redo as redo_edit, undo};
    use shrimply_timeline_edit::selection_state::EditorSelection;
    let active = project.borrow().active_sequence();
    let captured = EditorSelection::capture(selection, &project.borrow());
    let change = if redo { redo_edit } else { undo };
    if !change(&mut project.borrow_mut()) {
        return;
    }
    let (duration, frame_rate, cursor) = {
        let project = project.borrow();
        captured.reconcile(&project).restore(selection, &project);
        (
            project.duration(),
            project.fps,
            (active != project.active_sequence())
                .then(|| project.cursor_position.unwrap_or_default()),
        )
    };
    refresh_project(
        player,
        ProjectChange {
            duration: Some(duration),
            frame_rate: Some(frame_rate),
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            video: true,
            captions: true,
            inspector: true,
            ..Default::default()
        },
    );
    if let Some(cursor) = cursor {
        playback_state::seek_time(player, cursor);
    }
}
