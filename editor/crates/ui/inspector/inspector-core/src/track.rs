use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_project_document::project::{ItemKind, Project, TrackAddress};
use shrimply_timeline_edit::edit;

use crate::{InspectorController, InspectorDetail};

pub(crate) fn title(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Video => "Video Track",
        ItemKind::Comment => "Comment Track",
        ItemKind::Caption => "Caption Track",
        ItemKind::Audio => "Audio Track",
    }
}

pub(crate) fn details(project: &Project, address: &TrackAddress) -> Vec<InspectorDetail> {
    let Some(track) = project.track(address) else {
        return Vec::new();
    };
    let ordinal = match address {
        TrackAddress::Comment { track_id } => project
            .comment_tracks
            .iter()
            .position(|t| t.id == *track_id),
        TrackAddress::Caption { track_id } => project
            .caption_tracks
            .iter()
            .position(|t| t.id == *track_id),
        TrackAddress::Video {
            sequence_path,
            track_id,
        } => project
            .video_tracks_for_path(sequence_path)
            .and_then(|tracks| tracks.iter().position(|t| t.id == *track_id)),
        TrackAddress::Audio {
            sequence_path,
            track_id,
        } => project
            .audio_tracks_for_path(sequence_path)
            .and_then(|tracks| tracks.iter().position(|t| t.id == *track_id)),
    };
    let Some(ordinal) = ordinal else {
        return Vec::new();
    };
    vec![
        InspectorDetail {
            label: "Type",
            value: title(address.kind()).to_string(),
        },
        InspectorDetail {
            label: "Track",
            value: (ordinal + 1).to_string(),
        },
        InspectorDetail {
            label: "Items",
            value: track.items().count().to_string(),
        },
    ]
}

impl InspectorController {
    pub fn set_track_enabled(&self, address: &TrackAddress, next: bool) -> Result<(), String> {
        let kind = address.kind();
        let mut project = self.project.borrow_mut();
        if edit::set_track_enabled(&mut project, address, next) != Some(true) {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, "toggle-track-enabled");
        let duration = project.duration();
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                duration: Some(duration),
                audio: kind == ItemKind::Audio,
                audio_beats: kind == ItemKind::Audio,
                audio_waveforms: kind == ItemKind::Audio,
                video: kind == ItemKind::Video,
                captions: kind == ItemKind::Caption,
                inspector: true,
                ..ProjectChange::default()
            },
        );
        Ok(())
    }

    pub fn set_caption_track_language(
        &self,
        address: &TrackAddress,
        language: Option<&str>,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        if project.track(address).is_none()
            || !edit::set_caption_track_language(&mut project, address, language)?
        {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, "set-caption-track-language");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                captions: true,
                inspector: true,
                ..ProjectChange::default()
            },
        );
        Ok(())
    }
}
