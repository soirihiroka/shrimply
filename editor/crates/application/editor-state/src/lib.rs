pub mod live_state;
pub mod manim_status;
pub use shrimply_player_core as player_state;
pub use shrimply_preferences_core as preferences;
pub mod preview_focus;
pub mod shortcuts;

/// Resolve stable selection addresses against the restored document before
/// notifying the inspector, preview, or timeline of the history change.
pub fn change_history(
    project: &std::rc::Rc<std::cell::RefCell<shrimply_project_document::project::Project>>,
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
            live_preview: false,
            captions: true,
            inspector: true,
            ..Default::default()
        },
    );
}
