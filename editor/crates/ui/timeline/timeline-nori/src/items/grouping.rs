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

pub fn fold_items(
    project: &mut Project,
    selected_items: &[ItemKey],
    name: &str,
) -> Option<Vec<ItemKey>> {
    let mut keys: Vec<_> = selected_items
        .iter()
        .copied()
        .filter(|k| {
            matches!(k.kind, TrackKind::Video | TrackKind::Audio)
                && item_times(project, *k).is_some()
        })
        .collect();
    keys.sort_by_key(item_key_sort_key);
    keys.dedup();
    if keys.is_empty() || keys.len() != selected_items.len() {
        return None;
    }
    let origin = keys
        .iter()
        .filter_map(|k| item_times(project, *k).map(|t| t.0))
        .min()?;
    let end = keys
        .iter()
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
    let sequence_video_tracks =
        extract_folded_tracks(&mut project.video_tracks, &items_by_track, origin);
    let sequence_audio_tracks =
        extract_folded_tracks(&mut project.audio_tracks, &items_by_track, origin);

    let video_needs_enabled = sequence_video_tracks.iter().any(|t| t.enabled);
    let audio_needs_enabled = sequence_audio_tracks.iter().any(|t| t.enabled);
    let sequence = FoldedSequence {
        id: Uuid::new_v4(),
        name: name.into(),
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
