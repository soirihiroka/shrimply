use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use panko_core::time_from_sample_frame;
use shrimply_project_document::project::Time;
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureOption, DeviceFeatureValue,
    LiveDeviceDescriptor, LiveMediaKind, LiveTelemetryMap, RecordedFeatureTelemetry,
};
use uuid::Uuid;

use super::device::{connect_host, select_rate_config};
use super::{AtomicF32, CHANNELS, codec, output::write_frame};

const LIVE_MIC_GAIN_MIN_DB: f32 = -24.0;
const LIVE_MIC_GAIN_MAX_DB: f32 = 24.0;
const AGC_TARGET_DBFS: f32 = -18.0;
const AGC_NOISE_FLOOR_DBFS: f32 = -55.0;
const AGC_ATTACK_ALPHA: f32 = 0.25;
const AGC_RELEASE_ALPHA: f32 = 0.06;
const TELEMETRY_CHANGE_THRESHOLD_DB: f32 = 0.25;
const RECORDING_OPUS_BIT_RATE: usize = 96_000;

static LIVE_AUDIO_PEAKS: LazyLock<Mutex<HashMap<Uuid, f32>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct FinishedRecording {
    pub path: PathBuf,
    pub duration: Time,
    pub recorded_telemetry: RecordedFeatureTelemetry,
}

pub struct MicRecordingSnapshot {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

fn named_input_devices(
    host: &cpal::Host,
) -> Result<impl Iterator<Item = (String, String, cpal::Device)>, String> {
    Ok(host
        .input_devices()
        .map_err(|e| e.to_string())?
        .filter_map(|d| {
            Some((
                d.id().ok()?.to_string(),
                d.description().ok()?.name().to_owned(),
                d,
            ))
        }))
}

pub fn input_devices() -> Result<Vec<(String, String)>, String> {
    Ok(named_input_devices(&connect_host()?)?
        .map(|(id, name, _)| (id, name))
        .collect())
}

pub fn set_live_audio_peak_db(item_id: Uuid, peak_db: f32) {
    if let Ok(mut peaks) = LIVE_AUDIO_PEAKS.try_lock() {
        peaks.insert(item_id, peak_db);
    }
}

pub fn live_audio_peak_db(item_id: Uuid) -> Option<f32> {
    LIVE_AUDIO_PEAKS.lock().ok()?.get(&item_id).copied()
}

pub fn clear_live_audio_peak(item_id: Uuid) {
    if let Ok(mut peaks) = LIVE_AUDIO_PEAKS.lock() {
        peaks.remove(&item_id);
    }
}

fn feature(
    id: &str,
    label: &str,
    kind: DeviceFeatureKind,
    current: Option<DeviceFeatureValue>,
) -> DeviceFeatureDescriptor {
    DeviceFeatureDescriptor {
        id: id.into(),
        label: label.into(),
        kind,
        current,
        keyframeable: false,
        auto_feature_id: None,
        read_only: false,
    }
}

fn probe_device_features(device: &cpal::Device) -> Vec<DeviceFeatureDescriptor> {
    let Ok(default) = device.default_input_config() else {
        return Vec::new();
    };
    let mut rates = vec![default.sample_rate()];
    if let Ok(configs) = device.supported_input_configs() {
        for range in configs.filter(|r| {
            r.channels() == default.channels() && r.sample_format() == default.sample_format()
        }) {
            let (min, max) = (range.min_sample_rate(), range.max_sample_rate());
            rates.extend([min, max]);
            rates.extend(
                [44_100, 48_000, 96_000]
                    .into_iter()
                    .filter(|r| (min..=max).contains(r)),
            );
        }
    }
    rates.sort_unstable();
    rates.dedup();

    let mut channel_options = vec![
        DeviceFeatureOption::new("auto", "Auto"),
        DeviceFeatureOption::new("mono_mix", "Mono (Mix)"),
    ];
    if default.channels() >= 2 {
        channel_options.extend([
            DeviceFeatureOption::new("mono_left", "Mono (Left)"),
            DeviceFeatureOption::new("mono_right", "Mono (Right)"),
            DeviceFeatureOption::new("stereo", "Stereo"),
        ]);
    }
    let rate_options = std::iter::once(DeviceFeatureOption::new("", "Device Default"))
        .chain(
            rates
                .into_iter()
                .map(|r| DeviceFeatureOption::new(r.to_string(), format!("{r} Hz"))),
        )
        .collect();

    let choice = |id, label, options, default: String| {
        feature(
            id,
            label,
            DeviceFeatureKind::Choice {
                options,
                default: default.clone(),
            },
            Some(DeviceFeatureValue::Choice(default)),
        )
    };
    let mut gain = feature(
        "gain_db",
        "Gain",
        DeviceFeatureKind::Float {
            min: f64::from(LIVE_MIC_GAIN_MIN_DB),
            max: f64::from(LIVE_MIC_GAIN_MAX_DB),
            step: 0.5,
            default: 0.0,
            unit: Some("dB".into()),
        },
        Some(DeviceFeatureValue::Float(0.0)),
    );
    gain.keyframeable = true;
    gain.auto_feature_id = Some("auto_gain".into());

    let mut level = feature(
        "input_level_db",
        "Input Level",
        DeviceFeatureKind::Float {
            min: -96.0,
            max: 0.0,
            step: 0.1,
            default: -96.0,
            unit: Some("dBFS".into()),
        },
        Some(DeviceFeatureValue::Float(-96.0)),
    );
    level.keyframeable = true;
    level.read_only = true;

    vec![
        feature(
            "auto_gain",
            "Shrimply Automatic Gain",
            DeviceFeatureKind::Bool { default: false },
            None,
        ),
        gain,
        choice("channel_mode", "Channels", channel_options, "auto".into()),
        choice("sample_rate", "Sample Rate", rate_options, String::new()),
        level,
    ]
}

pub fn local_audio_devices() -> Vec<LiveDeviceDescriptor> {
    let Ok(host) = connect_host() else {
        return Vec::new();
    };
    let describe = |id: String, name: String, device: &cpal::Device| LiveDeviceDescriptor {
        id,
        name,
        features: probe_device_features(device),
        media: LiveMediaKind::Audio,
        device_type: "cpal_microphone".into(),
    };
    let default = host
        .default_input_device()
        .map(|d| describe(String::new(), "Default Audio Input".into(), &d));
    let devices = named_input_devices(&host)
        .into_iter()
        .flatten()
        .map(|(id, name, d)| describe(id, name, &d));
    default.into_iter().chain(devices).collect()
}

fn resolve_input_device(host: &cpal::Host, source: Option<&str>) -> Result<cpal::Device, String> {
    match source {
        Some(source) if !source.is_empty() => {
            let id = source.parse().map_err(|e: cpal::Error| e.to_string())?;
            host.device_by_id(&id)
                .ok_or_else(|| "The selected audio input is unavailable".to_string())
        }
        _ => host
            .default_input_device()
            .ok_or_else(|| "No default audio input device".to_string()),
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum ChannelMode {
    #[default]
    Auto = 0,
    MonoMix = 1,
    MonoLeft = 2,
    MonoRight = 3,
    Stereo = 4,
}

impl ChannelMode {
    fn parse(mode: &str) -> Self {
        match mode {
            "mono_mix" => Self::MonoMix,
            "mono_left" => Self::MonoLeft,
            "mono_right" => Self::MonoRight,
            "stereo" => Self::Stereo,
            _ => Self::Auto,
        }
    }

    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::MonoMix,
            2 => Self::MonoLeft,
            3 => Self::MonoRight,
            4 => Self::Stereo,
            _ => Self::Auto,
        }
    }
}

#[derive(Default)]
struct LiveMicTelemetryRecorder {
    next_sample_frame: u64,
    last_gain_db: Option<f32>,
    last_level_db: Option<f32>,
    log: RecordedFeatureTelemetry,
}

impl LiveMicTelemetryRecorder {
    fn record(
        &mut self,
        frame_index: u64,
        sample_rate: u32,
        gain_db: f32,
        level_db: f32,
        force: bool,
    ) {
        if !force && frame_index < self.next_sample_frame {
            return;
        }
        self.next_sample_frame = frame_index.saturating_add(u64::from((sample_rate / 10).max(1)));
        let time = time_from_sample_frame(frame_index.min(i64::MAX as u64), sample_rate.max(1));
        let mut record_metric = |last: &mut Option<f32>, key: &str, value: f32| {
            if force
                || last.is_none_or(|prev| (value - prev).abs() >= TELEMETRY_CHANGE_THRESHOLD_DB)
            {
                *last = Some(value);
                self.log
                    .entry(key.into())
                    .or_default()
                    .push((time, DeviceFeatureValue::Float(f64::from(value))));
            }
        };
        record_metric(&mut self.last_gain_db, "gain_db", gain_db);
        record_metric(&mut self.last_level_db, "input_level_db", level_db);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveMicConfig {
    sample_rate: Option<u32>,
    auto_gain: bool,
    gain_db: Option<f32>,
    channel_mode: ChannelMode,
}

impl LiveMicConfig {
    pub fn from_features(features: &LiveTelemetryMap) -> Self {
        Self {
            sample_rate: features
                .get("sample_rate")
                .and_then(DeviceFeatureValue::as_str)
                .and_then(|r| r.parse().ok()),
            auto_gain: features
                .get("auto_gain")
                .and_then(DeviceFeatureValue::as_bool)
                .unwrap_or(false),
            gain_db: features.get("gain_db").and_then(DeviceFeatureValue::as_f32),
            channel_mode: features
                .get("channel_mode")
                .and_then(DeviceFeatureValue::as_str)
                .map_or(ChannelMode::Auto, ChannelMode::parse),
        }
    }

    pub fn sample_rate(&self) -> Option<u32> {
        self.sample_rate
    }
}

#[derive(Default)]
struct LiveMicCapture {
    samples: Vec<f32>,
    telemetry: LiveMicTelemetryRecorder,
}

struct LiveMicShared {
    item_id: Uuid,
    sample_rate: u32,
    input_failed: AtomicBool,
    recording: AtomicBool,
    monitor: AtomicBool,
    auto_gain: AtomicBool,
    manual_gain_active: AtomicBool,
    manual_gain_db: AtomicF32,
    effective_gain_db: AtomicF32,
    input_level_db: AtomicF32,
    channel_mode: AtomicU8,
    capture: Mutex<Option<LiveMicCapture>>,
    monitor_ring: Mutex<VecDeque<f32>>,
}

pub struct LiveMicSession {
    item_id: Uuid,
    _input_stream: cpal::Stream,
    monitor_stream: std::cell::OnceCell<Option<cpal::Stream>>,
    shared: Arc<LiveMicShared>,
    sample_rate: u32,
}

impl LiveMicSession {
    pub fn start(
        item_id: Uuid,
        source: Option<&str>,
        config: &LiveMicConfig,
    ) -> Result<Self, String> {
        let host = connect_host()?;
        let device = resolve_input_device(&host, source)?;
        let default_config = device.default_input_config().map_err(|e| e.to_string())?;
        let selected = match config.sample_rate {
            Some(rate) => select_rate_config(
                default_config,
                device.supported_input_configs().into_iter().flatten(),
                rate,
            ),
            None => default_config,
        };
        let stream_cfg = selected.config();
        let sample_rate = stream_cfg.sample_rate;
        let initial_gain_db = config
            .gain_db
            .unwrap_or(0.0)
            .clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB);
        let shared = Arc::new(LiveMicShared {
            item_id,
            sample_rate,
            input_failed: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            monitor: AtomicBool::new(false),
            auto_gain: AtomicBool::new(config.auto_gain),
            manual_gain_active: AtomicBool::new(config.gain_db.is_some()),
            manual_gain_db: AtomicF32::new(initial_gain_db),
            effective_gain_db: AtomicF32::new(initial_gain_db),
            input_level_db: AtomicF32::new(-96.0),
            channel_mode: AtomicU8::new(config.channel_mode as u8),
            capture: Mutex::new(None),
            monitor_ring: Mutex::new(VecDeque::with_capacity(sample_rate as usize / 2 * CHANNELS)),
        });
        let input_stream = build_live_input_stream(
            &device,
            &stream_cfg,
            selected.sample_format(),
            stream_cfg.channels as usize,
            shared.clone(),
        )?;
        input_stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            item_id,
            _input_stream: input_stream,
            monitor_stream: std::cell::OnceCell::new(),
            shared,
            sample_rate,
        })
    }

    pub fn apply_config(&self, config: &LiveMicConfig) {
        self.shared
            .auto_gain
            .store(config.auto_gain, Ordering::Relaxed);
        if let Some(db) = config.gain_db {
            self.shared.manual_gain_db.store(
                db.clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB),
                Ordering::Relaxed,
            );
        }
        self.shared
            .manual_gain_active
            .store(config.gain_db.is_some(), Ordering::Release);
        self.shared
            .channel_mode
            .store(config.channel_mode as u8, Ordering::Relaxed);
    }

    pub fn input_failed(&self) -> bool {
        self.shared.input_failed.load(Ordering::Acquire)
    }

    pub fn set_monitor(&self, enabled: bool) {
        let enabled = enabled
            && self
                .monitor_stream
                .get_or_init(|| {
                    let host = connect_host().ok()?;
                    build_monitor_output_stream(&host, self.shared.clone()).ok()
                })
                .is_some();
        self.shared.monitor.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut ring) = self.shared.monitor_ring.lock() {
            ring.clear();
        }
    }

    pub fn current_telemetry(&self) -> LiveTelemetryMap {
        let gain_db = self.shared.effective_gain_db.load(Ordering::Relaxed);
        let level_db = self.shared.input_level_db.load(Ordering::Relaxed);
        LiveTelemetryMap::from([
            (
                "gain_db".into(),
                DeviceFeatureValue::Float(f64::from(gain_db)),
            ),
            (
                "input_level_db".into(),
                DeviceFeatureValue::Float(f64::from(level_db)),
            ),
        ])
    }

    pub fn begin_recording(&self) {
        if let Ok(mut capture) = self.shared.capture.lock() {
            *capture = Some(LiveMicCapture::default());
            self.shared.recording.store(true, Ordering::Release);
        }
    }

    pub fn finish_recording(&self) -> Result<FinishedRecording, String> {
        self.shared.recording.store(false, Ordering::Release);
        let capture = self
            .shared
            .capture
            .lock()
            .map_err(|_| "Live microphone buffer died".to_string())?
            .take()
            .ok_or("No active microphone recording")?;
        if capture.samples.len() < CHANNELS {
            return Err("Recording captured no audio".to_string());
        }
        let frames = u64::try_from(
            i64::try_from(capture.samples.len() / CHANNELS)
                .map_err(|_| "Recorded audio is too long".to_string())?,
        )
        .expect("non-negative frame count");
        let path =
            shrimply_path_core::recording_directory()?.join(format!("{}.opus", Uuid::new_v4()));
        codec::stage_opus_file(&path, true, |staged| {
            codec::encode_audio(
                staged,
                &capture.samples,
                self.sample_rate,
                codec::EncodeCodec::Opus {
                    bit_rate: RECORDING_OPUS_BIT_RATE,
                },
            )
        })?;
        Ok(FinishedRecording {
            path,
            duration: time_from_sample_frame(frames, self.sample_rate.max(1)),
            recorded_telemetry: capture.telemetry.log,
        })
    }

    pub fn recorded_snapshot(&self) -> MicRecordingSnapshot {
        let samples = self
            .shared
            .capture
            .lock()
            .ok()
            .and_then(|c| c.as_ref().map(|c| c.samples.clone()))
            .unwrap_or_default();
        MicRecordingSnapshot {
            samples,
            sample_rate: self.sample_rate,
        }
    }
}

impl Drop for LiveMicSession {
    fn drop(&mut self) {
        self.shared.recording.store(false, Ordering::Release);
        self.shared.monitor.store(false, Ordering::Release);
        clear_live_audio_peak(self.item_id);
    }
}

fn build_monitor_output_stream(
    host: &cpal::Host,
    shared: Arc<LiveMicShared>,
) -> Result<cpal::Stream, String> {
    let device = host
        .default_output_device()
        .ok_or("No default output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    let channels = (config.channels as usize).max(1);
    macro_rules! build_mon {
        ($ty:ty) => {
            device.build_output_stream(
                config,
                move |out: &mut [$ty], _| {
                    let silence = <$ty>::from_sample(0.0_f32);
                    if !shared.monitor.load(Ordering::Relaxed) {
                        out.fill(silence);
                        return;
                    }
                    let Ok(mut ring) = shared.monitor_ring.try_lock() else {
                        out.fill(silence);
                        return;
                    };
                    for frame in out.chunks_mut(channels) {
                        let left = ring.pop_front().unwrap_or(0.0);
                        let right = ring.pop_front().unwrap_or(left);
                        write_frame(frame, left, right);
                    }
                },
                |error| tracing::debug!("Live mic monitor stream error: {error}"),
                None,
            )
        };
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build_mon!(f32),
        cpal::SampleFormat::I16 => build_mon!(i16),
        cpal::SampleFormat::U16 => build_mon!(u16),
        other => return Err(format!("Unsupported audio monitor sample format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn build_live_input_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    input_channels: usize,
    shared: Arc<LiveMicShared>,
) -> Result<cpal::Stream, String> {
    macro_rules! dispatch {
        ($($fmt:ident => $ty:ty),+ $(,)?) => {
            match sample_format {
                $(cpal::SampleFormat::$fmt => build_typed_live_input_stream::<$ty>(device, config, input_channels, shared),)+
                other => Err(format!("Unsupported audio input sample format {other:?}")),
            }
        };
    }
    dispatch!(
        F32 => f32, F64 => f64, I16 => i16, I24 => cpal::I24, I32 => i32,
        U16 => u16, I8 => i8, I64 => i64, U8 => u8, U32 => u32, U64 => u64,
    )
}

#[inline]
fn amplitude_to_dbfs(amp: f32) -> f32 {
    if amp > 1e-6 {
        20.0 * amp.log10()
    } else {
        -96.0
    }
}

fn process_live_input(shared: &LiveMicShared, agc_gain_db: &mut f32, buf: &mut [f32]) {
    const MAX_MONITOR_SAMPLES: usize = 48_000;
    let mode = ChannelMode::from_u8(shared.channel_mode.load(Ordering::Relaxed));
    let record = shared.recording.load(Ordering::Acquire);
    let monitor = shared.monitor.load(Ordering::Relaxed);
    let effective_gain_db = if shared.manual_gain_active.load(Ordering::Acquire) {
        *agc_gain_db = shared.manual_gain_db.load(Ordering::Relaxed);
        *agc_gain_db
    } else if shared.auto_gain.load(Ordering::Relaxed) {
        if !buf.is_empty() {
            let sum_sq: f64 = buf.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
            let rms_db = amplitude_to_dbfs((sum_sq / buf.len() as f64).sqrt() as f32);
            if rms_db > AGC_NOISE_FLOOR_DBFS {
                let target =
                    (AGC_TARGET_DBFS - rms_db).clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB);
                let alpha = if target < *agc_gain_db {
                    AGC_ATTACK_ALPHA
                } else {
                    AGC_RELEASE_ALPHA
                };
                *agc_gain_db += (target - *agc_gain_db) * alpha;
            }
        }
        agc_gain_db.clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB)
    } else {
        *agc_gain_db = 0.0;
        0.0
    };
    shared
        .effective_gain_db
        .store(effective_gain_db, Ordering::Relaxed);
    let gain = super::effects::db_gain(effective_gain_db);

    let mut peak = 0.0_f32;
    for ch in buf.as_chunks_mut::<CHANNELS>().0 {
        let (l, r) = match mode {
            ChannelMode::MonoMix => {
                let m = (ch[0] + ch[1]) * 0.5;
                (m, m)
            }
            ChannelMode::MonoLeft => (ch[0], ch[0]),
            ChannelMode::MonoRight => (ch[1], ch[1]),
            ChannelMode::Auto | ChannelMode::Stereo => (ch[0], ch[1]),
        };
        ch[0] = (l * gain).clamp(-1.0, 1.0);
        ch[1] = (r * gain).clamp(-1.0, 1.0);
        peak = peak.max(ch[0].abs()).max(ch[1].abs());
    }
    let peak_db = amplitude_to_dbfs(peak);
    shared.input_level_db.store(peak_db, Ordering::Relaxed);
    set_live_audio_peak_db(shared.item_id, peak_db);
    if record
        && !buf.is_empty()
        && let Ok(mut capture) = shared.capture.lock()
        && let Some(capture) = capture.as_mut()
    {
        let frame = (capture.samples.len() / CHANNELS) as u64;
        capture.telemetry.record(
            frame,
            shared.sample_rate,
            effective_gain_db,
            peak_db,
            frame == 0,
        );
        capture.samples.extend_from_slice(buf);
    }
    if monitor
        && !buf.is_empty()
        && let Ok(mut ring) = shared.monitor_ring.try_lock()
    {
        let keep = &buf[buf.len().saturating_sub(MAX_MONITOR_SAMPLES)..];
        let overflow = ring
            .len()
            .saturating_add(keep.len())
            .saturating_sub(MAX_MONITOR_SAMPLES);
        let drop_len = overflow.min(ring.len());
        ring.drain(..drop_len);
        ring.extend(keep.iter().copied());
    }
}

fn build_typed_live_input_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    input_channels: usize,
    shared: Arc<LiveMicShared>,
) -> Result<cpal::Stream, String>
where
    T: Sample + SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let error_state = Arc::clone(&shared);
    let mut agc_gain_db = 0.0_f32;
    let mut buf = Vec::new();
    device
        .build_input_stream(
            *config,
            move |data: &[T], _| {
                if input_channels == 0 {
                    return;
                }
                buf.clear();
                for frame in data.chunks(input_channels) {
                    let l: f32 = frame.first().copied().map(Sample::to_sample).unwrap_or(0.0);
                    let r: f32 = frame.get(1).copied().map(Sample::to_sample).unwrap_or(l);
                    buf.extend([l, r]);
                }
                process_live_input(&shared, &mut agc_gain_db, &mut buf);
            },
            move |error| {
                error_state.input_failed.store(true, Ordering::Release);
                tracing::error!("Live microphone input stream error: {error}");
            },
            None,
        )
        .map_err(|e| e.to_string())
}

pub struct GeneratedOpus {
    directory: tempfile::TempDir,
    path: PathBuf,
    pub duration: Time,
}

impl GeneratedOpus {
    pub fn save(project_directory: &Path, filename: &str, wav: &[u8]) -> Result<Self, String> {
        if Path::new(filename).file_name() != Some(filename.as_ref()) {
            return Err("Invalid generated speech filename".to_string());
        }
        if !wav.starts_with(b"RIFF") || wav.get(8..12) != Some(b"WAVE") {
            return Err("Server returned invalid WAV audio".to_string());
        }
        let root = project_directory.join("media/tts");
        fs::create_dir_all(&root)
            .map_err(|e| format!("Could not create {}: {e}", root.display()))?;
        let directory = tempfile::Builder::new()
            .prefix("")
            .tempdir_in(&root)
            .map_err(|e| format!("Could not stage generated speech: {e}"))?;
        let path = directory.path().join(filename);
        let duration = codec::stage_opus_file(&path, true, |staged| {
            let duration =
                codec::transcode_bytes_to_opus(wav, "wav", staged, None, RECORDING_OPUS_BIT_RATE)?;
            if duration <= Time::ZERO {
                return Err("Generated file has no valid audio".to_string());
            }
            Ok(duration)
        })?;
        Ok(Self {
            directory,
            path,
            duration,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn asset(&self) -> crate::project::Asset {
        self.path().into()
    }

    pub fn keep(self) {
        let _ = self.directory.keep();
    }
}
