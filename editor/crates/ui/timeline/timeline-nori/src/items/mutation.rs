use super::*;
use crate::project::{TrackAddress, TrackMut};
use shrimply_timeline_edit::edit::{ResizeMode, resize_audio, resize_video};

pub trait TimelineItem: Clone + TimeSlice {
    fn id(&self) -> Uuid;
    fn set_id(&mut self, id: Uuid);
    fn set_times(&mut self, start: Time, end: Time);
    fn trim_start(&mut self, start: Time);
    fn set_end(&mut self, end: Time);
    fn resize_preserving_transitions(&mut self, start: Time, end: Time);
    fn reset_id(&mut self);
    fn group_id(&self) -> Option<u64>;
    fn set_group_id(&mut self, group_id: Option<u64>);
}

pub trait TimelineTrack: Default {
    type Item: TimelineItem;
    const KIND: TrackKind;

    fn id(&self) -> Uuid;
    fn set_id(&mut self, id: Uuid);
    fn items(&self) -> &[Self::Item];
    fn items_mut(&mut self) -> &mut Vec<Self::Item>;
    fn tracks(project: &Project) -> &[Self];
    fn tracks_mut(project: &mut Project) -> &mut Vec<Self>;
    fn root_track_address(track_id: Uuid) -> TrackAddress;
    fn root_item_address(track_id: Uuid, item_id: Uuid) -> ItemAddress;
    fn extract_project_item(item: &ProjectItem) -> Option<Self::Item>;
}

/// Shared track/item metadata for scoped media tracks (`VisualTrack` and `AudioTrack`).
pub(crate) trait MediaTrack: TimelineTrack {
    const PREFER_SOURCE_TRACK: bool;

    fn wrap_item(item: Self::Item) -> ProjectItem;
    fn to_next_duration(item: &Self::Item) -> Option<Time>;
    fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]>;
    fn folded_tracks(sequence: &FoldedSequence) -> &[Self];
    fn folded_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self>;
    fn folded_reference(item: &Self::Item) -> Option<SequenceReference>;
    fn folded_reference_mut(item: &mut Self::Item) -> Option<&mut SequenceReference>;
    fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>);
    fn is_obscured(tracks: &[Self], track_index: usize, start: Time, end: Time) -> bool;
    fn make_track_address(sequence_path: Vec<Uuid>, track_id: Uuid) -> TrackAddress;
    fn make_item_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress;
}

macro_rules! impl_timeline_item {
    ($Item:ty $(, $resize:path, $regen:path)?) => {
        impl TimelineItem for $Item {
            fn id(&self) -> Uuid { self.id }
            fn set_id(&mut self, id: Uuid) { self.id = id; }
            fn set_times(&mut self, start: Time, end: Time) { self.start = start; self.end = end; }
            fn trim_start(&mut self, start: Time) { impl_timeline_item!(@trim_start self, start $(, $resize)?); }
            fn set_end(&mut self, end: Time) { impl_timeline_item!(@set_end self, end $(, $resize)?); }
            fn resize_preserving_transitions(&mut self, start: Time, end: Time) {
                impl_timeline_item!(@resize self, start, end $(, $resize)?);
            }
            fn reset_id(&mut self) { self.id = Uuid::new_v4(); $($regen(self);)? }
            fn group_id(&self) -> Option<u64> { self.group_id }
            fn set_group_id(&mut self, group_id: Option<u64>) { self.group_id = group_id; }
        }
    };
    (@trim_start $self:ident, $start:ident) => { $self.start = $start; };
    (@trim_start $self:ident, $start:ident, $resize:path) => { $resize($self, $start, $self.end, ResizeMode::Trim); };
    (@set_end $self:ident, $end:ident) => { $self.end = $end; };
    (@set_end $self:ident, $end:ident, $resize:path) => { $resize($self, $self.start, $end, ResizeMode::Trim); };
    (@resize $self:ident, $start:ident, $end:ident) => { $self.start = $start; $self.end = $end; };
    (@resize $self:ident, $start:ident, $end:ident, $resize:path) => { $resize($self, $start, $end, ResizeMode::PreserveTransitions); };
}

macro_rules! impl_timeline_track {
    ($Track:ty, $Item:ty, $Variant:ident, $field:ident $(, $scoped:ident)?) => {
        impl TimelineTrack for $Track {
            type Item = $Item;
            const KIND: TrackKind = TrackKind::$Variant;
            fn id(&self) -> Uuid { self.id }
            fn set_id(&mut self, id: Uuid) { self.id = id; }
            fn items(&self) -> &[Self::Item] { &self.items }
            fn items_mut(&mut self) -> &mut Vec<Self::Item> { &mut self.items }
            fn tracks(project: &Project) -> &[Self] { &project.$field }
            fn tracks_mut(project: &mut Project) -> &mut Vec<Self> { &mut project.$field }
            fn root_track_address(track_id: Uuid) -> TrackAddress {
                impl_timeline_track!(@track_addr $Variant, track_id $(, $scoped)?)
            }
            fn root_item_address(track_id: Uuid, item_id: Uuid) -> ItemAddress {
                impl_timeline_track!(@item_addr $Variant, track_id, item_id $(, $scoped)?)
            }
            fn extract_project_item(item: &ProjectItem) -> Option<Self::Item> {
                impl_timeline_track!(@extract $Variant, item $(, $scoped)?)
            }
        }
    };
    (@track_addr $Variant:ident, $tid:ident) => { TrackAddress::$Variant { track_id: $tid } };
    (@track_addr $Variant:ident, $tid:ident, scoped) => {
        TrackAddress::$Variant { sequence_path: Vec::new(), track_id: $tid }
    };
    (@item_addr $Variant:ident, $tid:ident, $iid:ident) => {
        ItemAddress::$Variant { track_id: $tid, item_id: $iid }
    };
    (@item_addr $Variant:ident, $tid:ident, $iid:ident, scoped) => {
        ItemAddress::$Variant { sequence_path: Vec::new(), track_id: $tid, item_id: $iid }
    };
    (@extract $Variant:ident, $item:ident) => {
        match $item { ProjectItem::$Variant(i) => Some(i.clone()), _ => None }
    };
    (@extract $Variant:ident, $item:ident, scoped) => {
        match $item { ProjectItem::$Variant(i) => Some(i.as_ref().clone()), _ => None }
    };
}

macro_rules! impl_media_track {
    (
        $Track:ty,
        prefer_source: $prefer:expr,
        variant: $Variant:ident,
        tracks_for_path: $path_fn:ident,
        folded_field: $folded:ident,
        ref_field: $ref_field:ident,
        ref_variant: $RefEnum:ident,
        obscured: $obscured:expr
    ) => {
        impl MediaTrack for $Track {
            const PREFER_SOURCE_TRACK: bool = $prefer;

            fn wrap_item(item: Self::Item) -> ProjectItem {
                ProjectItem::$Variant(Box::new(item))
            }
            fn to_next_duration(item: &Self::Item) -> Option<Time> {
                item.transitions.to_next.as_ref().map(|t| t.duration)
            }
            fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]> {
                project.$path_fn(path)
            }
            fn folded_tracks(sequence: &FoldedSequence) -> &[Self] {
                &sequence.$folded
            }
            fn folded_tracks_mut(sequence: &mut FoldedSequence) -> &mut Vec<Self> {
                &mut sequence.$folded
            }
            fn folded_reference(item: &Self::Item) -> Option<SequenceReference> {
                match item.$ref_field {
                    $RefEnum::FoldedSequence(r) => Some(r),
                    _ => None,
                }
            }
            fn folded_reference_mut(item: &mut Self::Item) -> Option<&mut SequenceReference> {
                match &mut item.$ref_field {
                    $RefEnum::FoldedSequence(r) => Some(r),
                    _ => None,
                }
            }
            fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>) {
                if let Some(t) = item.transitions.to_next.as_mut() {
                    match item_map.get(&t.target_item_id) {
                        Some(&target) => t.target_item_id = target,
                        None => item.transitions.to_next = None,
                    }
                }
            }
            fn is_obscured(tracks: &[Self], track_index: usize, start: Time, end: Time) -> bool {
                $obscured(tracks, track_index, start, end)
            }
            fn make_track_address(sequence_path: Vec<Uuid>, track_id: Uuid) -> TrackAddress {
                TrackAddress::$Variant {
                    sequence_path,
                    track_id,
                }
            }
            fn make_item_address(
                sequence_path: Vec<Uuid>,
                track_id: Uuid,
                item_id: Uuid,
            ) -> ItemAddress {
                ItemAddress::$Variant {
                    sequence_path,
                    track_id,
                    item_id,
                }
            }
        }
    };
}

impl_timeline_item!(CommentItem);
impl_timeline_item!(CaptionItem);
impl_timeline_item!(
    VideoItem,
    resize_video,
    Project::regenerate_video_property_ids
);
impl_timeline_item!(
    AudioItem,
    resize_audio,
    Project::regenerate_audio_property_ids
);

impl_timeline_track!(CommentTrack, CommentItem, Comment, comment_tracks);
impl_timeline_track!(CaptionTrack, CaptionItem, Caption, caption_tracks);
impl_timeline_track!(VisualTrack, VideoItem, Video, video_tracks, scoped);
impl_timeline_track!(AudioTrack, AudioItem, Audio, audio_tracks, scoped);

impl_media_track!(
    VisualTrack,
    prefer_source: false,
    variant: Video,
    tracks_for_path: video_tracks_for_path,
    folded_field: video_tracks,
    ref_field: content,
    ref_variant: VideoItemContent,
    obscured: visual_track_is_obscured
);
impl_media_track!(
    AudioTrack,
    prefer_source: true,
    variant: Audio,
    tracks_for_path: audio_tracks_for_path,
    folded_field: audio_tracks,
    ref_field: source,
    ref_variant: AudioSource,
    obscured: |_: &[AudioTrack], _, _, _| false
);

/// Convert a timeline `[start, end]` range to frame-snapped, sorted sequence coordinates.
pub(crate) fn sequence_range(
    project: &Project,
    kind: ItemKind,
    path: &[Uuid],
    start: Time,
    end: Time,
) -> Option<(Time, Time)> {
    let step = project.frame_step();
    let a = project
        .timeline_time_to_sequence_path(kind, path, start)?
        .snapped(step);
    let b = project
        .timeline_time_to_sequence_path(kind, path, end)?
        .snapped(step);
    let (lo, hi) = (a.min(b), a.max(b));
    (lo < hi).then_some((lo, hi))
}

pub(crate) fn overwrite_track_mut(track: TrackMut<'_>, start: Time, end: Time) {
    dispatch_track_mut!(track, |items| overwrite_items(items, start, end));
}

pub fn overwrite_items<T: TimelineItem>(items: &mut Vec<T>, start: Time, end: Time) {
    let mut index = 0;
    while index < items.len() {
        let (item_start, item_end) = (items[index].start(), items[index].end());
        if !time_ranges_collide(start, end, item_start, item_end) {
            index += 1;
            continue;
        }
        if start <= item_start && end >= item_end {
            items.remove(index);
        } else if item_start < start && end < item_end {
            let mut right = items[index].clone();
            right.reset_id();
            right.trim_start(end);
            items[index].set_end(start);
            items.insert(index + 1, right);
            index += 2;
        } else if item_start < start {
            items[index].set_end(start);
            index += 1;
        } else {
            items[index].trim_start(end);
            index += 1;
        }
    }
}

/// Shared commit pipeline for both root move and root resize operations across all track kinds.
pub(super) fn commit_placements_all(
    project: &mut Project,
    placements: &[ItemPlacement],
    mut new_tracks_for: impl FnMut(TrackKind) -> Vec<usize>,
    overwrite: bool,
    apply_move: bool,
) -> Option<Vec<ItemKey>> {
    let mut selection = Vec::with_capacity(placements.len());
    for kind in ALL_TRACK_KINDS {
        let new_tracks = new_tracks_for(kind);
        dispatch_track_kind!(kind, |T| {
            let apply = if apply_move {
                TimelineItem::set_times
            } else {
                TimelineItem::resize_preserving_transitions
            };
            commit_placements::<T>(
                project,
                placements,
                &new_tracks,
                overwrite,
                apply,
                &mut selection,
            )?;
        });
    }
    Some(selection)
}

pub(super) fn commit_placements<T: TimelineTrack>(
    project: &mut Project,
    placements: &[ItemPlacement],
    new_tracks: &[usize],
    overwrite: bool,
    apply_times: fn(&mut T::Item, Time, Time),
    selection: &mut Vec<ItemKey>,
) -> Option<()> {
    let mut moved = Vec::new();
    let mut remove_keys = Vec::new();
    for placement in placements.iter().copied().filter(|p| p.key.kind == T::KIND) {
        let item = T::tracks(project)
            .get(placement.key.track_index)?
            .items()
            .get(placement.key.item_index)?
            .clone();
        moved.push((placement, item));
        remove_keys.push((placement.key.track_index, placement.key.item_index));
    }
    if moved.is_empty() && new_tracks.is_empty() {
        return Some(());
    }
    remove_keys.sort_unstable();
    for (track_index, item_index) in remove_keys.into_iter().rev() {
        let items = T::tracks_mut(project).get_mut(track_index)?.items_mut();
        items.get(item_index)?;
        items.remove(item_index);
    }
    if overwrite {
        for &(placement, _) in &moved {
            let Some(track_index) =
                original_track_index(placement.target_track_index, new_tracks.iter().copied())
            else {
                continue;
            };
            overwrite_items(
                T::tracks_mut(project).get_mut(track_index)?.items_mut(),
                placement.start,
                placement.end,
            );
        }
    }
    if !new_tracks.is_empty() {
        insert_new_tracks(T::tracks_mut(project), new_tracks)?;
    }
    for (placement, mut item) in moved {
        apply_times(&mut item, placement.start, placement.end);
        let target_items = T::tracks_mut(project)
            .get_mut(placement.target_track_index)?
            .items_mut();
        let item_index = insert_sorted(target_items, item);
        push_moved_selection(
            selection,
            ItemKey {
                kind: T::KIND,
                track_index: placement.target_track_index,
                item_index,
            },
        );
    }
    Some(())
}
