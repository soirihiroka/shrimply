use super::*;
use crate::project::{ItemAddress, ItemMut, TrackAddress};
use crate::timeline_operation::TimelineOperationContext;

pub struct AddressRippleResult {
    pub selection: Vec<ItemAddress>,
    pub shifted_position: Time,
    pub captions: bool,
    pub video: bool,
    pub audio: bool,
}

pub fn ripple_delete_item_addresses(
    context: &impl TimelineOperationContext,
    project: &mut Project,
    selected: &[ItemAddress],
    position: Time,
) -> Option<AddressRippleResult> {
    let selected = expand_grouped_item_addresses(context, project, selected);
    let ranges = selected
        .iter()
        .filter_map(|address| context.timeline_item_times(project, address))
        .collect::<Vec<_>>();
    let intervals = ripple_intervals_from_ranges(&ranges);
    if intervals.is_empty() {
        return None;
    }

    let mut captions = false;
    let mut video = false;
    let mut audio = false;
    for track in context.tracks(project) {
        let local_intervals = local_intervals(project, &track, &intervals)?;
        let selected_ids = selected
            .iter()
            .filter(|item| item.track() == track)
            .map(ItemAddress::item_id)
            .collect::<HashSet<_>>();
        let selected_indices = selected_indices(project, &track, &selected_ids)?;
        let changed = dispatch_track_mut!(project.track_mut(&track)?, |items| {
            let shift = ripple_track_shift_limit(
                items,
                &selected_indices,
                &local_intervals,
                ripple_total_shift(&local_intervals),
            );
            ripple_track_items(items, &selected_indices, &local_intervals, shift)
        });
        record_track_change(track.kind(), changed, &mut captions, &mut video, &mut audio);
    }

    let shift = ripple_position_shift(&intervals, position);
    Some(AddressRippleResult {
        selection: Vec::new(),
        shifted_position: position.saturating_sub(shift),
        captions,
        video,
        audio,
    })
}

pub fn ripple_trim_item_addresses(
    context: &impl TimelineOperationContext,
    project: &mut Project,
    selected: &[ItemAddress],
    cut: Time,
) -> Option<AddressRippleResult> {
    let selected = expand_grouped_item_addresses(context, project, selected)
        .into_iter()
        .filter(|address| {
            context
                .timeline_item_times(project, address)
                .is_some_and(|(start, end)| start < cut && cut < end)
        })
        .collect::<Vec<_>>();
    let ranges = selected
        .iter()
        .filter_map(|address| {
            let (start, _) = context.timeline_item_times(project, address)?;
            Some((start, cut))
        })
        .collect::<Vec<_>>();
    let intervals = ripple_intervals_from_ranges(&ranges);
    if intervals.is_empty() {
        return None;
    }

    let mut captions = false;
    let mut video = false;
    let mut audio = false;
    let frame_step = project.frame_step();
    for address in &selected {
        let local_cut = project
            .timeline_time_to_sequence(&address.track(), cut)?
            .snapped(frame_step);
        match project.item_mut(address)? {
            ItemMut::Comment(item) => item.trim_start(local_cut),
            ItemMut::Caption(item) => item.trim_start(local_cut),
            ItemMut::Video(item) => item.trim_start(local_cut),
            ItemMut::Audio(item) => item.trim_start(local_cut),
        }
        record_track_change(address.kind(), true, &mut captions, &mut video, &mut audio);
    }

    for track in context.tracks(project) {
        let local_intervals = local_intervals(project, &track, &intervals)?;
        let selected_indices = HashSet::new();
        let shift = ripple_total_shift(&local_intervals);
        let changed = dispatch_track_mut!(project.track_mut(&track)?, |items| {
            ripple_track_items(items, &selected_indices, &local_intervals, shift)
        });
        record_track_change(track.kind(), changed, &mut captions, &mut video, &mut audio);
    }

    Some(AddressRippleResult {
        selection: selected,
        shifted_position: cut.saturating_sub(ripple_total_shift(&intervals)),
        captions,
        video,
        audio,
    })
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
    let frame_step = project.frame_step();
    let ranges = intervals
        .iter()
        .map(|interval| {
            let first = project
                .timeline_time_to_sequence(track, interval.start)?
                .snapped(frame_step);
            let second = project
                .timeline_time_to_sequence(track, interval.end)?
                .snapped(frame_step);
            Some((first.min(second), first.max(second)))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ripple_intervals_from_ranges(&ranges))
}

fn selected_indices(
    project: &Project,
    track: &TrackAddress,
    selected_ids: &HashSet<Uuid>,
) -> Option<HashSet<usize>> {
    Some(
        project
            .track(track)?
            .items()
            .enumerate()
            .filter_map(|(index, item)| selected_ids.contains(&item.id()).then_some(index))
            .collect(),
    )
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
        remove_ranges_from_tracks::<CaptionTrack>(project, &intervals, &mut next_group, &mut group_map),
        remove_ranges_from_tracks::<VisualTrack>(project, &intervals, &mut next_group, &mut group_map),
        remove_ranges_from_tracks::<AudioTrack>(project, &intervals, &mut next_group, &mut group_map),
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

#[derive(Clone, Copy)]
pub struct RippleInterval {
    start: Time,
    end: Time,
}

pub fn ripple_intervals_from_ranges(ranges: &[(Time, Time)]) -> Vec<RippleInterval> {
    let mut intervals: Vec<_> = ranges
        .iter()
        .filter(|(start, end)| end > start)
        .map(|(start, end)| RippleInterval {
            start: *start,
            end: *end,
        })
        .collect();
    intervals.sort_by_key(|interval| (interval.start, interval.end));

    let mut merged: Vec<RippleInterval> = Vec::new();
    for interval in intervals {
        if let Some(last) = merged.last_mut()
            && interval.start <= last.end
        {
            last.end = last.end.max(interval.end);
            continue;
        }
        merged.push(interval);
    }
    merged
}

fn remove_ranges_from_tracks<T: TimelineTrack>(
    project: &mut Project,
    intervals: &[RippleInterval],
    next_group_id: &mut u64,
    group_map: &mut HashMap<(u64, usize), u64>,
) -> bool {
    let mut changed = false;
    for track in T::tracks_mut(project) {
        changed |= remove_ranges_from_items(track.items_mut(), intervals, next_group_id, group_map);
    }
    changed
}

fn remove_ranges_from_items<T: TimelineItem>(
    items: &mut Vec<T>,
    intervals: &[RippleInterval],
    next_group_id: &mut u64,
    group_map: &mut HashMap<(u64, usize), u64>,
) -> bool {
    let original = items.clone();
    for interval in intervals {
        overwrite_items(items, interval.start, interval.end);
    }

    let trimmed = std::mem::take(items);
    for mut item in trimmed {
        if let Some(group_id) = item.group_id() {
            let segment = kept_segment_index(intervals, item.start());
            let group_id = *group_map.entry((group_id, segment)).or_insert_with(|| {
                let group_id = *next_group_id;
                *next_group_id = next_group_id.saturating_add(1);
                group_id
            });
            item.set_group_id(Some(group_id));
        }
        let shift = ripple_position_shift(intervals, item.start());
        if shift > Time::ZERO {
            let start = item.start().saturating_sub(shift);
            let end = item.end().saturating_sub(shift);
            item.set_times(start, end);
        }
        insert_sorted(items, item);
    }

    items.len() != original.len()
        || items.iter().zip(original.iter()).any(|(left, right)| {
            left.start() != right.start()
                || left.end() != right.end()
                || left.group_id() != right.group_id()
        })
}

pub fn kept_segment_index(intervals: &[RippleInterval], time: Time) -> usize {
    intervals
        .iter()
        .take_while(|interval| interval.end <= time)
        .count()
}

pub fn ripple_total_shift(intervals: &[RippleInterval]) -> Time {
    intervals.iter().fold(Time::ZERO, |shift, interval| {
        shift.saturating_add(interval.end.saturating_sub(interval.start))
    })
}

fn ripple_track_shift_limit<T: TimeSlice>(
    items: &[T],
    selected_indices: &HashSet<usize>,
    intervals: &[RippleInterval],
    max_shift: Time,
) -> Time {
    let mut shift = max_shift;
    let mut ranges = ripple_track_ranges(items, selected_indices);
    ranges.sort_by_key(|range| (range.0, range.1));
    let mut available_gap = Time::ZERO;
    let mut previous_end = None;

    for (start, end) in ranges {
        available_gap =
            available_gap.saturating_add(previous_end.map_or(start, |previous_end: Time| {
                start.saturating_sub(previous_end)
            }));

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

fn ripple_track_ranges<T: TimeSlice>(
    items: &[T],
    selected_indices: &HashSet<usize>,
) -> Vec<(Time, Time)> {
    items
        .iter()
        .enumerate()
        .filter(|(index, _)| !selected_indices.contains(index))
        .map(|(_, item)| (item.start(), item.end()))
        .collect()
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
        .filter(|(index, _)| !selected_indices.contains(index))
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
        .map(|(_, _, shift)| (*shift).min(shift_limit))
        .collect();

    for index in (1..remaining.len()).rev() {
        let gap = remaining[index].0.saturating_sub(remaining[index - 1].1);
        let required_shift = shifts[index].saturating_sub(gap);
        if required_shift > shifts[index - 1] {
            assert!(
                remaining[index - 1].2 > Time::ZERO,
                "ripple shift crossed its anchor"
            );
            shifts[index - 1] = required_shift;
        }
    }

    let mut remaining_index = 0;
    for (index, mut item) in original.into_iter().enumerate() {
        if selected_indices.contains(&index) {
            continue;
        }

        let original_start = item.start();
        let original_end = item.end();
        let duration = original_end.saturating_sub(original_start);
        let shift = shifts[remaining_index];
        remaining_index += 1;
        if shift > Time::ZERO {
            let target_start = original_start.saturating_sub(shift);
            let target_end = target_start.saturating_add(duration);
            if target_start != original_start || target_end != original_end {
                item.set_times(target_start, target_end);
                changed = true;
            }
        }

        insert_sorted(items, item);
    }

    changed
}

pub fn ripple_position_shift(intervals: &[RippleInterval], position: Time) -> Time {
    let mut shift = Time::ZERO;

    for interval in intervals {
        if position <= interval.start {
            break;
        }
        shift = shift.saturating_add(position.min(interval.end).saturating_sub(interval.start));
        if position < interval.end {
            break;
        }
    }

    shift
}
