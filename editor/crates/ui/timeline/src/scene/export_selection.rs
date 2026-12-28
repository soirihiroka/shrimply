use super::{ExportSelection, Scene, TimelineItem};
use crate::project::{ItemAddress, ItemKind, Project, Time, TrackItems};
use hashbrown::HashSet;
use uuid::Uuid;

impl Scene {
    pub fn selected_project(&self, selection: ExportSelection) -> Result<Project, String> {
        let project = self.project.borrow();
        let mut ids: HashSet<_> = self
            .context
            .selected
            .iter()
            .filter(|a| match selection {
                ExportSelection::Clips => a.kind() != ItemKind::Comment,
                ExportSelection::Audio => a.kind() == ItemKind::Audio,
            })
            .map(ItemAddress::item_id)
            .collect();
        for address in &self.context.tracks {
            if address.kind() == ItemKind::Audio {
                let track = project
                    .track(address)
                    .ok_or("Selected track no longer exists")?;
                ids.extend(track.items().map(|item| item.id()));
            }
        }
        let origin = crate::rows::root_tracks(&project)
            .flat_map(|(_, track)| track.items())
            .filter(|item| ids.contains(&item.id()))
            .map(|item| item.times().0)
            .min()
            .ok_or("Nothing to export")?;

        // The open sequence is already in the root tracks. Detach its parent so
        // validation and serialization stay on the timeline the user selected.
        let mut snapshot = project.clone();
        snapshot.sequence_view = None;
        snapshot.comment_tracks.clear();
        for track in &mut snapshot.video_tracks {
            track.items = selected_items(&track.items, &ids, origin);
        }
        for track in &mut snapshot.audio_tracks {
            track.items = selected_items(&track.items, &ids, origin);
        }
        for track in &mut snapshot.caption_tracks {
            track.items = selected_items(&track.items, &ids, origin);
        }
        snapshot.prune_folded_sequences();
        snapshot.normalize_clip_transitions();
        Ok(snapshot)
    }
}

fn selected_items<T: TimelineItem>(
    items: &[T],
    ids: &HashSet<Uuid>,
    origin: Time,
) -> TrackItems<T> {
    items
        .iter()
        .filter(|item| ids.contains(&item.id()))
        .cloned()
        .map(|mut item| {
            item.rebase(origin);
            item
        })
        .collect()
}
