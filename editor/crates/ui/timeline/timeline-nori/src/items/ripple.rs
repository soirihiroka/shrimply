use super::clipboard::remap_id;
use super::*;
use crate::project::{ItemAddress, TrackAddress};
use crate::timeline_operation::SequenceTimeline;

pub struct AddressRippleResult {
    pub selection: Vec<ItemAddress>,
    pub shifted_position: Time,
    pub captions: bool,
    pub video: bool,
    pub audio: bool,
}

#[derive(Clone, Copy)]
pub struct RippleInterval {
    start: Time,
    end: Time,
}

pub fn ripple_delete_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    selected: &[ItemAddress],
    position: Time,
) -> Option<AddressRippleResult> {
    let selected = expand_grouped_item_addresses(context, project, selected);
    let ranges: Vec<_> = selected
        .iter()
        .filter_map(|a| context.timeline_item_times(project, a))
        .collect();
    let intervals = ripple_intervals_from_ranges(&ranges);
    if intervals.is_empty() {
        return None;
    }
    let (captions, video, audio) =
        ripple_context_tracks(context, project, &intervals, Some(&selected))?;
    Some(AddressRippleResult {
        selection: Vec::new(),
        shifted_position: position.saturating_sub(ripple_position_shift(&intervals, position)),
        captions,
        video,
        audio,
    })
}

pub fn ripple_trim_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    selected: &[ItemAddress],
    cut: Time,
) -> Option<AddressRippleResult> {
    let selected: Vec<_> = expand_grouped_item_addresses(context, project, selected)
        .into_iter()
        .filter(|a| {
            context
                .timeline_item_times(project, a)
                .is_some_and(|(s, e)| s < cut && cut < e)
        })
        .collect();
    let ranges: Vec<_> = selected
        .iter()
        .filter_map(|a| {
            context
                .timeline_item_times(project, a)
                .map(|(s, _)| (s, cut))
        })
        .collect();
    let intervals = ripple_intervals_from_ranges(&ranges);
    if intervals.is_empty() {
        return None;
    }
    let (mut captions, mut video, mut audio) = (false, false, false);
    let frame_step = project.frame_step();
    for address in &selected {
        let local_cut = project
            .timeline_time_to_sequence(&address.track(), cut)?
            .snapped(frame_step);
        dispatch_item_mut!(project.item_mut(address)?, |item| item
            .trim_start(local_cut));
        record_track_change(address.kind(), true, &mut captions, &mut video, &mut audio);
    }
    let (c, v, a) = ripple_context_tracks(context, project, &intervals, None)?;
    Some(AddressRippleResult {
        selection: selected,
        shifted_position: cut.saturating_sub(ripple_total_shift(&intervals)),
        captions: captions | c,
        video: video | v,
        audio: audio | a,
    })
}

fn ripple_context_tracks(
    context: &SequenceTimeline,
    project: &mut Project,
    intervals: &[RippleInterval],
    delete_selected: Option<&[ItemAddress]>,
) -> Option<(bool, bool, bool)> {
    let (mut captions, mut video, mut audio) = (false, false, false);
    for track in context.tracks(project) {
        let local = local_intervals(project, &track, intervals)?;
        let selected_indices = match delete_selected {
            Some(selected) => {
                let ids: HashSet<_> = selected
                    .iter()
                    .filter(|item| item.track() == track)
                    .map(ItemAddress::item_id)
                    .collect();
                project
                    .track(&track)?
                    .items()
                    .enumerate()
                    .filter_map(|(i, item)| ids.contains(&item.id()).then_some(i))
                    .collect()
            }
            None => HashSet::new(),
        };
        let changed = dispatch_track_mut!(project.track_mut(&track)?, |items| {
            let max_shift = ripple_total_shift(&local);
            let shift = if delete_selected.is_some() {
                ripple_track_shift_limit(items, &selected_indices, &local, max_shift)
            } else {
                max_shift
            };
            ripple_track_items(items, &selected_indices, &local, shift)
        });
        record_track_change(track.kind(), changed, &mut captions, &mut video, &mut audio);
    }
    Some((captions, video, audio))
}

fn record_track_change(
    kind: ItemKind,
    changed: bool,
    captions: &mut bool,
    video: &mut bool,
    audio: &mut bool,
) {
    match kind {
        ItemKind::Comment => {}
        ItemKind::Caption => *captions |= changed,
        ItemKind::Video => *video |= changed,
        ItemKind::Audio => *audio |= changed,
    }
}

fn local_intervals(
    project: &Project,
    track: &TrackAddress,
    intervals: &[RippleInterval],
) -> Option<Vec<RippleInterval>> {
    let step = project.frame_step();
    let ranges = intervals
        .iter()
        .map(|iv| {
            let a = project
                .timeline_time_to_sequence(track, iv.start)?
                .snapped(step);
            let b = project
                .timeline_time_to_sequence(track, iv.end)?
                .snapped(step);
            Some((a.min(b), a.max(b)))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ripple_intervals_from_ranges(&ranges))
}

pub fn ripple_remove_time_ranges(
    project: &mut Project,
    ranges: &[(Time, Time)],
) -> Option<(bool, bool, bool)> {
    let intervals = ripple_intervals_from_ranges(ranges);
    if intervals.is_empty() {
        return None;
    }
    let mut next_group = next_group_id(project);
    let mut group_map = HashMap::new();
    Some((
        remove_ranges_from_tracks::<CaptionTrack>(
            project,
            &intervals,
            &mut next_group,
            &mut group_map,
        ),
        remove_ranges_from_tracks::<VisualTrack>(
            project,
            &intervals,
            &mut next_group,
            &mut group_map,
        ),
        remove_ranges_from_tracks::<AudioTrack>(
            project,
            &intervals,
            &mut next_group,
            &mut group_map,
        ),
    ))
}

pub fn delete_track_gap(
    project: &mut Project,
    gap: shrimply_timeline_edit::TrackGap,
) -> Option<(bool, bool, bool)> {
    if track_gap_at(project, gap.track, gap.start) != Some(gap) {
        return None;
    }
    let intervals = ripple_intervals_from_ranges(&[(gap.start, gap.end)]);
    let shift = gap.end.saturating_sub(gap.start);
    let selected = HashSet::new();
    let changed = dispatch_track_kind!(gap.track.kind, |T| {
        ripple_track_items(
            T::tracks_mut(project)
                .get_mut(gap.track.track_index)?
                .items_mut(),
            &selected,
            &intervals,
            shift,
        )
    });
    changed.then_some((
        gap.track.kind == TrackKind::Caption,
        gap.track.kind == TrackKind::Video,
        gap.track.kind == TrackKind::Audio,
    ))
}

pub fn ripple_intervals_from_ranges(ranges: &[(Time, Time)]) -> Vec<RippleInterval> {
    crate::math::merge_intervals(ranges.to_vec(), Time::ZERO, true)
        .into_iter()
        .map(|(start, end)| RippleInterval { start, end })
        .collect()
}

fn remove_ranges_from_tracks<T: TimelineTrack>(
    project: &mut Project,
    intervals: &[RippleInterval],
    next_group_id: &mut u64,
    group_map: &mut HashMap<(u64, usize), u64>,
) -> bool {
    let mut changed = false;
    for track in T::tracks_mut(project) {
        let items = track.items_mut();
        let original = items.clone();
        for iv in intervals {
            overwrite_items(items, iv.start, iv.end);
        }
        for mut item in std::mem::take(items) {
            if let Some(group_id) = item.group_id() {
                let seg = kept_segment_index(intervals, item.start());
                item.set_group_id(Some(remap_id(next_group_id, group_map, (group_id, seg))));
            }
            let shift = ripple_position_shift(intervals, item.start());
            if shift > Time::ZERO {
                item.set_times(
                    item.start().saturating_sub(shift),
                    item.end().saturating_sub(shift),
                );
            }
            insert_sorted(items, item);
        }
        changed |= items.len() != original.len()
            || items.iter().zip(original.iter()).any(|(l, r)| {
                l.start() != r.start() || l.end() != r.end() || l.group_id() != r.group_id()
            });
    }
    changed
}

pub fn kept_segment_index(intervals: &[RippleInterval], time: Time) -> usize {
    intervals.iter().take_while(|iv| iv.end <= time).count()
}

pub fn ripple_total_shift(intervals: &[RippleInterval]) -> Time {
    intervals.iter().fold(Time::ZERO, |acc, iv| {
        acc.saturating_add(iv.end.saturating_sub(iv.start))
    })
}

fn ripple_track_shift_limit<T: TimeSlice>(
    items: &[T],
    selected_indices: &HashSet<usize>,
    intervals: &[RippleInterval],
    max_shift: Time,
) -> Time {
    let mut shift = max_shift;
    let mut ranges: Vec<_> = items
        .iter()
        .enumerate()
        .filter(|(i, _)| !selected_indices.contains(i))
        .map(|(_, item)| (item.start(), item.end()))
        .collect();
    ranges.sort_unstable();
    let mut available_gap = Time::ZERO;
    let mut previous_end: Option<Time> = None;
    for (start, end) in ranges {
        available_gap = available_gap
            .saturating_add(previous_end.map_or(start, |prev| start.saturating_sub(prev)));
        let item_shift = ripple_position_shift(intervals, start).min(max_shift);
        if item_shift == Time::ZERO {
            available_gap = Time::ZERO;
        } else if item_shift > available_gap {
            shift = shift.min(available_gap);
        }
        previous_end = Some(end);
    }
    shift
}

fn ripple_track_items<T: TimelineItem>(
    items: &mut Vec<T>,
    selected_indices: &HashSet<usize>,
    intervals: &[RippleInterval],
    shift_limit: Time,
) -> bool {
    let original = std::mem::take(items);
    let mut changed = !selected_indices.is_empty();
    let remaining: Vec<_> = original
        .iter()
        .enumerate()
        .filter(|(i, _)| !selected_indices.contains(i))
        .map(|(_, item)| {
            (
                item.start(),
                item.end(),
                ripple_position_shift(intervals, item.start()),
            )
        })
        .collect();
    let mut shifts: Vec<_> = remaining
        .iter()
        .map(|(_, _, s)| (*s).min(shift_limit))
        .collect();
    for i in (1..remaining.len()).rev() {
        let gap = remaining[i].0.saturating_sub(remaining[i - 1].1);
        let required = shifts[i].saturating_sub(gap);
        if required > shifts[i - 1] {
            assert!(
                remaining[i - 1].2 > Time::ZERO,
                "ripple shift crossed its anchor"
            );
            shifts[i - 1] = required;
        }
    }
    let mut rem_idx = 0;
    for (index, mut item) in original.into_iter().enumerate() {
        if selected_indices.contains(&index) {
            continue;
        }
        let (orig_start, orig_end) = (item.start(), item.end());
        let shift = shifts[rem_idx];
        rem_idx += 1;
        if shift > Time::ZERO {
            let start = orig_start.saturating_sub(shift);
            let end = start.saturating_add(orig_end.saturating_sub(orig_start));
            if start != orig_start || end != orig_end {
                item.set_times(start, end);
                changed = true;
            }
        }
        insert_sorted(items, item);
    }
    changed
}

pub fn ripple_position_shift(intervals: &[RippleInterval], position: Time) -> Time {
    let mut shift = Time::ZERO;
    for iv in intervals {
        if position <= iv.start {
            break;
        }
        shift = shift.saturating_add(position.min(iv.end).saturating_sub(iv.start));
        if position < iv.end {
            break;
        }
    }
    shift
}
