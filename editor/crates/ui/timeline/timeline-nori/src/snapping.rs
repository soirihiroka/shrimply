use hashbrown::HashSet;

use crate::folded_sequence::FoldedDragKind;
use crate::items::{
    ItemEdge, item_natural_end_edges_at_address, item_natural_resize_candidates_at_address,
    item_natural_snap_targets_for_item,
};
use crate::project::{ItemRef, Project, Time, TrackAddress};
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
                let mut targets = [start, end]
                    .into_iter()
                    .filter_map(|time| project.sequence_time_to_timeline(&track, time))
                    .collect::<Vec<_>>();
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

#[derive(Default)]
pub struct Cache {
    revision: Option<u64>,
    source_revision: u64,
    expanded_paths: Vec<Vec<uuid::Uuid>>,
    ignored: HashSet<uuid::Uuid>,
    beats: Vec<Time>,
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

    let mut ignored = HashSet::new();
    let mut offsets = Vec::new();
    let mut candidates = Vec::new();
    if let Some(drag) = request.folded_drag {
        let origin = match drag.kind {
            FoldedDragKind::Move | FoldedDragKind::ResizeStart => drag.start,
            FoldedDragKind::ResizeEnd => drag.end,
        };
        for item in &drag.items {
            ignored.insert(item.key.item_id());
            let edge = match drag.kind {
                FoldedDragKind::Move | FoldedDragKind::ResizeStart => item.start,
                FoldedDragKind::ResizeEnd => item.end,
            };
            let offset = edge.signed_sub(origin);
            offsets.push(offset);
            if drag.kind == FoldedDragKind::Move {
                offsets.push(item.end.signed_sub(origin));
                offsets.extend(
                    item_natural_end_edges_at_address(project, &item.key)
                        .into_iter()
                        .map(|target| target.signed_sub(origin)),
                );
            } else {
                candidates.extend(
                    item_natural_resize_candidates_at_address(project, &item.key)
                        .into_iter()
                        .map(|target| target.signed_sub(offset)),
                );
            }
        }
    } else if let Some(group) = request.dragged_group {
        for item in &group.items {
            let Some(address) = crate::selection_state::item_address(project, item.key) else {
                continue;
            };
            ignored.insert(address.item_id());
            offsets.extend([
                item.start.signed_sub(group.grabbed_start),
                item.end.signed_sub(group.grabbed_start),
            ]);
            offsets.extend(
                item_natural_end_edges_at_address(project, &address)
                    .into_iter()
                    .map(|target| target.signed_sub(group.grabbed_start)),
            );
        }
    } else if let Some(drag) = request.resize_drag {
        let origin = match drag.edge {
            ItemEdge::Start => drag.start,
            ItemEdge::End => drag.end,
        };
        for item in &drag.items {
            let Some(address) = crate::selection_state::item_address(project, item.key) else {
                continue;
            };
            ignored.insert(address.item_id());
            let offset = match drag.edge {
                ItemEdge::Start => item.start,
                ItemEdge::End => item.end,
            }
            .signed_sub(origin);
            offsets.push(offset);
            candidates.extend(
                item_natural_resize_candidates_at_address(project, &address)
                    .into_iter()
                    .map(|target| target.signed_sub(offset)),
            );
        }
    } else {
        offsets.push(Time::ZERO);
    }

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
        for row in crate::items::track_rows(project) {
            let track = row.address;
            if let Some(items) = project.track(&track) {
                for item in items.items() {
                    if !cache.ignored.contains(&item.id()) {
                        if let ItemRef::Video(video) = &item
                            && let Some(events) = shrimply_project_document::source_events::for_item(
                                video,
                                project.canvas_size,
                            )
                        {
                            let timing = crate::project::GeneratedEventTiming::from(*video);
                            // Sequence placement is affine; retain only the exact transform, not the project.
                            if let (Some(origin), Some(one)) = (
                                project.sequence_time_to_timeline(&track, Time::ZERO),
                                project.sequence_time_to_timeline(&track, Time::from_seconds(1)),
                            ) {
                                let scale = one.signed_sub(origin).seconds;
                                if scale != panko_core::Fraction::from(0) {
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
                        }
                        snappables.push(TimelineSnappable::Item {
                            project,
                            track: track.clone(),
                            item,
                        });
                    }
                }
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
        candidates,
        offsets,
        distance: request.distance,
        dynamic_time: Some(request.playhead),
    });
}
