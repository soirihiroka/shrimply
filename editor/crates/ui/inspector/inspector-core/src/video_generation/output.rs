use std::path::PathBuf;

use super::*;
use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{
    AudioItem, AudioSource, ItemAddress, ItemKind, ProjectItem, RepeatStrategy, Time, TrackAddress,
    TrackMut, TrackRef, Transform, VideoItemContent, default_playback_speed,
};
use shrimply_video_generation::GenerationResult;

pub(super) struct Generated {
    path: Option<PathBuf>,
    pub metadata: GenerationResult,
}

impl Generated {
    pub(super) fn new(path: PathBuf, metadata: GenerationResult) -> Self {
        Self {
            path: Some(path),
            metadata,
        }
    }
    pub fn path(&self) -> &Path {
        self.path.as_deref().expect("unclaimed generated video")
    }
    pub fn keep(mut self) {
        self.path.take();
    }
}

impl Drop for Generated {
    fn drop(&mut self) {
        if let Some(path) = &self.path
            && let Err(error) = std::fs::remove_file(path)
        {
            tracing::error!(%error, "Could not remove unclaimed generated video");
        }
    }
}

impl InspectorController {
    pub(super) fn apply_generated_video(
        &self,
        target: &InspectorTarget,
        settings: &VideoGenerationSettings,
        generated: Generated,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target else {
            return Err("Video-generation item is no longer available".into());
        };
        let mut candidate = self.project.borrow().clone();
        let item = candidate
            .video_item(address)
            .filter(|item| item.video_generation.as_deref() == Some(settings))
            .ok_or("Video-generation settings changed while generating")?;
        let result = generated.metadata;
        if !panko_core::fraction_is_finite(result.duration)
            || result.duration <= panko_core::FRACTION_ZERO
            || result.video_streams != 1
            || result.audio_streams > 1
            || result.width == 0
            || result.height == 0
        {
            return Err("Video generation produced invalid media metadata".into());
        }
        let source_duration = Time {
            seconds: result.duration,
        };
        let (start, item_id, previous_group) = (item.start, item.id, item.group_id);
        let previous_file = item.file.path().to_owned();
        let had_output = !previous_file.as_os_str().is_empty();
        let next_video_start = match candidate.track(&address.track()) {
            Some(TrackRef::Video(track)) => track
                .items
                .iter()
                .filter_map(|i| (i.id != item_id && i.start > start).then_some(i.start))
                .min(),
            _ => None,
        };
        let scope = candidate
            .track_scope(&address.track())
            .ok_or("Video-generation sequence is no longer available")?;
        let tracks = candidate
            .audio_tracks_for_scope(&scope)
            .ok_or("Video-generation audio sequence is no longer available")?;
        let paired = previous_group.and_then(|group| {
            tracks.iter().find_map(|track| {
                track.items.iter().find_map(|i| {
                    (had_output
                        && i.group_id == Some(group)
                        && matches!(i.source, AudioSource::Media)
                        && i.file.path() == previous_file)
                        .then_some((track.id, i.id))
                })
            })
        });
        let audio_changed = result.audio_streams > 0 || paired.is_some();
        let audio_path = audio_changed
            .then(|| {
                candidate
                    .sequence_path_for_scope(ItemKind::Audio, &scope)
                    .ok_or("Video-generation sequence has no audio presenter")
            })
            .transpose()?;
        let audio_track = paired
            .map(|(t, _)| t)
            .into_iter()
            .chain(tracks.iter().map(|t| t.id))
            .find(|&track_id| {
                tracks.iter().find(|t| t.id == track_id).is_some_and(|t| {
                    t.items.iter().all(|i| {
                        paired.is_some_and(|(_, id)| i.id == id)
                            || i.end <= start
                            || i.start > start
                    })
                })
            });
        let next_audio_start = audio_track
            .and_then(|id| tracks.iter().find(|t| t.id == id))
            .and_then(|t| {
                t.items
                    .iter()
                    .filter_map(|i| {
                        (paired.is_none_or(|(_, id)| i.id != id) && i.start > start)
                            .then_some(i.start)
                    })
                    .min()
            });
        let mut end = start
            .saturating_add(source_duration)
            .snapped(candidate.frame_step());
        if let Some(next) = next_video_start {
            end = end.min(next);
        }
        if result.audio_streams > 0
            && let Some(next) = next_audio_start
        {
            end = end.min(next);
        }
        if end <= start {
            return Err("Generated video has no usable timeline duration".into());
        }
        let group =
            previous_group.unwrap_or_else(|| shrimply_timeline_edit::next_group_id(&candidate));
        let previous_audio = paired.and_then(|(track_id, id)| {
            let addr = TrackAddress::Audio {
                sequence_path: audio_path.as_ref().expect("paired audio presenter").clone(),
                track_id,
            };
            match candidate.track_mut(&addr) {
                Some(TrackMut::Audio(t)) => t
                    .items
                    .iter()
                    .position(|i| i.id == id)
                    .map(|idx| t.items.remove(idx)),
                _ => None,
            }
        });
        if result.audio_streams > 0 {
            let audio_path = audio_path.as_ref().expect("generated audio presenter");
            let mut audio = previous_audio
                .unwrap_or_else(|| AudioItem::builder(start, end).group_id(Some(group)).build());
            audio.start = start;
            audio.group_id = Some(group);
            apply_generated_audio_media(&mut audio, end, source_duration, generated.path());
            let inserted = if let Some(track_id) = audio_track {
                candidate.insert_item(
                    &TrackAddress::Audio {
                        sequence_path: audio_path.clone(),
                        track_id,
                    },
                    ProjectItem::Audio(Box::new(audio)),
                )
            } else {
                candidate.insert_item_on_new_track(audio_path, ProjectItem::Audio(Box::new(audio)))
            };
            if inserted.is_none() {
                return Err("Could not insert generated audio into its sequence".into());
            }
        }
        let transform = Transform::natural_size(candidate.canvas_size, result.width, result.height);
        let item = candidate
            .video_item_mut(address)
            .expect("validated generated video item");
        item.end = end;
        item.time_offset = Time::ZERO;
        item.source_duration = source_duration;
        item.playback_speed
            .set_const(shrimply_property_model::timeline_value::TimelineFraction(
                default_playback_speed(),
            ));
        item.playback_fps = result.frame_rate;
        item.repeat_strategy = RepeatStrategy::Hold;
        if !had_output {
            item.transform = transform.clone();
            item.default_transform = Some(transform);
        }
        item.source_width = result.width;
        item.source_height = result.height;
        item.group_id = Some(group);
        item.content = VideoItemContent::Media;
        item.track_id = 0;
        item.file = generated.path().into();
        shrimply_project_document::project::commit_edit_checked(&candidate, "generate-video")?;
        generated.keep();
        let duration = candidate.duration();
        *self.project.borrow_mut() = candidate;
        self.refresh(ProjectChange {
            duration: Some(duration),
            video: true,
            audio: audio_changed,
            audio_beats: audio_changed,
            audio_waveforms: audio_changed,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }

    pub(super) fn apply_generated_audio(
        &self,
        target: &InspectorTarget,
        settings: &VideoGenerationSettings,
        generated: Generated,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target else {
            return Err("Audio-generation item is no longer available".into());
        };
        let mut candidate = self.project.borrow().clone();
        let item = candidate
            .audio_item(address)
            .filter(|item| item.audio_generation.as_deref() == Some(settings))
            .ok_or("Audio-generation settings changed while generating")?;
        let result = generated.metadata;
        if !panko_core::fraction_is_finite(result.duration)
            || result.duration <= panko_core::FRACTION_ZERO
            || result.audio_streams == 0
        {
            return Err("Audio generation produced invalid media metadata".into());
        }
        let source_duration = Time {
            seconds: result.duration,
        };
        let (start, item_id) = (item.start, item.id);
        let next_audio_start = match candidate.track(&address.track()) {
            Some(TrackRef::Audio(track)) => track
                .items
                .iter()
                .filter_map(|i| (i.id != item_id && i.start > start).then_some(i.start))
                .min(),
            _ => None,
        };
        let mut end = start
            .saturating_add(source_duration)
            .snapped(candidate.frame_step());
        if let Some(next) = next_audio_start {
            end = end.min(next);
        }
        if end <= start {
            return Err("Generated audio has no usable timeline duration".into());
        }
        let item = candidate
            .audio_item_mut(address)
            .expect("validated generated audio item");
        apply_generated_audio_media(item, end, source_duration, generated.path());
        shrimply_project_document::project::commit_edit_checked(&candidate, "generate-audio")?;
        generated.keep();
        let duration = candidate.duration();
        *self.project.borrow_mut() = candidate;
        self.refresh(ProjectChange {
            duration: Some(duration),
            audio: true,
            audio_beats: true,
            audio_waveforms: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }
}

fn apply_generated_audio_media(
    item: &mut AudioItem,
    end: Time,
    source_duration: Time,
    path: &std::path::Path,
) {
    item.end = end;
    item.time_offset = Time::ZERO;
    item.source_duration = source_duration;
    item.playback_speed
        .set_const(shrimply_property_model::timeline_value::TimelineFraction(
            default_playback_speed(),
        ));
    item.repeat_strategy = RepeatStrategy::Hold;
    item.source = AudioSource::Media;
    item.track_id = 0;
    item.file = path.into();
}
