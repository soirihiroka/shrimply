use super::*;
use crate::project::{ItemAddress, TrackAddress};
use crate::timeline_operation::SequenceTimeline;

pub struct AddressRippleResult {
    pub selection: Vec<ItemAddress>,
    pub shifted_position: Time,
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
    ripple_context_tracks(context, project, &intervals, Some(&selected))?;
    Some(AddressRippleResult {
        selection: Vec::new(),
        shifted_position: position.saturating_sub(ripple_position_shift(&intervals, position)),
    })
}

pub fn trim_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    selected: &[ItemAddress],
    cut: Time,
    trim_end: bool,
    ripple: bool,
) -> Option<AddressRippleResult> {
    let (selected, ranges): (Vec<_>, Vec<_>) =
        expand_grouped_item_addresses(context, project, selected)
            .into_iter()
            .filter_map(|address| {
                let (start, end) = context.timeline_item_times(project, &address)?;
                (start < cut && cut < end)
                    .then_some((address, if trim_end { (cut, end) } else { (start, cut) }))
            })
            .unzip();
    if selected.is_empty() {
        return None;
    }
    let frame_step = project.frame_step();
    for address in &selected {
        let local_cut = project
            .timeline_time_to_sequence(&address.track(), cut)?
            .snapped(frame_step);
        // Time conversion in a retimed sequence can snap the cut onto an edge.
        let (start, end) = project.item(address)?.times();
        if !(start < local_cut && local_cut < end) {
            return None;
        }
        dispatch_item_mut!(project.item_mut(address)?, |item| if trim_end {
            item.set_end(local_cut)
        } else {
            item.trim_start(local_cut)
        });
    }
    let mut shifted_position = cut;
    if ripple {
        let intervals = ripple_intervals_from_ranges(&ranges);
        ripple_context_tracks(context, project, &intervals, None)?;
        shifted_position = cut.saturating_sub(ripple_position_shift(&intervals, cut));
    }
    Some(AddressRippleResult {
        selection: selected,
        shifted_position,
    })
}

fn ripple_context_tracks(
    context: &SequenceTimeline,
    project: &mut Project,
    intervals: &[RippleInterval],
    delete_selected: Option<&[ItemAddress]>,
) -> Option<()> {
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
        dispatch_track_mut!(project.track_mut(&track)?, |items| {
            let max_shift = ripple_total_shift(&local);
            let shift = if delete_selected.is_some() {
                ripple_track_shift_limit(items, &selected_indices, &local, max_shift)
            } else {
                max_shift
            };
            ripple_track_items(items, &selected_indices, &local, shift);
        });
    }
    Some(())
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

pub fn delete_track_gap(
    project: &mut Project,
    gap: shrimply_timeline_edit::TrackGap,
) -> Option<()> {
    if track_gap_at(project, gap.track, gap.start) != Some(gap) {
        return None;
    }
    let intervals = [RippleInterval {
        start: gap.start,
        end: gap.end,
    }];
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
    changed.then_some(())
}

pub fn ripple_intervals_from_ranges(ranges: &[(Time, Time)]) -> Vec<RippleInterval> {
    let mut sorted: Vec<_> = ranges.iter().copied().filter(|(s, e)| e > s).collect();
    sorted.sort_unstable();
    let mut merged: Vec<RippleInterval> = Vec::with_capacity(sorted.len());
    for (start, end) in sorted {
        if let Some(last) = merged.last_mut()
            && start <= last.end
        {
            last.end = last.end.max(end);
        } else {
            merged.push(RippleInterval { start, end });
        }
    }
    merged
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
