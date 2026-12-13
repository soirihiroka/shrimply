use hashbrown::HashSet;

use crate::folded_sequence::FoldedDragKind;
use crate::items::{
    ItemEdge, item_natural_end_edges_at_address, item_natural_resize_candidates_at_address,
    item_natural_snap_targets_for_item,
};
use crate::project::{ItemAddress, ItemRef, Project, Time, TrackAddress};
pub use shrimply_timeline_snap::SnapRepo;
use shrimply_timeline_snap::{SnapQuery, SnapSources, TLSnappable};

pub(crate) fn snap_to_frame(repository: &SnapRepo, time: Time, frame_step: Time) -> Time {
    repository.snap(time).unwrap_or(time).snapped(frame_step)
}

enum TimelineSnappable<'a> {
    Globals {
        duration: Time,
        beats: Vec<Time>,
    },
    Item {
        project: &'a Project,
        track: TrackAddress,
        item: ItemRef<'a>,
    },
}

impl TLSnappable for TimelineSnappable<'_> {
    fn snap_times(self) -> Vec<Time> {
        match self {
            Self::Globals {
                duration,
                mut beats,
            } => {
                beats.extend([Time::ZERO, duration]);
                beats
            }
            Self::Item {
                project,
                track,
                item,
            } => {
                let (start, end) = item.times();
                let mut targets: Vec<_> = [start, end]
                    .into_iter()
                    .filter_map(|t| project.sequence_time_to_timeline(&track, t))
                    .collect();
                targets.extend(item_natural_snap_targets_for_item(project, &track, &item));
                targets
            }
        }
    }
}

pub struct Request<'a> {
    pub folded_drag: Option<&'a crate::folded_sequence::FoldedDrag>,
    pub dragged_group: Option<&'a crate::items::DraggedGroup>,
    pub resize_drag: Option<&'a crate::items::ResizeDrag>,
    pub beats: Vec<Time>,
    pub playhead: Time,
    pub distance: Option<Time>,
}

#[derive(Default, Eq, PartialEq)]
struct DragCacheKey {
    revision: u64,
    mode: u8,
    items: Vec<uuid::Uuid>,
}

#[derive(Default)]
pub struct Cache {
    revision: Option<u64>,
    source_revision: u64,
    expanded_paths: Vec<Vec<uuid::Uuid>>,
    ignored: HashSet<uuid::Uuid>,
    beats: Vec<Time>,
    drag_key: Option<DragCacheKey>,
    cached_offsets: Vec<Time>,
    cached_candidates: Vec<Time>,
}

fn collect_drag_item(
    project: &Project,
    address: &ItemAddress,
    origin: Time,
    start: Time,
    end: Time,
    is_move: bool,
    is_end_edge: bool,
    offsets: &mut Vec<Time>,
    candidates: &mut Vec<Time>,
) {
    let edge = if is_end_edge { end } else { start };
    let offset = edge.signed_sub(origin);
    offsets.push(offset);
    if is_move {
        offsets.push(end.signed_sub(origin));
        offsets.extend(
            item_natural_end_edges_at_address(project, address)
                .into_iter()
                .map(|t| t.signed_sub(origin)),
        );
    } else {
        candidates.extend(
            item_natural_resize_candidates_at_address(project, address)
                .into_iter()
                .map(|t| t.signed_sub(offset)),
        );
    }
}

pub fn update(
    project: &Project,
    revision: u64,
    cache: &mut Cache,
    repository: &mut SnapRepo,
    request: Request<'_>,
) {
    if request.distance.is_none() {
        repository.update_query(SnapQuery {
            candidates: Vec::new(),
            offsets: Vec::new(),
            distance: None,
            dynamic_time: None,
        });
        return;
    }

    let active_drag = if let Some(drag) = request.folded_drag {
        let (mode, is_move, is_end) = match drag.kind {
            FoldedDragKind::Move => (1, true, false),
            FoldedDragKind::ResizeStart => (2, false, false),
            FoldedDragKind::ResizeEnd => (3, false, true),
        };
        let origin = if is_end { drag.end } else { drag.start };
        let items: Vec<_> = drag
            .items
            .iter()
            .map(|i| (i.key.clone(), i.start, i.end))
            .collect();
        Some((mode, origin, is_move, is_end, items))
    } else if let Some(group) = request.dragged_group {
        let items = group
            .items
            .iter()
            .filter_map(|i| {
                Some((
                    crate::selection_state::item_address(project, i.key)?,
                    i.start,
                    i.end,
                ))
            })
            .collect();
        Some((4, group.grabbed_start, true, false, items))
    } else if let Some(drag) = request.resize_drag {
        let is_end = drag.edge == ItemEdge::End;
        let origin = if is_end { drag.end } else { drag.start };
        let items = drag
            .items
            .iter()
            .filter_map(|i| {
                Some((
                    crate::selection_state::item_address(project, i.key)?,
                    i.start,
                    i.end,
                ))
            })
            .collect();
        Some((if is_end { 6 } else { 5 }, origin, false, is_end, items))
    } else {
        None
    };

    let (mode, mut ids) = match &active_drag {
        Some((mode, _, _, _, items)) => {
            (*mode, items.iter().map(|(a, _, _)| a.item_id()).collect())
        }
        None => (0, Vec::new()),
    };
    ids.sort_unstable();
    let drag_key = DragCacheKey {
        revision,
        mode,
        items: ids,
    };
    if cache.drag_key.as_ref() != Some(&drag_key) {
        cache.cached_offsets.clear();
        cache.cached_candidates.clear();
        if let Some((_, origin, is_move, is_end, items)) = &active_drag {
            for (address, start, end) in items {
                collect_drag_item(
                    project,
                    address,
                    *origin,
                    *start,
                    *end,
                    *is_move,
                    *is_end,
                    &mut cache.cached_offsets,
                    &mut cache.cached_candidates,
                );
            }
        } else {
            cache.cached_offsets.push(Time::ZERO);
        }
        cache.drag_key = Some(drag_key);
    }

    let ignored: HashSet<uuid::Uuid> = cache
        .drag_key
        .as_ref()
        .map(|k| k.items.iter().copied().collect())
        .unwrap_or_default();
    let source_revision = shrimply_project_document::source_events::revision();
    if cache.revision != Some(revision)
        || cache.source_revision != source_revision
        || cache.expanded_paths != project.expanded_sequence_paths
        || cache.ignored != ignored
        || cache.beats != request.beats
    {
        cache.revision = Some(revision);
        cache.source_revision = source_revision;
        cache
            .expanded_paths
            .clone_from(&project.expanded_sequence_paths);
        cache.ignored = ignored;
        cache.beats = request.beats;
        let mut snappables = vec![TimelineSnappable::Globals {
            duration: project.duration(),
            beats: cache.beats.clone(),
        }];
        let mut nearest_sources = Vec::<Box<dyn Fn(Time) -> Option<Time>>>::new();
        for row in crate::rows::rows(project) {
            let track = row.address;
            let Some(items) = project.track(&track) else {
                continue;
            };
            for item in items.items() {
                if cache.ignored.contains(&item.id()) {
                    continue;
                }
                if let ItemRef::Video(video) = &item
                    && let Some(events) = shrimply_project_document::source_events::for_item(
                        video,
                        project.canvas_size,
                    )
                    && let (Some(origin), Some(one)) = (
                        project.sequence_time_to_timeline(&track, Time::ZERO),
                        project.sequence_time_to_timeline(&track, Time::from_seconds(1)),
                    )
                {
                    let scale = one.signed_sub(origin).seconds;
                    if scale != panko_core::Fraction::from(0) {
                        let timing = crate::project::GeneratedEventTiming::from(*video);
                        nearest_sources.push(Box::new(move |at| {
                            let local = Time {
                                seconds: (at.seconds - origin.seconds) / scale,
                            };
                            crate::project::generated_event_neighbors(
                                timing,
                                &events.index,
                                events.duration,
                                local,
                            )
                            .into_iter()
                            .flatten()
                            .map(|time| Time {
                                seconds: origin.seconds + time.seconds * scale,
                            })
                            .min_by_key(|target| (at.abs_diff(*target), *target))
                        }));
                    }
                }
                snappables.push(TimelineSnappable::Item {
                    project,
                    track: track.clone(),
                    item,
                });
            }
        }
        *repository = SnapRepo::new(SnapSources {
            snappables,
            candidates: Vec::new(),
            offsets: Vec::new(),
            frame_step: project.frame_step(),
            distance: request.distance,
        });
        repository.set_nearest_sources(nearest_sources);
    }
    repository.update_query(SnapQuery {
        candidates: cache.cached_candidates.clone(),
        offsets: cache.cached_offsets.clone(),
        distance: request.distance,
        dynamic_time: Some(request.playhead),
    });
}
