//! Native video capture, camera hardware controls, live preview registry, and low-latency streaming.
use panko_core::{Fraction, Time};
use shrimply_project_types::{LiveTelemetryMap, RecordedFeatureTelemetry};
use std::path::PathBuf;
use uuid::Uuid;

#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod camera;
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
#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
mod scaler;
#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod screen;
#[cfg(all(feature = "capture", target_os = "linux"))]
mod wayland;
#[cfg(all(feature = "capture", windows))]
#[path = "windows.rs"]
mod windows_capture;
#[cfg(all(feature = "capture", any(target_os = "linux", windows)))]
mod writer;

pub use shrimply_project_types::SCREEN_DEVICE_ID;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveVideoConfig {
    pub item_id: Uuid,
    pub fps: Fraction,
    pub camera_fps: Option<Fraction>,
    pub resolution: Option<[u32; 2]>,
    pub show_cursor: bool,
    pub capture_alpha: bool,
}

impl LiveVideoConfig {
    pub fn from_features(
        item_id: Uuid,
        project_fps: Fraction,
        features: &LiveTelemetryMap,
        capture_alpha_by_default: bool,
    ) -> Self {
        use shrimply_project_types::DeviceFeatureValue;
        let choice = |id| features.get(id).and_then(DeviceFeatureValue::as_str);
        let flag = |id| features.get(id).and_then(DeviceFeatureValue::as_bool);
        let fps = choice("fps").and_then(|rate| {
            let (numerator, denominator) = rate.split_once('/').unwrap_or((rate, "1"));
            let (numerator, denominator) = (numerator.parse().ok()?, denominator.parse().ok()?);
            (numerator > 0 && denominator > 0)
                .then(|| panko_core::fraction_new(numerator, denominator))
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
            capture_alpha: flag("capture_alpha").unwrap_or(capture_alpha_by_default),
        }
    }
}

pub enum LiveSessionEvent {
    Ready {
        width: u32,
        height: u32,
    },
    Telemetry(LiveTelemetryMap),
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    RecordingStarted,
    Cancelled,
    #[cfg(target_os = "macos")]
    PermissionDenied(String),
    Recorded(Result<FinishedVideoRecording, String>),
    Error(String),
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
mod capture {
    use super::{LiveSessionEvent, LiveVideoConfig};
    use panko_core::{Fraction, Time};
    use shrimply_project_types::LiveTelemetryMap;
    use std::path::PathBuf;
    use uuid::Uuid;

    #[cfg(target_os = "macos")]
    pub use crate::macos::{LiveCameraSession, LiveScreenSession, local_video_devices};
    #[cfg(target_os = "linux")]
    pub use crate::wayland::LiveScreenSession;
    #[cfg(windows)]
    pub use crate::windows_capture::LiveScreenSession;
    #[cfg(any(target_os = "linux", windows))]
    pub use crate::{camera::LiveCameraSession, camera_controls::local_video_devices};

    pub enum LiveVideoSession {
        Camera(LiveCameraSession),
        Screen(LiveScreenSession),
    }

    macro_rules! delegate_session {
        ($($vis:vis fn $name:ident(&self $(, $arg:ident : $ty:ty)*) $(-> $ret:ty)?;)+) => {
            $($vis fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                match self {
                    Self::Camera(session) => session.$name($($arg),*),
                    Self::Screen(session) => session.$name($($arg),*),
                }
            })+
        };
    }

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

        delegate_session! {
            pub fn begin_recording(&self, fps: Fraction);
            pub fn stop_recording(&self);
            pub fn stop(&self);
            pub fn try_event(&self) -> Result<LiveSessionEvent, std::sync::mpsc::TryRecvError>;
        }
    }

    macro_rules! impl_live_session {
        ($ty:ty, events $(, $($rest:tt)+)?) => {
            impl $ty {
                pub fn try_event(
                    &self,
                ) -> Result<crate::LiveSessionEvent, std::sync::mpsc::TryRecvError> {
                    self.events.try_recv()
                }
            }
            crate::impl_live_session!($ty $(, $($rest)+)?);
        };
        (
            $ty:ty,
            send = |$self:ident, $cmd:ident| $send:expr,
            start = |$fps:ident| $start:expr,
            stop_recording = $stop_rec:expr
        ) => {
            impl $ty {
                pub fn begin_recording(&self, $fps: panko_core::Fraction) {
                    let ($self, $cmd) = (self, $start);
                    $send;
                }

                pub fn stop_recording(&self) {
                    let ($self, $cmd) = (self, $stop_rec);
                    $send;
                }
            }
            crate::impl_live_session!($ty);
        };
        ($ty:ty) => {
            impl Drop for $ty {
                fn drop(&mut self) {
                    self.stop();
                }
            }
        };
    }

    pub(crate) use impl_live_session;

    pub(crate) fn elapsed_time(started: std::time::Instant) -> Time {
        Time::from_nanos(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX))
    }

    pub(crate) fn positive_fps_parts(fps: Fraction) -> (i64, i64) {
        let (num, den) = (
            panko_core::fraction_numerator(fps),
            panko_core::fraction_denominator(fps),
        );
        if num > 0 && den > 0 {
            (num, den)
        } else {
            (30, 1)
        }
    }

    pub(crate) fn new_recording_path(extension: &str) -> Result<PathBuf, String> {
        Ok(shrimply_path_core::recording_directory()?
            .join(format!("video-{}.{extension}", Uuid::new_v4())))
    }
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
pub use capture::{LiveCameraSession, LiveScreenSession, LiveVideoSession, local_video_devices};
#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
pub(crate) use capture::{elapsed_time, impl_live_session, new_recording_path, positive_fps_parts};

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

pub(crate) fn remove_incomplete_recording(path: &std::path::Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not remove incomplete recording")
        }
    }
}
