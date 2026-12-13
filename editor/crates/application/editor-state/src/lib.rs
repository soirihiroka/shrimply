pub mod live_state;
pub use shrimply_player_core as player_state;
pub use shrimply_preferences_core as preferences;

use std::{cell::RefCell, rc::Rc};

pub mod manim_status {
    use super::{Rc, RefCell};
    pub use shrimply_manim_state::{Update, error, parameters, set_parameters};

    pub fn apply(
        project: &Rc<RefCell<shrimply_project_document::project::Project>>,
        player: &crate::player_state::SharedPlayerState,
        update: Update,
    ) {
        if let Some(result) = shrimply_manim_state::apply(&mut project.borrow_mut(), update) {
            crate::player_state::refresh_project(
                player,
                crate::player_state::ProjectChange {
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

    pub use shrimply_preview_provider_nori::{PreviewFacetKey, PreviewTarget};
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

pub mod shortcuts {
    use crate::{player_state, preferences::shortcuts::Command};

    pub fn playback(player: &player_state::SharedPlayerState, command: Command) {
        match command {
            Command::PlayPause => player_state::toggle_playing(player),
            Command::StepPlayback => player_state::step_playback_speed_forward(player),
            Command::PreviousFrame => player_state::step_frames(player, -1),
            Command::NextFrame => player_state::step_frames(player, 1),
            _ => unreachable!("playback shortcut"),
        }
    }
}

/// Resolve stable selection addresses against the restored document before
/// notifying the inspector, preview, or timeline of the history change.
pub fn change_history(
    project: &Rc<RefCell<shrimply_project_document::project::Project>>,
    player: &player_state::SharedPlayerState,
    selection: &shrimply_timeline_edit::selection_state::SharedSelectionState,
    redo: bool,
) {
    use player_state::{ProjectChange, refresh_project};
    use shrimply_project_document::project::{redo as redo_edit, undo};
    use shrimply_timeline_edit::selection_state::EditorSelection;
    let captured = EditorSelection::capture(selection, &project.borrow());
    let change = if redo { redo_edit } else { undo };
    if !change(&mut project.borrow_mut()) {
        return;
    }
    let (duration, frame_rate) = {
        let project = project.borrow();
        captured.reconcile(&project).restore(selection, &project);
        (project.duration(), project.fps)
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
}
