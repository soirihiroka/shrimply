use crate::TrackAddAction;
use shrimply_player_core::{self as player_state, SharedPlayerState};
use shrimply_project_document::Project;
use shrimply_timeline_edit::TrackKey;
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use std::cell::RefCell;
use std::rc::Rc;

pub use shrimply_timeline_edit::TrackAddSettings;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackAddOutcome {
    Import,
    Changed,
    Unchanged,
}

pub fn activate_track_add_checked_at(
    project: &Rc<RefCell<Project>>,
    player_state: &SharedPlayerState,
    selection_state: &SharedSelectionState,
    key: TrackKey,
    action: TrackAddAction,
    settings: TrackAddSettings<'_>,
    position: crate::project::Time,
) -> Result<TrackAddOutcome, String> {
    if action == TrackAddAction::Import {
        return Ok(TrackAddOutcome::Import);
    }
    let mut edited = project.borrow().clone();
    let Some(item) = shrimply_timeline_edit::insert_track_add(
        &mut edited,
        key,
        action,
        position,
        settings,
        None,
    )?
    else {
        return Ok(TrackAddOutcome::Unchanged);
    };
    #[cfg(not(target_arch = "wasm32"))]
    shrimply_project_service::live::bind_new_clip(&mut edited, &item);
    let duration = edited.duration();
    shrimply_project_document::project::commit_edit_checked(&edited, "create-generated-item")?;
    *project.borrow_mut() = edited;
    selection_state::select_item_address(selection_state, &project.borrow(), item);
    player_state::refresh_project(
        player_state,
        crate::scene::project_change_for_kinds(Some(duration), [key.kind], true, true),
    );
    Ok(TrackAddOutcome::Changed)
}
