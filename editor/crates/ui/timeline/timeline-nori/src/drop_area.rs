use crate::items::{DragCollisionMode, DragPreviewStatus, DragTrackRow, hit_item_at};
use crate::project::{AudioSource, ItemAddress, ItemRef, Project, SequenceReference, Time, TrackAddress, VideoItemContent};
use crate::selection_state;
use crate::timeline_operation::SequenceTimeline;
use crate::view::TimelineViewState;

#[derive(Clone)]
pub enum DropDestination {
    Track(TrackAddress),
    NewTrack(Vec<uuid::Uuid>),
}

#[derive(Clone, Copy)]
pub struct DragDropContext<'a> {
    pub project: &'a Project,
    pub view: TimelineViewState,
    pub position: panko::DVec2,
    pub collision_mode: DragCollisionMode,
}

pub fn root_item_drop(
    mut context: DragDropContext<'_>,
    group: &crate::items::DraggedGroup,
) -> Option<ItemDrop> {
    if group.items.len() != 1 {
        return None;
    }
    let (row, DragTrackRow::Original(original_row)) = group.hover_track? else {
        return None;
    };
    context.view.scroll_y += crate::math::row_y(original_row) - crate::math::row_y(row);
    let item = &group.items[0];
    let source = selection_state::item_address(context.project, item.key)?;
    let drop = ItemDrop::at(
        context,
        &SequenceTimeline::root(),
        &source,
        crate::items::target_item_times(group, item)?,
    )?;
    if !drop.is_nested() {
        if !group.valid_drop
            || !group.new_tracks.is_empty()
            || context.collision_mode == DragCollisionMode::NewTrack
        {
            return None;
        }
        let index = crate::items::target_track_index(group, item)?;
        let resolved = selection_state::track_address(
            context.project,
            shrimply_timeline_edit::TrackKey {
                kind: item.key.kind,
                track_index: index,
            },
        )?;
        if drop.target_track() != Some(&resolved) {
            return None;
        }
    }
    Some(drop)
}

pub fn update_root_preview(context: DragDropContext<'_>, group: &mut crate::items::DraggedGroup) {
    if let Some(drop) = root_item_drop(context, group).filter(ItemDrop::is_nested) {
        group.valid_drop = drop.can_apply(context.project);
        group.preview_status = if !group.valid_drop {
            DragPreviewStatus::Blocked
        } else {
            match context.collision_mode {
                DragCollisionMode::Overwrite => DragPreviewStatus::Overwrite,
                DragCollisionMode::Block => DragPreviewStatus::Clear,
                DragCollisionMode::NewTrack => DragPreviewStatus::NewTrack,
            }
        };
        group.cross_scope_preview_row = match group.hover_track {
            Some((_, DragTrackRow::Original(row))) => Some(row),
            _ => None,
        };
        group.new_tracks.clear();
        group.blocked_indicators.clear();
        group.overwrite_indicators.clear();
    }
}

#[derive(Clone)]
pub struct ItemDrop {
    source: ItemAddress,
    destination: DropDestination,
    start: Time,
    end: Time,
    collision_mode: DragCollisionMode,
}

impl ItemDrop {
    pub fn at(
        context: DragDropContext<'_>,
        operation: &SequenceTimeline,
        source: &ItemAddress,
        (start, end): (Time, Time),
    ) -> Option<Self> {
        let (x, y) = (context.position.x, context.position.y);
        let destination = folded_proxy_target(context.project, context.view, x, y, source)
            .filter(|d| destination_allowed(context.project, d, source, operation))
            .or_else(|| {
                track_row_target(context.project, context.view, y, source)
                    .filter(|d| destination_allowed(context.project, d, source, operation))
            })?;
        Some(Self {
            source: source.clone(),
            destination,
            start,
            end,
            collision_mode: context.collision_mode,
        })
    }

    pub fn target_track(&self) -> Option<&TrackAddress> {
        match &self.destination {
            DropDestination::Track(track) => Some(track),
            DropDestination::NewTrack(_) => None,
        }
    }

    pub fn is_nested(&self) -> bool {
        self.destination.is_nested()
    }

    /// Zero-clone read-only validation of whether `apply` will succeed.
    pub fn can_apply(&self, project: &Project) -> bool {
        if project.item(&self.source).is_none() {
            return false;
        }
        match &self.destination {
            DropDestination::Track(track) => {
                let Some((start, end)) = track_drop_range(project, track, (self.start, self.end)) else {
                    return false;
                };
                if !project.can_insert_item(track, self.source.kind())
                    || !project.can_move_item_to_sequence_path(&self.source, track.sequence_path())
                {
                    return false;
                }
                match self.collision_mode {
                    DragCollisionMode::Overwrite | DragCollisionMode::NewTrack => true,
                    DragCollisionMode::Block => !crate::folded_sequence::track_collides_ignoring(
                        project,
                        track,
                        start,
                        end,
                        |id| track == &self.source.track() && id == self.source.item_id(),
                    ),
                }
            }
            DropDestination::NewTrack(path) => {
                let Some(start) =
                    project.timeline_time_to_sequence_path(self.source.kind(), path, self.start)
                else {
                    return false;
                };
                let Some(end) =
                    project.timeline_time_to_sequence_path(self.source.kind(), path, self.end)
                else {
                    return false;
                };
                frame_aligned_range(start, end, project.frame_step()).is_some()
                    && project.sequence_scope_for_path(self.source.kind(), path).is_some()
                    && !path.contains(&self.source.item_id())
                    && project.can_move_item_to_sequence_path(&self.source, path)
            }
        }
    }

    pub fn apply(self, project: &mut Project) -> Option<ItemAddress> {
        self.destination.move_item(project, &self.source, self.start, self.end, self.collision_mode)
    }
}

impl DropDestination {
    pub fn move_item(
        &self,
        project: &mut Project,
        source: &ItemAddress,
        start: Time,
        end: Time,
        collision_mode: DragCollisionMode,
    ) -> Option<ItemAddress> {
        match self {
            Self::Track(track) => {
                let (start, end) = track_drop_range(project, track, (start, end))?;
                crate::folded_sequence::move_item_with_collision(
                    project,
                    source,
                    track,
                    start,
                    end,
                    collision_mode,
                )
            }
            Self::NewTrack(path) => {
                let start = project.timeline_time_to_sequence_path(source.kind(), path, start)?;
                let end = project.timeline_time_to_sequence_path(source.kind(), path, end)?;
                let (start, end) = frame_aligned_range(start, end, project.frame_step())?;
                let moved = project.move_item_to_new_track(source, path, start, end)?;
                if !project.expanded_sequence_paths.contains(path) {
                    project.expanded_sequence_paths.push(path.clone());
                }
                Some(moved)
            }
        }
    }

    pub fn is_nested(&self) -> bool {
        match self {
            Self::Track(track) => !track.is_root(),
            Self::NewTrack(path) => !path.is_empty(),
        }
    }
}

pub(crate) fn track_drop_range(
    project: &Project,
    track: &TrackAddress,
    (start, end): (Time, Time),
) -> Option<(Time, Time)> {
    let start = project.timeline_time_to_sequence(track, start)?;
    let end = project.timeline_time_to_sequence(track, end)?;
    frame_aligned_range(start, end, project.frame_step())
}

fn folded_proxy_target(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    source: &ItemAddress,
) -> Option<DropDestination> {
    let host = hit_item_at(project, view, x, y)
        .and_then(|key| selection_state::item_address(project, key))
        .filter(|addr| folder_reference(project, addr).is_some())
        .or_else(|| {
            crate::folded_sequence::hit_projected_item(project, view, x, y)
                .map(|hit| hit.key)
                .filter(|addr| folder_reference(project, addr).is_some())
        })?;
    if host.item_id() == source.item_id() {
        return None;
    }
    let reference = folder_reference(project, &host)?;
    let target_scope = project.item_scope(&host)?.child(reference.instance_id);
    let path = project.sequence_path_for_scope(source.kind(), &target_scope)?;
    (!path.contains(&source.item_id()) && project.can_move_item_to_sequence_path(source, &path))
        .then_some(DropDestination::NewTrack(path))
}

fn track_row_target(
    project: &Project,
    view: TimelineViewState,
    y: f64,
    source: &ItemAddress,
) -> Option<DropDestination> {
    if y < crate::metrics::RULER_HEIGHT {
        return None;
    }
    let row = crate::math::track_row_at_y(y + view.scroll_y)?;
    let target = crate::rows::rows(project).get(row)?.address.clone();
    (target.kind() == source.kind()
        && !target.sequence_path().contains(&source.item_id())
        && project.can_move_item_to_sequence_path(source, target.sequence_path()))
    .then_some(DropDestination::Track(target))
}

fn destination_allowed(
    project: &Project,
    destination: &DropDestination,
    source: &ItemAddress,
    operation: &SequenceTimeline,
) -> bool {
    match destination {
        DropDestination::Track(target) => operation.allows_track_drop(project, source, target),
        DropDestination::NewTrack(path) => operation.allows_new_track_drop(project, source, path),
    }
}

fn frame_aligned_range(first: Time, second: Time, step: Time) -> Option<(Time, Time)> {
    let (start, end) = (first.min(second).snapped(step), first.max(second).snapped(step));
    (start < end).then_some((start, end))
}

pub(crate) fn folder_reference(
    project: &Project,
    address: &ItemAddress,
) -> Option<SequenceReference> {
    match project.item(address)? {
        ItemRef::Video(item) => match item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        },
        ItemRef::Audio(item) => match item.source {
            AudioSource::FoldedSequence(reference) => Some(reference),
            _ => None,
        },
        _ => None,
    }
}
