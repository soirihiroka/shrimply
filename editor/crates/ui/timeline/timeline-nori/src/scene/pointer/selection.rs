use super::*;

pub(crate) use crate::selection::select_item_in_context;
pub(in crate::scene) use crate::cutting::timeline_cut;
pub(in crate::scene) use crate::track_controls::select_track;

pub(in crate::scene) fn activate_track_button(runtime: &mut Scene, (key, action): TrackButtonId) {
    let position = player_state::current_time(&runtime.player);
    match action {
        TrackLabelAction::Toggle => runtime.pending_track_toggle = Some(key),
        TrackLabelAction::AudioRecord => {
            runtime.pending_audio_record = Some(TrackRecordingRequest { key, position });
        }
        TrackLabelAction::VideoRecord => {
            runtime.pending_video_record = Some(TrackRecordingRequest { key, position });
        }
        TrackLabelAction::Add => {
            let selected_tracks = selection_state::selected_tracks(&runtime.selection);
            let button_bounds =
                track_controls::track_button_bounds(&runtime.project.borrow(), runtime.view, (key, action));
            let point = button_bounds.map_or_else(
                || runtime.pointer_release_pos.or(runtime.pointer_pos).unwrap_or(Vec2::ZERO),
                |b| Vec2::new(b.center().x, b.max.y),
            );
            runtime.pending_track_add_menu = Some(TrackAddMenuRequest {
                key,
                touch: runtime.pointer_touch,
                point,
                button_bounds,
                position,
                import_targets: if selected_tracks.contains(&key) {
                    selected_tracks
                } else {
                    vec![key]
                },
            });
        }
        TrackLabelAction::Select => unreachable!("track selection is not a button"),
    }
}

pub fn set_timeline_selection(
    project: &Project,
    selection_state: &SharedSelectionState,
    selected_items: Vec<ItemKey>,
    focused_item: Option<ItemKey>,
) {
    set_selection(project, selection_state, selected_items, focused_item, true);
}

pub(in crate::scene) fn set_selection(
    project: &Project,
    selection_state: &SharedSelectionState,
    selected_items: Vec<ItemKey>,
    focused_item: Option<ItemKey>,
    expand_groups: bool,
) {
    let mut selected = if expand_groups {
        expand_grouped_selection(project, &selected_items)
    } else {
        selected_items
    };
    selected.sort_by_key(item_key_sort_key);
    selected.dedup();
    let focused = focused_item.filter(|item| selected.contains(item));
    selection_state::set_selected_items(selection_state, selected, focused);
}
