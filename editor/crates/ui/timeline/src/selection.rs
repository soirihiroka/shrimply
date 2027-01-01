use crate::{
    project::{ItemAddress, Project},
    selection_state,
    timeline_operation::SequenceTimeline,
};
use hashbrown::HashMap;

fn finalize_selection(
    context: &SequenceTimeline,
    project: &Project,
    selection: &selection_state::SharedSelectionState,
    mut selected: Vec<ItemAddress>,
    focused: Option<ItemAddress>,
) {
    let order: HashMap<ItemAddress, usize> = context
        .items(project)
        .into_iter()
        .enumerate()
        .map(|(i, item)| (item, i))
        .collect();
    selected.sort_by_key(|item| order.get(item).copied().unwrap_or(usize::MAX));
    selected.dedup();
    selection_state::set_selected_item_addresses(selection, project, selected, focused);
}

pub fn commit_rectangle_selection(
    context: &SequenceTimeline,
    project: &Project,
    selection_state: &selection_state::SharedSelectionState,
    selection: crate::TimelineSelection,
    track_height: f64,
) {
    let mut selected = if selection.add_to_selection {
        selection_state::selected_item_addresses(selection_state, project)
            .into_iter()
            .filter(|item| context.contains_item(project, item))
            .collect()
    } else {
        Vec::new()
    };
    selected.extend(crate::items::selected_item_addresses(
        context,
        project,
        selection,
        track_height,
    ));
    if !selection.ignore_grouping {
        selected = crate::items::expand_grouped_item_addresses(context, project, &selected);
    }
    finalize_selection(context, project, selection_state, selected, None);
}

pub fn select_item_in_context(
    context: &SequenceTimeline,
    project: &Project,
    selection_state: &selection_state::SharedSelectionState,
    hit: ItemAddress,
    ctrl: bool,
    shift: bool,
) -> bool {
    assert!(
        context.contains_item(project, &hit),
        "selected item must belong to its operation context"
    );
    let mut selected: Vec<_> = selection_state::selected_item_addresses(selection_state, project)
        .into_iter()
        .filter(|item| context.contains_item(project, item))
        .collect();
    let members = if shift {
        vec![hit.clone()]
    } else {
        crate::items::expand_grouped_item_addresses(context, project, std::slice::from_ref(&hit))
    };
    if ctrl {
        if members.iter().all(|item| selected.contains(item)) {
            selected.retain(|item| !members.contains(item));
        } else {
            selected.extend(members);
        }
    } else if !selected.contains(&hit) || shift {
        selected = members;
    }
    let focused = selected.contains(&hit).then_some(hit);
    let hit_selected = focused.is_some();
    finalize_selection(context, project, selection_state, selected, focused);
    hit_selected
}
