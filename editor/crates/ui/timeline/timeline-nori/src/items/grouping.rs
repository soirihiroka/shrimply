use super::*;
use crate::timeline_operation::SequenceTimeline;

pub fn item_address_group_id(project: &Project, address: &ItemAddress) -> Option<u64> {
    dispatch_item_ref!(project.item(address)?, |item| item.group_id)
}

pub fn set_item_address_group_id(
    project: &mut Project,
    address: &ItemAddress,
    group_id: Option<u64>,
) -> bool {
    let Some(item) = project.item_mut(address) else {
        return false;
    };
    dispatch_item_mut!(item, |item| item.group_id = group_id);
    true
}

pub fn group_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    selected_items: &[ItemAddress],
) -> Option<Vec<ItemAddress>> {
    assert!(
        selected_items
            .iter()
            .all(|a| context.contains_item(project, a)),
        "grouped items must belong to their operation context"
    );
    if selected_items.len() < 2 {
        return None;
    }
    let mut seen = HashSet::new();
    let addresses: Vec<_> = selected_items
        .iter()
        .filter(|a| project.item(a).is_some() && seen.insert((*a).clone()))
        .cloned()
        .collect();
    if addresses.len() < 2 {
        return None;
    }
    let group_id = Some(next_group_id(project));
    for address in &addresses {
        set_item_address_group_id(project, address, group_id);
    }
    Some(addresses)
}

pub fn ungroup_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    selected_items: &[ItemAddress],
) -> Option<Vec<ItemAddress>> {
    let addresses = expand_grouped_item_addresses(context, project, selected_items);
    let mut changed = false;
    for address in &addresses {
        if item_address_group_id(project, address).is_some() {
            changed |= set_item_address_group_id(project, address, None);
        }
    }
    changed.then_some(addresses)
}

pub fn expand_grouped_item_addresses(
    context: &SequenceTimeline,
    project: &Project,
    selected_items: &[ItemAddress],
) -> Vec<ItemAddress> {
    assert!(
        selected_items
            .iter()
            .all(|a| context.contains_item(project, a)),
        "grouped items must belong to their operation context"
    );
    let mut group_ids = HashSet::new();
    let mut expanded = Vec::with_capacity(selected_items.len());
    let mut seen = HashSet::new();
    for address in selected_items {
        if let Some(group_id) = item_address_group_id(project, address) {
            group_ids.insert(group_id);
        } else if project.item(address).is_some() && seen.insert(address.clone()) {
            expanded.push(address.clone());
        }
    }
    if !group_ids.is_empty() {
        for member in context.items(project) {
            if item_address_group_id(project, &member).is_some_and(|g| group_ids.contains(&g))
                && seen.insert(member.clone())
            {
                expanded.push(member);
            }
        }
    }
    expanded
}

pub(crate) fn can_fold_selection(selected: &[ItemAddress]) -> bool {
    selected
        .iter()
        .any(|i| matches!(i.kind(), ItemKind::Video | ItemKind::Audio))
        && selected.iter().all(|i| {
            matches!(
                i.kind(),
                ItemKind::Video | ItemKind::Audio | ItemKind::Comment
            )
        })
}

pub fn fold_items(
    project: &mut Project,
    selected_items: &[ItemKey],
    name: &str,
) -> Option<Vec<ItemKey>> {
    let mut keys: Vec<_> = selected_items
        .iter()
        .copied()
        .filter(|k| {
            matches!(
                k.kind,
                TrackKind::Video | TrackKind::Audio | TrackKind::Comment
            ) && item_times(project, *k).is_some()
        })
        .collect();
    keys.sort_by_key(item_key_sort_key);
    keys.dedup();
    if keys.len() != selected_items.len()
        || !keys
            .iter()
            .any(|k| matches!(k.kind, TrackKind::Video | TrackKind::Audio))
    {
        return None;
    }
    let origin = keys
        .iter()
        .filter_map(|k| item_times(project, *k).map(|t| t.0))
        .min()?;
    let end = keys
        .iter()
        .filter(|k| matches!(k.kind, TrackKind::Video | TrackKind::Audio))
        .filter_map(|k| item_times(project, *k).map(|t| t.1))
        .max()?;
    let duration = end.saturating_sub(origin);
    if duration <= Time::ZERO {
        return None;
    }

    let mut items_by_track = HashMap::<_, HashSet<_>>::new();
    for key in &keys {
        items_by_track
            .entry((key.kind, key.track_index))
            .or_default()
            .insert(key.item_index);
    }
    let sequence_comment_tracks =
        extract_folded_tracks(&mut project.comment_tracks, &items_by_track, origin);
    let sequence_video_tracks =
        extract_folded_tracks(&mut project.video_tracks, &items_by_track, origin);
    let sequence_audio_tracks =
        extract_folded_tracks(&mut project.audio_tracks, &items_by_track, origin);

    let video_needs_enabled = sequence_video_tracks.iter().any(|t| t.enabled);
    let audio_needs_enabled = sequence_audio_tracks.iter().any(|t| t.enabled);
    let sequence = FoldedSequence {
        id: Uuid::new_v4(),
        name: name.into(),
        comment_tracks: sequence_comment_tracks,
        video_tracks: sequence_video_tracks,
        audio_tracks: sequence_audio_tracks,
    };
    let (video, audio) = sequence_clips(project, &sequence, origin, end);
    project.folded_sequences.push(sequence);

    let source_tracks = |kind| {
        let mut indices: Vec<_> = items_by_track
            .keys()
            .filter_map(|&(k, i)| (k == kind).then_some(i))
            .collect();
        indices.sort_unstable();
        indices
    };
    let mut selection = Vec::new();
    if let Some(item) = video {
        selection.push(insert_folded_proxy(
            &mut project.video_tracks,
            &source_tracks(TrackKind::Video),
            item,
            |track| {
                (!video_needs_enabled || track.enabled)
                    && !timeline_search::collides(&track.items, origin, end)
            },
        ));
    }
    if let Some(item) = audio {
        selection.push(insert_folded_proxy(
            &mut project.audio_tracks,
            &source_tracks(TrackKind::Audio),
            item,
            |track| {
                (!audio_needs_enabled || track.enabled)
                    && track.gain_db == 0.0
                    && !timeline_search::collides(&track.items, origin, end)
            },
        ));
    }
    Some(selection)
}

pub(crate) fn sequence_clips(
    project: &Project,
    sequence: &FoldedSequence,
    origin: Time,
    end: Time,
) -> (Option<VideoItem>, Option<AudioItem>) {
    let reference = SequenceReference {
        sequence_id: sequence.id,
        instance_id: Uuid::new_v4(),
    };
    let duration = end.saturating_sub(origin);
    let video = !sequence.video_tracks.is_empty();
    let audio = !sequence.audio_tracks.is_empty();
    let group_id = (video && audio).then(|| next_group_id(project));
    (
        video.then(|| VideoItem {
            start: origin,
            end,
            source_duration: duration,
            repeat_strategy: RepeatStrategy::Empty,
            transform: Transform::fill(project.canvas_size),
            source_width: project.canvas_size.width,
            source_height: project.canvas_size.height,
            group_id,
            content: VideoItemContent::FoldedSequence(reference),
            ..VideoItem::default()
        }),
        audio.then(|| {
            AudioItem::builder(origin, end)
                .source_duration(duration)
                .repeat_strategy(RepeatStrategy::Empty)
                .group_id(group_id)
                .source(AudioSource::FoldedSequence(reference))
                .build()
        }),
    )
}

fn extract_folded_tracks<T: TimelineTrack + Clone>(
    tracks: &mut [T],
    items_by_track: &HashMap<(TrackKind, usize), HashSet<usize>>,
    origin: Time,
) -> Vec<T> {
    let mut nested_tracks = Vec::new();
    for (track_index, track) in tracks.iter_mut().enumerate() {
        let Some(indices) = items_by_track.get(&(T::KIND, track_index)) else {
            continue;
        };
        let mut kept = Vec::with_capacity(track.items().len());
        let mut moved = Vec::with_capacity(indices.len());
        for (i, mut item) in std::mem::take(track.items_mut()).into_iter().enumerate() {
            if indices.contains(&i) {
                item.set_times(
                    item.start().saturating_sub(origin),
                    item.end().saturating_sub(origin),
                );
                moved.push(item);
            } else {
                kept.push(item);
            }
        }
        let mut nested = track.clone();
        *track.items_mut() = kept;
        nested.set_id(Uuid::new_v4());
        *nested.items_mut() = moved;
        nested_tracks.push(nested);
    }
    nested_tracks
}

fn insert_folded_proxy<T: TimelineTrack>(
    tracks: &mut Vec<T>,
    indices: &[usize],
    item: T::Item,
    can_reuse: impl Fn(&T) -> bool,
) -> ItemKey {
    let preferred = indices[0];
    let (track_index, item_index) = if let Some(index) = indices
        .iter()
        .copied()
        .find(|&i| tracks.get(i).is_some_and(&can_reuse))
    {
        (index, insert_sorted(tracks[index].items_mut(), item))
    } else {
        let mut track = T::default();
        track.set_id(Uuid::new_v4());
        track.items_mut().push(item);
        tracks.insert(preferred, track);
        (preferred, 0)
    };
    ItemKey {
        kind: T::KIND,
        track_index,
        item_index,
    }
}

pub fn expand_grouped_selection(project: &Project, selection: &[ItemKey]) -> Vec<ItemKey> {
    let addresses: Vec<_> = selection
        .iter()
        .filter_map(|k| crate::selection_state::item_address(project, *k))
        .collect();
    expand_grouped_item_addresses(&SequenceTimeline::root(), project, &addresses)
        .iter()
        .filter_map(|a| crate::selection_state::item_key(project, a))
        .collect()
}

pub fn split_item_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    addresses: &[ItemAddress],
    cut: Time,
) -> (Vec<ItemAddress>, Vec<ItemAddress>) {
    let mut addresses = expand_grouped_item_addresses(context, project, addresses);
    addresses.sort_by_key(|a| (kind_order(a.kind()), a.track_id(), a.item_id()));
    addresses.dedup();

    let mut groups: Vec<(Option<u64>, Vec<ItemAddress>)> = Vec::new();
    for address in addresses {
        let group_id = item_address_group_id(project, &address);
        if let Some(id) = group_id
            && let Some((_, members)) = groups.iter_mut().find(|(g, _)| *g == Some(id))
        {
            members.push(address);
        } else {
            groups.push((group_id, vec![address]));
        }
    }

    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (group_id, members) in groups {
        let split_ids = group_id.map(|_| {
            let l = next_group_id(project);
            (l, l.saturating_add(1))
        });
        for address in members {
            let Some((start, end)) = context.timeline_item_times(project, &address) else {
                continue;
            };
            if start < cut && cut < end {
                let Some((l_addr, r_addr)) = split_item_address(project, &address, cut) else {
                    continue;
                };
                if let Some((lg, rg)) = split_ids {
                    set_item_address_group_id(project, &l_addr, Some(lg));
                    set_item_address_group_id(project, &r_addr, Some(rg));
                }
                left.push(l_addr);
                right.push(r_addr);
            } else if end <= cut {
                if let Some((lg, _)) = split_ids {
                    set_item_address_group_id(project, &address, Some(lg));
                }
                left.push(address);
            } else {
                if let Some((_, rg)) = split_ids {
                    set_item_address_group_id(project, &address, Some(rg));
                }
                right.push(address);
            }
        }
    }
    (left, right)
}

pub(crate) fn sequence_id(project: &Project, address: &ItemAddress) -> Option<Uuid> {
    match project.item(address)? {
        ItemRef::Video(item) => VisualTrack::folded_reference(item),
        ItemRef::Audio(item) => AudioTrack::folded_reference(item),
        _ => None,
    }
    .map(|reference| reference.sequence_id)
}

pub(crate) fn sequence_target(
    project: &Project,
    address: &ItemAddress,
    position: Time,
) -> Option<(Uuid, Option<Time>)> {
    let id = sequence_id(project, address)?;
    let item = project.item(address)?;
    let (start, end) = item.times();
    let duration = project.folded_sequence(id)?.duration();
    let cursor = (position >= start && position <= end)
        .then(|| {
            let (source, time_offset, speed) = match item {
                ItemRef::Video(item) => (
                    crate::project::video_source_time_with_duration(item, position, duration),
                    item.time_offset,
                    item.playback_speed,
                ),
                ItemRef::Audio(item) => (
                    crate::project::audio_source_time_with_duration(item, position, duration),
                    item.time_offset,
                    item.playback_speed,
                ),
                _ => return None,
            };
            source.or_else(|| {
                (position == end && !crate::project::playback_speed_is_zero(speed)).then(|| {
                    time_offset
                        .saturating_add(crate::project::scaled_time_delta(
                            end.signed_sub(start),
                            speed,
                        ))
                        .clamp(Time::ZERO, duration)
                })
            })
        })
        .flatten();
    Some((id, cursor))
}

pub(crate) fn snapped_clip_duration(start: Time, default_duration: Time, step: Time) -> Time {
    start
        .saturating_add(default_duration)
        .snapped(step)
        .saturating_sub(start)
        .max(step)
}

pub(crate) fn is_freezable_video(item: &VideoItem) -> bool {
    item.supports_playback_speed()
        && !(matches!(item.content, VideoItemContent::Live(_)) && !item.has_recorded_live_media())
}

struct FreezeTarget {
    address: ItemAddress,
    track: crate::project::TrackAddress,
    freeze: VideoItem,
    at_end: bool,
}

enum FreezeOffset {
    Animation {
        offset: Time,
        viewport: Time,
    },
    Media {
        time_offset: Time,
        animation_offset: Time,
    },
}

fn freeze_offset(item: &VideoItem, local_cut: Time, step: Time) -> Option<FreezeOffset> {
    if !is_freezable_video(item) {
        return None;
    }
    let sample_pos = item.playback_sample_time(if local_cut >= item.end {
        item.end.saturating_sub(step).max(item.start)
    } else {
        local_cut.clamp(item.start, item.end)
    });
    if matches!(
        item.content,
        VideoItemContent::Manim(_) | VideoItemContent::Ebi(_) | VideoItemContent::Blender(_)
    ) {
        let extent = (item.source_duration > Time::ZERO).then_some(item.source_duration);
        let offset = crate::project::generated_source_time_with_extent(item, sample_pos, extent)?;
        let viewport = item
            .source_duration
            .max(crate::project::generated_time_viewport(item));
        Some(FreezeOffset::Animation { offset, viewport })
    } else {
        let time_offset = if matches!(item.content, VideoItemContent::LayeredImage(_))
            && item.source_duration == Time::ZERO
        {
            shifted_media_source_offset(
                item.time_offset,
                item.start,
                sample_pos,
                item.playback_speed,
            )
        } else {
            crate::project::video_source_time_at(item, sample_pos)?
        };
        let animation_offset = item
            .animation_time_offset
            .saturating_add(sample_pos.signed_sub(item.start));
        Some(FreezeOffset::Media {
            time_offset,
            animation_offset,
        })
    }
}

fn freeze_candidate<'a>(
    context: &SequenceTimeline,
    project: &'a Project,
    address: &ItemAddress,
    position: Time,
    step: Time,
    allow_end: bool,
) -> Option<(
    crate::project::TrackAddress,
    &'a VideoItem,
    Time,
    bool,
    FreezeOffset,
)> {
    if address.kind() != ItemKind::Video || !context.contains_item(project, address) {
        return None;
    }
    let track = address.track();
    let local_cut = project
        .timeline_time_to_sequence(&track, position)?
        .snapped(step);
    let item = project.video_item(address)?;
    if item.start >= item.end {
        return None;
    }
    let at_end = local_cut == item.end;
    if !(local_cut >= item.start && (local_cut < item.end || (allow_end && at_end))) {
        return None;
    }
    let offset = freeze_offset(item, local_cut, step)?;
    Some((track, item, local_cut, at_end, offset))
}

fn freeze_targets(
    context: &SequenceTimeline,
    project: &Project,
    candidates: &[ItemAddress],
    position: Time,
    default_duration: Time,
    allow_end: bool,
) -> Vec<FreezeTarget> {
    let step = project.frame_step();
    let mut by_track: Vec<FreezeTarget> = Vec::new();
    for address in candidates {
        let Some((track, item, local_cut, at_end, offset)) =
            freeze_candidate(context, project, address, position, step, allow_end)
        else {
            continue;
        };
        let existing = by_track.iter().position(|t| t.track == track);
        if existing.is_some_and(|i| !(by_track[i].at_end && !at_end)) {
            continue;
        }
        let duration = snapped_clip_duration(local_cut, default_duration, step);
        let mut freeze = item.clone();
        match offset {
            FreezeOffset::Animation { offset, viewport } => {
                freeze.animation_time_offset = offset;
                if matches!(freeze.content, VideoItemContent::Ebi(_)) {
                    freeze.source_duration = viewport;
                }
            }
            FreezeOffset::Media {
                time_offset,
                animation_offset,
            } => {
                freeze.time_offset = time_offset;
                freeze.animation_time_offset = animation_offset;
            }
        }
        freeze.id = Uuid::new_v4();
        Project::regenerate_video_property_ids(&mut freeze);
        if let VideoItemContent::FoldedSequence(reference) = &mut freeze.content {
            reference.instance_id = Uuid::new_v4();
        }
        freeze.group_id = None;
        freeze.transitions = crate::project::VisualTransitions::default();
        freeze.playback_speed = panko_core::FRACTION_ZERO;
        freeze.start = local_cut;
        freeze.end = local_cut.saturating_add(duration);
        let candidate = FreezeTarget {
            address: address.clone(),
            track,
            freeze,
            at_end,
        };
        if let Some(i) = existing {
            by_track[i] = candidate;
        } else {
            by_track.push(candidate);
        }
    }
    by_track
}

pub fn can_freeze_frame(
    context: &SequenceTimeline,
    project: &Project,
    candidates: &[ItemAddress],
    position: Time,
    allow_end: bool,
) -> bool {
    let step = project.frame_step();
    candidates.iter().any(|address| {
        freeze_candidate(context, project, address, position, step, allow_end).is_some()
    })
}

pub fn freeze_frame_addresses(
    context: &SequenceTimeline,
    project: &mut Project,
    candidates: &[ItemAddress],
    position: Time,
    default_duration: Time,
    allow_end: bool,
) -> Vec<ItemAddress> {
    let targets = freeze_targets(
        context,
        project,
        candidates,
        position,
        default_duration,
        allow_end,
    );
    if targets.is_empty() {
        return Vec::new();
    }
    let step = project.frame_step();
    let target_addresses: Vec<_> = targets.iter().map(|t| t.address.clone()).collect();
    let grouped = expand_grouped_item_addresses(context, project, &target_addresses);

    let mut affected_tracks: Vec<_> = targets.iter().map(|t| t.track.clone()).collect();
    for address in &grouped {
        let track = address.track();
        if affected_tracks.contains(&track) {
            continue;
        }
        let Some(local_cut) = project
            .timeline_time_to_sequence(&track, position)
            .map(|time| time.snapped(step))
        else {
            continue;
        };
        if project
            .item(address)
            .is_some_and(|item| item.times().1 > local_cut)
        {
            affected_tracks.push(track);
        }
    }

    let split_position = project
        .sequence_time_to_timeline(&targets[0].track, targets[0].freeze.start)
        .unwrap_or(position);
    split_item_addresses(context, project, &target_addresses, split_position);

    for track in affected_tracks {
        let Some(local_cut) = project
            .timeline_time_to_sequence(&track, position)
            .map(|time| time.snapped(step))
        else {
            continue;
        };
        let duration = snapped_clip_duration(local_cut, default_duration, step);
        if let Some(track_mut) = project.track_mut(&track) {
            dispatch_track_mut!(track_mut, |items| {
                for item in items.iter_mut() {
                    if item.start() >= local_cut {
                        item.set_times(
                            item.start().saturating_add(duration),
                            item.end().saturating_add(duration),
                        );
                    }
                }
            });
        }
    }

    let mut inserted = Vec::with_capacity(targets.len());
    for target in targets {
        if let Some(crate::project::TrackMut::Video(track)) = project.track_mut(&target.track) {
            let item_id = target.freeze.id;
            insert_sorted(&mut track.items, target.freeze);
            inserted.push(target.track.item(item_id));
        }
    }
    project.normalize_clip_transitions();
    inserted
}
