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
        selected_items.iter().all(|a| context.contains_item(project, a)),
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
        selected_items.iter().all(|a| context.contains_item(project, a)),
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

pub fn fold_items(project: &mut Project, selected_items: &[ItemKey]) -> Option<Vec<ItemKey>> {
    let mut keys: Vec<_> = selected_items
        .iter()
        .copied()
        .filter(|k| matches!(k.kind, TrackKind::Video | TrackKind::Audio) && item_times(project, *k).is_some())
        .collect();
    keys.sort_by_key(item_key_sort_key);
    keys.dedup();
    if keys.len() < 2 || keys.len() != selected_items.len() {
        return None;
    }
    let origin = keys.iter().filter_map(|k| item_times(project, *k).map(|t| t.0)).min()?;
    let end = keys.iter().filter_map(|k| item_times(project, *k).map(|t| t.1)).max()?;
    let duration = end.saturating_sub(origin);
    if duration <= Time::ZERO {
        return None;
    }

    let sequence_id = Uuid::new_v4();
    let reference = SequenceReference {
        sequence_id,
        instance_id: Uuid::new_v4(),
    };
    let group_id = (keys.iter().any(|k| k.kind == TrackKind::Video)
        && keys.iter().any(|k| k.kind == TrackKind::Audio))
    .then(|| next_group_id(project));

    let mut items_by_track = HashMap::<_, HashSet<_>>::new();
    for key in &keys {
        items_by_track.entry((key.kind, key.track_index)).or_default().insert(key.item_index);
    }
    let (sequence_video_tracks, visual_proxy) =
        extract_folded_tracks(&project.video_tracks, &items_by_track, origin);
    let (sequence_audio_tracks, audio_proxy) =
        extract_folded_tracks(&project.audio_tracks, &items_by_track, origin);
    remove_folded_items(&mut project.video_tracks, &sequence_video_tracks);
    remove_folded_items(&mut project.audio_tracks, &sequence_audio_tracks);

    let video_needs_enabled = sequence_video_tracks.iter().any(|t| t.enabled);
    let audio_needs_enabled = sequence_audio_tracks.iter().any(|t| t.enabled);
    project.folded_sequences.push(FoldedSequence {
        id: sequence_id,
        video_tracks: sequence_video_tracks,
        audio_tracks: sequence_audio_tracks,
    });

    let source_tracks = |kind| {
        let mut indices: Vec<_> = items_by_track
            .keys()
            .filter_map(|&(k, i)| (k == kind).then_some(i))
            .collect();
        indices.sort_unstable();
        indices
    };
    let mut selection = Vec::new();
    if let Some(mut item) = visual_proxy {
        item.id = Uuid::new_v4();
        item.start = origin;
        item.end = end;
        item.time_offset = Time::ZERO;
        item.source_duration = duration;
        item.playback_speed = default_playback_speed();
        item.playback_fps = crate::project::native_playback_fps();
        item.frame_rate_limit = None;
        item.repeat_strategy = RepeatStrategy::Empty;
        item.stabilize_video = false;
        item.animation_time_offset = Time::ZERO;
        item.transform = Transform::fill(project.canvas_size);
        item.modifiers.clear();
        item.sample_method = Default::default();
        item.compositing = Default::default();
        item.visibility = shrimply_property_model::timeline_value::TimelineValue::new_const(
            shrimply_property_model::timeline_value::TimelineBool::True,
        );
        item.alpha_mask_video = None;
        item.transitions = Default::default();
        item.svg_color_overrides.clear();
        item.source_width = project.canvas_size.width;
        item.source_height = project.canvas_size.height;
        item.default_transform = None;
        item.render_canvas_size = None;
        item.group_id = group_id;
        item.content = VideoItemContent::FoldedSequence(reference);
        item.file = Default::default();
        item.track_id = 0;
        selection.push(insert_folded_proxy(
            &mut project.video_tracks,
            &source_tracks(TrackKind::Video),
            item,
            |track| (!video_needs_enabled || track.enabled) && !timeline_search::collides(&track.items, origin, end),
            |item| VisualTrack { id: Uuid::new_v4(), enabled: true, items: vec![item] },
        ));
    }
    if let Some(mut item) = audio_proxy {
        item.id = Uuid::new_v4();
        item.start = origin;
        item.end = end;
        item.time_offset = Time::ZERO;
        item.source_duration = duration;
        item.playback_speed = default_playback_speed();
        item.repeat_strategy = RepeatStrategy::Empty;
        item.speed_method = Default::default();
        item.modifiers.clear();
        item.transitions = Default::default();
        item.beat_detection = false;
        item.group_id = group_id;
        item.source = AudioSource::FoldedSequence(reference);
        item.file = Default::default();
        item.track_id = 0;
        selection.push(insert_folded_proxy(
            &mut project.audio_tracks,
            &source_tracks(TrackKind::Audio),
            item,
            |track| {
                (!audio_needs_enabled || track.enabled)
                    && track.gain_db == 0.0
                    && !timeline_search::collides(&track.items, origin, end)
            },
            |item| AudioTrack { id: Uuid::new_v4(), enabled: true, gain_db: 0.0, items: vec![item] },
        ));
    }
    Some(selection)
}

fn extract_folded_tracks<T: TimelineTrack + Clone>(
    tracks: &[T],
    items_by_track: &HashMap<(TrackKind, usize), HashSet<usize>>,
    origin: Time,
) -> (Vec<T>, Option<T::Item>) {
    let mut nested_tracks = Vec::new();
    let mut proxy = None;
    for (track_index, track) in tracks.iter().enumerate() {
        let Some(indices) = items_by_track.get(&(T::KIND, track_index)) else {
            continue;
        };
        let mut nested = track.clone();
        nested.set_id(Uuid::new_v4());
        let extracted = std::mem::take(nested.items_mut())
            .into_iter()
            .enumerate()
            .filter_map(|(i, mut item)| {
                indices.contains(&i).then(|| {
                    item.set_times(item.start().saturating_sub(origin), item.end().saturating_sub(origin));
                    item
                })
            })
            .collect();
        *nested.items_mut() = extracted;
        if proxy.is_none() {
            proxy = nested.items().first().cloned();
        }
        nested_tracks.push(nested);
    }
    (nested_tracks, proxy)
}

fn remove_folded_items<T: TimelineTrack>(tracks: &mut [T], folded: &[T]) {
    let ids: HashSet<Uuid> = folded
        .iter()
        .flat_map(|t| t.items().iter().map(TimelineItem::id))
        .collect();
    for track in tracks.iter_mut() {
        track.items_mut().retain(|item| !ids.contains(&item.id()));
    }
}

fn insert_folded_proxy<T: TimelineTrack>(
    tracks: &mut Vec<T>,
    indices: &[usize],
    item: T::Item,
    can_reuse: impl Fn(&T) -> bool,
    new_track: impl FnOnce(T::Item) -> T,
) -> ItemKey {
    let preferred = indices[0];
    let (track_index, item_index) = if let Some(index) = indices
        .iter()
        .copied()
        .find(|&i| tracks.get(i).is_some_and(&can_reuse))
    {
        (index, insert_sorted(tracks[index].items_mut(), item))
    } else {
        tracks.insert(preferred, new_track(item));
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
