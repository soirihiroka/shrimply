use super::*;
use crate::math::{time_to_x, track_row_at_y};
use crate::project::{TrackRef, TransitionSide};
use crate::timeline_operation::SequenceTimeline;
use crate::{DragMode, ITEM_RESIZE_HANDLE_WIDTH, TimelineCursor};

pub const TRANSITION_TOP_STRIP_HEIGHT: f64 = 12.0;
pub const TRANSITION_HANDLE_RADIUS: f64 = 7.0;

#[derive(Clone, Copy)]
pub struct CursorState {
    pub view: TimelineViewState,
    pub drag_mode: DragMode,
    pub resize_edge: Option<ItemEdge>,
    pub folded_drag: Option<crate::folded_sequence::FoldedDragKind>,
    pub item_transition_drag: bool,
    pub clip_transition_center_drag: Option<bool>,
}

struct HitTarget {
    address: ItemAddress,
    start: Time,
    end: Time,
    row: usize,
    projected: bool,
}

fn in_track_area(view: TimelineViewState, x: f64, y: f64) -> bool {
    x >= timeline_x(view) && y >= RULER_HEIGHT
}

pub(crate) fn projected_resize_edge(
    view: TimelineViewState,
    start: Time,
    end: Time,
    x: f64,
) -> Option<ItemEdge> {
    let (item_x, item_width) = crate::math::item_rect(start, end, timeline_x(view), view);
    if x <= item_x + ITEM_RESIZE_HANDLE_WIDTH {
        Some(ItemEdge::Start)
    } else if x >= item_x + item_width - ITEM_RESIZE_HANDLE_WIDTH {
        Some(ItemEdge::End)
    } else {
        None
    }
}

fn hit_target_at(project: &Project, view: TimelineViewState, x: f64, y: f64) -> Option<HitTarget> {
    if !in_track_area(view, x, y) {
        return None;
    }
    let row = track_row_at_y(y + view.scroll_y)?;
    if let Some(hit) = crate::folded_sequence::hit_projected_item(project, view, x, y) {
        return Some(HitTarget {
            address: hit.key,
            start: hit.start,
            end: hit.end,
            row,
            projected: true,
        });
    }
    let item_key = hit_item_at(project, view, x, y)?;
    let address = crate::selection_state::item_address(project, item_key)?;
    let (start, end) = item_times(project, item_key)?;
    Some(HitTarget {
        address,
        start,
        end,
        row,
        projected: false,
    })
}

pub fn timeline_cursor(project: &Project, state: CursorState, x: f64, y: f64) -> TimelineCursor {
    let resize_cursor = |edge| match edge {
        ItemEdge::Start => TimelineCursor::ResizeStart,
        ItemEdge::End => TimelineCursor::ResizeEnd,
    };
    match state.drag_mode {
        DragMode::ResizeItem => state
            .resize_edge
            .or_else(|| match state.folded_drag? {
                crate::folded_sequence::FoldedDragKind::ResizeStart => Some(ItemEdge::Start),
                crate::folded_sequence::FoldedDragKind::ResizeEnd => Some(ItemEdge::End),
                crate::folded_sequence::FoldedDragKind::Move => None,
            })
            .map_or(TimelineCursor::Default, resize_cursor),
        DragMode::Transition => {
            if state.clip_transition_center_drag == Some(true) {
                TimelineCursor::ResizeHorizontal
            } else if state.item_transition_drag || state.clip_transition_center_drag.is_some() {
                TimelineCursor::Crosshair
            } else {
                TimelineCursor::Default
            }
        }
        DragMode::None => {
            if let Some(target) = hit_target_at(project, state.view, x, y) {
                if let Some(hit) =
                    hit_clip_transition_for_target(project, state.view, x, y, &target)
                {
                    match hit.action {
                        ClipTransitionHitAction::Body => {}
                        ClipTransitionHitAction::CenterHandle => {
                            return TimelineCursor::ResizeHorizontal;
                        }
                        ClipTransitionHitAction::Create
                        | ClipTransitionHitAction::StartHandle
                        | ClipTransitionHitAction::EndHandle => return TimelineCursor::Crosshair,
                    }
                }
                if hit_transition_for_target(project, state.view, x, y, &target)
                    .is_some_and(|hit| !matches!(hit.action, TransitionHitAction::Body))
                {
                    return TimelineCursor::Crosshair;
                }
                if target.projected
                    && let Some(edge) =
                        projected_resize_edge(state.view, target.start, target.end, x)
                {
                    return resize_cursor(edge);
                }
            }
            hit_resize_handle_at(project, state.view, x, y, ITEM_RESIZE_HANDLE_WIDTH)
                .map_or(TimelineCursor::Default, |(_, edge)| resize_cursor(edge))
        }
        _ => TimelineCursor::Default,
    }
}

pub fn is_item_selected(
    selected_items: &[ItemKey],
    kind: TrackKind,
    track_index: usize,
    item_index: usize,
) -> bool {
    selected_items.contains(&ItemKey {
        kind,
        track_index,
        item_index,
    })
}

pub fn is_item_dragged(
    dragged_group: Option<&DraggedGroup>,
    kind: TrackKind,
    track_index: usize,
    item_index: usize,
) -> bool {
    dragged_group
        .is_some_and(|g| placement::drag_items_contain(&g.items, kind, track_index, item_index))
}

pub fn hit_item_at(project: &Project, view: TimelineViewState, x: f64, y: f64) -> Option<ItemKey> {
    if !in_track_area(view, x, y) {
        return None;
    }
    let (kind, track_index, _) = track_at_y(project, y + view.scroll_y)?;
    let time = Time::from_seconds_f64(x_to_time(x, view));
    dispatch_track_kind!(kind, |T| {
        timeline_search::overlapping(T::tracks(project).get(track_index)?.items(), time, time)
            .next()
            .map(|(item_index, _)| ItemKey {
                kind,
                track_index,
                item_index,
            })
    })
}

pub fn hit_gap_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<shrimply_timeline_edit::TrackGap> {
    if !in_track_area(view, x, y) {
        return None;
    }
    let (kind, track_index, _) = track_at_y(project, y + view.scroll_y)?;
    track_gap_at(
        project,
        TrackKey { kind, track_index },
        Time::from_seconds_f64(x_to_time(x, view).max(0.0)),
    )
}

pub fn hit_resize_handle_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    handle_width: f64,
) -> Option<(ItemKey, ItemEdge)> {
    if !in_track_area(view, x, y) {
        return None;
    }
    let content_y = y + view.scroll_y;
    let (kind, track_index, row) = track_at_y(project, content_y)?;
    if !(row_y(row)..=row_y(row) + TRACK_HEIGHT).contains(&content_y) {
        return None;
    }
    let min_time = Time::from_seconds_f64(x_to_time(x - handle_width - 1.0, view));
    let max_time = Time::from_seconds_f64(x_to_time(x + handle_width + 1.0, view));
    let origin = timeline_x(view);
    let mut hit: Option<(ItemKey, ItemEdge, f64, f64)> = None;
    dispatch_track_kind!(kind, |T| {
        for (item_index, item) in timeline_search::overlapping(
            T::tracks(project).get(track_index)?.items(),
            min_time,
            max_time,
        ) {
            let start_x = time_to_x(item.start().as_secs_f64(), origin, view);
            let end_x = time_to_x(item.end().as_secs_f64(), origin, view);
            let (edge, dist, edge_x) = if (x - start_x).abs() <= (x - end_x).abs() {
                (ItemEdge::Start, (x - start_x).abs(), start_x)
            } else {
                (ItemEdge::End, (x - end_x).abs(), end_x)
            };
            if (edge == ItemEdge::Start && x < edge_x)
                || (edge == ItemEdge::End && x > edge_x)
                || dist > handle_width
                || x < start_x - handle_width
                || x > end_x + handle_width
            {
                continue;
            }
            let replace = match hit {
                None => true,
                Some((_, prev_edge, prev_x, prev_dist)) => {
                    dist < prev_dist
                        || ((dist - prev_dist).abs() <= f64::EPSILON
                            && (edge_x - prev_x).abs() <= f64::EPSILON
                            && matches!(
                                (prev_edge, edge),
                                (ItemEdge::End, ItemEdge::Start) if x > edge_x
                            )
                            || (dist - prev_dist).abs() <= f64::EPSILON
                                && (edge_x - prev_x).abs() <= f64::EPSILON
                                && matches!(
                                    (prev_edge, edge),
                                    (ItemEdge::Start, ItemEdge::End) if x < edge_x
                                ))
                }
            };
            if replace {
                hit = Some((
                    ItemKey {
                        kind,
                        track_index,
                        item_index,
                    },
                    edge,
                    edge_x,
                    dist,
                ));
            }
        }
    });
    hit.map(|(key, edge, _, _)| (key, edge))
}

pub fn hit_transition_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<TransitionHit> {
    let target = hit_target_at(project, view, x, y)?;
    hit_transition_for_target(project, view, x, y, &target)
}

fn hit_transition_for_target(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    target: &HitTarget,
) -> Option<TransitionHit> {
    if matches!(target.address.kind(), ItemKind::Caption | ItemKind::Comment) {
        return None;
    }
    let local_y = y + view.scroll_y - row_y(target.row);
    if !(0.0..=TRACK_HEIGHT).contains(&local_y) {
        return None;
    }
    let origin = timeline_x(view);
    let start_x = time_to_x(target.start.as_secs_f64(), origin, view);
    let end_x = time_to_x(target.end.as_secs_f64(), origin, view);
    let (intro, outro) = transition_durations(project, &target.address)?;
    let sides = [
        (
            TransitionSide::Intro,
            start_x,
            intro.map(|d| time_to_x(target.start.saturating_add(d).as_secs_f64(), origin, view)),
        ),
        (
            TransitionSide::Outro,
            end_x,
            outro.map(|d| time_to_x(target.end.saturating_sub(d).as_secs_f64(), origin, view)),
        ),
    ];
    let top_strip = local_y <= TRANSITION_TOP_STRIP_HEIGHT;
    if top_strip {
        for &(side, _, handle_x) in &sides {
            if handle_x.is_some_and(|hx| (x - hx).abs() <= TRANSITION_HANDLE_RADIUS) {
                return Some(TransitionHit {
                    key: target.address.clone(),
                    side,
                    action: TransitionHitAction::Handle,
                });
            }
        }
    }
    for &(side, edge_x, handle_x) in &sides {
        let Some(hx) = handle_x else {
            continue;
        };
        let (in_span, numerator, denom) = match side {
            TransitionSide::Intro => (
                x > edge_x + ITEM_RESIZE_HANDLE_WIDTH && x <= hx,
                hx - x,
                hx - edge_x,
            ),
            TransitionSide::Outro => (
                x >= hx && x < edge_x - ITEM_RESIZE_HANDLE_WIDTH,
                x - hx,
                edge_x - hx,
            ),
        };
        if in_span && local_y <= TRACK_HEIGHT * numerator / denom.max(f64::EPSILON) {
            return Some(TransitionHit {
                key: target.address.clone(),
                side,
                action: TransitionHitAction::Body,
            });
        }
    }
    if top_strip {
        for &(side, edge_x, handle_x) in &sides {
            if handle_x.is_none() && (x - edge_x).abs() <= TRANSITION_HANDLE_RADIUS {
                return Some(TransitionHit {
                    key: target.address.clone(),
                    side,
                    action: TransitionHitAction::Create,
                });
            }
        }
    }
    None
}

pub fn hit_clip_transition_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<ClipTransitionHit> {
    let target = hit_target_at(project, view, x, y)?;
    hit_clip_transition_for_target(project, view, x, y, &target)
}

fn hit_clip_transition_for_target(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
    target: &HitTarget,
) -> Option<ClipTransitionHit> {
    if matches!(target.address.kind(), ItemKind::Caption | ItemKind::Comment) {
        return None;
    }
    let local_y = y + view.scroll_y - row_y(target.row);
    if !(0.0..=TRACK_HEIGHT).contains(&local_y) {
        return None;
    }
    let top_strip = local_y <= TRANSITION_TOP_STRIP_HEIGHT;
    let track = target.address.track();
    let origin = timeline_x(view);
    let pairs = adjacent_clip_pairs(project.track(&track)?, target.address.item_id())?;
    for (outgoing, incoming) in pairs.into_iter().flatten() {
        if outgoing.end != incoming.start {
            continue;
        }
        let outgoing_address = track.item(outgoing.id);
        let incoming_address = track.item(incoming.id);
        let context = SequenceTimeline::for_item(project, &outgoing_address)?;
        let (_, timeline_cut) = context.timeline_item_times(project, &outgoing_address)?;
        let cut_x = time_to_x(timeline_cut.as_secs_f64(), origin, view);
        let duration = outgoing
            .to_next
            .filter(|(t, _)| *t == incoming.id)
            .map(|(_, d)| d);
        if let Some(duration) = duration {
            let half = crate::math::clip_transition_half_duration(duration);
            let start =
                project.sequence_time_to_timeline(&track, outgoing.end.saturating_sub(half))?;
            let end =
                project.sequence_time_to_timeline(&track, incoming.start.saturating_add(half))?;
            let start_x = time_to_x(start.as_secs_f64(), origin, view);
            let end_x = time_to_x(end.as_secs_f64(), origin, view);
            let action = if top_strip && (x - start_x).abs() <= TRANSITION_HANDLE_RADIUS {
                ClipTransitionHitAction::StartHandle
            } else if top_strip && (x - end_x).abs() <= TRANSITION_HANDLE_RADIUS {
                ClipTransitionHitAction::EndHandle
            } else if (x - cut_x).abs() <= ITEM_RESIZE_HANDLE_WIDTH
                || (top_strip && x >= start_x && x <= end_x)
            {
                ClipTransitionHitAction::CenterHandle
            } else if x >= start_x && x <= end_x {
                ClipTransitionHitAction::Body
            } else {
                continue;
            };
            return Some(ClipTransitionHit {
                outgoing: outgoing_address,
                incoming: incoming_address,
                cut: outgoing.end,
                duration: Some(duration),
                action,
            });
        }
        if top_strip
            && outgoing.outro_empty
            && outgoing.to_next.is_none()
            && incoming.intro_empty
            && (x - cut_x).abs() <= TRANSITION_HANDLE_RADIUS
        {
            return Some(ClipTransitionHit {
                outgoing: outgoing_address,
                incoming: incoming_address,
                cut: outgoing.end,
                duration: None,
                action: ClipTransitionHitAction::Create,
            });
        }
    }
    None
}

#[derive(Clone, Copy)]
struct ClipItemInfo {
    id: Uuid,
    start: Time,
    end: Time,
    intro_empty: bool,
    outro_empty: bool,
    to_next: Option<(Uuid, Time)>,
}

/// Zero-allocation lookup of the at most two adjacent pairs surrounding `item_id`.
fn adjacent_clip_pairs(
    track: TrackRef<'_>,
    item_id: Uuid,
) -> Option<[Option<(ClipItemInfo, ClipItemInfo)>; 2]> {
    macro_rules! pair_at {
        ($items:expr) => {{
            let idx = $items.iter().position(|item| item.id == item_id)?;
            let info = |i: usize| {
                $items.get(i).map(|item| ClipItemInfo {
                    id: item.id,
                    start: item.start,
                    end: item.end,
                    intro_empty: item.transitions.intro.is_none(),
                    outro_empty: item.transitions.outro.is_none(),
                    to_next: item
                        .transitions
                        .to_next
                        .as_ref()
                        .map(|t| (t.target_item_id, t.duration)),
                })
            };
            let prev = idx.checked_sub(1).and_then(|p| info(p).zip(info(idx)));
            let next = info(idx).zip(info(idx + 1));
            Some([prev, next])
        }};
    }
    match track {
        TrackRef::Video(track) => pair_at!(track.items),
        TrackRef::Audio(track) => pair_at!(track.items),
        TrackRef::Comment(_) | TrackRef::Caption(_) => None,
    }
}

pub fn transition_durations(
    project: &Project,
    key: &ItemAddress,
) -> Option<(Option<Time>, Option<Time>)> {
    SequenceTimeline::for_item(project, key)?.timeline_transition_durations(project, key)
}
