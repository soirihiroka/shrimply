use crate::{
    TrackKey,
    draw_state::{LiveRecordingDraw, LiveVideoRecordingDraw},
    items::{self, ItemKey, TrackKind},
    metrics::RECORDING_DURATION_HEADROOM_SECONDS,
    project::{self, Asset, AssetOrigin, AudioItem, Project, Time, Transform, VideoSampleMethod},
    scene::Scene,
};
use shrimply_audio_engine::recording::{LiveMicConfig, LiveMicSession};
use shrimply_player_core::{self as player_state, ProjectChange, SharedPlayerState};
use shrimply_property_model::timeline_value::TimelineValue;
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
        player: &SharedPlayerState,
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
        player_state::seek_time(player, start);
        player_state::set_playing(player, true);
        Ok(Self {
            key,
            start,
            recording,
        })
    }

    pub fn finish(
        self,
        project: &RefCell<Project>,
        player: &SharedPlayerState,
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
        player_state::refresh_project(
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

    pub fn maintain_duration(&self, player: &SharedPlayerState) {
        ensure_duration(player, player_state::snapshot(player).position);
    }

    pub fn draw(&self, waveform_chunks_per_second: u32) -> Option<LiveRecordingDraw> {
        let snapshot = self.recording.recorded_snapshot();
        const CHANNELS: usize = 2;
        let frames = snapshot.samples.len() / CHANNELS;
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

fn ensure_duration(player: &SharedPlayerState, position: Time) {
    let duration = position.saturating_add(Time::from_seconds(RECORDING_DURATION_HEADROOM_SECONDS));
    if duration > player_state::snapshot(player).duration {
        player_state::set_duration(player, duration);
    }
}

fn video_track_index(project: &Project, track_id: uuid::Uuid) -> Option<usize> {
    project
        .video_tracks
        .iter()
        .position(|track| track.id == track_id)
}

fn contains_time(track: &project::VideoTrack, time: Time) -> bool {
    track
        .items
        .iter()
        .any(|item| item.start <= time && time < item.end)
}

#[derive(Debug)]
pub enum VideoRecordingCommand {
    Start {
        fps: crate::Fraction,
        source: Option<String>,
    },
    Stop,
}

pub use shrimply_video_recording::{FinishedVideoRecording, VideoRecordingEvent};

pub(crate) struct ActiveVideoRecording {
    track_id: uuid::Uuid,
    start: Time,
    stop_at: Option<Time>,
    ready: bool,
    stopping: bool,
}

impl Drop for ActiveVideoRecording {
    fn drop(&mut self) {
        shrimply_video_recording::live_preview::clear();
    }
}

impl Scene {
    pub fn video_recording_clock_active(&self) -> bool {
        self.active_video_recording
            .as_ref()
            .is_some_and(|active| active.ready && !active.stopping)
    }

    pub fn toggle_video_recording(&mut self, key: TrackKey) -> Result<(), String> {
        self.toggle_video_recording_at(key, player_state::current_time(&self.player))
    }

    pub fn toggle_video_recording_at(
        &mut self,
        key: TrackKey,
        position: Time,
    ) -> Result<(), String> {
        if !self.recording_available.1 {
            return Err("Video recording is unavailable".into());
        }
        if key.kind != TrackKind::Video {
            return Err("Video recording requires a video track".into());
        }
        if self.active_video_recording.is_some() {
            self.stop_video_recording();
            return Ok(());
        }
        let (track_id, start, stop_at, fps) = {
            let project = self.project.borrow();
            let start = position.snapped(project.frame_step());
            let track = project
                .video_tracks
                .get(key.track_index)
                .ok_or("Video track no longer exists")?;
            if contains_time(track, start) {
                return Err("The playhead is inside an existing item on this video track".into());
            }
            let stop_at = track
                .items
                .iter()
                .find(|item| item.start > start)
                .map(|item| item.start);
            (track.id, start, stop_at, project.fps)
        };
        player_state::set_playing(&self.player, false);
        shrimply_video_recording::live_preview::begin(track_id, start, stop_at);
        self.active_video_recording = Some(ActiveVideoRecording {
            track_id,
            start,
            stop_at,
            ready: false,
            stopping: false,
        });
        self.video_recording_commands
            .push_back(VideoRecordingCommand::Start {
                fps,
                source: self.video_source.clone(),
            });
        Ok(())
    }

    pub fn take_video_recording_command(&mut self) -> Option<VideoRecordingCommand> {
        self.video_recording_commands.pop_front()
    }

    pub fn handle_video_recording_event(
        &mut self,
        event: VideoRecordingEvent,
    ) -> Result<(), String> {
        match event {
            VideoRecordingEvent::Ready { width, height } => {
                if width == 0 || height == 0 {
                    self.stop_video_recording();
                    return Err("Video capture returned an empty frame size".into());
                }
                let Some(active) = self.active_video_recording.as_ref() else {
                    return Err("Video capture became ready after it was cancelled".into());
                };
                if active.stopping {
                    return Ok(());
                }
                let (track_id, start) = (active.track_id, active.start);
                let occupied = {
                    let project = self.project.borrow();
                    video_track_index(&project, track_id)
                        .is_none_or(|index| contains_time(&project.video_tracks[index], start))
                };
                if occupied {
                    self.stop_video_recording();
                    return Err(
                        "The recording position became occupied before capture started".into(),
                    );
                }
                self.active_video_recording
                    .as_mut()
                    .expect("active video recording exists")
                    .ready = true;
                ensure_duration(&self.player, start);
                player_state::set_playing(&self.player, true);
                Ok(())
            }
            VideoRecordingEvent::Cancelled => {
                if self
                    .active_video_recording
                    .take()
                    .is_some_and(|active| active.ready)
                {
                    player_state::set_playing(&self.player, false);
                }
                Ok(())
            }
            VideoRecordingEvent::Finished(result) => {
                let Some(active) = self.active_video_recording.take() else {
                    return Ok(());
                };
                if active.ready {
                    player_state::set_playing(&self.player, false);
                }
                self.finish_video_recording(active, result?)
            }
        }
    }

    pub fn maintain_video_recording(&mut self) -> bool {
        let Some(active) = self.active_video_recording.as_ref() else {
            return false;
        };
        if !active.ready || active.stopping {
            return false;
        }
        let snapshot = player_state::snapshot(&self.player);
        let track_exists = video_track_index(&self.project.borrow(), active.track_id).is_some();
        if !track_exists
            || !snapshot.playing
            || active
                .stop_at
                .is_some_and(|stop_at| snapshot.position >= stop_at)
        {
            self.stop_video_recording();
            return true;
        }
        ensure_duration(&self.player, snapshot.position);
        true
    }

    pub(crate) fn stop_video_recording_before_backward_seek(&mut self, position: Time) {
        if self.active_video_recording.is_some()
            && position < player_state::snapshot(&self.player).position
        {
            self.stop_video_recording();
        }
    }

    pub(crate) fn video_recording_draw(
        &self,
    ) -> (Option<TrackKey>, Option<LiveVideoRecordingDraw>) {
        let Some(active) = self.active_video_recording.as_ref() else {
            return (None, None);
        };
        let Some(track_index) = video_track_index(&self.project.borrow(), active.track_id) else {
            return (None, None);
        };
        let key = TrackKey {
            kind: TrackKind::Video,
            track_index,
        };
        let current = player_state::current_time(&self.player);
        let end = active
            .stop_at
            .map_or(current, |stop_at| current.min(stop_at));
        (
            Some(key),
            (active.ready && end > active.start).then_some(LiveVideoRecordingDraw {
                key,
                start: active.start,
                end,
            }),
        )
    }

    pub(crate) fn stop_video_recording(&mut self) {
        let Some(active) = self.active_video_recording.as_mut() else {
            return;
        };
        if active.stopping {
            return;
        }
        active.stopping = true;
        if active.ready {
            player_state::set_playing(&self.player, false);
        }
        self.video_recording_commands
            .push_back(VideoRecordingCommand::Stop);
    }

    fn finish_video_recording(
        &mut self,
        active: ActiveVideoRecording,
        finished: FinishedVideoRecording,
    ) -> Result<(), String> {
        if !active.ready || finished.duration <= Time::ZERO {
            return Ok(());
        }
        let mut candidate = self.project.borrow().clone();
        let track_index =
            video_track_index(&candidate, active.track_id).ok_or("Video track no longer exists")?;
        let recorded_end = active
            .start
            .saturating_add(finished.duration)
            .snapped(candidate.frame_step());
        let end = active
            .stop_at
            .map_or(recorded_end, |stop_at| recorded_end.min(stop_at));
        if end <= active.start {
            return Err("The recording has no free space on the video track".into());
        }
        if crate::timeline_search::collides(
            &candidate.video_tracks[track_index].items,
            active.start,
            end,
        ) {
            return Err("The recording position overlaps another video item".into());
        }
        let mut transform =
            Transform::natural_size(candidate.canvas_size, finished.width, finished.height);
        if finished.rotation_degrees != 0 {
            transform.rotation_degrees = TimelineValue::new_const(finished.rotation_degrees as f32);
        }
        let asset = candidate
            .register_asset_with_origin(Asset::new(finished.path()), AssetOrigin::Recording)?;
        let mut item = crate::import_placement::default_video_item(
            active.start,
            end,
            finished.duration,
            finished.width,
            finished.height,
            transform,
            asset,
        );
        item.sample_method = TimelineValue::new_const(VideoSampleMethod::Xbrz);
        item.alpha_mask_video = finished.alpha_track_id;
        let item_index = items::insert_sorted(&mut candidate.video_tracks[track_index].items, item);
        drop(active);
        let key = ItemKey {
            kind: TrackKind::Video,
            track_index,
            item_index,
        };
        self.commit_project_edit(
            candidate,
            "record-video",
            ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        )?;
        finished.keep();
        crate::scene::pointer::set_timeline_selection(
            &self.project.borrow(),
            &self.selection,
            vec![key],
            Some(key),
        );
        Ok(())
    }
}
