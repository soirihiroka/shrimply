use super::*;
use crate::project::TrackAddress;
use shrimply_timeline_edit::edit::{ResizeMode, resize_audio, resize_video};

pub trait TimelineItem: Clone + TimeSlice + 'static {
    fn id(&self) -> Uuid;
    fn set_id(&mut self, id: Uuid);
    fn set_times(&mut self, start: Time, end: Time);
    fn rebase(&mut self, origin: Time) {
        self.set_times(
            self.start().saturating_sub(origin),
            self.end().saturating_sub(origin),
        );
    }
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

    fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]>;
    fn folded_reference(item: &Self::Item) -> Option<SequenceReference>;
    fn folded_reference_mut(item: &mut Self::Item) -> Option<(&mut SequenceReference, &mut Time)>;
    fn remap_to_next(item: &mut Self::Item, item_map: &HashMap<Uuid, Uuid>);
    fn is_obscured(tracks: &[Self], track_index: usize, start: Time, end: Time) -> bool;
    fn make_track_address(sequence_path: Vec<Uuid>, track_id: Uuid) -> TrackAddress;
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
        ref_field: $ref_field:ident,
        ref_variant: $RefEnum:ident,
        obscured: $obscured:expr
    ) => {
        impl MediaTrack for $Track {
            const PREFER_SOURCE_TRACK: bool = $prefer;

            fn tracks_for_path<'a>(project: &'a Project, path: &[Uuid]) -> Option<&'a [Self]> {
                project.$path_fn(path)
            }
            fn folded_reference(item: &Self::Item) -> Option<SequenceReference> {
                match item.$ref_field {
                    $RefEnum::FoldedSequence(r) => Some(r),
                    _ => None,
                }
            }
            fn folded_reference_mut(
                item: &mut Self::Item,
            ) -> Option<(&mut SequenceReference, &mut Time)> {
                match &mut item.$ref_field {
                    $RefEnum::FoldedSequence(r) => Some((r, &mut item.source_duration)),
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
    ref_field: content,
    ref_variant: VideoItemContent,
    obscured: visual_track_is_obscured
);
impl_media_track!(
    AudioTrack,
    prefer_source: true,
    variant: Audio,
    tracks_for_path: audio_tracks_for_path,
    ref_field: source,
    ref_variant: AudioSource,
    obscured: |_: &[AudioTrack], _, _, _| false
);

pub fn overwrite_items<T: TimelineItem>(items: &mut Vec<T>, start: Time, end: Time) {
    overwrite_segments(
        items,
        start..end,
        |i| Some(i.start()..i.end()),
        T::trim_start,
        T::set_end,
        T::reset_id,
    );
}

/// Notes use ticks, clips use project time. A missing span skips other lanes and moving items.
pub(crate) fn overwrite_segments<T: Clone, X: Copy + Ord>(
    items: &mut Vec<T>,
    cut: std::ops::Range<X>,
    span: impl Fn(&T) -> Option<std::ops::Range<X>>,
    trim_start: impl Fn(&mut T, X),
    set_end: impl Fn(&mut T, X),
    reset_id: impl Fn(&mut T),
) {
    let mut index = 0;
    while index < items.len() {
        let item = &mut items[index];
        let Some(range) =
            span(item).filter(|r| time_ranges_collide(cut.start, cut.end, r.start, r.end))
        else {
            index += 1;
            continue;
        };
        match (range.start < cut.start, range.end > cut.end) {
            (false, false) => {
                items.remove(index);
                continue;
            }
            (true, true) => {
                let mut right = item.clone();
                reset_id(&mut right);
                trim_start(&mut right, cut.end);
                set_end(item, cut.start);
                items.insert(index + 1, right);
                index += 1;
            }
            (true, false) => set_end(item, cut.start),
            (false, true) => trim_start(item, cut.end),
        }
        index += 1;
    }
}

/// Shared commit pipeline for root move, duplicate, and resize operations across all track kinds.
pub(super) fn commit_placements_all(
    project: &mut Project,
    placements: &[ItemPlacement],
    mut new_tracks_for: impl FnMut(TrackKind) -> Vec<usize>,
    overwrite: bool,
    apply_move: bool,
    duplicate: bool,
) -> Option<Vec<ItemKey>> {
    let mut selection = Vec::with_capacity(placements.len());
    let mut group_remap = HashMap::<u64, u64>::new();
    let mut instance_remap = HashMap::<Uuid, Uuid>::new();
    let mut next_group = duplicate.then(|| next_group_id(project));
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
                duplicate,
                apply,
                &mut group_remap,
                &mut instance_remap,
                &mut next_group,
                &mut selection,
            )?;
        });
    }
    Some(selection)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_placements<T: TimelineTrack>(
    project: &mut Project,
    placements: &[ItemPlacement],
    new_tracks: &[usize],
    overwrite: bool,
    duplicate: bool,
    apply_times: fn(&mut T::Item, Time, Time),
    group_remap: &mut HashMap<u64, u64>,
    instance_remap: &mut HashMap<Uuid, Uuid>,
    next_group: &mut Option<u64>,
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
    if !duplicate {
        remove_keys.sort_unstable();
        for (track_index, item_index) in remove_keys.into_iter().rev() {
            let items = T::tracks_mut(project).get_mut(track_index)?.items_mut();
            items.get(item_index)?;
            items.remove(item_index);
        }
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
    let mut id_remap = HashMap::<Uuid, Uuid>::new();
    if duplicate {
        for (_, item) in &mut moved {
            let old_id = item.id();
            item.reset_id();
            id_remap.insert(old_id, item.id());
            if let Some(gid) = item.group_id()
                && let Some(counter) = next_group.as_mut()
            {
                let fresh = *group_remap.entry(gid).or_insert_with(|| {
                    let id = *counter;
                    *counter = counter.saturating_add(1);
                    id
                });
                item.set_group_id(Some(fresh));
            }
        }
    }
    for (placement, mut item) in moved {
        apply_times(&mut item, placement.start, placement.end);
        if duplicate && !id_remap.is_empty() {
            remap_duplicated_item_links(&mut item, &id_remap, instance_remap);
        }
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

fn remap_duplicated_item_links<Item: 'static>(
    item: &mut Item,
    id_remap: &HashMap<Uuid, Uuid>,
    instance_remap: &mut HashMap<Uuid, Uuid>,
) {
    let any: &mut dyn std::any::Any = item;
    if let Some(video) = any.downcast_mut::<VideoItem>() {
        VisualTrack::remap_to_next(video, id_remap);
        if let Some((reference, _)) = VisualTrack::folded_reference_mut(video) {
            reference.instance_id = *instance_remap
                .entry(reference.instance_id)
                .or_insert_with(Uuid::new_v4);
        }
    } else if let Some(audio) = any.downcast_mut::<AudioItem>() {
        AudioTrack::remap_to_next(audio, id_remap);
        if let Some((reference, _)) = AudioTrack::folded_reference_mut(audio) {
            reference.instance_id = *instance_remap
                .entry(reference.instance_id)
                .or_insert_with(Uuid::new_v4);
        }
    }
}
