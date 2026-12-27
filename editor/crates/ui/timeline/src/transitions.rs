use crate::Fraction;
use crate::items::{ClipTransitionHitAction, ItemEdge, TransitionHitAction, transition_durations};
use crate::math::{time_at_x, time_to_x};
use crate::project::{ItemAddress, ItemKind, Project, Time, TrackRef, TransitionSide};
use crate::selection_state::{self, SharedSelectionState};
use crate::timeline_operation::SequenceTimeline;
use crate::view::{ClipTransitionDrag, TimelineViewState, TransitionDrag};
use shrimply_timeline_snap::SnapRepo;

fn clip_transition_limits(
    project: &Project,
    outgoing: &ItemAddress,
    incoming: &ItemAddress,
) -> Option<(Time, Time, Time)> {
    let (left_start, left_end) = project.item(outgoing)?.times();
    let (right_start, right_end) = project.item(incoming)?.times();
    let left_dur = left_end.saturating_sub(left_start);
    let right_dur = right_end.saturating_sub(right_start);
    let left_intro = transition_durations(project, outgoing).and_then(|(i, _)| i);
    let right_outro = transition_durations(project, incoming).and_then(|(_, o)| o);
    let max_dur =
        crate::math::maximum_clip_transition_duration(left_dur, right_dur, left_intro, right_outro);
    Some((left_dur, right_dur, max_dur))
}

fn snapped_sequence_time(
    project: &Project,
    track: &crate::project::TrackAddress,
    timeline_time: Time,
    snaps: &SnapRepo,
) -> Option<Time> {
    let snapped = snaps.snap(timeline_time).unwrap_or(timeline_time);
    project
        .timeline_time_to_sequence(track, snapped)
        .map(|t| t.snapped(project.frame_step()))
}

pub fn update_clip_transition_drag(
    drag: &mut ClipTransitionDrag,
    project: &Project,
    view: TimelineViewState,
    x: f64,
    snaps: &SnapRepo,
) {
    let track = drag.outgoing.track();
    if drag.center_resize {
        let Some(timeline_cut) = project.sequence_time_to_timeline(&track, drag.cut) else {
            return;
        };
        let cut_x = time_to_x(timeline_cut.as_secs_f64(), view.timeline_x(), view);
        let Some(target) = snapped_sequence_time(
            project,
            &track,
            time_at_x(view, cut_x + x - view.drag_start_x),
            snaps,
        ) else {
            return;
        };
        if let Some((min, max)) = clip_transition_cut_range(drag, project, project.frame_step()) {
            drag.target_cut = target.clamp(min, max);
        }
        return;
    }
    let Some(handle) = drag.handle else {
        return;
    };
    let Some(target) = snapped_sequence_time(project, &track, time_at_x(view, x), snaps) else {
        return;
    };
    let distance = match handle {
        ItemEdge::Start => drag.cut.saturating_sub(target),
        ItemEdge::End => target.saturating_sub(drag.cut),
    };
    let Some((_, _, maximum)) = clip_transition_limits(project, &drag.outgoing, &drag.incoming)
    else {
        return;
    };
    let duration = Time {
        seconds: distance.seconds * Fraction::from(2_u8),
    }
    .min(maximum);
    drag.target_duration = (duration > Time::ZERO).then_some(duration);
}

fn clip_transition_cut_range(
    drag: &ClipTransitionDrag,
    project: &Project,
    min_item: Time,
) -> Option<(Time, Time)> {
    let duration = drag.original_duration?;
    let (left_start, _) = project.item(&drag.outgoing)?.times();
    let (_, right_end) = project.item(&drag.incoming)?.times();
    let left_intro = transition_durations(project, &drag.outgoing)?.0;
    let right_outro = transition_durations(project, &drag.incoming)?.1;
    let (prev_dur, next_dur) = surrounding_clip_transition_durations(drag, project)?;
    let min_for = |edge: Option<Time>, neighbor: Option<Time>| {
        crate::math::minimum_clip_transition_item_duration(duration, edge)
            .max(neighbor.map_or(min_item, |d| {
                crate::math::minimum_clip_transition_item_duration(d, None)
            }))
            .max(min_item)
    };
    let minimum = left_start.saturating_add(min_for(left_intro, prev_dur));
    let maximum = right_end.saturating_sub(min_for(right_outro, next_dur));
    (minimum <= maximum).then_some((minimum, maximum))
}

fn surrounding_clip_transition_durations(
    drag: &ClipTransitionDrag,
    project: &Project,
) -> Option<(Option<Time>, Option<Time>)> {
    macro_rules! surrounding {
        ($items:expr) => {{
            let idx = $items
                .iter()
                .position(|i| i.id == drag.outgoing.item_id())?;
            let prev = idx.checked_sub(1).and_then(|p| {
                $items[p]
                    .transitions
                    .to_next
                    .as_ref()
                    .filter(|t| t.target_item_id == drag.outgoing.item_id())
                    .map(|t| t.duration)
            });
            let next = $items
                .get(idx + 1)?
                .transitions
                .to_next
                .as_ref()
                .and_then(|t| {
                    $items
                        .get(idx + 2)
                        .is_some_and(|i| t.target_item_id == i.id)
                        .then_some(t.duration)
                });
            Some((prev, next))
        }};
    }
    match project.track(&drag.outgoing.track())? {
        TrackRef::Video(track) => surrounding!(track.items),
        TrackRef::Audio(track) => surrounding!(track.items),
        TrackRef::Comment(_) | TrackRef::Caption(_) => None,
    }
}

pub fn update_transition_drag(
    drag: &mut TransitionDrag,
    project: &Project,
    view: TimelineViewState,
    x: f64,
    snaps: &SnapRepo,
) {
    let Some(context) = SequenceTimeline::for_item(project, &drag.key) else {
        return;
    };
    let Some((start, end)) = context.timeline_item_times(project, &drag.key) else {
        return;
    };
    let origin = view.timeline_x();
    drag.remove = x <= time_to_x(start.as_secs_f64(), origin, view)
        || x >= time_to_x(end.as_secs_f64(), origin, view);
    if drag.remove {
        return;
    }
    let (intro, outro) = context
        .transition_durations(project, &drag.key)
        .unwrap_or_default();
    let Some((item_start, item_end)) = project.item(&drag.key).map(|i| i.times()) else {
        return;
    };
    let Some(target) = snapped_sequence_time(project, &drag.key.track(), time_at_x(view, x), snaps)
    else {
        return;
    };
    let (other, duration) = match drag.side {
        TransitionSide::Intro => (outro, target.saturating_sub(item_start)),
        TransitionSide::Outro => (intro, item_end.saturating_sub(target)),
    };
    let available = item_end
        .saturating_sub(item_start)
        .saturating_sub(other.unwrap_or(Time::ZERO));
    drag.target_duration = duration.clamp(Time::ZERO, available);
    drag.target_timeline_duration = context
        .timeline_transition_duration(project, &drag.key, drag.side, drag.target_duration)
        .unwrap_or(Time::ZERO);
}

#[derive(Default)]
pub struct Gesture {
    pub clip: Option<ClipTransitionDrag>,
    pub item: Option<TransitionDrag>,
}

pub struct Applied {
    pub message: &'static str,
    pub focus: Option<TransitionSide>,
    pub kind: ItemKind,
    pub rolling: bool,
}

fn select_transition_focus(
    project: &Project,
    selection: &SharedSelectionState,
    key: &ItemAddress,
    focus: Option<TransitionSide>,
) -> Option<SequenceTimeline> {
    let context = SequenceTimeline::for_item(project, key)?;
    if !crate::selection::select_item_in_context(
        &context,
        project,
        selection,
        key.clone(),
        false,
        false,
    ) {
        return None;
    }
    if let Some(side) = focus {
        selection_state::set_focused_transition(selection, side);
    }
    Some(context)
}

impl Gesture {
    pub fn is_active(&self) -> bool {
        self.clip.is_some() || self.item.is_some()
    }

    pub fn begin(
        project: &Project,
        selection: &SharedSelectionState,
        view: TimelineViewState,
        point: panko::DVec2,
    ) -> Option<Self> {
        if let Some(hit) = crate::items::hit_clip_transition_at(project, view, point.x, point.y) {
            let focus = hit.duration.map(|_| TransitionSide::Outro);
            if select_transition_focus(project, selection, &hit.outgoing, focus).is_none() {
                return Some(Self::default());
            }
            return Some(Self {
                clip: (!matches!(hit.action, ClipTransitionHitAction::Body)).then_some(
                    ClipTransitionDrag {
                        outgoing: hit.outgoing,
                        incoming: hit.incoming,
                        cut: hit.cut,
                        target_cut: hit.cut,
                        original_duration: hit.duration,
                        target_duration: hit.duration,
                        center_resize: matches!(hit.action, ClipTransitionHitAction::CenterHandle),
                        handle: match hit.action {
                            ClipTransitionHitAction::StartHandle => Some(ItemEdge::Start),
                            ClipTransitionHitAction::EndHandle => Some(ItemEdge::End),
                            _ => None,
                        },
                    },
                ),
                item: None,
            });
        }
        let hit = crate::items::hit_transition_at(project, view, point.x, point.y)?;
        let Some(context) = select_transition_focus(project, selection, &hit.key, Some(hit.side))
        else {
            return Some(Self::default());
        };
        let (intro, outro) = context
            .transition_durations(project, &hit.key)
            .unwrap_or_default();
        let (tl_intro, tl_outro) = transition_durations(project, &hit.key).unwrap_or_default();
        let pick = |pair: (Option<Time>, Option<Time>)| match hit.side {
            TransitionSide::Intro => pair.0.unwrap_or(Time::ZERO),
            TransitionSide::Outro => pair.1.unwrap_or(Time::ZERO),
        };
        Some(Self {
            clip: None,
            item: (!matches!(hit.action, TransitionHitAction::Body)).then_some(TransitionDrag {
                key: hit.key,
                side: hit.side,
                target_duration: pick((intro, outro)),
                target_timeline_duration: pick((tl_intro, tl_outro)),
                remove: false,
            }),
        })
    }

    pub fn update(
        &mut self,
        project: &Project,
        selection: &SharedSelectionState,
        view: TimelineViewState,
        x: f64,
        snaps: &SnapRepo,
    ) {
        if let Some(mut drag) = self.clip.take() {
            if drag.original_duration.is_none() && drag.handle.is_none() && view.drag_moved {
                let (side, key) = if x < view.drag_start_x {
                    (TransitionSide::Outro, drag.outgoing)
                } else {
                    (TransitionSide::Intro, drag.incoming)
                };
                select_transition_focus(project, selection, &key, Some(side));
                self.item = Some(TransitionDrag {
                    key,
                    side,
                    target_duration: Time::ZERO,
                    target_timeline_duration: Time::ZERO,
                    remove: false,
                });
            } else {
                update_clip_transition_drag(&mut drag, project, view, x, snaps);
                self.clip = Some(drag);
            }
        }
        if let Some(drag) = &mut self.item {
            update_transition_drag(drag, project, view, x, snaps);
        }
    }

    pub fn finish(self, project: &mut Project, moved: bool) -> Option<Applied> {
        if let Some(drag) = self.clip {
            let context = SequenceTimeline::for_item(project, &drag.outgoing)?;
            if drag.center_resize && drag.target_cut != drag.cut {
                return context
                    .apply_clip_transition_cut(
                        project,
                        &drag.outgoing,
                        &drag.incoming,
                        drag.target_cut,
                    )
                    .then_some(Applied {
                        message: "roll-clip-transition",
                        focus: Some(TransitionSide::Outro),
                        kind: drag.outgoing.kind(),
                        rolling: true,
                    });
            }
            let duration = if drag.original_duration.is_none() && !moved {
                let (left_dur, right_dur, max_dur) =
                    clip_transition_limits(project, &drag.outgoing, &drag.incoming)?;
                let d =
                    crate::math::default_clip_transition_duration(left_dur, right_dur).min(max_dur);
                (d > Time::ZERO).then_some(d)
            } else if drag.handle.is_some() && moved {
                drag.target_duration
            } else {
                drag.original_duration
            };
            return (duration != drag.original_duration
                && context.apply_clip_transition(
                    project,
                    &drag.outgoing,
                    &drag.incoming,
                    duration,
                ))
            .then_some(Applied {
                message: "edit-clip-transition",
                focus: duration.map(|_| TransitionSide::Outro),
                kind: drag.outgoing.kind(),
                rolling: false,
            });
        }
        let drag = self
            .item
            .filter(|d| moved && (d.remove || d.target_duration > Time::ZERO))?;
        let context = SequenceTimeline::for_item(project, &drag.key)?;
        let duration = (!drag.remove).then_some(drag.target_duration);
        context
            .apply_transition(project, &drag.key, drag.side, duration)
            .then_some(Applied {
                message: "edit-item-transition",
                focus: duration.map(|_| drag.side),
                kind: drag.key.kind(),
                rolling: false,
            })
    }
}
