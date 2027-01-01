use super::*;
use crate::project::{
    Asset, AssetOrigin, LiveInput, ProjectItem, RecordedFrame, TrackAddress, VideoItem,
};
use crate::recording::ensure_duration;
use shrimply_video_recording::{
    FinishedVideoRecording, LiveScreenSession, LiveSessionEvent, LiveVideoConfig, live_preview,
};
use std::task::Poll;

enum Phase {
    Picking,
    Starting,
    Recording,
    Finishing,
}

pub(super) struct ScreenRecording {
    pub(super) track: TrackAddress,
    start: Time,
    end: Option<Time>,
    session: LiveScreenSession,
    phase: Phase,
}

fn space(project: &Project, track: &TrackAddress, start: Time) -> Result<Option<Time>, String> {
    let track = project
        .track(track)
        .ok_or("Recording track no longer exists")?;
    let (occupied, next) =
        shrimply_timeline_edit::track_span(track.items().map(|item| item.times()), start);
    if occupied {
        return Err("Choose an empty space on the video track to record".into());
    }
    Ok(next)
}

impl Scene {
    pub(super) fn toggle_screen_recording(
        &mut self,
        key: TrackKey,
        position: Time,
    ) -> Result<(), String> {
        if let Some(recording) = &mut self.screen_recording {
            if matches!(recording.phase, Phase::Picking) {
                self.screen_recording = None;
            } else {
                recording.stop(&self.player);
            }
            return Ok(());
        }
        let project = self.project.borrow();
        let track = selection_state::track_address(&project, key)
            .ok_or("Recording track no longer exists")?;
        let start = position.snapped(project.frame_step());
        let end = space(&project, &track, start)?;
        // Before insertion the track owns the preview. No temporary clip goes into history.
        let config = LiveVideoConfig::from_features(
            track.track_id(),
            project.fps,
            &Default::default(),
            true,
        );
        drop(project);
        let session = LiveScreenSession::start(config)?;
        live_preview::begin(track.track_id(), start, end);
        playback_state::set_playing(&self.player, false);
        self.screen_recording = Some(ScreenRecording {
            track,
            start,
            end,
            session,
            phase: Phase::Picking,
        });
        Ok(())
    }

    pub(super) fn poll_screen_recording(&mut self) -> bool {
        let Some(recording) = &mut self.screen_recording else {
            return false;
        };
        let fps = self.project.borrow().fps;
        let Poll::Ready(result) = recording.poll(&self.player, fps) else {
            return false;
        };
        let recording = self.screen_recording.take().expect("completed recording");
        playback_state::set_playing(&self.player, false);
        let error = match result {
            Ok(Some(media)) => {
                // A concurrent edit can remove the track or fill the gap while the picker is open.
                let result = recording.commit(self, &media);
                let error = result
                    .err()
                    .map(|error| format!("{error}. Recording saved to {}", media.path().display()));
                media.keep();
                error
            }
            Ok(None) => None,
            Err(error) => Some(error),
        };
        let duration = self.project.borrow().duration();
        playback_state::set_duration(&self.player, duration);
        if let Some(error) = error {
            self.pending_errors.push_back(error);
        }
        true
    }
}

impl ScreenRecording {
    fn stop(&mut self, player: &SharedPlaybackState) {
        if matches!(self.phase, Phase::Starting | Phase::Recording) {
            self.phase = Phase::Finishing;
            playback_state::set_playing(player, false);
            self.session.stop_recording();
        }
    }

    fn poll(
        &mut self,
        player: &SharedPlaybackState,
        fps: Fraction,
    ) -> Poll<Result<Option<FinishedVideoRecording>, String>> {
        loop {
            match self.session.try_event() {
                Ok(LiveSessionEvent::Ready { .. }) if matches!(self.phase, Phase::Picking) => {
                    self.session.begin_recording(fps);
                    self.phase = Phase::Starting;
                }
                Ok(LiveSessionEvent::RecordingStarted) if matches!(self.phase, Phase::Starting) => {
                    self.phase = Phase::Recording;
                    ensure_duration(player, self.start);
                    playback_state::seek_time(player, self.start);
                    playback_state::set_playing(player, true);
                }
                Ok(LiveSessionEvent::Cancelled) => return Poll::Ready(Ok(None)),
                Ok(LiveSessionEvent::Recorded(result)) => {
                    return Poll::Ready(result.map(Some));
                }
                Ok(LiveSessionEvent::Error(error)) => return Poll::Ready(Err(error)),
                #[cfg(target_os = "macos")]
                Ok(LiveSessionEvent::PermissionDenied(error)) => return Poll::Ready(Err(error)),
                Ok(_) => (),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Poll::Ready(Err("Screen capture disconnected".into()));
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if matches!(self.phase, Phase::Recording) {
            let state = playback_state::snapshot(player);
            if !state.playing
                || state.position < self.start
                || self.end.is_some_and(|end| state.position >= end)
            {
                self.stop(player);
            } else {
                ensure_duration(player, state.position);
            }
        }
        Poll::Pending
    }

    fn commit(&self, scene: &Scene, media: &FinishedVideoRecording) -> Result<(), String> {
        let mut project = scene.project.borrow().clone();
        let mut end = self
            .start
            .saturating_add(media.duration)
            .snapped(project.frame_step());
        if let Some(next) = space(&project, &self.track, self.start)? {
            end = end.min(next);
        }
        if end <= self.start {
            return Err("The recording is shorter than one project frame".into());
        }
        let mut item =
            VideoItem::live_video_item(project.canvas_size, self.start, end, LiveInput::screen());
        item.file =
            project.register_asset_with_origin(Asset::new(media.path()), AssetOrigin::Recording)?;
        item.source_duration = media.duration;
        item.alpha_mask_video = media.alpha_track_id;
        item.live_item_mut().expect("live video").recorded_frame = Some(RecordedFrame {
            size: [media.width, media.height],
            rotation_degrees: media.rotation_degrees,
        });
        let address = project
            .insert_item(&self.track, ProjectItem::Video(Box::new(item)))
            .ok_or("Recording track no longer exists")?;
        shrimply_project_service::live::bind_new_clip(&mut project, &address);
        project
            .video_item_mut(&address)
            .expect("inserted video")
            .mark_live_recorded(Default::default(), &[]);
        scene.commit_project_edit(
            project,
            "record-video",
            ProjectChange {
                video: true,
                asset_contents: true,
                inspector: true,
                ..Default::default()
            },
        )?;
        selection_state::select_item_address(&scene.selection, &scene.project.borrow(), address);
        Ok(())
    }
}

impl Drop for ScreenRecording {
    fn drop(&mut self) {
        live_preview::clear(self.track.track_id());
    }
}
