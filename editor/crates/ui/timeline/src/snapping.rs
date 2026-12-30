use hashbrown::HashSet;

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
                let mut targets: Vec<_> = [start, end]
                    .into_iter()
                    .filter_map(|t| project.sequence_time_to_timeline(&track, t))
                    .collect();
                targets.extend(item_natural_snap_targets_for_item(project, &track, &item));
                let marker_source = match item {
                    ItemRef::Video(v) => Some((
                        v.start,
                        v.end,
                        v.time_offset,
                        v.animation_time_offset,
                        &v.playback_speed,
                        &v.markers,
                    )),
                    ItemRef::Audio(a) => Some((
                        a.start,
                        a.end,
                        a.time_offset,
                        Time::ZERO,
                        &a.playback_speed,
                        &a.markers,
                    )),
                    _ => None,
                };
                if let Some((start, end, offset, kf_origin, speed, markers)) = marker_source {
                    for m in markers {
                        for at in crate::project::clip_marker_timeline_times(
                            start, end, offset, kf_origin, speed, m.at,
                        ) {
                            if let Some(tl) = project.sequence_time_to_timeline(&track, at) {
                                targets.push(tl);
                            }
                        }
                    }
                }
                targets
            }
        }
    }
}

/// Register the stationary notes once per gesture. The musical grid is periodic,
/// so even a long score only needs one nearest-target lookup.
pub(crate) fn keyboard(
    k: &crate::project::Keyboard,
    ignore: &std::collections::BTreeSet<uuid::Uuid>,
    ticks: std::ops::Range<u32>,
    step: u32,
    playhead: Time,
) -> SnapRepo {
    let beats = k
        .notes
        .iter()
        .filter(|n| !ignore.contains(&n.id))
        .flat_map(|n| [k.time(n.start), k.time(n.start.saturating_add(n.length))])
        .chain([k.time(ticks.start), playhead.snapped(k.time(1))])
        .collect();
    let mut repo = SnapRepo::new(SnapSources {
        snappables: [TimelineSnappable::Globals {
            duration: k.time(ticks.end),
            beats,
        }],
        candidates: Vec::new(),
        offsets: Vec::new(),
        frame_step: k.time(1),
        distance: None,
    });
    let spacing = k.time(step);
    repo.set_nearest_sources(vec![Box::new(move |time| Some(time.snapped(spacing)))]);
    repo
}

pub struct Request<'a> {
    pub dragged_group: Option<&'a crate::items::DraggedGroup>,
    pub resize_drag: Option<&'a crate::items::ResizeDrag>,
    pub beats: Option<(
        &'a crate::audio::beat::BeatMap,
        u64,
        crate::TimelineViewState,
    )>,
    pub playhead: Time,
    pub distance: Option<Time>,
}

#[derive(Default, Eq, PartialEq)]
struct DragCacheKey {
    revision: u64,
    mode: u8,
    duplicate: bool,
    items: Vec<uuid::Uuid>,
}

#[derive(Default)]
pub struct Cache {
    revision: Option<u64>,
    source_revision: u64,
    ignored: HashSet<uuid::Uuid>,
    beats_key: Option<(u64, u64, u64)>,
    beats: Vec<Time>,
    drag_key: Option<DragCacheKey>,
    cached_offsets: Vec<Time>,
    cached_candidates: Vec<Time>,
    last_query: Option<(Option<Time>, Time)>,
}

pub fn update(
    project: &Project,
    revision: u64,
    cache: &mut Cache,
    repository: &mut SnapRepo,
    request: Request<'_>,
) {
    if request.distance.is_none() {
        if cache.last_query.take().is_some() {
            repository.update_query(SnapQuery {
                candidates: Vec::new(),
                offsets: Vec::new(),
                distance: None,
                dynamic_time: None,
            });
        }
        return;
    }

    let mut drag_changed = false;
    let has_drag = request.dragged_group.is_some() || request.resize_drag.is_some();
    if !has_drag {
        let idle = cache
            .drag_key
            .as_ref()
            .is_some_and(|k| k.revision == revision && k.mode == 0 && k.items.is_empty());
        if !idle {
            cache.cached_offsets.clear();
            cache.cached_offsets.push(Time::ZERO);
            cache.cached_candidates.clear();
            cache.drag_key = Some(DragCacheKey {
                revision,
                mode: 0,
                duplicate: false,
                items: Vec::new(),
            });
            drag_changed = true;
        }
    } else {
        let root_items = |items: &[crate::items::DraggedGroupItem]| -> Vec<_> {
            items
                .iter()
                .filter_map(|i| {
                    Some((
                        crate::selection_state::item_address(project, i.key)?,
                        i.start,
                        i.end,
                    ))
                })
                .collect()
        };
        let duplicate = request.dragged_group.is_some_and(|g| g.duplicate);
        let (mode, origin, is_move, is_end, items): (u8, Time, bool, bool, Vec<_>) =
            if let Some(group) = request.dragged_group {
                (
                    4,
                    group.grabbed_start,
                    true,
                    false,
                    root_items(&group.items),
                )
            } else {
                let drag = request.resize_drag.expect("checked has_drag");
                let is_end = drag.edge == ItemEdge::End;
                let origin = if is_end { drag.end } else { drag.start };
                (
                    if is_end { 6 } else { 5 },
                    origin,
                    false,
                    is_end,
                    root_items(&drag.items),
                )
            };
        let mut ids: Vec<_> = items.iter().map(|(a, _, _)| a.item_id()).collect();
        ids.sort_unstable();
        let drag_key = DragCacheKey {
            revision,
            mode,
            duplicate,
            items: ids,
        };
        if cache.drag_key.as_ref() != Some(&drag_key) {
            cache.cached_offsets.clear();
            cache.cached_candidates.clear();
            for (address, start, end) in &items {
                let offset = if is_end { *end } else { *start }.signed_sub(origin);
                cache.cached_offsets.push(offset);
                if is_move {
                    cache.cached_offsets.push(end.signed_sub(origin));
                    cache.cached_offsets.extend(
                        item_natural_end_edges_at_address(project, address)
                            .into_iter()
                            .map(|t| t.signed_sub(origin)),
                    );
                } else {
                    cache.cached_candidates.extend(
                        item_natural_resize_candidates_at_address(project, address)
                            .into_iter()
                            .map(|t| t.signed_sub(offset)),
                    );
                }
            }
            cache.drag_key = Some(drag_key);
            drag_changed = true;
        }
    }

    let beats_changed = {
        let next_key = request
            .beats
            .map(|(_, beats_rev, view)| (revision, beats_rev, view.seconds_per_pixel.to_bits()));
        if cache.beats_key != next_key {
            cache.beats_key = next_key;
            let next = match request.beats {
                Some((beats, _, view)) => crate::beat_grid::snap_targets(project, beats, view),
                None => Vec::new(),
            };
            let diff = cache.beats != next;
            cache.beats = next;
            diff
        } else {
            false
        }
    };

    let ignored_items: &[uuid::Uuid] = match &cache.drag_key {
        Some(key) if !key.duplicate => &key.items,
        _ => &[],
    };
    let ignored_changed = ignored_items.len() != cache.ignored.len()
        || ignored_items.iter().any(|id| !cache.ignored.contains(id));

    let source_revision = shrimply_project_document::source_events::revision();
    let mut rebuilt = false;
    if cache.revision != Some(revision)
        || cache.source_revision != source_revision
        || ignored_changed
        || beats_changed
    {
        rebuilt = true;
        cache.revision = Some(revision);
        cache.source_revision = source_revision;
        cache.ignored.clear();
        cache.ignored.extend(ignored_items.iter().copied());
        let mut snappables = vec![TimelineSnappable::Globals {
            duration: project.duration(),
            beats: cache.beats.clone(),
        }];
        let mut nearest_sources = Vec::<Box<dyn Fn(Time) -> Option<Time>>>::new();
        for (track, items) in crate::rows::root_tracks(project) {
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
                                &timing,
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

    let query_key = (request.distance, request.playhead);
    if drag_changed || rebuilt || cache.last_query != Some(query_key) {
        cache.last_query = Some(query_key);
        repository.update_query(SnapQuery {
            candidates: cache.cached_candidates.clone(),
            offsets: cache.cached_offsets.clone(),
            distance: request.distance,
            dynamic_time: Some(request.playhead),
        });
    }
}
