use shrimply_project_document::project::{Project, Time};
use shrimply_timeline_edit::{ItemKey, TrackKind, selection_state};

#[derive(Clone)]
pub struct SelectedAudioProject {
    pub project: Project,
    pub start: Time,
}

impl SelectedAudioProject {
    pub fn at_zero(mut self) -> Project {
        for track in &mut self.project.audio_tracks {
            for item in &mut track.items {
                item.start = item.start.saturating_sub(self.start);
                item.end = item.end.saturating_sub(self.start);
            }
        }
        self.project
    }
}

impl crate::scene::Scene {
    pub fn selected_audio_project(&self) -> Option<SelectedAudioProject> {
        let project = self.project.borrow();
        let selected_items = selection_state::selected_items(&self.selection);
        let selected_tracks = selection_state::selected_tracks(&self.selection);
        let any_audio_track = selected_tracks.iter().any(|k| k.kind == TrackKind::Audio);
        let mut start = None::<Time>;
        let audio_tracks = project
            .audio_tracks
            .iter()
            .enumerate()
            .map(|(track_index, track)| {
                let mut track = track.clone();
                let track_selected = any_audio_track
                    && selected_tracks
                        .iter()
                        .any(|k| k.kind == TrackKind::Audio && k.track_index == track_index);
                track.items = track
                    .items
                    .iter()
                    .enumerate()
                    .filter_map(|(item_index, item)| {
                        let include = if any_audio_track {
                            track_selected
                        } else {
                            selected_items.contains(&ItemKey {
                                kind: TrackKind::Audio,
                                track_index,
                                item_index,
                            })
                        };
                        include.then(|| {
                            start = Some(start.map_or(item.start, |v| v.min(item.start)));
                            item.clone()
                        })
                    })
                    .collect();
                track
            })
            .collect();
        let mut selected = SelectedAudioProject {
            project: Project {
                format_version: project.format_version,
                name: project.name.clone(),
                tags: project.tags.clone(),
                fps: project.fps,
                canvas_size: project.canvas_size,
                audio_tracks,
                folded_sequences: project.folded_sequences.clone(),
                ..Default::default()
            },
            start: start?,
        };
        selected.project.prune_folded_sequences();
        Some(selected)
    }
}
