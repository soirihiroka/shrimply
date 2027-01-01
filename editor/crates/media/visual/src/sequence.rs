//! Shared visual-track traversal and folded-sequence time resolution.
use crate::clip_transition::ActiveClipTransition;
use shrimply_project_document::project::{
    FoldedSequence, ItemAddress, Project, SequenceReference, Time, VideoItem, VideoItemContent,
    VisualTrack, video_source_time_at,
};
use uuid::Uuid;

/// Follow the selected instance's hosts, then include its whole subtree.
#[derive(Clone, Copy)]
pub enum Selection<'a> {
    Item(&'a ItemAddress),
    Track(&'a shrimply_project_document::project::TrackAddress),
}

impl Selection<'_> {
    pub fn includes(self, active: &ActiveVideoItem<'_>, depth: usize) -> bool {
        let (path, track, item) = match self {
            Self::Item(a) => (a.sequence_path(), a.track_id(), Some(a.item_id())),
            Self::Track(t) => (t.sequence_path(), t.track_id(), None),
        };
        if let Some(host) = path.get(depth) {
            return active.item.id == *host;
        }
        depth > path.len()
            || (active.track_id == track && item.is_none_or(|id| active.item.id == id))
    }
}

pub struct ActiveVideoItem<'a> {
    pub track_index: usize,
    pub track_id: Uuid,
    pub item: &'a VideoItem,
    pub clip_transition: Option<ActiveClipTransition>,
    pub previous: Option<&'a VideoItem>,
}

#[derive(Clone, Copy)]
pub struct MorphEndpoint {
    pub peer_index: usize,
    pub peer_id: Uuid,
    pub sample_time: Time,
}

pub fn active_tracks<'a>(
    tracks: &'a [VisualTrack],
    position: Time,
    item_ids: Option<&[Uuid]>,
) -> Vec<ActiveVideoItem<'a>> {
    tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.enabled)
        .flat_map(|(track_index, track)| {
            crate::clip_transition::active_items(&track.items, position, item_ids)
                .into_iter()
                .filter(|active| {
                    active.item.video_generation.is_none()
                        || !active.item.file.as_os_str().is_empty()
                })
                .map(move |active| ActiveVideoItem {
                    track_index,
                    track_id: track.id,
                    item: active.item,
                    clip_transition: active.clip_transition,
                    previous: active.previous,
                })
        })
        .collect()
}

pub fn morph_endpoint(items: &[ActiveVideoItem<'_>], index: usize) -> Option<MorphEndpoint> {
    use crate::clip_transition::ClipTransitionRole as Role;
    use shrimply_project_document::project::VisualClipTransitionKind;

    let active = &items[index];
    let transition = active
        .clip_transition
        .filter(|t| t.definition.kind == VisualClipTransitionKind::Morph)?;
    let want_role = match transition.role {
        Role::Outgoing => Role::Incoming,
        Role::Incoming => Role::Outgoing,
    };
    let matches_peer = |candidate: &ActiveVideoItem<'_>| {
        candidate.track_id == active.track_id
            && candidate.clip_transition.is_some_and(|t| {
                t.definition.kind == VisualClipTransitionKind::Morph
                    && t.role == want_role
                    && t.progress == transition.progress
            })
    };
    let (peer_index, cut_time) = match transition.role {
        Role::Outgoing => (
            index + 1 + items[index + 1..].iter().position(matches_peer)?,
            active.item.end,
        ),
        Role::Incoming => {
            let peer = items[..index].iter().rposition(matches_peer)?;
            (peer, items[peer].item.end)
        }
    };
    let (source, target) =
        panko_media::clip_transition_bounds(cut_time, transition.definition.duration);
    Some(MorphEndpoint {
        peer_index,
        peer_id: items[peer_index].item.id,
        sample_time: match transition.role {
            Role::Outgoing => source,
            Role::Incoming => target,
        },
    })
}

fn lookup_sequence<'a>(
    project: &'a Project,
    sequence_id: Uuid,
    ancestors: &[Uuid],
) -> Result<&'a FoldedSequence, String> {
    if ancestors.contains(&sequence_id) {
        return Err(format!(
            "cyclic folded sequence reference involving {sequence_id}"
        ));
    }
    project
        .folded_sequence(sequence_id)
        .ok_or_else(|| format!("missing folded sequence {sequence_id}"))
}

pub fn resolve<'a>(
    project: &'a Project,
    item: &VideoItem,
    reference: SequenceReference,
    position: Time,
    ancestors: &[Uuid],
) -> Result<Option<(&'a FoldedSequence, Time)>, String> {
    let Some(position) = video_source_time_at(item, position) else {
        return Ok(None);
    };
    Ok(Some((
        lookup_sequence(project, reference.sequence_id, ancestors)?,
        position,
    )))
}

pub fn video_item_addresses(project: &Project) -> Result<Vec<ItemAddress>, String> {
    fn collect(
        project: &Project,
        tracks: &[VisualTrack],
        sequence_path: &mut Vec<Uuid>,
        sequence_stack: &mut Vec<Uuid>,
        addresses: &mut Vec<ItemAddress>,
    ) -> Result<(), String> {
        for track in tracks {
            for item in &track.items {
                addresses.push(ItemAddress::Video {
                    sequence_path: sequence_path.clone(),
                    track_id: track.id,
                    item_id: item.id,
                });
                let VideoItemContent::FoldedSequence(reference) = item.content else {
                    continue;
                };
                let sequence = lookup_sequence(project, reference.sequence_id, sequence_stack)?;
                sequence_stack.push(reference.sequence_id);
                sequence_path.push(item.id);
                let result = collect(
                    project,
                    &sequence.video_tracks,
                    sequence_path,
                    sequence_stack,
                    addresses,
                );
                sequence_path.pop();
                sequence_stack.pop();
                result?;
            }
        }
        Ok(())
    }

    let mut addresses = Vec::new();
    collect(
        project,
        &project.video_tracks,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut addresses,
    )?;
    Ok(addresses)
}
