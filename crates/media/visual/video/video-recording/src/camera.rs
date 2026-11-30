use super::{
    LiveSessionEvent, LiveVideoConfig, VideoRecordingEvent,
    camera_controls::{CameraOverrides, read_camera_features},
    live_preview, remove_incomplete_recording, writer,
};
use ffmpeg::{ffi, format, frame, software};
use ffmpeg_next as ffmpeg;
use shrimply_math_core::{Fraction, Time};
use shrimply_project_types::{LiveTelemetryMap, RecordedFeatureTelemetry};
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
    use windows::Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Media::{
            DirectShow::ICreateDevEnum,
            MediaFoundation::{CLSID_SystemDeviceEnum, CLSID_VideoInputDeviceCategory},
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, CreateBindCtx, StructuredStorage::IPropertyBag,
            },
            Variant::VARIANT,
        },
    };
    use windows::core::{BSTR, w};

    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if initialized != RPC_E_CHANGED_MODE {
            initialized.ok().map_err(|error| error.to_string())?;
        }
        let result: windows::core::Result<_> = (|| {
            let devices: ICreateDevEnum =
                CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)?;
            let mut cameras = None;
            devices.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut cameras, 0)?;
            let Some(cameras) = cameras else {
                return Ok(Vec::new());
            };
            let context = CreateBindCtx(0)?;
            let mut rows = Vec::new();
            loop {
                let mut next = [None];
                cameras.Next(&mut next, None).ok()?;
                let [Some(camera)] = next else {
                    break;
                };
                let display = camera.GetDisplayName(&context, None)?;
                let name = display.to_string();
                CoTaskMemFree(Some(display.0.cast()));
                let Ok(name) = name else {
                    continue;
                };
                let name = name.replace(':', "_");
                let label = (|| {
                    let properties: IPropertyBag = camera.BindToStorage(&context, None).ok()?;
                    let mut value = VARIANT::default();
                    properties.Read(w!("FriendlyName"), &mut value, None).ok()?;
                    Some(BSTR::try_from(&value).ok()?.to_string())
                })()
                .unwrap_or_else(|| name.clone());
                rows.push((name, label));
            }
            Ok(rows)
        })();
        if initialized.is_ok() {
            CoUninitialize();
        }
        result.map_err(|error| error.to_string())
    }
}

pub struct CameraRecording {
    stopped: Arc<AtomicBool>,
    events: mpsc::Receiver<VideoRecordingEvent>,
}

impl CameraRecording {
    pub fn start(source: &str, fps: Fraction) -> Result<Self, String> {
        let source = if cfg!(windows) {
            format!("video={source}")
        } else {
            source.into()
        };
        let source = CString::new(source).map_err(|error| error.to_string())?;
        let (send, events) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stopped);
        std::thread::Builder::new()
            .name("camera-recording".into())
            .spawn(move || {
                let result = record(&source, fps, &worker_stop, &send);
                let _ = send.send(match result {
                    Ok(Some(recording)) => VideoRecordingEvent::Finished(Ok(recording)),
                    Ok(None) => VideoRecordingEvent::Cancelled,
                    Err(error) => VideoRecordingEvent::Finished(Err(error)),
                });
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { stopped, events })
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn try_event(&self) -> Result<VideoRecordingEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for CameraRecording {
    fn drop(&mut self) {
        self.stop();
    }
}

fn record(
    source: &CStr,
    fps: Fraction,
    stopped: &AtomicBool,
    events: &mpsc::Sender<VideoRecordingEvent>,
) -> Result<Option<super::FinishedVideoRecording>, String> {
    if stopped.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let input_format = input_format()?;
    let mut input = unsafe {
        let mut context = ffi::avformat_alloc_context();
        if context.is_null() {
            return Err("Could not allocate the camera input".into());
        }
        (*context).flags |= ffi::AVFMT_FLAG_NONBLOCK;
        let status = ffi::avformat_open_input(
            &mut context,
            source.as_ptr(),
            input_format,
            std::ptr::null_mut(),
        );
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
    let (path, temporary) = writer::recording_paths()?;
    let result = (|| {
        let mut recording: Option<writer::VideoWriter> = None;
        let mut scaler: Option<software::scaling::Context> = None;
        let mut packet = ffmpeg::Packet::empty();
        let mut captured = frame::Video::empty();
        let mut converted = frame::Video::empty();
        while !stopped.load(Ordering::Relaxed) {
            match packet.read(&mut input) {
                Ok(()) => {}
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                }
                Err(error) => return Err(error.to_string()),
            }
            if packet.stream() != index {
                continue;
            }
            decoder
                .send_packet(&packet)
                .map_err(|error| error.to_string())?;
            while !stopped.load(Ordering::Relaxed) {
                match decoder.receive_frame(&mut captured) {
                    Ok(()) => {}
                    Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                    Err(error) => return Err(error.to_string()),
                }
                let scaler = match &mut scaler {
                    Some(scaler) => scaler,
                    entry @ None => {
                        let width = captured.width();
                        let height = captured.height();
                        let pixel = format::Pixel::BGRA;
                        let color = writer::CaptureFormat {
                            pixel,
                            width,
                            height,
                            alpha: None,
                        };
                        let writer = writer::VideoWriter::new(
                            color,
                            writer::valid_fps(fps),
                            path.clone(),
                            temporary.clone(),
                        )?
                        .with_quick_preview();
                        let ready = VideoRecordingEvent::Ready {
                            width: writer.width,
                            height: writer.height,
                        };
                        recording = Some(writer);
                        let _ = events.send(ready);
                        entry.insert(
                            software::scaling::Context::get(
                                captured.format(),
                                width,
                                height,
                                pixel,
                                width,
                                height,
                                software::scaling::Flags::BILINEAR,
                            )
                            .map_err(|error| error.to_string())?,
                        )
                    }
                };
                scaler
                    .run(&captured, &mut converted)
                    .map_err(|error| error.to_string())?;
                let stride =
                    i32::try_from(converted.stride(0)).map_err(|_| "Camera frame is too wide")?;
                recording.as_mut().expect("camera writer").write_frame(
                    converted.data(0),
                    stride,
                    None,
                )?;
            }
        }
        recording.map(writer::VideoWriter::finish).transpose()
    })();
    if result.is_err() {
        remove_incomplete_recording(&temporary);
    }
    result
}

const TELEMETRY_POLL_INTERVAL: Duration = Duration::from_millis(100);

enum LiveCameraCommand {
    StartRecording(Fraction),
    StopRecording,
    ApplyFeatures(LiveTelemetryMap),
    Shutdown,
}

pub struct LiveCameraSession {
    item_id: uuid::Uuid,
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
        let source_name = if cfg!(windows) {
            format!("video={device_id}")
        } else {
            device_id.to_owned()
        };
        let source = CString::new(source_name).map_err(|error| error.to_string())?;
        let device_id_owned = device_id.to_owned();
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stopped);
        let item_id = config.item_id;
        std::thread::Builder::new()
            .name("live-camera".into())
            .spawn(move || {
                if let Err(error) = run_live_camera(
                    &device_id_owned,
                    &source,
                    config,
                    initial_features,
                    &worker_stop,
                    cmd_rx,
                    &event_tx,
                ) {
                    let _ = event_tx.send(LiveSessionEvent::Error(error));
                }
                live_preview::clear_item(item_id);
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            item_id,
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
        live_preview::clear_item(self.item_id);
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
        let changed = force || entries.last().is_none_or(|(_, last)| last != value);
        if changed {
            entries.push((time, value.clone()));
        }
    }
}

fn elapsed_time(started: Instant) -> Time {
    Time::from_nanos(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX))
}

fn run_live_camera(
    device_id: &str,
    source: &CStr,
    config: LiveVideoConfig,
    initial_features: LiveTelemetryMap,
    stopped: &AtomicBool,
    commands: mpsc::Receiver<LiveCameraCommand>,
    events: &mpsc::Sender<LiveSessionEvent>,
) -> Result<(), String> {
    if stopped.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut overrides = CameraOverrides::new(device_id);
    overrides.replace(initial_features)?;
    let input_format = input_format()?;
    let mut options: *mut ffi::AVDictionary = std::ptr::null_mut();
    if let Some([w, h]) = config.resolution
        && w > 0
        && h > 0
    {
        let size = CString::new(format!("{w}x{h}")).map_err(|e| e.to_string())?;
        unsafe {
            ffi::av_dict_set(&mut options, c"video_size".as_ptr(), size.as_ptr(), 0);
        }
    }
    if let Some(fps) = config.camera_fps {
        let rate = CString::new(format!(
            "{}/{}",
            shrimply_math_core::fraction_numerator(fps),
            shrimply_math_core::fraction_denominator(fps),
        ))
        .map_err(|error| error.to_string())?;
        unsafe {
            ffi::av_dict_set(&mut options, c"framerate".as_ptr(), rate.as_ptr(), 0);
        }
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
    let mut active_writer: Option<(
        writer::VideoWriter,
        std::path::PathBuf,
        Instant,
        RecordedFeatureTelemetry,
    )> = None;
    let mut pending_record_fps: Option<Fraction> = None;
    let mut packet = ffmpeg::Packet::empty();
    let mut captured = frame::Video::empty();
    let mut converted = frame::Video::empty();
    let mut announced_ready = false;
    let mut last_telemetry_poll = Instant::now()
        .checked_sub(TELEMETRY_POLL_INTERVAL)
        .unwrap_or_else(Instant::now);
    let mut last_telemetry: LiveTelemetryMap = LiveTelemetryMap::new();

    while !stopped.load(Ordering::Relaxed) {
        while let Ok(command) = commands.try_recv() {
            match command {
                LiveCameraCommand::ApplyFeatures(updates) => {
                    if let Err(error) = overrides.replace(updates) {
                        tracing::warn!(%error, "Could not update camera controls");
                    }
                }
                LiveCameraCommand::StartRecording(fps) => {
                    if active_writer.is_none() {
                        if let Some(color) = capture_format {
                            let (path, temp) = writer::recording_paths()?;
                            match writer::VideoWriter::new(
                                color,
                                writer::valid_fps(fps),
                                path,
                                temp.clone(),
                            ) {
                                Ok(w) => {
                                    let started = Instant::now();
                                    let mut log = RecordedFeatureTelemetry::new();
                                    if let Ok(snapshot) = read_camera_features(device_id) {
                                        record_telemetry_snapshot(
                                            &mut log,
                                            Time::ZERO,
                                            &snapshot,
                                            true,
                                        );
                                        if snapshot != last_telemetry {
                                            last_telemetry = snapshot.clone();
                                            let _ =
                                                events.send(LiveSessionEvent::Telemetry(snapshot));
                                        }
                                    }
                                    active_writer = Some((w, temp, started, log));
                                }
                                Err(error) => {
                                    remove_incomplete_recording(&temp);
                                    let _ = events.send(LiveSessionEvent::Recorded(Err(error)));
                                }
                            }
                        } else {
                            pending_record_fps = Some(fps);
                        }
                    }
                }
                LiveCameraCommand::StopRecording => {
                    if pending_record_fps.take().is_some() {
                        let _ = events.send(LiveSessionEvent::Recorded(Err(
                            "Camera captured no frames".into(),
                        )));
                    }
                    if let Some((w, temp, started, mut log)) = active_writer.take() {
                        if let Ok(snapshot) = read_camera_features(device_id) {
                            record_telemetry_snapshot(
                                &mut log,
                                elapsed_time(started),
                                &snapshot,
                                false,
                            );
                        }
                        let finished = w.finish().map(|mut rec| {
                            rec.recorded_telemetry = log;
                            rec
                        });
                        if finished.is_err() {
                            remove_incomplete_recording(&temp);
                        }
                        let _ = events.send(LiveSessionEvent::Recorded(finished));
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
                if let Some((_, _, started, log)) = active_writer.as_mut() {
                    record_telemetry_snapshot(log, elapsed_time(*started), &snapshot, false);
                }
                if snapshot != last_telemetry {
                    last_telemetry = snapshot.clone();
                    let _ = events.send(LiveSessionEvent::Telemetry(snapshot));
                }
            }
        }
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }
            Err(error) => {
                if let Some((_, temp, _, _)) = active_writer.take() {
                    remove_incomplete_recording(&temp);
                }
                return Err(error.to_string());
            }
        }
        if packet.stream() != index {
            continue;
        }
        decoder
            .send_packet(&packet)
            .map_err(|error| error.to_string())?;
        while !stopped.load(Ordering::Relaxed) {
            match decoder.receive_frame(&mut captured) {
                Ok(()) => {}
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => break,
                Err(error) => return Err(error.to_string()),
            }
            let width = captured.width();
            let height = captured.height();
            if width < 2 || height < 2 {
                continue;
            }
            let scaler = match &mut scaler {
                Some(scaler) => scaler,
                entry @ None => {
                    let pixel = format::Pixel::BGRA;
                    let color = writer::CaptureFormat {
                        pixel,
                        width,
                        height,
                        alpha: None,
                    };
                    capture_format = Some(color);
                    if !announced_ready {
                        announced_ready = true;
                        let _ = events.send(LiveSessionEvent::Ready { width, height });
                    }
                    if let Some(fps) = pending_record_fps.take() {
                        let (path, temp) = writer::recording_paths()?;
                        match writer::VideoWriter::new(
                            color,
                            writer::valid_fps(fps),
                            path,
                            temp.clone(),
                        ) {
                            Ok(w) => {
                                let started = Instant::now();
                                let mut log = RecordedFeatureTelemetry::new();
                                if let Ok(snapshot) = read_camera_features(device_id) {
                                    record_telemetry_snapshot(
                                        &mut log,
                                        Time::ZERO,
                                        &snapshot,
                                        true,
                                    );
                                }
                                active_writer = Some((w, temp, started, log));
                            }
                            Err(error) => {
                                remove_incomplete_recording(&temp);
                                let _ = events.send(LiveSessionEvent::Recorded(Err(error)));
                            }
                        }
                    }
                    entry.insert(
                        software::scaling::Context::get(
                            captured.format(),
                            width,
                            height,
                            pixel,
                            width,
                            height,
                            software::scaling::Flags::BILINEAR,
                        )
                        .map_err(|error| error.to_string())?,
                    )
                }
            };
            scaler
                .run(&captured, &mut converted)
                .map_err(|error| error.to_string())?;
            let stride =
                i32::try_from(converted.stride(0)).map_err(|_| "Camera frame is too wide")?;
            let bytes = converted.data(0);
            live_preview::publish_item_pixels(
                config.item_id,
                width,
                height,
                stride,
                live_preview::PixelFormat::Bgrx,
                0,
                bytes,
            );
            if let Some((w, temp, _, _)) = active_writer.as_mut()
                && let Err(error) = w.write_frame(bytes, stride, None)
            {
                let temp = temp.clone();
                active_writer = None;
                remove_incomplete_recording(&temp);
                let _ = events.send(LiveSessionEvent::Recorded(Err(error)));
            }
        }
    }
    if let Some((w, temp, started, mut log)) = active_writer.take() {
        if let Ok(snapshot) = read_camera_features(device_id) {
            record_telemetry_snapshot(&mut log, elapsed_time(started), &snapshot, false);
        }
        let finished = w.finish().map(|mut rec| {
            rec.recorded_telemetry = log;
            rec
        });
        if finished.is_err() {
            remove_incomplete_recording(&temp);
        }
        let _ = events.send(LiveSessionEvent::Recorded(finished));
    }
    Ok(())
}
