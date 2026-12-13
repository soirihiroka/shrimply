use super::*;
use crate::project::{ItemAddress, SequenceScopeId, TrackAddress};
use crate::timeline_operation::TimelineOperationContext;

pub fn selected_item_addresses(
    context: &impl TimelineOperationContext,
    project: &Project,
    selection: TimelineSelection,
) -> Vec<ItemAddress> {
    let mut selected = Vec::new();
    let start = selection.start.min(selection.end);
    let end = selection.start.max(selection.end);
    let items = context.items(project);
    for (row, track) in track_rows(project).into_iter().enumerate() {
        let track = track.address;
        if !context.contains_track(project, &track) || !selection_intersects_row(selection, row) {
            continue;
        }
        selected.extend(items.iter().filter_map(|item| {
            if item.track() != track {
                return None;
            }
            let (item_start, item_end) = context.timeline_item_times(project, item)?;
            (item_start <= end && item_end >= start).then(|| item.clone())
        }));
    }
    selected
}

pub fn copy_items(project: &Project, selected_items: &[ItemAddress]) -> Option<TimelineClipboard> {
    let sequence_scope = project.item_scope(selected_items.first()?)?;
    if selected_items
        .iter()
        .any(|address| project.item_scope(address).as_ref() != Some(&sequence_scope))
    {
        return None;
    }
    let origin = selected_items
        .iter()
        .filter_map(|address| project.projected_item_times(address).map(|times| times.0))
        .min()?;

    let mut items = Vec::new();
    for address in selected_items {
        let item = match project.item(address)? {
            ItemRef::Comment(item) => ProjectItem::Comment(item.clone()),
            ItemRef::Caption(item) => ProjectItem::Caption(item.clone()),
            ItemRef::Video(item) => ProjectItem::Video(Box::new(item.clone())),
            ItemRef::Audio(item) => ProjectItem::Audio(Box::new(item.clone())),
        };
        let (start, end) = project.projected_item_times(address)?;
        items.push(CopiedItem {
            track_index: scoped_track_index(project, &address.track())?,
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
) -> PasteResult {
    let mut result = PasteResult {
        selection: Vec::new(),
        captions: false,
        video: false,
        audio: false,
    };
    let mut remapping = PasteRemapping {
        next_group_id: next_group_id(project),
        group_map: HashMap::new(),
        sequence_instance_map: HashMap::new(),
        item_map: HashMap::new(),
    };
    paste_root_items::<CommentTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut result.selection,
        &mut remapping,
        |item| match item {
            ProjectItem::Comment(item) => Some(item.clone()),
            _ => None,
        },
        |track_id, item_id| ItemAddress::Comment { track_id, item_id },
    );
    result.captions = paste_root_items::<CaptionTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut result.selection,
        &mut remapping,
        |item| match item {
            ProjectItem::Caption(item) => Some(item.clone()),
            _ => None,
        },
        |track_id, item_id| ItemAddress::Caption { track_id, item_id },
    );
    result.video = paste_scoped_items::<VisualTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut result.selection,
        &mut remapping,
    );
    result.audio = paste_scoped_items::<AudioTrack>(
        project,
        clipboard,
        sequence_scope,
        timeline_start,
        &mut result.selection,
        &mut remapping,
    );
    result
}

struct PasteRemapping {
    next_group_id: u64,
    group_map: HashMap<u64, u64>,
    sequence_instance_map: HashMap<Uuid, Uuid>,
    item_map: HashMap<Uuid, Uuid>,
}

fn scoped_track_index(project: &Project, track: &TrackAddress) -> Option<usize> {
    match track {
        TrackAddress::Comment { track_id } => project
            .comment_tracks
            .iter()
            .position(|track| track.id == *track_id),
        TrackAddress::Caption { track_id } => project
            .caption_tracks
            .iter()
            .position(|track| track.id == *track_id),
        TrackAddress::Video {
            sequence_path,
            track_id,
        } => project
            .video_tracks_for_path(sequence_path)?
            .iter()
            .position(|track| track.id == *track_id),
        TrackAddress::Audio {
            sequence_path,
            track_id,
        } => project
            .audio_tracks_for_path(sequence_path)?
            .iter()
            .position(|track| track.id == *track_id),
    }
}

pub fn remap_item_group_id(
    next_group_id: &mut u64,
    group_map: &mut HashMap<u64, u64>,
    group_id: Option<u64>,
) -> Option<u64> {
    group_id.map(|group_id| {
        *group_map.entry(group_id).or_insert_with(|| {
            let id = *next_group_id;
            *next_group_id = next_group_id.saturating_add(1);
            id
        })
    })
}

#[allow(clippy::too_many_arguments)]
fn paste_root_items<T: TimelineTrack>(
    project: &mut Project,
    clipboard: &TimelineClipboard,
    sequence_scope: &SequenceScopeId,
    start: Time,
    selection: &mut Vec<ItemAddress>,
    remapping: &mut PasteRemapping,
    extract: impl Fn(&ProjectItem) -> Option<T::Item>,
    make_address: impl Fn(Uuid, Uuid) -> ItemAddress,
) -> bool {
    if !sequence_scope.is_root() {
        return false;
    }
    let items: Vec<_> = clipboard
        .items
        .iter()
        .filter_map(|copied| {
            let mut item = extract(&copied.item)?;
            item.set_id(Uuid::new_v4());
            let group_id = remap_item_group_id(
                &mut remapping.next_group_id,
                &mut remapping.group_map,
                item.group_id(),
            );
            item.set_group_id(group_id);
            let item_start = start.saturating_add(copied.start_offset);
            Some((
                copied.track_index,
                item_start,
                item_start.saturating_add(copied.duration),
                item,
            ))
        })
        .collect();
    if items.is_empty() {
        return false;
    }

    let (source_base, footprint) = paste_footprint(&items);
    let tracks = T::tracks_mut(project);
    let target_base = choose_track_base(
        tracks.len(),
        &footprint,
        Some(source_base),
        |track_index, start, end| timeline_search::collides(tracks[track_index].items(), start, end),
        |_, _, _| false,
    );
    ensure_tracks(tracks, target_base + track_footprint_span(&footprint));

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
    true
}

trait ScopedMediaTrack: TimelineTrack {
    const ITEM_KIND: ItemKind;
    const PREFER_SOURCE_TRACK: bool;

    fn extract(item: &ProjectItem) -> Option<Self::Item>;
    fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]>;
    fn folded_sequence_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self>;
    fn folded_reference(item: &Self::Item) -> Option<SequenceReference>;
    fn folded_reference_mut(item: &mut Self::Item) -> Option<&mut SequenceReference>;
    fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>);
    fn is_obscured(tracks: &[Self], track_index: usize, start: Time, end: Time) -> bool;
    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress;
}

impl ScopedMediaTrack for VisualTrack {
    const ITEM_KIND: ItemKind = ItemKind::Video;
    const PREFER_SOURCE_TRACK: bool = false;

    fn extract(item: &ProjectItem) -> Option<Self::Item> {
        match item {
            ProjectItem::Video(item) => Some(item.as_ref().clone()),
            _ => None,
        }
    }

    fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]> {
        project.video_tracks_for_path(path)
    }

    fn folded_sequence_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self> {
        &mut sequence.video_tracks
    }

    fn folded_reference(item: &Self::Item) -> Option<SequenceReference> {
        match item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        }
    }

    fn folded_reference_mut(item: &mut Self::Item) -> Option<&mut SequenceReference> {
        match &mut item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        }
    }

    fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>) {
        if let Some(transition) = item.transitions.to_next.as_mut() {
            match item_map.get(&transition.target_item_id) {
                Some(target) => transition.target_item_id = *target,
                None => item.transitions.to_next = None,
            }
        }
    }

    fn is_obscured(tracks: &[Self], track_index: usize, start: Time, end: Time) -> bool {
        visual_track_is_obscured(tracks, track_index, start, end)
    }

    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Video {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

impl ScopedMediaTrack for AudioTrack {
    const ITEM_KIND: ItemKind = ItemKind::Audio;
    const PREFER_SOURCE_TRACK: bool = true;

    fn extract(item: &ProjectItem) -> Option<Self::Item> {
        match item {
            ProjectItem::Audio(item) => Some(item.as_ref().clone()),
            _ => None,
        }
    }

    fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]> {
        project.audio_tracks_for_path(path)
    }

    fn folded_sequence_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self> {
        &mut sequence.audio_tracks
    }

    fn folded_reference(item: &Self::Item) -> Option<SequenceReference> {
        match item.source {
            AudioSource::FoldedSequence(reference) => Some(reference),
            AudioSource::Media
            | AudioSource::Tts(_)
            | AudioSource::Generator(_)
            | AudioSource::Live(_) => None,
        }
    }

    fn folded_reference_mut(item: &mut Self::Item) -> Option<&mut SequenceReference> {
        match &mut item.source {
            AudioSource::FoldedSequence(reference) => Some(reference),
            AudioSource::Media
            | AudioSource::Tts(_)
            | AudioSource::Generator(_)
            | AudioSource::Live(_) => None,
        }
    }

    fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>) {
        if let Some(transition) = item.transitions.to_next.as_mut() {
            match item_map.get(&transition.target_item_id) {
                Some(target) => transition.target_item_id = *target,
                None => item.transitions.to_next = None,
            }
        }
    }

    fn is_obscured(_tracks: &[Self], _track_index: usize, _start: Time, _end: Time) -> bool {
        false
    }

    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Audio {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

fn paste_scoped_items<T: ScopedMediaTrack>(
    project: &mut Project,
    clipboard: &TimelineClipboard,
    sequence_scope: &SequenceScopeId,
    timeline_start: Time,
    selection: &mut Vec<ItemAddress>,
    remapping: &mut PasteRemapping,
) -> bool {
    let Some(sequence_path) = project.sequence_path_for_scope(T::ITEM_KIND, sequence_scope) else {
        return false;
    };
    let mut items: Vec<_> = clipboard
        .items
        .iter()
        .filter_map(|copied| {
            let mut item = T::extract(&copied.item)?;
            let source_id = item.id();
            item.set_id(Uuid::new_v4());
            remapping.item_map.insert(source_id, item.id());
            let group_id = remap_item_group_id(
                &mut remapping.next_group_id,
                &mut remapping.group_map,
                item.group_id(),
            );
            item.set_group_id(group_id);
            if let Some(reference) = T::folded_reference_mut(&mut item) {
                reference.instance_id = *remapping
                    .sequence_instance_map
                    .entry(reference.instance_id)
                    .or_insert_with(Uuid::new_v4);
            }
            let timeline_item_start = timeline_start.saturating_add(copied.start_offset);
            let timeline_item_end = timeline_item_start.saturating_add(copied.duration);
            let first = project
                .timeline_time_to_sequence_path(T::ITEM_KIND, &sequence_path, timeline_item_start)?
                .snapped(project.frame_step());
            let second = project
                .timeline_time_to_sequence_path(T::ITEM_KIND, &sequence_path, timeline_item_end)?
                .snapped(project.frame_step());
            (first != second).then_some((
                copied.track_index,
                first.min(second),
                first.max(second),
                item,
            ))
        })
        .collect();
    for (_, _, _, item) in &mut items {
        T::remap_to_next(item, &remapping.item_map);
    }
    if items.is_empty() {
        return false;
    }

    let Some(tracks) = T::tracks_for_path(project, &sequence_path) else {
        return false;
    };
    let (source_base, footprint) = paste_footprint(&items);
    let target_base = choose_track_base(
        tracks.len(),
        &footprint,
        T::PREFER_SOURCE_TRACK.then_some(source_base),
        |track_index, start, end| timeline_search::collides(tracks[track_index].items(), start, end),
        |track_index, start, end| T::is_obscured(tracks, track_index, start, end),
    );
    let required_tracks = target_base + track_footprint_span(&footprint);
    let Some(tracks) = tracks_mut_for_path::<T>(project, &sequence_path) else {
        return false;
    };
    ensure_tracks(tracks, required_tracks);

    for (source_track, start, end, mut item) in items {
        let track_index = target_base + source_track - source_base;
        item.set_times(start, end);
        let Some(track) = tracks.get_mut(track_index) else {
            continue;
        };
        let item_id = item.id();
        insert_sorted(track.items_mut(), item);
        selection.push(T::make_address(sequence_path.clone(), track.id(), item_id));
    }
    true
}

fn tracks_mut_for_path<'a, T: ScopedMediaTrack>(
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
    Some(T::folded_sequence_tracks_mut(
        project.folded_sequence_mut(sequence_id)?,
    ))
}

fn paste_footprint<T>(items: &[(usize, Time, Time, T)]) -> (usize, Vec<TrackFootprintItem>) {
    let source_base = items
        .iter()
        .map(|(track_index, _, _, _)| *track_index)
        .min()
        .unwrap_or(0);
    let footprint = items
        .iter()
        .map(|(source_track, start, end, _)| TrackFootprintItem {
            track_offset: source_track - source_base,
            start: *start,
            end: *end,
        })
        .collect();
    (source_base, footprint)
}

pub fn ensure_tracks<T: Default>(tracks: &mut Vec<T>, count: usize) {
    if tracks.len() < count {
        tracks.resize_with(count, T::default);
    }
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
    let selection_top = selection.start_y.min(selection.end_y);
    let selection_bottom = selection.start_y.max(selection.end_y);
    let row_top = row_y(row);
    let row_bottom = row_top + TRACK_HEIGHT;
    selection_top <= row_bottom && selection_bottom >= row_top
}
