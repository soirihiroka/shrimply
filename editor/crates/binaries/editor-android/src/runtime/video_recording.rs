//! Translate native screen-capture lifecycle to the shared timeline recording owner.
use super::Runtime;
use panko_core::{Fraction, Time, fraction_denominator, fraction_numerator};
use serde_json::{Value, json};
use shrimply_timeline_nori::recording::{
    FinishedVideoRecording, VideoRecordingCommand, VideoRecordingEvent,
};
use std::path::PathBuf;

const SCREEN_RECORDING_BITRATE: u32 = 20_000_000;
const SCREEN_RECORDING_KEYFRAME_SECONDS: u32 = 1;
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

pub(super) struct Recording {
    id: uuid::Uuid,
    path: PathBuf,
    fps: Fraction,
    camera_id: Option<String>,
    stopping: bool,
    discard: bool,
    #[cfg(target_os = "android")]
    live_item: Option<uuid::Uuid>,
    #[cfg(target_os = "android")]
    recorded_telemetry: shrimply_project_types::RecordedFeatureTelemetry,
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("Could not remove incomplete screen recording: {error}");
        }
    }
}

impl Runtime {
    pub fn request_recording(
        &mut self,
        request: shrimply_timeline_nori::scene::TrackRecordingRequest,
    ) -> Result<(), String> {
        let key = request.key;
        let operation = match key.kind {
            shrimply_timeline_edit::TrackKind::Audio => "show_audio_record",
            shrimply_timeline_edit::TrackKind::Video => "record_video",
            _ => return Err("This track cannot record media".into()),
        };
        let track_id = self
            .backend
            .project()
            .and_then(|project| {
                shrimply_timeline_edit::selection_state::track_address(&project, key)
            })
            .ok_or("The recording track no longer exists")?
            .track_id()
            .to_string();
        self.request(&json!({"op":operation,"project_path":self.backend.path(),
            "kind":key.kind.label().to_ascii_lowercase(),"track":key.track_index,
            "track_id":track_id,"position":request.position}))?;
        Ok(())
    }

    pub fn live_recording_active(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.live_capture
                .as_ref()
                .is_some_and(|capture| capture.is_recording())
        }
        #[cfg(not(target_os = "android"))]
        false
    }

    pub(super) fn request_live_microphone(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.live_capture.as_ref().is_some_and(|capture| {
                capture.microphone_permission()
                    == shrimply_editing_runtime::live_recording::MicrophonePermission::Requested
            })
        }
        #[cfg(not(target_os = "android"))]
        false
    }

    #[cfg(target_os = "android")]
    pub fn poll_live_recording(&mut self) -> bool {
        use shrimply_editor_state::live_state;
        let (Some(project), Some(capture)) =
            (self.backend.shared_project(), &mut self.live_capture)
        else {
            return std::mem::take(&mut self.streaming_video);
        };
        let before = shrimply_player_core::snapshot(&self.player);
        let was_recording = capture.is_recording();
        let old_microphone = capture.microphone_permission();
        let microphone_in_use = capture.microphone_in_use();
        capture.set_quick_video_active(
            self.video_recording
                .as_ref()
                .is_some_and(|recording| recording.live_item.is_none() || recording.stopping),
        );
        capture.poll(&project, &self.player, &self.backend.selection);
        let streaming = capture.is_streaming_video();
        let mut changed = old_microphone != capture.microphone_permission()
            || microphone_in_use != capture.microphone_in_use()
            || was_recording != capture.is_recording()
            || before != shrimply_player_core::snapshot(&self.player)
            || self.streaming_video != streaming;
        self.streaming_video = streaming;
        if let Some(error) = live_state::take_recording_error().or_else(live_state::take_last_error)
        {
            self.error = Some(error);
            changed = true;
        }
        let job = capture.android_capture();
        if let Some(recording) = &mut self.video_recording {
            if recording.live_item.is_some() {
                if let Some(job) = job.filter(|job| job.id == recording.id) {
                    if !recording.stopping && job.stopping.get() {
                        recording.stopping = true;
                        changed = true;
                    }
                } else if !recording.stopping {
                    recording.stopping = true;
                    recording.discard = true;
                    changed = true;
                }
            }
        } else if let Some(job) = job {
            let id = job.id;
            match shrimply_path_core::recording_directory() {
                Ok(directory) => {
                    self.video_recording = Some(Recording {
                        path: directory.join(format!(".incoming-{id}")),
                        id,
                        fps: job.config.fps,
                        camera_id: job.camera_id.clone(),
                        stopping: false,
                        discard: false,
                        live_item: Some(job.config.item_id),
                        recorded_telemetry: Default::default(),
                    })
                }
                Err(error) => capture.deliver_android_capture(
                    job.id,
                    shrimply_video_recording::LiveSessionEvent::Error(error),
                ),
            }
            changed = true;
        }
        changed
    }

    pub fn poll_video_recording(&mut self) -> Result<bool, String> {
        let mut changed = false;
        while let Some(command) = self
            .timeline
            .as_mut()
            .and_then(|scene| scene.take_video_recording_command())
        {
            changed = true;
            match command {
                VideoRecordingCommand::Start { fps, source } => {
                    #[cfg(target_os = "android")]
                    let preview_active = self.video_recording.as_ref().is_some_and(|recording| {
                        self.live_capture
                            .as_ref()
                            .and_then(|capture| capture.android_capture())
                            .is_some_and(|job| job.id == recording.id && job.preview_only)
                    });
                    #[cfg(not(target_os = "android"))]
                    let preview_active = false;
                    if self.video_recording.is_some() && !preview_active {
                        self.timeline
                            .as_mut()
                            .expect("recording scene")
                            .handle_video_recording_event(VideoRecordingEvent::Finished(Err(
                                "A video recording is already active".into(),
                            )))?;
                        continue;
                    }
                    let result = (|| {
                        let directory = shrimply_path_core::recording_directory()?;
                        let id = uuid::Uuid::new_v4();
                        Ok(Recording {
                            path: directory.join(format!(".incoming-{id}")),
                            id,
                            fps,
                            camera_id: source,
                            stopping: false,
                            discard: false,
                            #[cfg(target_os = "android")]
                            live_item: None,
                            #[cfg(target_os = "android")]
                            recorded_telemetry: Default::default(),
                        })
                    })();
                    match result {
                        #[cfg(target_os = "android")]
                        Ok(recording) if preview_active => {
                            self.queued_track_recording = Some(recording);
                            self.discard_active_video_recording();
                            if let Some(capture) = &mut self.live_capture {
                                capture.set_quick_video_active(true);
                            }
                        }
                        Ok(recording) => self.video_recording = Some(recording),
                        Err(error) => self
                            .timeline
                            .as_mut()
                            .expect("recording scene")
                            .handle_video_recording_event(VideoRecordingEvent::Finished(Err(
                                error,
                            )))?,
                    }
                }
                VideoRecordingCommand::Stop => {
                    #[cfg(target_os = "android")]
                    if let Some(pending) = self.queued_track_recording.as_mut() {
                        pending.stopping = true;
                        continue;
                    }
                    if let Some(recording) = &mut self.video_recording {
                        recording.stopping = true;
                    }
                }
            }
        }
        Ok(changed)
    }

    pub(super) fn discard_video_recording(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.queued_track_recording = None;
        }
        self.discard_active_video_recording();
    }

    fn discard_active_video_recording(&mut self) {
        if let Some(recording) = &mut self.video_recording {
            recording.stopping = true;
            recording.discard = true;
        }
    }

    pub fn recording_clock_active(&self) -> bool {
        self.live_recording_active()
            || self.timeline.as_ref().is_some_and(|scene| {
                scene.audio_recording_in_progress() || scene.video_recording_clock_active()
            })
    }

    pub(crate) fn recording_in_progress(&self) -> bool {
        self.live_recording_active()
            || self
                .timeline
                .as_ref()
                .is_some_and(|scene| scene.is_recording())
    }

    pub(super) fn live_microphone_in_use(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.live_capture
                .as_ref()
                .is_some_and(|capture| capture.microphone_in_use())
        }
        #[cfg(not(target_os = "android"))]
        false
    }

    pub(super) fn video_recording_snapshot(&self) -> Value {
        self.video_recording
            .as_ref()
            .map_or(Value::Null, |recording| {
                #[allow(unused_mut)]
                let mut snapshot = json!({
                    "id":recording.id, "path":recording.path, "camera_id":recording.camera_id,
                    "state":if recording.stopping { "stop" } else { "start" },
                    "fps_numerator":fraction_numerator(recording.fps),
                    "fps_denominator":fraction_denominator(recording.fps),
                    "mime":"video/avc", "bitrate":SCREEN_RECORDING_BITRATE,
                    "keyframe_seconds":SCREEN_RECORDING_KEYFRAME_SECONDS,
                    "notification_title":shrimply_i18n::text("Screen Recording"),
                    "notification_text":shrimply_i18n::text("Recording screen or application"),
                    "stop_label":shrimply_i18n::text("Stop"),
                });
                #[cfg(target_os = "android")]
                if let Some(job) = self
                    .live_capture
                    .as_ref()
                    .and_then(|capture| capture.android_capture())
                    .filter(|job| {
                        Some(job.config.item_id) == recording.live_item && job.id == recording.id
                    })
                {
                    snapshot["item_id"] = json!(job.config.item_id);
                    snapshot["preview_only"] = json!(job.preview_only);
                    snapshot["resolution"] = json!(job.config.resolution);
                    snapshot["features"] = json!(*job.features.borrow());
                }
                snapshot
            })
    }

    pub(super) fn video_recording_event(&mut self, request: &Value) -> Result<Value, String> {
        let Some(recording) = self.video_recording.as_ref() else {
            return Ok(json!({}));
        };
        if request["id"]
            .as_str()
            .and_then(|id| uuid::Uuid::parse_str(id).ok())
            != Some(recording.id)
        {
            return Ok(json!({}));
        }
        let event = request["event"]
            .as_str()
            .ok_or("Video recording event is required")?;
        let dimensions = || {
            let dimension = |key: &str| {
                request[key]
                    .as_u64()
                    .and_then(|value| u32::try_from(value).ok())
                    .filter(|value| *value > 0)
                    .ok_or_else(|| format!("Invalid video recording {key}"))
            };
            Ok::<_, String>((dimension("width")?, dimension("height")?))
        };
        #[cfg(target_os = "android")]
        if event == "telemetry" {
            if recording.live_item.is_some()
                && !recording.discard
                && let Some(capture) = &self.live_capture
            {
                let capture_id = recording.id;
                let values: shrimply_project_types::LiveTelemetryMap =
                    serde_json::from_value(request["values"].clone())
                        .map_err(|error| error.to_string())?;
                if let Some(elapsed) = request["elapsed_us"]
                    .as_i64()
                    .filter(|&elapsed| elapsed >= 0)
                {
                    let time = Time::from_fraction(elapsed, MICROSECONDS_PER_SECOND);
                    let recording = self
                        .video_recording
                        .as_mut()
                        .expect("recording telemetry owner");
                    for (id, value) in &values {
                        let samples = recording.recorded_telemetry.entry(id.clone()).or_default();
                        if samples.last().is_none_or(|(_, prior)| prior != value) {
                            samples.push((time, value.clone()));
                        }
                    }
                }
                capture.deliver_android_capture(
                    capture_id,
                    shrimply_video_recording::LiveSessionEvent::Telemetry(values),
                );
            }
            return Ok(json!({}));
        }
        #[cfg(target_os = "android")]
        let live_id = recording.live_item.map(|_| recording.id);
        let event = if event == "ready" {
            if recording.stopping {
                return Ok(json!({}));
            }
            let (width, height) = dimensions()?;
            VideoRecordingEvent::Ready { width, height }
        } else if matches!(event, "finished" | "cancelled" | "failed") {
            let recording = self.video_recording.take().expect("validated recording");
            #[cfg(target_os = "android")]
            if let Some(pending) = self.queued_track_recording.take() {
                if pending.stopping {
                    if let Some(timeline) = self.timeline.as_mut() {
                        timeline.handle_video_recording_event(VideoRecordingEvent::Cancelled)?;
                    }
                } else {
                    self.video_recording = Some(pending);
                }
            }
            if recording.discard || self.timeline.is_none() {
                return Ok(json!({}));
            }
            match event {
                "cancelled" => VideoRecordingEvent::Cancelled,
                "failed" => VideoRecordingEvent::Finished(Err(request["error"]
                    .as_str()
                    .unwrap_or("Video capture failed")
                    .to_owned())),
                _ => VideoRecordingEvent::Finished((|| {
                    let duration = request["duration_us"]
                        .as_i64()
                        .filter(|value| *value > 0)
                        .map(|value| Time::from_fraction(value, MICROSECONDS_PER_SECOND))
                        .ok_or("The video recording has no duration")?;
                    let (width, height) = dimensions()?;
                    let path = recording
                        .path
                        .with_file_name(format!("{}.mp4", recording.id));
                    std::fs::rename(&recording.path, &path).map_err(|error| error.to_string())?;
                    let mut finished =
                        FinishedVideoRecording::new(path, duration, width, height, None);
                    finished.rotation_degrees = match request["rotation"].as_i64() {
                        Some(rotation @ (90 | 180 | 270)) => rotation as i32,
                        _ => 0,
                    };
                    #[cfg(target_os = "android")]
                    {
                        finished.recorded_telemetry = recording.recorded_telemetry.clone();
                    }
                    Ok(finished)
                })()),
            }
        } else {
            return Err("Unknown video recording event".into());
        };
        #[cfg(target_os = "android")]
        if let Some(id) = live_id {
            if let Some(capture) = &self.live_capture {
                use shrimply_video_recording::LiveSessionEvent;
                let event = match event {
                    VideoRecordingEvent::Ready { width, height } => {
                        LiveSessionEvent::Ready { width, height }
                    }
                    VideoRecordingEvent::Cancelled => LiveSessionEvent::Cancelled,
                    VideoRecordingEvent::Finished(Err(error))
                        if request["permission_denied"] == true =>
                    {
                        LiveSessionEvent::PermissionDenied(error)
                    }
                    VideoRecordingEvent::Finished(result) => LiveSessionEvent::Recorded(result),
                };
                capture.deliver_android_capture(id, event);
            }
            return Ok(json!({}));
        }
        self.timeline
            .as_mut()
            .ok_or("The recording project is closed")?
            .handle_video_recording_event(event)?;
        self.timeline_changed()?;
        Ok(json!({}))
    }
}
