use super::*;
use crate::project::{ItemAddress, SequenceScopeId};
use crate::timeline_operation::SequenceTimeline;

pub fn selected_item_addresses(
    context: &SequenceTimeline,
    project: &Project,
    selection: TimelineSelection,
) -> Vec<ItemAddress> {
    let (start, end) = (
        selection.start.min(selection.end),
        selection.start.max(selection.end),
    );
    let mut selected = Vec::new();
    for (row, track) in track_rows(project).into_iter().enumerate() {
        let track = track.address;
        if !context.contains_track(project, &track) || !selection_intersects_row(selection, row) {
            continue;
        }
        let Some(track_ref) = project.track(&track) else {
            continue;
        };
        for item in track_ref.items() {
            let address = track.item(item.id());
            if let Some((item_start, item_end)) = context.timeline_item_times(project, &address)
                && item_start <= end
                && item_end >= start
            {
                selected.push(address);
            }
        }
    }
    selected
}

pub fn copy_items(project: &Project, selected_items: &[ItemAddress]) -> Option<TimelineClipboard> {
    let scope = project.item_scope(selected_items.first()?)?;
    if selected_items
        .iter()
        .any(|a| project.item_scope(a).as_ref() != Some(&scope))
    {
        return None;
    }
    let origin = selected_items
        .iter()
        .filter_map(|a| project.projected_item_times(a).map(|t| t.0))
        .min()?;
    let mut items = Vec::with_capacity(selected_items.len());
    for address in selected_items {
        let item = match project.item(address)? {
            ItemRef::Comment(i) => ProjectItem::Comment(i.clone()),
            ItemRef::Caption(i) => ProjectItem::Caption(i.clone()),
            ItemRef::Video(i) => ProjectItem::Video(Box::new(i.clone())),
            ItemRef::Audio(i) => ProjectItem::Audio(Box::new(i.clone())),
        };
        let (start, end) = project.projected_item_times(address)?;
        items.push(CopiedItem {
            track_index: crate::rows::track_index_in_path(project, &address.track())?,
            start_offset: start.saturating_sub(origin),
            duration: end.saturating_sub(start),
            item,
        });
    }
    (!items.is_empty()).then_some(TimelineClipboard { items })
}

pub fn paste_items(
    project: &mut Project,
    clipboard: &TimelineClipboard,
    sequence_scope: &SequenceScopeId,
    timeline_start: Time,
) -> Vec<ItemAddress> {
    let mut selection = Vec::new();
    let mut remapping = PasteRemapping {
        next_group_id: next_group_id(project),
        group_map: HashMap::new(),
        sequence_instance_map: HashMap::new(),
        item_map: HashMap::new(),
    };
    if sequence_scope.is_root() {
        paste_root_kind::<CommentTrack>(
            project,
            clipboard,
            timeline_start,
            &mut selection,
            &mut remapping,
            |item| match item {
                ProjectItem::Comment(i) => Some(i.clone()),
                _ => None,
            },
            |track_id, item_id| ItemAddress::Comment { track_id, item_id },
        );
        paste_root_kind::<CaptionTrack>(
            project,
            clipboard,
            timeline_start,
            &mut selection,
            &mut remapping,
            |item| match item {
                ProjectItem::Caption(i) => Some(i.clone()),
                _ => None,
            },
            |track_id, item_id| ItemAddress::Caption { track_id, item_id },
        );
    }
    paste_media_kind::<VisualTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut selection,
        &mut remapping,
    );
    paste_media_kind::<AudioTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut selection,
        &mut remapping,
    );
    selection
}

struct PasteRemapping {
    next_group_id: u64,
    group_map: HashMap<u64, u64>,
    sequence_instance_map: HashMap<Uuid, Uuid>,
    item_map: HashMap<Uuid, Uuid>,
}

impl PasteRemapping {
    fn group(&mut self, group_id: Option<u64>) -> Option<u64> {
        group_id.map(|id| {
            *self.group_map.entry(id).or_insert_with(|| {
                let next = self.next_group_id;
                self.next_group_id = next.saturating_add(1);
                next
            })
        })
    }
}

fn place_pasted_into_tracks<T: TimelineTrack>(
    tracks: &mut Vec<T>,
    items: Vec<(usize, Time, Time, T::Item)>,
    prefer_source: bool,
    obscured: impl Fn(&[T], usize, Time, Time) -> bool,
    make_address: impl Fn(Uuid, Uuid) -> ItemAddress,
    selection: &mut Vec<ItemAddress>,
) {
    if items.is_empty() {
        return;
    }
    let source_base = items.iter().map(|(t, _, _, _)| *t).min().unwrap_or(0);
    let footprint: Vec<_> = items
        .iter()
        .map(|&(source_track, start, end, _)| TrackFootprintItem {
            track_offset: source_track - source_base,
            start,
            end,
        })
        .collect();
    let target_base = choose_track_base(
        tracks.len(),
        &footprint,
        prefer_source.then_some(source_base),
        |idx, s, e| timeline_search::collides(tracks[idx].items(), s, e),
        |idx, s, e| obscured(tracks, idx, s, e),
    );
    let needed = target_base + track_footprint_span(&footprint);
    if tracks.len() < needed {
        tracks.resize_with(needed, T::default);
    }
    for (source_track, start, end, mut item) in items {
        let track_index = target_base + source_track - source_base;
        item.set_times(start, end);
        let Some(track) = tracks.get_mut(track_index) else {
            continue;
        };
        let item_id = item.id();
        insert_sorted(track.items_mut(), item);
        selection.push(make_address(track.id(), item_id));
    }
}

fn paste_root_kind<T: TimelineTrack>(
    project: &mut Project,
    clipboard: &TimelineClipboard,
    start: Time,
    selection: &mut Vec<ItemAddress>,
    remapping: &mut PasteRemapping,
    extract: impl Fn(&ProjectItem) -> Option<T::Item>,
    make_address: impl Fn(Uuid, Uuid) -> ItemAddress,
) {
    let items: Vec<_> = clipboard
        .items
        .iter()
        .filter_map(|copied| {
            let mut item = extract(&copied.item)?;
            item.set_id(Uuid::new_v4());
            item.set_group_id(remapping.group(item.group_id()));
            let item_start = start.saturating_add(copied.start_offset);
            Some((
                copied.track_index,
                item_start,
                item_start.saturating_add(copied.duration),
                item,
            ))
        })
        .collect();
    place_pasted_into_tracks(
        T::tracks_mut(project),
        items,
        true,
        |_, _, _, _| false,
        make_address,
        selection,
    );
}

fn paste_media_kind<T: MediaTrack>(
    project: &mut Project,
    clipboard: &TimelineClipboard,
    sequence_scope: &SequenceScopeId,
    timeline_start: Time,
    selection: &mut Vec<ItemAddress>,
    remapping: &mut PasteRemapping,
) {
    let Some(sequence_path) = project.sequence_path_for_scope(T::KIND, sequence_scope) else {
        return;
    };
    let mut items: Vec<_> = clipboard
        .items
        .iter()
        .filter_map(|copied| {
            let mut item = T::extract(&copied.item)?;
            let source_id = item.id();
            item.set_id(Uuid::new_v4());
            remapping.item_map.insert(source_id, item.id());
            item.set_group_id(remapping.group(item.group_id()));
            if let Some(reference) = T::folded_reference_mut(&mut item) {
                reference.instance_id = *remapping
                    .sequence_instance_map
                    .entry(reference.instance_id)
                    .or_insert_with(Uuid::new_v4);
            }
            let tl_start = timeline_start.saturating_add(copied.start_offset);
            let tl_end = tl_start.saturating_add(copied.duration);
            let (start, end) = sequence_range(project, T::KIND, &sequence_path, tl_start, tl_end)?;
            Some((copied.track_index, start, end, item))
        })
        .collect();
    for (_, _, _, item) in &mut items {
        T::remap_to_next(item, &remapping.item_map);
    }
    let Some(tracks) = tracks_mut_for_path::<T>(project, &sequence_path) else {
        return;
    };
    place_pasted_into_tracks(
        tracks,
        items,
        T::PREFER_SOURCE_TRACK,
        T::is_obscured,
        |track_id, item_id| T::make_item_address(sequence_path.clone(), track_id, item_id),
        selection,
    );
}

fn tracks_mut_for_path<'a, T: MediaTrack>(
    project: &'a mut Project,
    sequence_path: &[Uuid],
) -> Option<&'a mut Vec<T>> {
    let Some((host_id, parent_path)) = sequence_path.split_last() else {
        return Some(T::tracks_mut(project));
    };
    let sequence_id = T::tracks_for_path(project, parent_path)?
        .iter()
        .flat_map(|track| track.items())
        .find(|item| item.id() == *host_id)
        .and_then(T::folded_reference)?
        .sequence_id;
    Some(T::folded_tracks_mut(
        project.folded_sequence_mut(sequence_id)?,
    ))
}

pub fn push_moved_selection(selection: &mut Vec<ItemKey>, key: ItemKey) {
    for selected in selection.iter_mut() {
        if selected.kind == key.kind
            && selected.track_index == key.track_index
            && selected.item_index >= key.item_index
        {
            selected.item_index += 1;
        }
    }
    selection.push(key);
}

pub fn selection_intersects_row(selection: TimelineSelection, row: usize) -> bool {
    let (top, bottom) = (
        selection.start_y.min(selection.end_y),
        selection.start_y.max(selection.end_y),
    );
    let row_top = row_y(row);
    top <= row_top + TRACK_HEIGHT && bottom >= row_top
}
