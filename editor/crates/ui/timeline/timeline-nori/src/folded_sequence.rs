use crate::Fraction;
use crate::items::{
    DragCollisionMode, DragPreviewStatus, ItemKey, TimelineItem, TimelineTrack, TrackKind,
    fit_audio_transitions, fit_visual_transitions, hit_item_at, overwrite_track_mut,
};
use crate::project::{
    AudioItem, AudioSource, AudioTrack, FoldedSequence, ItemAddress, ItemKind, Project,
    ProjectItem, SequenceReference, Time, TrackAddress, VideoItem, VideoItemContent, VisualTrack,
    scaled_time_delta, unscaled_time_delta,
};
use uuid::Uuid;

use super::{TRACK_HEIGHT, TimelineViewState, timeline_x};
use crate::timeline_operation::TimelineOperationContext;

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum FoldedDragKind {
    Move,
    ResizeStart,
    ResizeEnd,
}

#[derive(Clone)]
pub struct FoldedDrag {
    pub key: ItemAddress,
    pub target_track: TrackAddress,
    pub kind: FoldedDragKind,
    pub start: Time,
    pub end: Time,
    pub target_start: Time,
    pub target_end: Time,
    pub pointer_offset: Time,
    pub items: Vec<FoldedDragItem>,
    pub cross_scope_preview_row: Option<usize>,
    pub valid_drop: bool,
    pub preview_status: DragPreviewStatus,
}

#[derive(Clone)]
pub struct FoldedDragItem {
    pub key: ItemAddress,
    pub start: Time,
    pub end: Time,
    pub target_track: TrackAddress,
    pub target_start: Time,
    pub target_end: Time,
}

pub struct ProjectedItemHit {
    pub key: ItemAddress,
    pub start: Time,
    pub end: Time,
}

pub struct ProjectedTrack<T> {
    pub row: usize,
    pub sequence_path: Vec<Uuid>,
    pub track_id: Uuid,
    pub items: Vec<ProjectedItem<T>>,
}

pub struct ProjectedItem<T> {
    pub item: T,
    pub sequence_path: Option<Vec<Uuid>>,
    pub played_range: Option<(Time, Time)>,
}

pub type ProjectedVideoTrack = ProjectedTrack<VideoItem>;
pub type ProjectedVideoItem = ProjectedItem<VideoItem>;
pub type ProjectedAudioTrack = ProjectedTrack<AudioItem>;
pub type ProjectedAudioItem = ProjectedItem<AudioItem>;

#[derive(Clone, Copy)]
struct ProjectionHost<'a, T> {
    item: &'a T,
    played_range: Option<(Time, Time)>,
}

trait FoldedMediaTrack: TimelineTrack {
    const REVERSE_NESTED: bool;

    fn sequence_tracks(sequence: &FoldedSequence) -> &[Self];
    fn folded_reference(item: &Self::Item) -> Option<SequenceReference>;
    fn time_offset(item: &Self::Item) -> Time;
    fn playback_speed(item: &Self::Item) -> Fraction;
    fn apply_mapped_timing(
        item: &mut Self::Item,
        host: &Self::Item,
        nested: &Self::Item,
        source_delta: Time,
    );
    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress;
}

impl FoldedMediaTrack for VisualTrack {
    const REVERSE_NESTED: bool = true;

    fn sequence_tracks(sequence: &FoldedSequence) -> &[Self] {
        &sequence.video_tracks
    }

    fn folded_reference(item: &Self::Item) -> Option<SequenceReference> {
        match item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        }
    }

    fn time_offset(item: &Self::Item) -> Time {
        item.time_offset
    }

    fn playback_speed(item: &Self::Item) -> Fraction {
        item.playback_speed
    }

    fn apply_mapped_timing(
        item: &mut Self::Item,
        host: &Self::Item,
        nested: &Self::Item,
        source_delta: Time,
    ) {
        item.time_offset = nested.time_offset.saturating_add(source_delta);
        item.animation_time_offset = nested.animation_time_offset.saturating_add(source_delta);
        item.playback_speed *= host.playback_speed;
    }

    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Video {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

impl FoldedMediaTrack for AudioTrack {
    const REVERSE_NESTED: bool = false;

    fn sequence_tracks(sequence: &FoldedSequence) -> &[Self] {
        &sequence.audio_tracks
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

    fn time_offset(item: &Self::Item) -> Time {
        item.time_offset
    }

    fn playback_speed(item: &Self::Item) -> Fraction {
        item.playback_speed
    }

    fn apply_mapped_timing(
        item: &mut Self::Item,
        host: &Self::Item,
        nested: &Self::Item,
        source_delta: Time,
    ) {
        item.time_offset = nested.time_offset.saturating_add(source_delta);
        item.playback_speed *= host.playback_speed;
    }

    fn make_address(sequence_path: Vec<Uuid>, track_id: Uuid, item_id: Uuid) -> ItemAddress {
        ItemAddress::Audio {
            sequence_path,
            track_id,
            item_id,
        }
    }
}

pub fn hit_folded_item(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<Vec<Uuid>> {
    if let Some(key) = hit_item_at(project, view, x, y)
        && reference(project, key).is_some()
    {
        return Some(vec![item_id(project, key)?]);
    }

    let row = ((y + view.scroll_y - super::RULER_HEIGHT) / TRACK_HEIGHT).floor() as usize;
    hit_folded_item_for::<VisualTrack>(project, view, x, row)
        .or_else(|| hit_folded_item_for::<AudioTrack>(project, view, x, row))
}

fn hit_folded_item_for<T: FoldedMediaTrack>(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    row: usize,
) -> Option<Vec<Uuid>> {
    for track_index in 0..T::tracks(project).len() {
        let parent_row = crate::items::row_for_track(project, T::KIND, track_index)?;
        for track in projected_tracks::<T>(project, track_index, parent_row) {
            if track.row != row {
                continue;
            }
            for item in track.items {
                if let Some(path) = item.sequence_path
                    && hits_item(x, item.item.start(), item.item.end(), view)
                {
                    return Some(path);
                }
            }
        }
    }
    None
}

pub fn hit_projected_item(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<ProjectedItemHit> {
    if x < timeline_x(view) || y < super::RULER_HEIGHT {
        return None;
    }
    let row = ((y + view.scroll_y - super::RULER_HEIGHT) / TRACK_HEIGHT).floor() as usize;
    hit_projected_item_for::<VisualTrack>(project, view, x, row)
        .or_else(|| hit_projected_item_for::<AudioTrack>(project, view, x, row))
}

fn hit_projected_item_for<T: FoldedMediaTrack>(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    row: usize,
) -> Option<ProjectedItemHit> {
    for track_index in 0..T::tracks(project).len() {
        let parent_row = crate::items::row_for_track(project, T::KIND, track_index)?;
        for track in projected_tracks::<T>(project, track_index, parent_row) {
            if track.row != row {
                continue;
            }
            let item = track
                .items
                .iter()
                .find(|item| hits_item(x, item.item.start(), item.item.end(), view))?;
            return Some(ProjectedItemHit {
                key: T::make_address(track.sequence_path, track.track_id, item.item.id()),
                start: item.item.start(),
                end: item.item.end(),
            });
        }
    }
    None
}

pub fn begin_drag(
    project: &Project,
    hit: ProjectedItemHit,
    kind: FoldedDragKind,
    pointer_seconds: f64,
    selected: &[ItemAddress],
) -> Option<FoldedDrag> {
    project.item(&hit.key)?;
    let scope = project.item_scope(&hit.key)?;
    let target_track = hit.key.track();
    let mut addresses = std::iter::once(hit.key.clone())
        .chain(selected.iter().cloned())
        .filter(|address| project.item_scope(address).as_ref() == Some(&scope))
        .filter(|address| project.item(address).is_some())
        .collect::<Vec<_>>();
    let mut identities = Vec::new();
    addresses.retain(|address| {
        let identity = (address.kind(), address.track_id(), address.item_id());
        if identities.contains(&identity) {
            false
        } else {
            identities.push(identity);
            true
        }
    });
    let items = addresses
        .into_iter()
        .filter_map(|key| {
            let (start, end) = project.timeline_item_times(&key)?;
            Some(FoldedDragItem {
                target_track: key.track(),
                key,
                start,
                end,
                target_start: start,
                target_end: end,
            })
        })
        .collect::<Vec<_>>();
    if items.iter().all(|item| item.key != hit.key) {
        return None;
    }
    Some(FoldedDrag {
        key: hit.key,
        target_track,
        kind,
        start: hit.start,
        end: hit.end,
        target_start: hit.start,
        target_end: hit.end,
        pointer_offset: Time::from_seconds_f64(pointer_seconds).signed_sub(hit.start),
        items,
        cross_scope_preview_row: None,
        valid_drop: true,
        preview_status: DragPreviewStatus::Clear,
    })
}

impl FoldedDrag {
    pub fn preview(&self, address: &ItemAddress) -> Option<&FoldedDragItem> {
        self.items.iter().find(|item| &item.key == address)
    }

    pub fn preview_at(&self, address: &ItemAddress) -> Option<&FoldedDragItem> {
        self.items.iter().find(|item| {
            item.key.item_id() == address.item_id() && item.target_track == address.track()
        })
    }

    pub fn set_target_track(
        &mut self,
        context: &dyn TimelineOperationContext,
        project: &Project,
        target: TrackAddress,
    ) -> bool {
        if !context.allows_track_drop(project, &self.key, &target) {
            return false;
        }
        let source_tracks = concrete_tracks(project, self.key.kind(), self.key.sequence_path());
        let Some(source_index) = source_tracks
            .iter()
            .position(|track| *track == self.key.track())
        else {
            return false;
        };
        let Some(destination_scope) = project.track_scope(&target) else {
            return false;
        };
        let destination_tracks = concrete_tracks(project, target.kind(), target.sequence_path());
        let Some(target_index) = destination_tracks.iter().position(|track| *track == target)
        else {
            return false;
        };
        let track_offset = target_index as isize - source_index as isize;
        let mut targets = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let source_kind_tracks =
                concrete_tracks(project, item.key.kind(), item.key.sequence_path());
            let Some(index) = source_kind_tracks
                .iter()
                .position(|track| *track == item.key.track())
            else {
                return false;
            };
            let destination_path = if item.key.kind() == target.kind() {
                Some(target.sequence_path().to_vec())
            } else {
                project.sequence_path_for_scope(item.key.kind(), &destination_scope)
            };
            let Some(destination_path) = destination_path else {
                return false;
            };
            let destination_kind_tracks =
                concrete_tracks(project, item.key.kind(), &destination_path);
            let target_index = index as isize + track_offset;
            if target_index < 0 || target_index as usize >= destination_kind_tracks.len() {
                return false;
            }
            targets.push(destination_kind_tracks[target_index as usize].clone());
        }
        for (item, target) in self.items.iter_mut().zip(targets) {
            item.target_track = target;
        }
        self.target_track = target;
        true
    }

    fn update_item_times(&mut self) {
        let start_delta = self.target_start.signed_sub(self.start);
        let end_delta = self.target_end.signed_sub(self.end);
        for item in &mut self.items {
            match self.kind {
                FoldedDragKind::Move => {
                    item.target_start = item.start.saturating_add(start_delta);
                    item.target_end = item.end.saturating_add(start_delta);
                }
                FoldedDragKind::ResizeStart => {
                    item.target_start = item.start.saturating_add(start_delta);
                    item.target_end = item.end;
                }
                FoldedDragKind::ResizeEnd => {
                    item.target_start = item.start;
                    item.target_end = item.end.saturating_add(end_delta);
                }
            }
        }
    }
}

fn concrete_tracks(project: &Project, kind: ItemKind, path: &[Uuid]) -> Vec<TrackAddress> {
    match kind {
        ItemKind::Comment => project
            .comment_tracks
            .iter()
            .filter(|_| path.is_empty())
            .map(|track| TrackAddress::Comment { track_id: track.id })
            .collect(),
        ItemKind::Caption => project
            .caption_tracks
            .iter()
            .filter(|_| path.is_empty())
            .map(|track| TrackAddress::Caption { track_id: track.id })
            .collect(),
        ItemKind::Video => project
            .video_tracks_for_path(path)
            .into_iter()
            .flatten()
            .map(|track| TrackAddress::Video {
                sequence_path: path.to_vec(),
                track_id: track.id,
            })
            .collect(),
        ItemKind::Audio => project
            .audio_tracks_for_path(path)
            .into_iter()
            .flatten()
            .map(|track| TrackAddress::Audio {
                sequence_path: path.to_vec(),
                track_id: track.id,
            })
            .collect(),
    }
}

pub fn apply_resize_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    if drag.kind == FoldedDragKind::Move {
        return None;
    }
    apply_group_drag(project, drag, collision_mode)
}

pub fn apply_move_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    (drag.kind == FoldedDragKind::Move).then(|| apply_group_drag(project, drag, collision_mode))?
}

struct FoldedPlacement {
    source: ItemAddress,
    target: TrackAddress,
    start: Time,
    end: Time,
    item: ProjectItem,
}

fn apply_group_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    let scope = project.item_scope(&drag.key)?;
    let target_scope = project.track_scope(&drag.target_track)?;
    if drag.items.is_empty()
        || drag
            .items
            .iter()
            .any(|item| project.item_scope(&item.key).as_ref() != Some(&scope))
    {
        return None;
    }
    let mut candidate = project.clone();
    let mut placements = Vec::with_capacity(drag.items.len());
    for member in &drag.items {
        if project.track_scope(&member.target_track).as_ref() != Some(&target_scope)
            || member.target_track.kind() != member.key.kind()
            || !project
                .can_move_item_to_sequence_path(&member.key, member.target_track.sequence_path())
        {
            return None;
        }
        let (start, end) = crate::drop_area::track_drop_range(
            project,
            &member.target_track,
            (member.target_start, member.target_end),
        )?;
        let mut item = candidate.take_item(&member.key)?;
        match &mut item {
            ProjectItem::Comment(_) | ProjectItem::Caption(_) => return None,
            ProjectItem::Video(item) => {
                apply_media_drag(item.as_mut(), drag.kind, start, end, fit_visual_transitions);
            }
            ProjectItem::Audio(item) => {
                apply_media_drag(item.as_mut(), drag.kind, start, end, fit_audio_transitions);
            }
        }
        placements.push(FoldedPlacement {
            source: member.key.clone(),
            target: member.target_track.clone(),
            start,
            end,
            item,
        });
    }
    if placements.iter().enumerate().any(|(index, placement)| {
        placements[index + 1..].iter().any(|other| {
            placement.target == other.target
                && placement.start < other.end
                && placement.end > other.start
        })
    }) {
        return None;
    }

    let mut new_tracks = Vec::<(TrackAddress, TrackAddress)>::new();
    if collision_mode == DragCollisionMode::NewTrack {
        for placement in &placements {
            if new_tracks
                .iter()
                .any(|(target, _)| target == &placement.target)
                || !track_collides(
                    &candidate,
                    &placement.target,
                    placement.start,
                    placement.end,
                )
            {
                continue;
            }
            let mut item = placement.item.clone();
            item.set_times(placement.start, placement.end);
            let address =
                candidate.insert_item_on_new_track(placement.target.sequence_path(), item)?;
            new_tracks.push((placement.target.clone(), address.track()));
            candidate
                .take_item(&address)
                .expect("new-track placement must be removable");
        }
    }

    if collision_mode == DragCollisionMode::Block
        && placements.iter().any(|placement| {
            track_collides(
                &candidate,
                &placement.target,
                placement.start,
                placement.end,
            )
        })
    {
        return None;
    }
    if collision_mode == DragCollisionMode::Overwrite {
        for placement in &placements {
            overwrite_track_mut(
                candidate.track_mut(&placement.target)?,
                placement.start,
                placement.end,
            );
        }
    }

    let mut moved = Vec::with_capacity(placements.len());
    for placement in placements {
        let target = new_tracks
            .iter()
            .find_map(|(source, target)| (source == &placement.target).then_some(target))
            .unwrap_or(&placement.target);
        if track_collides(&candidate, target, placement.start, placement.end) {
            return None;
        }
        let address = candidate
            .insert_item(target, placement.item)
            .expect("prevalidated folded group insertion must succeed");
        debug_assert_eq!(address.item_id(), placement.source.item_id());
        moved.push(address);
    }
    *project = candidate;
    Some(moved)
}

fn track_collides(project: &Project, track: &TrackAddress, start: Time, end: Time) -> bool {
    project.track(track).is_none_or(|track| {
        track.items().any(|item| {
            let (item_start, item_end) = item.times();
            item_start < end && item_end > start
        })
    })
}

pub fn can_apply_drag(project: &Project, drag: &FoldedDrag) -> bool {
    let mut candidate = project.clone();
    apply_group_drag(&mut candidate, drag, DragCollisionMode::Block).is_some()
}

pub fn move_item_with_collision(
    project: &mut Project,
    source: &ItemAddress,
    target: &TrackAddress,
    start: Time,
    end: Time,
    collision_mode: DragCollisionMode,
) -> Option<ItemAddress> {
    match collision_mode {
        DragCollisionMode::Overwrite => {
            overwrite_drag(project, source, target, FoldedDragKind::Move, start, end)
        }
        DragCollisionMode::Block => project.move_item(source, target, start, end),
        DragCollisionMode::NewTrack => project
            .move_item(source, target, start, end)
            .or_else(|| project.move_item_to_new_track(source, target.sequence_path(), start, end)),
    }
}

fn overwrite_drag(
    project: &mut Project,
    address: &ItemAddress,
    track: &TrackAddress,
    kind: FoldedDragKind,
    start: Time,
    end: Time,
) -> Option<ItemAddress> {
    if start >= end
        || !project.can_insert_item(track, address.kind())
        || !project.can_move_item_to_sequence_path(address, track.sequence_path())
    {
        return None;
    }
    if matches!(address.kind(), ItemKind::Comment | ItemKind::Caption)
        && kind != FoldedDragKind::Move
    {
        panic!("caption overwrite resizing must use the root resize operation");
    }
    let mut item = project.take_item(address)?;
    match &mut item {
        ProjectItem::Comment(item) => item.set_times(start, end),
        ProjectItem::Caption(item) => item.set_times(start, end),
        ProjectItem::Video(item) => {
            apply_media_drag(item.as_mut(), kind, start, end, fit_visual_transitions);
        }
        ProjectItem::Audio(item) => {
            apply_media_drag(item.as_mut(), kind, start, end, fit_audio_transitions);
        }
    }
    let track_mut = project
        .track_mut(track)
        .expect("prevalidated folded item insertion must succeed");
    assert_eq!(track.kind(), item.kind(), "prevalidated folded item insertion must succeed");
    overwrite_track_mut(track_mut, start, end);
    let address = project
        .insert_item(track, item)
        .expect("prevalidated folded item insertion must succeed");
    Some(address)
}

fn apply_media_drag<T: TimelineItem>(
    item: &mut T,
    kind: FoldedDragKind,
    start: Time,
    end: Time,
    fit_transitions: impl FnOnce(&mut T),
) {
    match kind {
        FoldedDragKind::Move => item.set_times(start, end),
        FoldedDragKind::ResizeStart => item.trim_start(start),
        FoldedDragKind::ResizeEnd => item.set_end(end),
    }
    fit_transitions(item);
}

pub fn update_drag(drag: &mut FoldedDrag, target: Time, minimum_duration: Time) {
    match drag.kind {
        FoldedDragKind::Move => {
            let earliest_offset = drag
                .items
                .iter()
                .map(|item| item.start.signed_sub(drag.start))
                .min()
                .unwrap_or(Time::ZERO)
                .min(Time::ZERO);
            let start = target.max(Time::ZERO.signed_sub(earliest_offset));
            let duration = drag.end.saturating_sub(drag.start);
            drag.target_start = start;
            drag.target_end = start.saturating_add(duration);
        }
        FoldedDragKind::ResizeStart => {
            let max_delta = drag
                .items
                .iter()
                .map(|item| {
                    item.end
                        .saturating_sub(item.start)
                        .signed_sub(minimum_duration)
                })
                .min()
                .unwrap_or(Time::ZERO);
            let delta = target.signed_sub(drag.start).min(max_delta);
            drag.target_start = drag.start.saturating_add(delta);
        }
        FoldedDragKind::ResizeEnd => {
            let min_delta = drag
                .items
                .iter()
                .map(|item| minimum_duration.signed_sub(item.end.saturating_sub(item.start)))
                .max()
                .unwrap_or(Time::ZERO);
            let delta = target.signed_sub(drag.end).max(min_delta);
            drag.target_end = drag.end.saturating_add(delta);
        }
    }
    drag.update_item_times();
}

fn hits_item(x: f64, start: Time, end: Time, view: TimelineViewState) -> bool {
    let start_x =
        timeline_x(view) + (start.as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    let end_x =
        timeline_x(view) + (end.as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    x >= start_x && x <= end_x
}

pub fn reference(project: &Project, key: ItemKey) -> Option<SequenceReference> {
    match key.kind {
        TrackKind::Video => VisualTrack::folded_reference(
            project
                .video_tracks
                .get(key.track_index)?
                .items
                .get(key.item_index)?,
        ),
        TrackKind::Audio => AudioTrack::folded_reference(
            project
                .audio_tracks
                .get(key.track_index)?
                .items
                .get(key.item_index)?,
        ),
        TrackKind::Comment | TrackKind::Caption => None,
    }
}

fn item_id(project: &Project, key: ItemKey) -> Option<Uuid> {
    match key.kind {
        TrackKind::Video => project
            .video_tracks
            .get(key.track_index)?
            .items
            .get(key.item_index)
            .map(|item| item.id),
        TrackKind::Audio => project
            .audio_tracks
            .get(key.track_index)?
            .items
            .get(key.item_index)
            .map(|item| item.id),
        TrackKind::Comment | TrackKind::Caption => None,
    }
}

pub fn expanded(project: &Project, path: &[Uuid]) -> bool {
    project
        .expanded_sequence_paths
        .iter()
        .any(|expanded| expanded == path)
}

pub fn expanded_timeline_end(project: &Project) -> Time {
    project
        .comment_tracks
        .iter()
        .flat_map(|track| &track.items)
        .map(|item| item.end)
        .max()
        .unwrap_or_default()
        .max(project.duration())
        .max(expanded_kind_end::<VisualTrack>(project))
        .max(expanded_kind_end::<AudioTrack>(project))
}

fn expanded_kind_end<T: FoldedMediaTrack>(project: &Project) -> Time {
    let mut end = Time::ZERO;
    for track in T::tracks(project) {
        for host in track.items() {
            let host_id = host.id();
            if let Some(reference) = T::folded_reference(host)
                && expanded(project, &[host_id])
            {
                end = end.max(expanded_end::<T>(
                    project,
                    reference,
                    host,
                    &[host_id],
                    &mut Vec::new(),
                ));
            }
        }
    }
    end
}

fn expanded_end<T: FoldedMediaTrack>(
    project: &Project,
    reference: SequenceReference,
    host: &T::Item,
    path: &[Uuid],
    stack: &mut Vec<Uuid>,
) -> Time {
    if stack.contains(&reference.sequence_id) {
        return Time::ZERO;
    }
    let Some(sequence) = project.folded_sequence(reference.sequence_id) else {
        return Time::ZERO;
    };
    stack.push(reference.sequence_id);
    let mut end = Time::ZERO;
    for track in T::sequence_tracks(sequence) {
        for item in track.items() {
            end = end.max(
                map_time(
                    host.start(),
                    T::time_offset(host),
                    T::playback_speed(host),
                    item.start(),
                )
                .max(map_time(
                    host.start(),
                    T::time_offset(host),
                    T::playback_speed(host),
                    item.end(),
                )),
            );
            if let Some(reference) = T::folded_reference(item) {
                let mut nested_path = path.to_vec();
                nested_path.push(item.id());
                if expanded(project, &nested_path)
                    && let Some(mapped) = map_item::<T>(host, item)
                {
                    end = end.max(expanded_end::<T>(
                        project,
                        reference,
                        &mapped,
                        &nested_path,
                        stack,
                    ));
                }
            }
        }
    }
    stack.pop();
    end
}

pub fn projected_video_tracks(
    project: &Project,
    track_index: usize,
    parent_row: usize,
) -> Vec<ProjectedVideoTrack> {
    projected_tracks::<VisualTrack>(project, track_index, parent_row)
}

pub fn projected_audio_tracks(
    project: &Project,
    track_index: usize,
    parent_row: usize,
) -> Vec<ProjectedAudioTrack> {
    projected_tracks::<AudioTrack>(project, track_index, parent_row)
}

fn projected_tracks<T: FoldedMediaTrack>(
    project: &Project,
    track_index: usize,
    parent_row: usize,
) -> Vec<ProjectedTrack<T::Item>> {
    let Some(track) = T::tracks(project).get(track_index) else {
        return Vec::new();
    };
    let mut row = parent_row + 1;
    let mut projected = Vec::new();
    for host in track.items() {
        let Some(reference) = T::folded_reference(host) else {
            continue;
        };
        let path = vec![host.id()];
        if expanded(project, &path) {
            project_sequence::<T>(
                project,
                reference,
                ProjectionHost {
                    item: host,
                    played_range: Some((host.start(), host.end())),
                },
                &path,
                &mut row,
                &mut projected,
                &mut Vec::new(),
            );
        }
    }
    projected
}

fn project_sequence<T: FoldedMediaTrack>(
    project: &Project,
    reference: SequenceReference,
    host: ProjectionHost<'_, T::Item>,
    path: &[Uuid],
    row: &mut usize,
    projected: &mut Vec<ProjectedTrack<T::Item>>,
    stack: &mut Vec<Uuid>,
) {
    if stack.contains(&reference.sequence_id) {
        return;
    }
    let Some(sequence) = project.folded_sequence(reference.sequence_id) else {
        return;
    };
    stack.push(reference.sequence_id);
    let tracks = T::sequence_tracks(sequence);
    for index in 0..tracks.len() {
        let track = &tracks[if T::REVERSE_NESTED {
            tracks.len() - 1 - index
        } else {
            index
        }];
        let items = track
            .items()
            .iter()
            .filter_map(|item| map_item::<T>(host.item, item))
            .map(|item| {
                let sequence_path = T::folded_reference(&item).map(|_| {
                    let mut nested = path.to_vec();
                    nested.push(item.id());
                    nested
                });
                ProjectedItem {
                    item,
                    sequence_path,
                    played_range: host.played_range,
                }
            })
            .collect();
        projected.push(ProjectedTrack {
            row: *row,
            sequence_path: path.to_vec(),
            track_id: track.id(),
            items,
        });
        *row += 1;

        for nested_host in track.items() {
            let Some(nested_reference) = T::folded_reference(nested_host) else {
                continue;
            };
            let mut nested_path = path.to_vec();
            nested_path.push(nested_host.id());
            if !expanded(project, &nested_path) {
                continue;
            }
            let Some(mapped_host) = map_item::<T>(host.item, nested_host) else {
                continue;
            };
            let nested_played_range =
                intersect_range(host.played_range, mapped_host.start(), mapped_host.end());
            project_sequence::<T>(
                project,
                nested_reference,
                ProjectionHost {
                    item: &mapped_host,
                    played_range: nested_played_range,
                },
                &nested_path,
                row,
                projected,
                stack,
            );
        }
    }
    stack.pop();
}

fn map_item<T: FoldedMediaTrack>(host: &T::Item, nested: &T::Item) -> Option<T::Item> {
    let mut item = nested.clone();
    let start = map_time(
        host.start(),
        T::time_offset(host),
        T::playback_speed(host),
        nested.start(),
    );
    let end = map_time(
        host.start(),
        T::time_offset(host),
        T::playback_speed(host),
        nested.end(),
    );
    let (mapped_start, mapped_end) = (start.min(end), start.max(end));
    item.set_times(mapped_start, mapped_end);
    (mapped_end > mapped_start).then(|| {
        let nested_speed = T::playback_speed(&item);
        let sequence_time = T::time_offset(host).saturating_add(scaled_time_delta(
            mapped_start.signed_sub(host.start()),
            T::playback_speed(host),
        ));
        let source_delta =
            scaled_time_delta(sequence_time.signed_sub(nested.start()), nested_speed);
        T::apply_mapped_timing(&mut item, host, nested, source_delta);
        item
    })
}

fn intersect_range(range: Option<(Time, Time)>, start: Time, end: Time) -> Option<(Time, Time)> {
    let (range_start, range_end) = range?;
    let start = start.max(range_start);
    let end = end.min(range_end);
    (end > start).then_some((start, end))
}

fn map_time(host_start: Time, host_offset: Time, host_speed: Fraction, nested_time: Time) -> Time {
    host_start.saturating_add(unscaled_time_delta(
        nested_time.signed_sub(host_offset),
        host_speed,
    ))
}

pub fn toggle_sequence(
    project: &std::rc::Rc<std::cell::RefCell<Project>>,
    selection: &crate::selection_state::SharedSelectionState,
    path: Vec<uuid::Uuid>,
) {
    let mut project = project.borrow_mut();
    let collapsed = if let Some(index) = project
        .expanded_sequence_paths
        .iter()
        .position(|expanded| *expanded == path)
    {
        project.expanded_sequence_paths.remove(index);
        true
    } else {
        project.expanded_sequence_paths.push(path.clone());
        false
    };
    #[cfg(not(target_arch = "wasm32"))]
    crate::project::save_view_state(&project);
    drop(project);
    if collapsed {
        let mut selected = crate::selection_state::selected_nested_items(selection);
        selected.retain(|item| !item.sequence_path().starts_with(&path));
        let focused = crate::selection_state::focused_nested_item(selection)
            .filter(|item| selected.contains(item));
        crate::selection_state::set_selected_nested_items(selection, selected, focused);
    }
}
