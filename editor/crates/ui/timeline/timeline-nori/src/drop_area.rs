use crate::items::hit_item_at;
use crate::items::{DragCollisionMode, DragTrackRow};
use crate::metrics::{RULER_HEIGHT, TRACK_HEIGHT};
use crate::project::{AudioSource, ItemAddress, TrackAddress, VideoItemContent};
use crate::project::{Project, Time};
use crate::selection_state;
use crate::timeline_operation::TimelineOperationContext;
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
    context.view.scroll_y += crate::drawing::row_y(original_row) - crate::drawing::row_y(row);
    let item = &group.items[0];
    let source = selection_state::item_address(context.project, item.key)?;
    let drop = ItemDrop::at(
        context,
        &crate::timeline_operation::SequenceTimeline::root(),
        &source,
        crate::items::target_item_times(group, item)?,
    )?;
    // A normal single-item drop may use the address-based path only when it
    // agrees with the track already chosen by the group placement resolver.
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
    if let Some(drop) = root_item_drop(context, group) {
        group.preview_range = drop
            .target_track()
            .and_then(|track| track_preview_range(context.project, track, (drop.start, drop.end)));
        if !drop.is_nested() {
            return;
        }
        group.valid_drop = drop.can_apply(context.project);
        group.preview_status = if !group.valid_drop {
            crate::items::DragPreviewStatus::Blocked
        } else {
            match context.collision_mode {
                DragCollisionMode::Overwrite => crate::items::DragPreviewStatus::Overwrite,
                DragCollisionMode::Block => crate::items::DragPreviewStatus::Clear,
                DragCollisionMode::NewTrack => crate::items::DragPreviewStatus::NewTrack,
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
        operation: &dyn TimelineOperationContext,
        source: &ItemAddress,
        times: (Time, Time),
    ) -> Option<Self> {
        let (start, end) = times;
        let destination = target(
            context.project,
            context.view,
            context.position.x,
            context.position.y,
            source,
            operation,
        )?;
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

    pub fn can_apply(&self, project: &Project) -> bool {
        self.clone().apply(&mut project.clone()).is_some()
    }

    pub fn apply(self, project: &mut Project) -> Option<ItemAddress> {
        self.destination.move_item(
            project,
            &self.source,
            self.start,
            self.end,
            self.collision_mode,
        )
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
                let start = project
                    .timeline_time_to_sequence_path(source.kind(), path, start)?
                    .snapped(project.frame_step());
                let end = project
                    .timeline_time_to_sequence_path(source.kind(), path, end)?
                    .snapped(project.frame_step());
                let (start, end) = ordered_times(start, end);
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
    let step = project.frame_step();
    let start = project
        .timeline_time_to_sequence(track, start)?
        .snapped(step);
    let end = project.timeline_time_to_sequence(track, end)?.snapped(step);
    Some(ordered_times(start, end))
}

pub(crate) fn track_preview_range(
    project: &Project,
    track: &TrackAddress,
    range: (Time, Time),
) -> Option<(Time, Time)> {
    let (start, end) = track_drop_range(project, track, range)?;
    let start = project.sequence_time_to_timeline(track, start)?;
    let end = project.sequence_time_to_timeline(track, end)?;
    Some(ordered_times(start, end))
}

trait DropArea {
    fn target(
        &self,
        project: &Project,
        view: TimelineViewState,
        x: f64,
        y: f64,
        source: &ItemAddress,
    ) -> Option<DropDestination>;
}

struct FoldedProxy;

impl DropArea for FoldedProxy {
    fn target(
        &self,
        project: &Project,
        view: TimelineViewState,
        x: f64,
        y: f64,
        source: &ItemAddress,
    ) -> Option<DropDestination> {
        let host = root_folder_at(project, view, x, y)
            .or_else(|| nested_folder_at(project, view, x, y))?;
        if host.item_id() == source.item_id() {
            return None;
        }
        let reference = folder_reference(project, &host)?;
        let host_scope = project.item_scope(&host)?;
        let target_scope = host_scope.child(reference.instance_id);
        let path = project.sequence_path_for_scope(source.kind(), &target_scope)?;
        (!path.contains(&source.item_id()) && project.can_move_item_to_sequence_path(source, &path))
            .then_some(DropDestination::NewTrack(path))
    }
}

struct TrackRow;

impl DropArea for TrackRow {
    fn target(
        &self,
        project: &Project,
        view: TimelineViewState,
        _x: f64,
        y: f64,
        source: &ItemAddress,
    ) -> Option<DropDestination> {
        if y < RULER_HEIGHT {
            return None;
        }
        let row = ((y + view.scroll_y - RULER_HEIGHT) / TRACK_HEIGHT).floor() as usize;
        let target = crate::items::track_rows(project).get(row)?.address.clone();
        (target.kind() == source.kind()
            && !target.sequence_path().contains(&source.item_id())
            && project.can_move_item_to_sequence_path(source, target.sequence_path()))
        .then_some(DropDestination::Track(target))
    }
}

fn target(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    source: &ItemAddress,
    operation: &dyn TimelineOperationContext,
) -> Option<DropDestination> {
    let areas: [&dyn DropArea; 2] = [&FoldedProxy, &TrackRow];
    areas.into_iter().find_map(|area| {
        let destination = area.target(project, view, x, y, source)?;
        destination_allowed(project, &destination, source, operation).then_some(destination)
    })
}

fn destination_allowed(
    project: &Project,
    destination: &DropDestination,
    source: &ItemAddress,
    operation: &dyn TimelineOperationContext,
) -> bool {
    match destination {
        DropDestination::Track(target) => operation.allows_track_drop(project, source, target),
        DropDestination::NewTrack(path) => operation.allows_new_track_drop(project, source, path),
    }
}

fn ordered_times(first: Time, second: Time) -> (Time, Time) {
    (first.min(second), first.max(second))
}

fn root_folder_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<ItemAddress> {
    let key = hit_item_at(project, view, x, y)?;
    let address = selection_state::item_address(project, key)?;
    is_folder(project, &address).then_some(address)
}

fn nested_folder_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<ItemAddress> {
    let hit = crate::folded_sequence::hit_projected_item(project, view, x, y)?;
    let address = hit.key;
    is_folder(project, &address).then_some(address)
}

fn is_folder(project: &Project, address: &ItemAddress) -> bool {
    folder_reference(project, address).is_some()
}

fn folder_reference(
    project: &Project,
    address: &ItemAddress,
) -> Option<crate::project::SequenceReference> {
    match project.item(address) {
        Some(crate::project::ItemRef::Video(item)) => match item.content {
            VideoItemContent::FoldedSequence(reference) => Some(reference),
            _ => None,
        },
        Some(crate::project::ItemRef::Audio(item)) => match item.source {
            AudioSource::FoldedSequence(reference) => Some(reference),
            AudioSource::Media
            | AudioSource::Tts(_)
            | AudioSource::Generator(_)
            | AudioSource::Live(_) => None,
        },
        _ => None,
    }
}
