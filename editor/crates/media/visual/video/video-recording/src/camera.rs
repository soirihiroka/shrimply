use super::{
    LiveSessionEvent, LiveVideoConfig,
    camera_controls::{CameraOverrides, read_camera_features},
    live_preview, remove_incomplete_recording, writer,
};
use ffmpeg::{ffi, format, frame, software};
use ffmpeg_next as ffmpeg;
use panko_core::{Fraction, Time};
use shrimply_project_types::{LiveTelemetryMap, RecordedFeatureTelemetry};
#[cfg(target_os = "linux")]
use std::ffi::CStr;
use std::ffi::CString;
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

pub fn devices() -> Vec<(String, String)> {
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
    use windows::Win32::System::{Com::StructuredStorage::IPropertyBag, Variant::VARIANT};
    use windows::core::{BSTR, w};

    let mut rows = Vec::new();
    super::camera_controls::dshow::for_each_camera(|name, camera, context| {
        let label = unsafe {
            (|| {
                let properties: IPropertyBag = camera.BindToStorage(context, None).ok()?;
                let mut value = VARIANT::default();
                properties.Read(w!("FriendlyName"), &mut value, None).ok()?;
                Some(BSTR::try_from(&value).ok()?.display().to_string())
            })()
        }
        .unwrap_or_else(|| name.clone());
        rows.push((name, label));
        Ok(None::<()>)
    })?;
    Ok(rows)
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
        let device_id_owned = device_id.to_owned();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stopped);
        let preview = config.preview();
        std::thread::Builder::new()
            .name("live-camera".into())
            .spawn(move || {
                if let Err(error) = run_live_camera(
                    &device_id_owned,
                    preview,
                    config,
                    initial_features,
                    &worker_stop,
                    cmd_rx,
                    &event_tx,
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

struct ActiveWriter {
    writer: writer::VideoWriter,
    temp: std::path::PathBuf,
    started: Instant,
    log: RecordedFeatureTelemetry,
}

impl ActiveWriter {
    fn finish(mut self, device_id: &str, events: &mpsc::Sender<LiveSessionEvent>) {
        if let Ok(snapshot) = read_camera_features(device_id) {
            record_telemetry_snapshot(&mut self.log, elapsed_time(self.started), &snapshot, false);
        }
        let finished = self.writer.finish().map(|mut rec| {
            rec.recorded_telemetry = self.log;
            rec
        });
        if finished.is_err() {
            remove_incomplete_recording(&self.temp);
        }
        let _ = events.send(LiveSessionEvent::Recorded(finished));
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

fn elapsed_time(started: Instant) -> Time {
    Time::from_nanos(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX))
}

fn emit_telemetry(
    snapshot: LiveTelemetryMap,
    last: &mut LiveTelemetryMap,
    events: &mpsc::Sender<LiveSessionEvent>,
) {
    if snapshot != *last {
        *last = snapshot.clone();
        let _ = events.send(LiveSessionEvent::Telemetry(snapshot));
    }
}

fn run_live_camera(
    device_id: &str,
    preview: live_preview::ItemCapture,
    config: LiveVideoConfig,
    initial_features: LiveTelemetryMap,
    stopped: &AtomicBool,
    commands: mpsc::Receiver<LiveCameraCommand>,
    events: &mpsc::Sender<LiveSessionEvent>,
) -> Result<(), String> {
    if stopped.load(Ordering::Relaxed) {
        return Ok(());
    }
    let source = CString::new(if cfg!(windows) {
        format!("video={device_id}")
    } else {
        device_id.to_owned()
    })
    .map_err(|error| error.to_string())?;
    let mut overrides = CameraOverrides::new(device_id);
    overrides.replace(initial_features)?;
    let input_format = input_format()?;
    let mut options: *mut ffi::AVDictionary = std::ptr::null_mut();
    if let Some([w, h]) = config.resolution
        && w > 0
        && h > 0
    {
        let size = CString::new(format!("{w}x{h}")).map_err(|e| e.to_string())?;
        unsafe { ffi::av_dict_set(&mut options, c"video_size".as_ptr(), size.as_ptr(), 0) };
    }
    if let Some(fps) = config.camera_fps {
        let rate = CString::new(format!(
            "{}/{}",
            panko_core::fraction_numerator(fps),
            panko_core::fraction_denominator(fps),
        ))
        .map_err(|error| error.to_string())?;
        unsafe { ffi::av_dict_set(&mut options, c"framerate".as_ptr(), rate.as_ptr(), 0) };
    }
    let mut input = unsafe {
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
        format::context::Input::wrap(context)
    };
    let video = input
        .streams()
        .best(ffmpeg::media::Type::Video)
        .ok_or("The camera has no video input")?;
    let index = video.index();
    let mut decoder = ffmpeg::codec::Context::from_parameters(video.parameters())
        .and_then(|context| context.decoder().video())
        .map_err(|error| error.to_string())?;

    let mut scaler: Option<software::scaling::Context> = None;
    let mut capture_format: Option<writer::CaptureFormat> = None;
    let mut active_writer: Option<ActiveWriter> = None;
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
                LiveCameraCommand::StartRecording(fps) if active_writer.is_none() => {
                    let started = (|| {
                        let format = capture_format
                            .ok_or("No video frame is available from the selected camera")?;
                        let stride = i32::try_from(converted.stride(0))
                            .map_err(|_| "Camera frame is too wide")?;
                        writer::VideoWriter::start_with_frame(
                            format,
                            fps,
                            converted.data(0),
                            stride,
                        )
                    })();
                    match started {
                        Ok((writer, temp)) => {
                            let mut log = RecordedFeatureTelemetry::new();
                            if let Ok(snapshot) = read_camera_features(device_id) {
                                record_telemetry_snapshot(&mut log, Time::ZERO, &snapshot, true);
                                emit_telemetry(snapshot, &mut last_telemetry, events);
                            }
                            active_writer = Some(ActiveWriter {
                                writer,
                                temp,
                                started: Instant::now(),
                                log,
                            });
                            let _ = events.send(LiveSessionEvent::RecordingStarted);
                        }
                        Err(error) => {
                            let _ = events.send(LiveSessionEvent::Recorded(Err(error)));
                        }
                    }
                }
                LiveCameraCommand::StartRecording(_) => {}
                LiveCameraCommand::StopRecording => {
                    if let Some(active) = active_writer.take() {
                        active.finish(device_id, events);
                    }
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
            if let Ok(snapshot) = read_camera_features(device_id) {
                if let Some(active) = active_writer.as_mut() {
                    record_telemetry_snapshot(
                        &mut active.log,
                        elapsed_time(active.started),
                        &snapshot,
                        false,
                    );
                }
                emit_telemetry(snapshot, &mut last_telemetry, events);
            }
        }
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            Err(error) => {
                if let Some(active) = active_writer.take() {
                    remove_incomplete_recording(&active.temp);
                }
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
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                Err(error) => return Err(error.to_string()),
            }
            let (width, height) = (captured.width(), captured.height());
            if width < 2 || height < 2 {
                continue;
            }
            let scaler = match &mut scaler {
                Some(scaler) => scaler,
                entry @ None => entry.insert(
                    software::scaling::Context::get(
                        captured.format(),
                        width,
                        height,
                        format::Pixel::BGRA,
                        width,
                        height,
                        software::scaling::Flags::BILINEAR,
                    )
                    .map_err(|error| error.to_string())?,
                ),
            };
            scaler
                .run(&captured, &mut converted)
                .map_err(|e| e.to_string())?;
            let stride =
                i32::try_from(converted.stride(0)).map_err(|_| "Camera frame is too wide")?;
            let bytes = converted.data(0);
            if capture_format.is_none() {
                capture_format = Some(writer::CaptureFormat {
                    pixel: format::Pixel::BGRA,
                    width,
                    height,
                    alpha: None,
                });
                let _ = events.send(LiveSessionEvent::Ready { width, height });
            }
            preview.publish(
                (width, height),
                (width, height),
                stride,
                live_preview::PixelFormat::Bgrx,
                bytes,
            );
            if let Some(active) = active_writer.as_mut()
                && let Err(error) = active.writer.write_frame(bytes, stride, None)
            {
                let temp = active.temp.clone();
                active_writer = None;
                remove_incomplete_recording(&temp);
                let _ = events.send(LiveSessionEvent::Recorded(Err(error)));
            }
        }
    }
    if let Some(active) = active_writer.take() {
        active.finish(device_id, events);
    }
    Ok(())
}
