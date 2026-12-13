use super::{
    LiveSessionEvent, LiveVideoConfig,
    camera_controls::CameraOverrides,
    elapsed_time, live_preview,
    scaler::{FrameScaler, is_eagain},
    screen::CaptureRecorder,
    writer::CaptureFormat,
};
use ffmpeg::{ffi, format, frame};
use ffmpeg_next as ffmpeg;
use panko_core::{Fraction, Time};
use shrimply_project_types::{LiveTelemetryMap, RecordedFeatureTelemetry};
use std::borrow::Cow;
use std::ffi::{CStr, CString};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

fn input_format() -> Result<*const ffi::AVInputFormat, String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let name = if cfg!(windows) { c"dshow" } else { c"v4l2" };
    let format = unsafe { ffi::av_find_input_format(name.as_ptr()) };
    if format.is_null() {
        return Err("Camera capture is unavailable".into());
    }
    Ok(format)
}

pub(crate) fn devices() -> Vec<(String, String)> {
    enumerate().unwrap_or_else(|error| {
        tracing::warn!(%error, "Could not list cameras");
        Vec::new()
    })
}

#[cfg(target_os = "linux")]
fn enumerate() -> Result<Vec<(String, String)>, String> {
    let mut list = std::ptr::null_mut();
    let status = unsafe {
        ffi::avdevice_list_input_sources(
            input_format()?,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut list,
        )
    };
    let rows = if status > 0 && !list.is_null() {
        unsafe {
            std::slice::from_raw_parts((*list).devices, status as usize)
                .iter()
                .filter_map(|&device| {
                    let device = device.as_ref()?;
                    let name = CStr::from_ptr(device.device_name).to_string_lossy();
                    let label = if device.device_description.is_null() {
                        name.clone()
                    } else {
                        CStr::from_ptr(device.device_description).to_string_lossy()
                    };
                    Some((name.into_owned(), label.into_owned()))
                })
                .collect()
        }
    } else {
        Vec::new()
    };
    unsafe { ffi::avdevice_free_list_devices(&mut list) };
    if status < 0 {
        return Err(ffmpeg::Error::from(status).to_string());
    }
    Ok(rows)
}

#[cfg(windows)]
fn enumerate() -> Result<Vec<(String, String)>, String> {
    super::camera_controls::dshow::enumerate()
}

const TELEMETRY_POLL_INTERVAL: Duration = Duration::from_millis(100);

enum LiveCameraCommand {
    StartRecording(Fraction),
    StopRecording,
    ApplyFeatures(LiveTelemetryMap),
    Shutdown,
}

pub struct LiveCameraSession {
    preview: live_preview::ItemCapture,
    commands: mpsc::Sender<LiveCameraCommand>,
    stopped: Arc<AtomicBool>,
    events: mpsc::Receiver<LiveSessionEvent>,
}

impl LiveCameraSession {
    pub fn start(
        device_id: &str,
        config: LiveVideoConfig,
        initial_features: LiveTelemetryMap,
    ) -> Result<Self, String> {
        let device_id = device_id.to_owned();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stopped);
        let preview = live_preview::ItemCapture::start(config.item_id);
        std::thread::Builder::new()
            .name("live-camera".into())
            .spawn(move || {
                if let Err(error) = run_live_camera(
                    &device_id,
                    preview,
                    config,
                    initial_features,
                    &worker_stop,
                    cmd_rx,
                    event_tx.clone(),
                ) {
                    let _ = event_tx.send(LiveSessionEvent::Error(error));
                }
                preview.finish();
            })
            .map_err(|error| {
                preview.finish();
                error.to_string()
            })?;
        Ok(Self {
            preview,
            commands: cmd_tx,
            stopped,
            events,
        })
    }

    pub fn apply_features(&self, updates: LiveTelemetryMap) {
        let _ = self
            .commands
            .send(LiveCameraCommand::ApplyFeatures(updates));
    }

    pub fn begin_recording(&self, fps: Fraction) {
        let _ = self.commands.send(LiveCameraCommand::StartRecording(fps));
    }

    pub fn stop_recording(&self) {
        let _ = self.commands.send(LiveCameraCommand::StopRecording);
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        let _ = self.commands.send(LiveCameraCommand::Shutdown);
        self.preview.finish();
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for LiveCameraSession {
    fn drop(&mut self) {
        self.stop();
    }
}

fn record_telemetry_snapshot(
    log: &mut RecordedFeatureTelemetry,
    time: Time,
    snapshot: &LiveTelemetryMap,
    force: bool,
) {
    for (id, value) in snapshot {
        let entries = log.entry(id.clone()).or_default();
        if force || entries.last().is_none_or(|(_, last)| last != value) {
            entries.push((time, value.clone()));
        }
    }
}

fn emit_telemetry(
    snapshot: LiveTelemetryMap,
    last: &mut LiveTelemetryMap,
    events: &mpsc::Sender<LiveSessionEvent>,
) {
    if snapshot != *last {
        last.clone_from(&snapshot);
        let _ = events.send(LiveSessionEvent::Telemetry(snapshot));
    }
}

fn open_camera_input(
    device_id: &str,
    config: LiveVideoConfig,
) -> Result<format::context::Input, String> {
    let source = CString::new(if cfg!(windows) {
        format!("video={device_id}")
    } else {
        device_id.to_owned()
    })
    .map_err(|error| error.to_string())?;
    let input_format = input_format()?;
    let mut pairs: Vec<(&CStr, CString)> = Vec::new();
    if let Some([w, h]) = config.resolution
        && w > 0
        && h > 0
    {
        pairs.push((
            c"video_size",
            CString::new(format!("{w}x{h}")).map_err(|e| e.to_string())?,
        ));
    }
    if let Some(fps) = config.camera_fps {
        pairs.push((
            c"framerate",
            CString::new(format!(
                "{}/{}",
                panko_core::fraction_numerator(fps),
                panko_core::fraction_denominator(fps),
            ))
            .map_err(|e| e.to_string())?,
        ));
    }
    let mut options: *mut ffi::AVDictionary = std::ptr::null_mut();
    for (key, value) in &pairs {
        unsafe { ffi::av_dict_set(&mut options, key.as_ptr(), value.as_ptr(), 0) };
    }
    unsafe {
        let mut context = ffi::avformat_alloc_context();
        if context.is_null() {
            ffi::av_dict_free(&mut options);
            return Err("Could not allocate the camera input".into());
        }
        (*context).flags |= ffi::AVFMT_FLAG_NONBLOCK;
        let status =
            ffi::avformat_open_input(&mut context, source.as_ptr(), input_format, &mut options);
        ffi::av_dict_free(&mut options);
        if status < 0 {
            return Err(format!(
                "Could not open camera: {}",
                ffmpeg::Error::from(status)
            ));
        }
        Ok(format::context::Input::wrap(context))
    }
}

fn finish_recording(
    recorder: &mut CaptureRecorder,
    telemetry_log: &mut Option<(Instant, RecordedFeatureTelemetry)>,
    overrides: &mut CameraOverrides<'_>,
) {
    if let Some((started, mut log)) = telemetry_log.take() {
        if let Ok(snapshot) = overrides.read_features() {
            record_telemetry_snapshot(&mut log, elapsed_time(started), &snapshot, false);
        }
        recorder.finish_with(|recording| recording.recorded_telemetry = log);
    } else {
        recorder.finish();
    }
}

fn run_live_camera(
    device_id: &str,
    preview: live_preview::ItemCapture,
    config: LiveVideoConfig,
    initial_features: LiveTelemetryMap,
    stopped: &AtomicBool,
    commands: mpsc::Receiver<LiveCameraCommand>,
    events: mpsc::Sender<LiveSessionEvent>,
) -> Result<(), String> {
    if stopped.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut overrides = CameraOverrides::new(device_id);
    overrides.replace(initial_features)?;
    let mut input = open_camera_input(device_id, config)?;
    let video = input
        .streams()
        .best(ffmpeg::media::Type::Video)
        .ok_or("The camera has no video input")?;
    let index = video.index();
    let mut decoder = ffmpeg::codec::Context::from_parameters(video.parameters())
        .and_then(|context| context.decoder().video())
        .map_err(|error| error.to_string())?;

    let mut scaler = FrameScaler::new(c"bilinear")?;
    let mut recorder = CaptureRecorder::new(preview, events.clone());
    let mut telemetry_log: Option<(Instant, RecordedFeatureTelemetry)> = None;
    let mut packet = ffmpeg::Packet::empty();
    let mut captured = frame::Video::empty();
    let mut converted = frame::Video::empty();
    let mut last_telemetry_poll = Instant::now()
        .checked_sub(TELEMETRY_POLL_INTERVAL)
        .unwrap_or_else(Instant::now);
    let mut last_telemetry = LiveTelemetryMap::new();

    while !stopped.load(Ordering::Relaxed) {
        while let Ok(command) = commands.try_recv() {
            match command {
                LiveCameraCommand::ApplyFeatures(updates) => {
                    if let Err(error) = overrides.replace(updates) {
                        tracing::warn!(%error, "Could not update camera controls");
                    }
                }
                LiveCameraCommand::StartRecording(fps) => {
                    if recorder.begin(fps) {
                        let mut log = RecordedFeatureTelemetry::new();
                        if let Ok(snapshot) = overrides.read_features() {
                            record_telemetry_snapshot(&mut log, Time::ZERO, &snapshot, true);
                            emit_telemetry(snapshot, &mut last_telemetry, &events);
                        }
                        telemetry_log = Some((Instant::now(), log));
                    }
                }
                LiveCameraCommand::StopRecording => {
                    finish_recording(&mut recorder, &mut telemetry_log, &mut overrides);
                }
                LiveCameraCommand::Shutdown => {
                    stopped.store(true, Ordering::Relaxed);
                    break;
                }
            }
        }
        if stopped.load(Ordering::Relaxed) {
            break;
        }
        if last_telemetry_poll.elapsed() >= TELEMETRY_POLL_INTERVAL {
            last_telemetry_poll = Instant::now();
            if let Ok(snapshot) = overrides.read_features() {
                if let Some((started, log)) = telemetry_log.as_mut() {
                    record_telemetry_snapshot(log, elapsed_time(*started), &snapshot, false);
                }
                emit_telemetry(snapshot, &mut last_telemetry, &events);
            }
        }
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(error) if is_eagain(&error) => {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            Err(error) => {
                recorder.abort();
                return Err(error.to_string());
            }
        }
        if packet.stream() != index {
            continue;
        }
        decoder.send_packet(&packet).map_err(|e| e.to_string())?;
        while !stopped.load(Ordering::Relaxed) {
            match decoder.receive_frame(&mut captured) {
                Ok(()) => {}
                Err(error) if is_eagain(&error) => break,
                Err(error) => return Err(error.to_string()),
            }
            let (width, height) = (captured.width(), captured.height());
            if width < 2 || height < 2 {
                continue;
            }
            if (converted.width(), converted.height()) != (width, height) {
                converted = frame::Video::new(format::Pixel::BGRA, width, height);
            }
            scaler.run(&captured, &mut converted)?;
            let stride =
                i32::try_from(converted.stride(0)).map_err(|_| "Camera frame is too wide")?;
            recorder.push_frame(
                CaptureFormat {
                    pixel: format::Pixel::BGRA,
                    width,
                    height,
                    alpha: None,
                },
                stride,
                Cow::Borrowed(converted.data(0)),
                None,
            );
            if !recorder.is_recording() {
                telemetry_log = None;
            }
        }
    }
    finish_recording(&mut recorder, &mut telemetry_log, &mut overrides);
    Ok(())
}
