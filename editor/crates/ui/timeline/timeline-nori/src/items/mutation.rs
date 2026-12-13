use super::*;
use crate::project::TrackMut;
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
}

macro_rules! impl_timeline_item {
    ($Item:ty $(, $resize:path, $regen:path)?) => {
        impl TimelineItem for $Item {
            fn id(&self) -> Uuid {
                self.id
            }

            fn set_id(&mut self, id: Uuid) {
                self.id = id;
            }

            fn set_times(&mut self, start: Time, end: Time) {
                self.start = start;
                self.end = end;
            }

            fn trim_start(&mut self, start: Time) {
                impl_timeline_item!(@trim_start self, start $(, $resize)?);
            }

            fn set_end(&mut self, end: Time) {
                impl_timeline_item!(@set_end self, end $(, $resize)?);
            }

            fn resize_preserving_transitions(&mut self, start: Time, end: Time) {
                impl_timeline_item!(@resize self, start, end $(, $resize)?);
            }

            fn reset_id(&mut self) {
                self.id = Uuid::new_v4();
                $($regen(self);)?
            }

            fn group_id(&self) -> Option<u64> {
                self.group_id
            }

            fn set_group_id(&mut self, group_id: Option<u64>) {
                self.group_id = group_id;
            }
        }
    };
    (@trim_start $self:ident, $start:ident) => {
        $self.start = $start;
    };
    (@trim_start $self:ident, $start:ident, $resize:path) => {
        $resize($self, $start, $self.end, ResizeMode::Trim);
    };
    (@set_end $self:ident, $end:ident) => {
        $self.end = $end;
    };
    (@set_end $self:ident, $end:ident, $resize:path) => {
        $resize($self, $self.start, $end, ResizeMode::Trim);
    };
    (@resize $self:ident, $start:ident, $end:ident) => {
        $self.start = $start;
        $self.end = $end;
    };
    (@resize $self:ident, $start:ident, $end:ident, $resize:path) => {
        $resize($self, $start, $end, ResizeMode::PreserveTransitions);
    };
}

macro_rules! impl_timeline_track {
    ($Track:ty, $Item:ty, $kind:expr, $field:ident) => {
        impl TimelineTrack for $Track {
            type Item = $Item;
            const KIND: TrackKind = $kind;

            fn id(&self) -> Uuid {
                self.id
            }

            fn set_id(&mut self, id: Uuid) {
                self.id = id;
            }

            fn items(&self) -> &[Self::Item] {
                &self.items
            }

            fn items_mut(&mut self) -> &mut Vec<Self::Item> {
                &mut self.items
            }

            fn tracks(project: &Project) -> &[Self] {
                &project.$field
            }

            fn tracks_mut(project: &mut Project) -> &mut Vec<Self> {
                &mut project.$field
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

impl_timeline_track!(CommentTrack, CommentItem, TrackKind::Comment, comment_tracks);
impl_timeline_track!(CaptionTrack, CaptionItem, TrackKind::Caption, caption_tracks);
impl_timeline_track!(VisualTrack, VideoItem, TrackKind::Video, video_tracks);
impl_timeline_track!(AudioTrack, AudioItem, TrackKind::Audio, audio_tracks);

pub(super) fn overwrite_track_items<T: TimelineTrack>(
    project: &mut Project,
    placements: &[ItemPlacement],
    new_track_indices: &[usize],
) -> Option<()> {
    for placement in placements
        .iter()
        .copied()
        .filter(|placement| placement.key.kind == T::KIND)
    {
        let Some(track_index) = target_existing_track_index(new_track_indices, placement) else {
            continue;
        };
        let items = T::tracks_mut(project).get_mut(track_index)?.items_mut();
        overwrite_items(items, placement.start, placement.end);
    }
    Some(())
}

pub(crate) fn overwrite_track_mut(track: TrackMut<'_>, start: Time, end: Time) {
    dispatch_track_mut!(track, |items| overwrite_items(items, start, end));
}

pub fn overwrite_items<T: TimelineItem>(items: &mut Vec<T>, start: Time, end: Time) {
    let mut index = 0;
    while index < items.len() {
        let item_start = items[index].start();
        let item_end = items[index].end();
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

pub(super) fn remove_track_items<T: TimelineTrack>(
    project: &mut Project,
    placements: &[ItemPlacement],
) -> Option<()> {
    let mut keys: Vec<_> = placements
        .iter()
        .map(|placement| placement.key)
        .filter(|key| key.kind == T::KIND)
        .collect();
    keys.sort_by_key(|key| (key.track_index, key.item_index));
    for key in keys.into_iter().rev() {
        let items = T::tracks_mut(project).get_mut(key.track_index)?.items_mut();
        items.get(key.item_index)?;
        items.remove(key.item_index);
    }
    Some(())
}
