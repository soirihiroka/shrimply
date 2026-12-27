use crate::{VideoFrameSelection, selection_state};
use panko_core::Time;
use shrimply_playback as playback_state;
use shrimply_project_document::project::Project;
use shrimply_timeline_edit::TrackKind;

impl crate::scene::Scene {
    pub fn selected_video_frame(
        &self,
        kind: VideoFrameSelection,
    ) -> (Project, Time, Vec<uuid::Uuid>) {
        let project = self.project.borrow().clone();
        let item_ids = match kind {
            VideoFrameSelection::Items => selection_state::selected_items(&self.selection)
                .iter()
                .filter(|k| k.kind == TrackKind::Video)
                .filter_map(|k| {
                    Some(
                        project
                            .video_tracks
                            .get(k.track_index)?
                            .items
                            .get(k.item_index)?
                            .id,
                    )
                })
                .collect(),
            VideoFrameSelection::Tracks => selection_state::selected_tracks(&self.selection)
                .iter()
                .filter(|k| k.kind == TrackKind::Video)
                .filter_map(|k| project.video_tracks.get(k.track_index))
                .flat_map(|t| t.items.iter().map(|i| i.id))
                .collect(),
        };
        (
            project,
            playback_state::snapshot(&self.player).position,
            item_ids,
        )
    }
}

/// Preserve track ordering, enabled state, canvas settings and nested sequence dependencies.
pub fn selected_video_project(
    project: &Project,
    item_ids: &[uuid::Uuid],
) -> Result<Project, String> {
    if item_ids.is_empty() {
        return Err("No video is selected.".into());
    }
    let mut selected = project.clone();
    for track in &mut selected.video_tracks {
        track.items.retain(|item| item_ids.contains(&item.id));
    }
    selected.caption_tracks.clear();
    Ok(selected)
}
