use std::ops::ControlFlow;

use crate::Fraction;
use crate::items::{
    DragCollisionMode, DragPreviewStatus, ItemKey, MediaTrack, TimelineItem, TrackKind,
    fit_audio_transitions, fit_visual_transitions, hit_item_at, overwrite_track_mut,
};
use crate::math::{time_to_x, track_row_at_y};
use crate::project::{
    AudioItem, AudioTrack, ItemAddress, ItemKind, Project, ProjectItem, SequenceReference, Time,
    TrackAddress, VideoItem, VisualTrack, scaled_time_delta, unscaled_time_delta,
};
use crate::rows::track_index_in_path;
use crate::timeline_operation::SequenceTimeline;
use crate::timeline_search::TimeSlice;
use crate::view::TimelineViewState;
use uuid::Uuid;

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

pub(crate) trait FoldedTiming: MediaTrack {
    fn time_offset(item: &Self::Item) -> Time;
    fn playback_speed(item: &Self::Item) -> Fraction;
    fn apply_mapped_timing(
        item: &mut Self::Item,
        host: &Self::Item,
        nested: &Self::Item,
        delta: Time,
    );
}

impl FoldedTiming for VisualTrack {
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
        delta: Time,
    ) {
        item.time_offset = nested.time_offset.saturating_add(delta);
        item.animation_time_offset = nested.animation_time_offset.saturating_add(delta);
        item.playback_speed *= host.playback_speed;
    }
}

impl FoldedTiming for AudioTrack {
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
        delta: Time,
    ) {
        item.time_offset = nested.time_offset.saturating_add(delta);
        item.playback_speed *= host.playback_speed;
    }
}

/// Streaming, zero-clone hit-test across expanded tracks of kind `T`.
fn find_projected_hit<T: FoldedTiming, R>(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    target_row: usize,
    mut extract: impl FnMut(&[Uuid], Uuid, &T::Item, Time, Time) -> Option<R>,
) -> Option<R> {
    if project.expanded_sequence_paths.is_empty() {
        return None;
    }
    let origin = view.timeline_x();
    for track_index in 0..T::tracks(project).len() {
        let parent_row = crate::rows::row_for_track(project, T::KIND, track_index)?;
        let result = visit_expanded_raw::<T, R>(
            project,
            track_index,
            parent_row,
            |row, path, track, host, _| {
                if row != target_row {
                    return ControlFlow::Continue(());
                }
                for item in track.items() {
                    let Some((start, end)) = mapped_item_times::<T>(host, item) else {
                        continue;
                    };
                    let start_x = time_to_x(start.as_secs_f64(), origin, view);
                    let end_x = time_to_x(end.as_secs_f64(), origin, view);
                    if x >= start_x
                        && x <= end_x
                        && let Some(hit) = extract(path, track.id(), item, start, end)
                    {
                        return ControlFlow::Break(hit);
                    }
                }
                ControlFlow::Continue(())
            },
        );
        if let ControlFlow::Break(hit) = result {
            return Some(hit);
        }
    }
    None
}

pub fn hit_folded_item(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<Vec<Uuid>> {
    if let Some(key) = hit_item_at(project, view, x, y)
        && reference(project, key).is_some()
        && let Some(addr) = crate::selection_state::item_address(project, key)
    {
        return Some(vec![addr.item_id()]);
    }
    if x < view.timeline_x() || y < crate::metrics::RULER_HEIGHT {
        return None;
    }
    let row = track_row_at_y(y + view.scroll_y)?;
    let extract_folder = |path: &[Uuid], has_ref: bool, id: Uuid| {
        has_ref.then(|| path.iter().copied().chain(std::iter::once(id)).collect())
    };
    find_projected_hit::<VisualTrack, _>(project, view, x, row, |path, _, item, _, _| {
        extract_folder(path, VisualTrack::folded_reference(item).is_some(), item.id)
    })
    .or_else(|| {
        find_projected_hit::<AudioTrack, _>(project, view, x, row, |path, _, item, _, _| {
            extract_folder(path, AudioTrack::folded_reference(item).is_some(), item.id)
        })
    })
}

pub fn hit_projected_item(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<ProjectedItemHit> {
    if x < view.timeline_x() || y < crate::metrics::RULER_HEIGHT {
        return None;
    }
    let row = track_row_at_y(y + view.scroll_y)?;
    find_projected_hit::<VisualTrack, _>(
        project,
        view,
        x,
        row,
        |path, track_id, item, start, end| {
            Some(ProjectedItemHit {
                key: VisualTrack::make_item_address(path.to_vec(), track_id, item.id),
                start,
                end,
            })
        },
    )
    .or_else(|| {
        find_projected_hit::<AudioTrack, _>(
            project,
            view,
            x,
            row,
            |path, track_id, item, start, end| {
                Some(ProjectedItemHit {
                    key: AudioTrack::make_item_address(path.to_vec(), track_id, item.id),
                    start,
                    end,
                })
            },
        )
    })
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
    let mut seen = hashbrown::HashSet::new();
    let items: Vec<_> = std::iter::once(hit.key.clone())
        .chain(selected.iter().cloned())
        .filter(|a| {
            project.item_scope(a).as_ref() == Some(&scope)
                && project.item(a).is_some()
                && seen.insert((a.kind(), a.track_id(), a.item_id()))
        })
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
        .collect();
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
        context: &SequenceTimeline,
        project: &Project,
        target: TrackAddress,
    ) -> bool {
        if !context.allows_track_drop(project, &self.key, &target) {
            return false;
        }
        let (Some(source_index), Some(target_index), Some(dest_scope)) = (
            track_index_in_path(project, &self.key.track()),
            track_index_in_path(project, &target),
            project.track_scope(&target),
        ) else {
            return false;
        };
        let track_offset = target_index as isize - source_index as isize;
        let mut targets = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let Some(index) = track_index_in_path(project, &item.key.track()) else {
                return false;
            };
            let dest_path = if item.key.kind() == target.kind() {
                Some(target.sequence_path().to_vec())
            } else {
                project.sequence_path_for_scope(item.key.kind(), &dest_scope)
            };
            let Some(dest_path) = dest_path else {
                return false;
            };
            let Some(dest_idx) = index.checked_add_signed(track_offset) else {
                return false;
            };
            let Some(dest_track) = track_at_path(project, item.key.kind(), &dest_path, dest_idx)
            else {
                return false;
            };
            targets.push(dest_track);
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

fn track_at_path(
    project: &Project,
    kind: ItemKind,
    path: &[Uuid],
    index: usize,
) -> Option<TrackAddress> {
    match kind {
        ItemKind::Comment if path.is_empty() => project
            .comment_tracks
            .get(index)
            .map(|t| TrackAddress::Comment { track_id: t.id }),
        ItemKind::Caption if path.is_empty() => project
            .caption_tracks
            .get(index)
            .map(|t| TrackAddress::Caption { track_id: t.id }),
        ItemKind::Video => VisualTrack::tracks_for_path(project, path)?
            .get(index)
            .map(|t| VisualTrack::make_track_address(path.to_vec(), t.id)),
        ItemKind::Audio => AudioTrack::tracks_for_path(project, path)?
            .get(index)
            .map(|t| AudioTrack::make_track_address(path.to_vec(), t.id)),
        _ => None,
    }
}

pub fn apply_resize_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    (drag.kind != FoldedDragKind::Move).then(|| apply_group_drag(project, drag, collision_mode))?
}

pub fn apply_move_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    (drag.kind == FoldedDragKind::Move).then(|| apply_group_drag(project, drag, collision_mode))?
}

fn validate_group_drag(
    project: &Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<(usize, Time, Time)>> {
    let scope = project.item_scope(&drag.key)?;
    let target_scope = project.track_scope(&drag.target_track)?;
    if drag.items.is_empty()
        || drag
            .items
            .iter()
            .any(|i| project.item_scope(&i.key).as_ref() != Some(&scope))
    {
        return None;
    }
    let mut ranges = Vec::with_capacity(drag.items.len());
    for (idx, member) in drag.items.iter().enumerate() {
        if project.track_scope(&member.target_track).as_ref() != Some(&target_scope)
            || member.target_track.kind() != member.key.kind()
            || !matches!(member.key.kind(), ItemKind::Video | ItemKind::Audio)
            || !project
                .can_move_item_to_sequence_path(&member.key, member.target_track.sequence_path())
            || project.item(&member.key).is_none()
            || project.track(&member.target_track).is_none()
        {
            return None;
        }
        let (start, end) = crate::drop_area::track_drop_range(
            project,
            &member.target_track,
            (member.target_start, member.target_end),
        )?;
        ranges.push((idx, start, end));
    }
    if ranges
        .iter()
        .enumerate()
        .any(|(i, &(a_idx, a_start, a_end))| {
            ranges[i + 1..].iter().any(|&(b_idx, b_start, b_end)| {
                drag.items[a_idx].target_track == drag.items[b_idx].target_track
                    && a_start < b_end
                    && a_end > b_start
            })
        })
    {
        return None;
    }
    if collision_mode == DragCollisionMode::Block {
        for &(idx, start, end) in &ranges {
            let target = &drag.items[idx].target_track;
            if track_collides_ignoring(project, target, start, end, |id| {
                drag.items
                    .iter()
                    .any(|m| &m.key.track() == target && m.key.item_id() == id)
            }) {
                return None;
            }
        }
    }
    Some(ranges)
}

/// Zero-clone read-only validation for `FoldedDrag` (replaces per-pointer-move `project.clone()`).
pub fn can_apply_drag(project: &Project, drag: &FoldedDrag) -> bool {
    validate_group_drag(project, drag, DragCollisionMode::Block).is_some()
}

pub(crate) fn can_apply_move_drag(
    project: &Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> bool {
    drag.kind == FoldedDragKind::Move
        && validate_group_drag(project, drag, collision_mode).is_some()
}

fn apply_group_drag(
    project: &mut Project,
    drag: &FoldedDrag,
    collision_mode: DragCollisionMode,
) -> Option<Vec<ItemAddress>> {
    let ranges = validate_group_drag(project, drag, collision_mode)?;
    let mut candidate = project.clone();
    let mut placements = Vec::with_capacity(ranges.len());
    for (idx, start, end) in ranges {
        let member = &drag.items[idx];
        let mut item = candidate.take_item(&member.key)?;
        apply_project_item_drag(&mut item, drag.kind, start, end)?;
        placements.push((
            member.key.clone(),
            member.target_track.clone(),
            start,
            end,
            item,
        ));
    }

    let mut new_tracks = Vec::<(TrackAddress, TrackAddress)>::new();
    if collision_mode == DragCollisionMode::NewTrack {
        for (_, target, start, end, item) in &placements {
            if new_tracks.iter().any(|(t, _)| t == target)
                || !track_collides_ignoring(&candidate, target, *start, *end, |_| false)
            {
                continue;
            }
            let mut probe = item.clone();
            probe.set_times(*start, *end);
            let address = candidate.insert_item_on_new_track(target.sequence_path(), probe)?;
            new_tracks.push((target.clone(), address.track()));
            candidate
                .take_item(&address)
                .expect("new-track placement must be removable");
        }
    }
    if collision_mode == DragCollisionMode::Overwrite {
        for (_, target, start, end, _) in &placements {
            overwrite_track_mut(candidate.track_mut(target)?, *start, *end);
        }
    }

    let mut moved = Vec::with_capacity(placements.len());
    for (source, target, start, end, item) in placements {
        let dest = new_tracks
            .iter()
            .find_map(|(src, dst)| (src == &target).then_some(dst))
            .unwrap_or(&target);
        if track_collides_ignoring(&candidate, dest, start, end, |_| false) {
            return None;
        }
        let address = candidate
            .insert_item(dest, item)
            .expect("prevalidated folded insertion");
        debug_assert_eq!(address.item_id(), source.item_id());
        moved.push(address);
    }
    *project = candidate;
    Some(moved)
}

pub(crate) fn track_collides_ignoring(
    project: &Project,
    track: &TrackAddress,
    start: Time,
    end: Time,
    mut ignore: impl FnMut(Uuid) -> bool,
) -> bool {
    project.track(track).is_none_or(|track| {
        track.items().any(|item| {
            !ignore(item.id()) && {
                let (s, e) = item.times();
                s < end && e > start
            }
        })
    })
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
            if start >= end
                || !project.can_insert_item(target, source.kind())
                || !project.can_move_item_to_sequence_path(source, target.sequence_path())
            {
                return None;
            }
            let mut item = project.take_item(source)?;
            apply_project_item_drag(&mut item, FoldedDragKind::Move, start, end)?;
            overwrite_track_mut(project.track_mut(target)?, start, end);
            project.insert_item(target, item)
        }
        DragCollisionMode::Block => project.move_item(source, target, start, end),
        DragCollisionMode::NewTrack => project
            .move_item(source, target, start, end)
            .or_else(|| project.move_item_to_new_track(source, target.sequence_path(), start, end)),
    }
}

fn apply_project_item_drag(
    item: &mut ProjectItem,
    kind: FoldedDragKind,
    start: Time,
    end: Time,
) -> Option<()> {
    fn apply_media<T: TimelineItem>(
        item: &mut T,
        kind: FoldedDragKind,
        start: Time,
        end: Time,
        fit: fn(&mut T),
    ) {
        match kind {
            FoldedDragKind::Move => item.set_times(start, end),
            FoldedDragKind::ResizeStart => item.trim_start(start),
            FoldedDragKind::ResizeEnd => item.set_end(end),
        }
        fit(item);
    }
    match item {
        ProjectItem::Comment(i) if kind == FoldedDragKind::Move => i.set_times(start, end),
        ProjectItem::Caption(i) if kind == FoldedDragKind::Move => i.set_times(start, end),
        ProjectItem::Video(i) => apply_media(i.as_mut(), kind, start, end, fit_visual_transitions),
        ProjectItem::Audio(i) => apply_media(i.as_mut(), kind, start, end, fit_audio_transitions),
        _ => return None,
    }
    Some(())
}

pub fn update_drag(drag: &mut FoldedDrag, target: Time, minimum_duration: Time) {
    match drag.kind {
        FoldedDragKind::Move => {
            let earliest_offset = drag
                .items
                .iter()
                .map(|i| i.start.signed_sub(drag.start))
                .min()
                .unwrap_or(Time::ZERO)
                .min(Time::ZERO);
            let start = target.max(Time::ZERO.signed_sub(earliest_offset));
            drag.target_start = start;
            drag.target_end = start.saturating_add(drag.end.saturating_sub(drag.start));
        }
        FoldedDragKind::ResizeStart => {
            let max_delta = drag
                .items
                .iter()
                .map(|i| i.end.saturating_sub(i.start).signed_sub(minimum_duration))
                .min()
                .unwrap_or(Time::ZERO);
            drag.target_start = drag
                .start
                .saturating_add(target.signed_sub(drag.start).min(max_delta));
        }
        FoldedDragKind::ResizeEnd => {
            let min_delta = drag
                .items
                .iter()
                .map(|i| minimum_duration.signed_sub(i.end.saturating_sub(i.start)))
                .max()
                .unwrap_or(Time::ZERO);
            drag.target_end = drag
                .end
                .saturating_add(target.signed_sub(drag.end).max(min_delta));
        }
    }
    drag.update_item_times();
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

pub fn expanded(project: &Project, path: &[Uuid]) -> bool {
    project.expanded_sequence_paths.iter().any(|p| p == path)
}

pub fn expanded_timeline_end(project: &Project) -> Time {
    let mut end = project
        .comment_tracks
        .iter()
        .flat_map(|t| &t.items)
        .map(|i| i.end)
        .max()
        .unwrap_or_default()
        .max(project.duration());
    if !project.expanded_sequence_paths.is_empty() {
        end = end
            .max(expanded_kind_end::<VisualTrack>(project))
            .max(expanded_kind_end::<AudioTrack>(project));
    }
    end
}

fn expanded_kind_end<T: FoldedTiming>(project: &Project) -> Time {
    let mut end = Time::ZERO;
    for track_index in 0..T::tracks(project).len() {
        let _ = visit_expanded_raw::<T, ()>(project, track_index, 0, |_, _, track, host, _| {
            for item in track.items() {
                if let Some((_, item_end)) = mapped_item_times::<T>(host, item) {
                    end = end.max(item_end);
                }
            }
            ControlFlow::Continue(())
        });
    }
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

fn projected_tracks<T: FoldedTiming>(
    project: &Project,
    track_index: usize,
    parent_row: usize,
) -> Vec<ProjectedTrack<T::Item>> {
    let mut projected = Vec::new();
    visit_expanded_projected::<T>(
        project,
        track_index,
        parent_row,
        |_| true,
        |t| projected.push(t),
    );
    projected
}

/// Streams projected expanded tracks, only materializing items for rows where `include_row(row)` is true.
pub(crate) fn visit_expanded_projected<T: FoldedTiming>(
    project: &Project,
    track_index: usize,
    parent_row: usize,
    mut include_row: impl FnMut(usize) -> bool,
    mut on_track: impl FnMut(ProjectedTrack<T::Item>),
) {
    let _ = visit_expanded_raw::<T, ()>(
        project,
        track_index,
        parent_row,
        |row, path, track, host, played_range| {
            if !include_row(row) {
                return ControlFlow::Continue(());
            }
            let items = track
                .items()
                .iter()
                .filter_map(|item| map_item::<T>(host, item))
                .map(|item| {
                    let sequence_path = T::folded_reference(&item).map(|_| {
                        let mut nested = path.to_vec();
                        nested.push(item.id());
                        nested
                    });
                    ProjectedItem {
                        item,
                        sequence_path,
                        played_range,
                    }
                })
                .collect();
            on_track(ProjectedTrack {
                row,
                sequence_path: path.to_vec(),
                track_id: track.id(),
                items,
            });
            ControlFlow::Continue(())
        },
    );
}

fn visit_expanded_raw<T: FoldedTiming, B>(
    project: &Project,
    track_index: usize,
    parent_row: usize,
    mut on_track: impl FnMut(usize, &[Uuid], &T, &T::Item, Option<(Time, Time)>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if project.expanded_sequence_paths.is_empty() {
        return ControlFlow::Continue(());
    }
    let Some(track) = T::tracks(project).get(track_index) else {
        return ControlFlow::Continue(());
    };
    let mut row = parent_row + 1;
    let mut stack = Vec::new();
    let mut path = Vec::new();
    for host in track.items() {
        let Some(reference) = T::folded_reference(host) else {
            continue;
        };
        path.clear();
        path.push(host.id());
        if expanded(project, &path) {
            visit_sequence::<T, B>(
                project,
                reference,
                host,
                Some((host.start(), host.end())),
                &mut path,
                &mut row,
                &mut stack,
                &mut on_track,
            )?;
        }
    }
    ControlFlow::Continue(())
}

#[allow(clippy::too_many_arguments)]
fn visit_sequence<T: FoldedTiming, B>(
    project: &Project,
    reference: SequenceReference,
    host: &T::Item,
    played_range: Option<(Time, Time)>,
    path: &mut Vec<Uuid>,
    row: &mut usize,
    stack: &mut Vec<Uuid>,
    on_track: &mut impl FnMut(usize, &[Uuid], &T, &T::Item, Option<(Time, Time)>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if stack.contains(&reference.sequence_id) {
        return ControlFlow::Continue(());
    }
    let Some(sequence) = project.folded_sequence(reference.sequence_id) else {
        return ControlFlow::Continue(());
    };
    stack.push(reference.sequence_id);
    let tracks = T::folded_tracks(sequence);
    for idx in 0..tracks.len() {
        let track = &tracks[crate::rows::visual_index(T::KIND, tracks.len(), idx)];
        let current_row = *row;
        *row += 1;
        on_track(current_row, path, track, host, played_range)?;

        for nested_host in track.items() {
            let Some(nested_ref) = T::folded_reference(nested_host) else {
                continue;
            };
            path.push(nested_host.id());
            if expanded(project, path)
                && let Some(mapped) = map_item::<T>(host, nested_host)
            {
                let nested_played = played_range.and_then(|(rs, re)| {
                    let (s, e) = (mapped.start().max(rs), mapped.end().min(re));
                    (e > s).then_some((s, e))
                });
                visit_sequence::<T, B>(
                    project,
                    nested_ref,
                    &mapped,
                    nested_played,
                    path,
                    row,
                    stack,
                    on_track,
                )?;
            }
            path.pop();
        }
    }
    stack.pop();
    ControlFlow::Continue(())
}

fn mapped_item_times<T: FoldedTiming>(host: &T::Item, nested: &T::Item) -> Option<(Time, Time)> {
    let map_time = |t: Time| {
        host.start().saturating_add(unscaled_time_delta(
            t.signed_sub(T::time_offset(host)),
            T::playback_speed(host),
        ))
    };
    let (a, b) = (map_time(nested.start()), map_time(nested.end()));
    let (start, end) = (a.min(b), a.max(b));
    (end > start).then_some((start, end))
}

fn map_item<T: FoldedTiming>(host: &T::Item, nested: &T::Item) -> Option<T::Item> {
    let (start, end) = mapped_item_times::<T>(host, nested)?;
    let mut item = nested.clone();
    item.set_times(start, end);
    let seq_time = T::time_offset(host).saturating_add(scaled_time_delta(
        start.signed_sub(host.start()),
        T::playback_speed(host),
    ));
    let delta = scaled_time_delta(
        seq_time.signed_sub(nested.start()),
        T::playback_speed(&item),
    );
    T::apply_mapped_timing(&mut item, host, nested, delta);
    Some(item)
}

pub fn toggle_sequence(
    project: &std::rc::Rc<std::cell::RefCell<Project>>,
    selection: &crate::selection_state::SharedSelectionState,
    path: Vec<Uuid>,
) {
    let mut project = project.borrow_mut();
    let collapsed = if let Some(idx) = project
        .expanded_sequence_paths
        .iter()
        .position(|p| *p == path)
    {
        project.expanded_sequence_paths.remove(idx);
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
