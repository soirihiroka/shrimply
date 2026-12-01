//! Native video capture, camera hardware controls, live preview registry, and low-latency streaming.
use shrimply_math_core::{Fraction, Time};
use shrimply_project_types::{LiveTelemetryMap, RecordedFeatureTelemetry};
use std::path::PathBuf;
use uuid::Uuid;

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod camera_controls;
#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
mod devices;
pub mod live_preview;
pub mod live_stream;
#[cfg(all(feature = "capture", target_os = "macos"))]
mod macos;
#[cfg(all(feature = "capture", target_os = "macos"))]
pub use macos::{LiveCameraSession, LiveScreenSession, camera_devices, local_video_devices};

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
pub use camera_controls::local_video_devices;
pub use shrimply_project_types::SCREEN_DEVICE_ID;

#[cfg(all(feature = "capture", target_os = "linux"))]
mod wayland;
#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod writer;
#[cfg(all(feature = "capture", target_os = "linux"))]
pub use wayland::LiveScreenSession;
#[cfg(all(feature = "capture", windows))]
#[path = "windows.rs"]
mod windows_capture;
#[cfg(all(feature = "capture", windows))]
pub use windows_capture::LiveScreenSession;

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod camera;
#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
pub use camera::{LiveCameraSession, devices as camera_devices};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveVideoConfig {
    pub item_id: Uuid,
    pub fps: Fraction,
    pub camera_fps: Option<Fraction>,
    pub resolution: Option<[u32; 2]>,
    pub show_cursor: bool,
    pub capture_alpha: bool,
    #[cfg(all(
        feature = "capture",
        any(target_os = "linux", windows, target_os = "macos")
    ))]
    quick: bool,
}

impl LiveVideoConfig {
    pub fn from_features(
        item_id: Uuid,
        project_fps: Fraction,
        features: &LiveTelemetryMap,
    ) -> Self {
        use shrimply_project_types::DeviceFeatureValue;
        let choice = |id| features.get(id).and_then(DeviceFeatureValue::as_str);
        let flag = |id| features.get(id).and_then(DeviceFeatureValue::as_bool);
        let fps = choice("fps").and_then(|rate| {
            let (numerator, denominator) = rate.split_once('/').unwrap_or((rate, "1"));
            let (numerator, denominator) = (numerator.parse().ok()?, denominator.parse().ok()?);
            (numerator > 0 && denominator > 0)
                .then(|| shrimply_math_core::fraction_new(numerator, denominator))
        });
        let resolution = choice("resolution").and_then(|value| {
            let (width, height) = value.split_once('x')?;
            Some([width.parse().ok()?, height.parse().ok()?])
        });
        Self {
            item_id,
            fps: fps.unwrap_or(project_fps),
            camera_fps: fps,
            resolution,
            show_cursor: flag("show_cursor").unwrap_or(true),
            capture_alpha: flag("capture_alpha").unwrap_or(false),
            #[cfg(all(
                feature = "capture",
                any(target_os = "linux", windows, target_os = "macos")
            ))]
            quick: false,
        }
    }

    #[cfg(all(
        feature = "capture",
        any(target_os = "linux", windows, target_os = "macos")
    ))]
    fn preview(self) -> live_preview::ItemCapture {
        if self.quick {
            live_preview::ItemCapture::start_quick(self.item_id)
        } else {
            live_preview::ItemCapture::start(self.item_id)
        }
    }
}

pub enum LiveSessionEvent {
    Ready {
        width: u32,
        height: u32,
    },
    Telemetry(LiveTelemetryMap),
    #[cfg(target_os = "macos")]
    RecordingStarted,
    Cancelled,
    #[cfg(any(target_os = "android", target_os = "macos"))]
    PermissionDenied(String),
    Recorded(Result<FinishedVideoRecording, String>),
    Error(String),
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
pub enum LiveVideoSession {
    Camera(LiveCameraSession),
    Screen(LiveScreenSession),
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
impl LiveVideoSession {
    pub fn start_camera(
        device_id: &str,
        config: LiveVideoConfig,
        initial_features: LiveTelemetryMap,
    ) -> Result<Self, String> {
        LiveCameraSession::start(device_id, config, initial_features).map(Self::Camera)
    }

    pub fn start_screen(config: LiveVideoConfig) -> Result<Self, String> {
        LiveScreenSession::start(config).map(Self::Screen)
    }

    pub fn apply_features(&self, updates: LiveTelemetryMap) {
        #[cfg(any(target_os = "linux", windows))]
        if let Self::Camera(session) = self {
            session.apply_features(updates);
        }
        #[cfg(target_os = "macos")]
        let _ = updates;
    }

    pub fn begin_recording(&self, fps: Fraction) {
        match self {
            Self::Camera(session) => session.begin_recording(fps),
            Self::Screen(session) => session.begin_recording(fps),
        }
    }

    pub fn stop_recording(&self) {
        match self {
            Self::Camera(session) => session.stop_recording(),
            Self::Screen(session) => session.stop_recording(),
        }
    }

    pub fn stop(&self) {
        match self {
            Self::Camera(session) => session.stop(),
            Self::Screen(session) => session.stop(),
        }
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, std::sync::mpsc::TryRecvError> {
        match self {
            Self::Camera(session) => session.try_event(),
            Self::Screen(session) => session.try_event(),
        }
    }
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
pub struct VideoRecording {
    session: LiveVideoSession,
    fps: Fraction,
    capture_size: std::cell::Cell<Option<(u32, u32)>>,
    cancelled: std::cell::Cell<bool>,
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
impl VideoRecording {
    pub fn start(
        fps: shrimply_math_core::Fraction,
        source: Option<&str>,
        #[cfg(windows)] native_window: usize,
    ) -> Result<Self, String> {
        let mut config =
            LiveVideoConfig::from_features(Uuid::new_v4(), fps, &LiveTelemetryMap::new());
        config.quick = true;
        #[cfg(target_os = "linux")]
        if source.is_none() {
            config.capture_alpha = true;
        }
        let session = if let Some(source) = source {
            LiveVideoSession::start_camera(source, config, LiveTelemetryMap::new())?
        } else {
            #[cfg(windows)]
            let screen = LiveScreenSession::start_with_owner(config, native_window)?;
            #[cfg(not(windows))]
            let screen = LiveScreenSession::start(config)?;
            LiveVideoSession::Screen(screen)
        };
        Ok(Self {
            session,
            fps,
            capture_size: None.into(),
            cancelled: false.into(),
        })
    }

    pub fn stop(&self) {
        if self.capture_size.get().is_some() {
            self.session.stop_recording();
        } else {
            self.cancelled.set(true);
            self.session.stop();
        }
    }

    pub fn try_event(&self) -> Result<VideoRecordingEvent, std::sync::mpsc::TryRecvError> {
        if self.cancelled.get() {
            return Ok(VideoRecordingEvent::Cancelled);
        }
        loop {
            match self.session.try_event()? {
                LiveSessionEvent::Ready { width, height } => {
                    if self.capture_size.replace(Some((width, height))).is_none() {
                        self.session.begin_recording(self.fps);
                        #[cfg(not(target_os = "macos"))]
                        return Ok(VideoRecordingEvent::Ready { width, height });
                    }
                }
                #[cfg(target_os = "macos")]
                LiveSessionEvent::RecordingStarted => {
                    if let Some((width, height)) = self.capture_size.get() {
                        return Ok(VideoRecordingEvent::Ready { width, height });
                    }
                }
                LiveSessionEvent::Telemetry(_) => (),
                LiveSessionEvent::Cancelled => return Ok(VideoRecordingEvent::Cancelled),
                LiveSessionEvent::Recorded(result) => {
                    return Ok(VideoRecordingEvent::Finished(result));
                }
                LiveSessionEvent::Error(error) => {
                    return Ok(VideoRecordingEvent::Finished(Err(error)));
                }
                #[cfg(target_os = "macos")]
                LiveSessionEvent::PermissionDenied(error) => {
                    return Ok(VideoRecordingEvent::Finished(Err(error)));
                }
            }
        }
    }
}

pub enum VideoRecordingEvent {
    Ready { width: u32, height: u32 },
    Cancelled,
    Finished(Result<FinishedVideoRecording, String>),
}

pub struct FinishedVideoRecording {
    path: Option<PathBuf>,
    pub duration: Time,
    pub width: u32,
    pub height: u32,
    pub alpha_track_id: Option<u32>,
    pub rotation_degrees: i32,
    pub recorded_telemetry: RecordedFeatureTelemetry,
}

impl FinishedVideoRecording {
    pub fn new(
        path: PathBuf,
        duration: Time,
        width: u32,
        height: u32,
        alpha_track_id: Option<u32>,
    ) -> Self {
        Self {
            path: Some(path),
            duration,
            width,
            height,
            alpha_track_id,
            rotation_degrees: 0,
            recorded_telemetry: RecordedFeatureTelemetry::new(),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        self.path.as_deref().expect("recording file is owned")
    }

    pub fn keep(mut self) {
        self.path.take();
    }
}

impl Drop for FinishedVideoRecording {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            remove_incomplete_recording(&path);
        }
    }
}

fn remove_incomplete_recording(path: &std::path::Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not remove incomplete recording")
        }
    }
}
