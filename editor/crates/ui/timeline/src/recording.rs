use crate::{
    TrackKey,
    draw_state::LiveRecordingDraw,
    items,
    metrics::RECORDING_DURATION_HEADROOM_SECONDS,
    project::{self, Asset, AssetOrigin, AudioItem, Project, Time},
};
use shrimply_audio_engine::recording::{LiveMicConfig, LiveMicSession};
use shrimply_playback::{self as playback_state, ProjectChange, SharedPlaybackState};
use std::cell::RefCell;

pub struct AudioRecording {
    pub key: TrackKey,
    pub start: Time,
    recording: LiveMicSession,
}

impl AudioRecording {
    pub fn start_at(
        key: TrackKey,
        project: &Project,
        player: &SharedPlaybackState,
        position: Time,
        source: Option<&str>,
    ) -> Result<Self, String> {
        if project.audio_tracks.get(key.track_index).is_none() {
            return Err("Audio track no longer exists".into());
        }
        let start = position.snapped(project.frame_step());
        let recording =
            LiveMicSession::start(uuid::Uuid::new_v4(), source, &LiveMicConfig::default())?;
        recording.begin_recording();
        ensure_duration(player, start);
        playback_state::seek_time(player, start);
        playback_state::set_playing(player, true);
        Ok(Self {
            key,
            start,
            recording,
        })
    }

    pub fn finish(
        self,
        project: &RefCell<Project>,
        player: &SharedPlaybackState,
    ) -> Result<(), String> {
        let finished = self.recording.finish_recording()?;
        let recording = shrimply_media_import::OwnedFile::new(finished.path);
        if finished.duration <= Time::ZERO {
            return Ok(());
        }
        let mut candidate = project.borrow().clone();
        let end = self
            .start
            .saturating_add(finished.duration)
            .snapped(candidate.frame_step());
        if end <= self.start {
            return Err("The recording is shorter than one project frame".into());
        }
        if self.key.track_index >= candidate.audio_tracks.len() {
            return Err("Audio track no longer exists".into());
        }
        let asset = candidate
            .register_asset_with_origin(Asset::new(recording.path()), AssetOrigin::Recording)?;
        let track = &mut candidate.audio_tracks[self.key.track_index];
        let item = AudioItem::builder(self.start, end)
            .source_duration(finished.duration)
            .file(asset)
            .build();
        items::overwrite_items(&mut track.items, self.start, end);
        items::insert_sorted(&mut track.items, item);
        project::commit_edit_checked(&candidate, "record-audio")?;
        let duration = candidate.duration();
        project.replace(candidate);
        recording.keep();
        playback_state::refresh_project(
            player,
            ProjectChange {
                duration: Some(duration),
                audio: true,
                audio_waveforms: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    pub fn maintain_duration(&self, player: &SharedPlaybackState) {
        ensure_duration(player, playback_state::snapshot(player).position);
    }

    pub fn draw(&self, waveform_chunks_per_second: u32) -> Option<LiveRecordingDraw> {
        let snapshot = self.recording.recorded_snapshot();
        let frames = snapshot.samples.len() / 2;
        if frames == 0 {
            return None;
        }
        let duration = Time::from_fraction(
            i64::try_from(frames).ok()?,
            i64::from(snapshot.sample_rate.max(1)),
        );
        Some(LiveRecordingDraw {
            key: self.key,
            item: AudioItem::builder(self.start, self.start.saturating_add(duration))
                .source_duration(duration)
                .file(std::path::PathBuf::from("live-recording.opus"))
                .build(),
            waveform: shrimply_audio_engine::waveform::from_stereo_samples(
                &snapshot.samples,
                snapshot.sample_rate,
                waveform_chunks_per_second,
            ),
        })
    }
}

pub(crate) fn ensure_duration(player: &SharedPlaybackState, position: Time) {
    let duration = position.saturating_add(Time::from_seconds(RECORDING_DURATION_HEADROOM_SECONDS));
    if duration > playback_state::snapshot(player).duration {
        playback_state::set_duration(player, duration);
    }
}
