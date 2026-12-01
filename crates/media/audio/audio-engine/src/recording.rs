use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use cached::{Cached, stores::LruCache};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use ffmpeg::{ChannelLayout, codec, encoder, format, frame};
use ffmpeg_next as ffmpeg;
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_project_document::project::Time;
use shrimply_project_types::{
    DeviceFeatureDescriptor, DeviceFeatureKind, DeviceFeatureOption, DeviceFeatureValue,
    LiveDeviceDescriptor, LiveMediaKind, LiveTelemetryMap, RecordedFeatureTelemetry,
};
use uuid::Uuid;

pub const LIVE_MIC_GAIN_MIN_DB: f32 = -24.0;
pub const LIVE_MIC_GAIN_MAX_DB: f32 = 24.0;
const AGC_TARGET_DBFS: f32 = -18.0;
const AGC_NOISE_FLOOR_DBFS: f32 = -55.0;
const AGC_ATTACK_ALPHA: f32 = 0.25;
const AGC_RELEASE_ALPHA: f32 = 0.06;
const TELEMETRY_CHANGE_THRESHOLD_DB: f32 = 0.25;

const CHANNELS: usize = 2;
const OPUS_RATE: u32 = 48_000;
const TTS_REFERENCE_RATE: u32 = 24_000;
const TTS_REFERENCE_MAX_SECONDS: usize = 15;
const TTS_REFERENCE_CACHE_ENTRIES: usize = 4;
const WAV_HEADER_BYTES: usize = 44;
const WAV_FORMAT_FLOAT: u16 = 3;
const WAV_BITS_PER_SAMPLE: u16 = 32;

static TTS_REFERENCE_WAV_CACHE: LazyLock<Mutex<LruCache<AssetSnapshot, Vec<u8>>>> =
    LazyLock::new(|| {
        Mutex::new(
            LruCache::builder()
                .max_size(TTS_REFERENCE_CACHE_ENTRIES)
                .build()
                .expect("valid TTS reference WAV cache size"),
        )
    });

pub struct MicRecording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
}

pub struct FinishedRecording {
    pub path: PathBuf,
    pub duration: Time,
    pub recorded_telemetry: RecordedFeatureTelemetry,
}

pub struct MicRecordingSnapshot {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

pub fn input_devices() -> Result<Vec<(String, String)>, String> {
    let host = super::host::connect()?;
    let devices = host.input_devices().map_err(|error| error.to_string())?;
    Ok(devices
        .filter_map(|device| {
            Some((
                device.id().ok()?.to_string(),
                device.description().ok()?.name().into(),
            ))
        })
        .collect())
}

static LIVE_AUDIO_PEAKS: LazyLock<Mutex<HashMap<Uuid, f32>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn set_live_audio_peak_db(item_id: Uuid, peak_db: f32) {
    if let Ok(mut peaks) = LIVE_AUDIO_PEAKS.lock() {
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

fn probe_device_features(device: &cpal::Device) -> Vec<DeviceFeatureDescriptor> {
    let Ok(default) = device.default_input_config() else {
        return Vec::new();
    };
    let mut rates = vec![default.sample_rate()];
    if let Ok(configs) = device.supported_input_configs() {
        for range in configs.filter(|range| {
            range.channels() == default.channels()
                && range.sample_format() == default.sample_format()
        }) {
            rates.extend([range.min_sample_rate(), range.max_sample_rate()]);
            rates.extend([44_100, 48_000, 96_000].into_iter().filter(|&rate| {
                (range.min_sample_rate()..=range.max_sample_rate()).contains(&rate)
            }));
        }
    }
    rates.sort_unstable();
    rates.dedup();

    let mut channel_options = vec![
        DeviceFeatureOption::new("auto", "Auto"),
        DeviceFeatureOption::new("mono_mix", "Mono (Mix)"),
    ];
    if default.channels() >= 2 {
        channel_options.push(DeviceFeatureOption::new("mono_left", "Mono (Left)"));
        channel_options.push(DeviceFeatureOption::new("mono_right", "Mono (Right)"));
        channel_options.push(DeviceFeatureOption::new("stereo", "Stereo"));
    }

    let mut rate_options = vec![DeviceFeatureOption::new("", "Device Default")];
    for rate in rates {
        rate_options.push(DeviceFeatureOption::new(
            rate.to_string(),
            format!("{rate} Hz"),
        ));
    }

    vec![
        DeviceFeatureDescriptor {
            id: "auto_gain".into(),
            label: "Shrimply Automatic Gain".into(),
            kind: DeviceFeatureKind::Bool { default: false },
            current: None,
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        },
        DeviceFeatureDescriptor {
            id: "gain_db".into(),
            label: "Gain".into(),
            kind: DeviceFeatureKind::Float {
                min: f64::from(LIVE_MIC_GAIN_MIN_DB),
                max: f64::from(LIVE_MIC_GAIN_MAX_DB),
                step: 0.5,
                default: 0.0,
                unit: Some("dB".into()),
            },
            current: Some(DeviceFeatureValue::Float(0.0)),
            keyframeable: true,
            auto_feature_id: Some("auto_gain".into()),
            read_only: false,
        },
        DeviceFeatureDescriptor {
            id: "channel_mode".into(),
            label: "Channels".into(),
            kind: DeviceFeatureKind::Choice {
                options: channel_options,
                default: "auto".into(),
            },
            current: Some(DeviceFeatureValue::Choice("auto".into())),
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        },
        DeviceFeatureDescriptor {
            id: "sample_rate".into(),
            label: "Sample Rate".into(),
            kind: DeviceFeatureKind::Choice {
                options: rate_options,
                default: String::new(),
            },
            current: Some(DeviceFeatureValue::Choice(String::new())),
            keyframeable: false,
            auto_feature_id: None,
            read_only: false,
        },
        DeviceFeatureDescriptor {
            id: "input_level_db".into(),
            label: "Input Level".into(),
            kind: DeviceFeatureKind::Float {
                min: -96.0,
                max: 0.0,
                step: 0.1,
                default: -96.0,
                unit: Some("dBFS".into()),
            },
            current: Some(DeviceFeatureValue::Float(-96.0)),
            keyframeable: true,
            auto_feature_id: None,
            read_only: true,
        },
    ]
}

pub fn local_audio_devices() -> Vec<LiveDeviceDescriptor> {
    let Ok(host) = super::host::connect() else {
        return Vec::new();
    };
    let default = host
        .default_input_device()
        .map(|device| LiveDeviceDescriptor {
            id: String::new(),
            name: "Default Audio Input".into(),
            features: probe_device_features(&device),
            media: LiveMediaKind::Audio,
            device_type: "cpal_microphone".into(),
        });
    let devices = host.input_devices().into_iter().flatten();
    default
        .into_iter()
        .chain(devices.filter_map(|device| {
            Some(LiveDeviceDescriptor {
                id: device.id().ok()?.to_string(),
                name: device.description().ok()?.name().to_owned(),
                features: probe_device_features(&device),
                media: LiveMediaKind::Audio,
                device_type: "cpal_microphone".into(),
            })
        }))
        .collect()
}

fn resolve_input_device(host: &cpal::Host, source: Option<&str>) -> Result<cpal::Device, String> {
    match source {
        Some(source) if !source.is_empty() => {
            let id = source
                .parse()
                .map_err(|error: cpal::Error| error.to_string())?;
            host.device_by_id(&id)
                .ok_or_else(|| "The selected audio input is unavailable".to_string())
        }
        _ => host
            .default_input_device()
            .ok_or_else(|| "No default audio input device".to_string()),
    }
}

fn encode_channel_mode(mode: &str) -> u8 {
    match mode {
        "mono_mix" => 1,
        "mono_left" => 2,
        "mono_right" => 3,
        "stereo" => 4,
        _ => 0,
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
        let step = u64::from((sample_rate / 10).max(1));
        self.next_sample_frame = frame_index.saturating_add(step);
        let time = Time::from_fraction(
            i64::try_from(frame_index).unwrap_or(i64::MAX),
            i64::from(sample_rate.max(1)),
        );
        if force
            || self
                .last_gain_db
                .is_none_or(|prev| (gain_db - prev).abs() >= TELEMETRY_CHANGE_THRESHOLD_DB)
        {
            self.last_gain_db = Some(gain_db);
            self.log
                .entry("gain_db".into())
                .or_default()
                .push((time, DeviceFeatureValue::Float(f64::from(gain_db))));
        }
        if force
            || self
                .last_level_db
                .is_none_or(|prev| (level_db - prev).abs() >= TELEMETRY_CHANGE_THRESHOLD_DB)
        {
            self.last_level_db = Some(level_db);
            self.log
                .entry("input_level_db".into())
                .or_default()
                .push((time, DeviceFeatureValue::Float(f64::from(level_db))));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMicConfig {
    sample_rate: Option<u32>,
    auto_gain: bool,
    gain_db: Option<f32>,
    channel_mode: u8,
}

impl LiveMicConfig {
    pub fn from_features(features: &LiveTelemetryMap) -> Self {
        Self {
            sample_rate: features
                .get("sample_rate")
                .and_then(DeviceFeatureValue::as_str)
                .and_then(|rate| rate.parse().ok()),
            auto_gain: features
                .get("auto_gain")
                .and_then(DeviceFeatureValue::as_bool)
                .unwrap_or(false),
            gain_db: features.get("gain_db").and_then(DeviceFeatureValue::as_f32),
            channel_mode: features
                .get("channel_mode")
                .and_then(DeviceFeatureValue::as_str)
                .map_or(0, encode_channel_mode),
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
    manual_gain_db_bits: AtomicU32,
    effective_gain_db_bits: AtomicU32,
    input_level_db_bits: AtomicU32,
    channel_mode: AtomicU8,
    capture: Mutex<Option<LiveMicCapture>>,
    monitor_ring: Mutex<VecDeque<f32>>,
}

pub struct LiveMicSession {
    item_id: Uuid,
    _input_stream: cpal::Stream,
    _monitor_stream: Option<cpal::Stream>,
    shared: Arc<LiveMicShared>,
    sample_rate: u32,
}

impl LiveMicSession {
    pub fn start(
        item_id: Uuid,
        source: Option<&str>,
        config: &LiveMicConfig,
    ) -> Result<Self, String> {
        let LiveMicConfig {
            sample_rate: requested_sample_rate,
            auto_gain,
            gain_db: manual_gain_db,
            channel_mode,
        } = *config;
        let host = super::host::connect()?;
        let device = resolve_input_device(&host, source)?;
        let default_config = device
            .default_input_config()
            .map_err(|error| error.to_string())?;
        let mut config = default_config.config();
        if let Some(rate) = requested_sample_rate
            && device
                .supported_input_configs()
                .ok()
                .is_some_and(|mut cfgs| {
                    cfgs.any(|r| {
                        r.channels() == default_config.channels()
                            && r.sample_format() == default_config.sample_format()
                            && (r.min_sample_rate()..=r.max_sample_rate()).contains(&rate)
                    })
                })
        {
            config.sample_rate = rate;
        }
        let input_channels = config.channels as usize;
        let sample_rate = config.sample_rate;
        let initial_gain_db = manual_gain_db
            .unwrap_or(0.0)
            .clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB);
        let shared = Arc::new(LiveMicShared {
            item_id,
            sample_rate,
            input_failed: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            monitor: AtomicBool::new(false),
            auto_gain: AtomicBool::new(auto_gain),
            manual_gain_active: AtomicBool::new(manual_gain_db.is_some()),
            manual_gain_db_bits: AtomicU32::new(initial_gain_db.to_bits()),
            effective_gain_db_bits: AtomicU32::new(initial_gain_db.to_bits()),
            input_level_db_bits: AtomicU32::new((-96.0_f32).to_bits()),
            channel_mode: AtomicU8::new(channel_mode),
            capture: Mutex::new(None),
            monitor_ring: Mutex::new(VecDeque::with_capacity(sample_rate as usize / 2 * CHANNELS)),
        });
        let input_stream = build_live_input_stream(
            &device,
            &config,
            default_config.sample_format(),
            input_channels,
            shared.clone(),
        )?;
        input_stream.play().map_err(|error| error.to_string())?;
        let monitor_stream = build_monitor_output_stream(&host, shared.clone()).ok();
        Ok(Self {
            item_id,
            _input_stream: input_stream,
            _monitor_stream: monitor_stream,
            shared,
            sample_rate,
        })
    }

    pub fn apply_config(&self, config: &LiveMicConfig) {
        self.set_auto_gain(config.auto_gain);
        self.set_manual_gain_db(config.gain_db);
        self.shared
            .channel_mode
            .store(config.channel_mode, Ordering::Relaxed);
    }

    pub fn input_failed(&self) -> bool {
        self.shared.input_failed.load(Ordering::Acquire)
    }

    fn set_auto_gain(&self, enabled: bool) {
        self.shared.auto_gain.store(enabled, Ordering::Relaxed);
    }

    fn set_manual_gain_db(&self, gain_db: Option<f32>) {
        match gain_db {
            Some(db) => {
                let clamped = db.clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB);
                self.shared
                    .manual_gain_db_bits
                    .store(clamped.to_bits(), Ordering::Relaxed);
                self.shared
                    .manual_gain_active
                    .store(true, Ordering::Release);
            }
            None => {
                self.shared
                    .manual_gain_active
                    .store(false, Ordering::Release);
            }
        }
    }

    pub fn set_monitor(&self, enabled: bool) {
        self.shared.monitor.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut ring) = self.shared.monitor_ring.lock() {
            ring.clear();
        }
    }

    pub fn current_telemetry(&self) -> LiveTelemetryMap {
        let mut map = LiveTelemetryMap::new();
        let gain_db = f32::from_bits(self.shared.effective_gain_db_bits.load(Ordering::Relaxed));
        let level_db = f32::from_bits(self.shared.input_level_db_bits.load(Ordering::Relaxed));
        map.insert(
            "gain_db".into(),
            DeviceFeatureValue::Float(f64::from(gain_db)),
        );
        map.insert(
            "input_level_db".into(),
            DeviceFeatureValue::Float(f64::from(level_db)),
        );
        map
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
        let samples = capture.samples;
        let recorded_telemetry = capture.telemetry.log;
        let frames = samples.len() / CHANNELS;
        if samples.len() < CHANNELS {
            return Err("Recording captured no audio".to_string());
        }
        let directory = shrimply_path_core::recording_directory()?;
        let path = directory.join(format!("{}.opus", Uuid::new_v4()));
        publish_opus(&path, |staged| {
            write_opus(staged, &samples, self.sample_rate)
        })?;
        let duration = Time::from_fraction(
            i64::try_from(frames).map_err(|_| "Recorded audio is too long".to_string())?,
            i64::from(self.sample_rate.max(1)),
        );
        Ok(FinishedRecording {
            path,
            duration,
            recorded_telemetry,
        })
    }

    pub fn recorded_snapshot(&self) -> MicRecordingSnapshot {
        let samples = self
            .shared
            .capture
            .lock()
            .map(|capture| {
                capture
                    .as_ref()
                    .map_or_else(Vec::new, |capture| capture.samples.clone())
            })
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
    let output_config = device
        .default_output_config()
        .map_err(|error| error.to_string())?;
    let config = output_config.config();
    let channels = config.channels as usize;
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [f32], _| {
                if !shared.monitor.load(Ordering::Relaxed) {
                    out.fill(0.0);
                    return;
                }
                let Ok(mut ring) = shared.monitor_ring.lock() else {
                    out.fill(0.0);
                    return;
                };
                for frame in out.chunks_mut(channels.max(1)) {
                    let left = ring.pop_front().unwrap_or(0.0);
                    let right = ring.pop_front().unwrap_or(left);
                    if let Some(slot) = frame.first_mut() {
                        *slot = left;
                    }
                    if let Some(slot) = frame.get_mut(1) {
                        *slot = right;
                    }
                    for slot in frame.iter_mut().skip(2) {
                        *slot = 0.0;
                    }
                }
            },
            |error| tracing::debug!("Live mic monitor stream error: {error}"),
            None,
        )
        .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(stream)
}

fn build_live_input_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    input_channels: usize,
    shared: Arc<LiveMicShared>,
) -> Result<cpal::Stream, String> {
    match sample_format {
        cpal::SampleFormat::F32 => {
            build_typed_live_input_stream::<f32>(device, config, input_channels, shared)
        }
        cpal::SampleFormat::F64 => {
            build_typed_live_input_stream::<f64>(device, config, input_channels, shared)
        }
        cpal::SampleFormat::I16 => {
            build_typed_live_input_stream::<i16>(device, config, input_channels, shared)
        }
        cpal::SampleFormat::I24 => {
            build_typed_live_input_stream::<cpal::I24>(device, config, input_channels, shared)
        }
        cpal::SampleFormat::I32 => {
            build_typed_live_input_stream::<i32>(device, config, input_channels, shared)
        }
        cpal::SampleFormat::U16 => {
            build_typed_live_input_stream::<u16>(device, config, input_channels, shared)
        }
        other => Err(format!("Unsupported audio input sample format {other:?}")),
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
    const MAX_MONITOR_SAMPLES: usize = 48_000;
    let mut agc_gain_db = 0.0_f32;
    device
        .build_input_stream(
            *config,
            move |data: &[T], _| {
                if input_channels == 0 {
                    return;
                }
                let mode = shared.channel_mode.load(Ordering::Relaxed);
                let record = shared.recording.load(Ordering::Acquire);
                let monitor = shared.monitor.load(Ordering::Relaxed);

                // Compute pre-gain RMS so Automatic Gain Control tracks actual room/mic level.
                let mut sum_sq = 0.0_f64;
                let mut raw_frames = 0_usize;
                for frame in data.chunks(input_channels) {
                    let raw_l: f32 = frame.first().copied().map(Sample::to_sample).unwrap_or(0.0);
                    let raw_r: f32 = frame
                        .get(1)
                        .copied()
                        .map(Sample::to_sample)
                        .unwrap_or(raw_l);
                    sum_sq +=
                        f64::from(raw_l) * f64::from(raw_l) + f64::from(raw_r) * f64::from(raw_r);
                    raw_frames += 1;
                }
                let effective_gain_db = if shared.manual_gain_active.load(Ordering::Acquire) {
                    let manual = f32::from_bits(shared.manual_gain_db_bits.load(Ordering::Relaxed));
                    agc_gain_db = manual;
                    manual
                } else if shared.auto_gain.load(Ordering::Relaxed) {
                    if raw_frames > 0 {
                        let rms = (sum_sq / (raw_frames * 2) as f64).sqrt() as f32;
                        let rms_db = if rms > 1e-6 {
                            20.0 * rms.log10()
                        } else {
                            -96.0
                        };
                        if rms_db > AGC_NOISE_FLOOR_DBFS {
                            let target_gain = (AGC_TARGET_DBFS - rms_db)
                                .clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB);
                            let alpha = if target_gain < agc_gain_db {
                                AGC_ATTACK_ALPHA
                            } else {
                                AGC_RELEASE_ALPHA
                            };
                            agc_gain_db += (target_gain - agc_gain_db) * alpha;
                        }
                    }
                    agc_gain_db.clamp(LIVE_MIC_GAIN_MIN_DB, LIVE_MIC_GAIN_MAX_DB)
                } else {
                    agc_gain_db = 0.0;
                    0.0
                };
                shared
                    .effective_gain_db_bits
                    .store(effective_gain_db.to_bits(), Ordering::Relaxed);
                let gain = super::effects::db_gain(effective_gain_db);

                let mut peak = 0.0_f32;
                let mut buf = if record || monitor {
                    Vec::with_capacity(data.len() / input_channels * CHANNELS)
                } else {
                    Vec::new()
                };
                for frame in data.chunks(input_channels) {
                    let raw_l: f32 = frame.first().copied().map(Sample::to_sample).unwrap_or(0.0);
                    let raw_r: f32 = frame
                        .get(1)
                        .copied()
                        .map(Sample::to_sample)
                        .unwrap_or(raw_l);
                    let (l, r) = match mode {
                        1 => {
                            let m = (raw_l + raw_r) * 0.5;
                            (m, m)
                        }
                        2 => (raw_l, raw_l),
                        3 => (raw_r, raw_r),
                        _ => (raw_l, raw_r),
                    };
                    let l = (l * gain).clamp(-1.0, 1.0);
                    let r = (r * gain).clamp(-1.0, 1.0);
                    peak = peak.max(l.abs()).max(r.abs());
                    if record || monitor {
                        buf.push(l);
                        buf.push(r);
                    }
                }
                let peak_db = if peak > 1e-6 {
                    20.0 * peak.log10()
                } else {
                    -96.0
                };
                shared
                    .input_level_db_bits
                    .store(peak_db.to_bits(), Ordering::Relaxed);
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
                    capture.samples.extend_from_slice(&buf);
                }
                if monitor && let Ok(mut ring) = shared.monitor_ring.lock() {
                    for sample in buf {
                        if ring.len() >= MAX_MONITOR_SAMPLES {
                            ring.pop_front();
                        }
                        ring.push_back(sample);
                    }
                }
            },
            move |error| {
                error_state.input_failed.store(true, Ordering::Release);
                tracing::error!("Live microphone input stream error: {error}");
            },
            None,
        )
        .map_err(|error| error.to_string())
}

impl MicRecording {
    pub fn start(source: Option<&str>) -> Result<Self, String> {
        let host = super::host::connect()?;
        let device = match source {
            Some(source) => {
                let id = source
                    .parse()
                    .map_err(|error: cpal::Error| error.to_string())?;
                host.device_by_id(&id)
                    .ok_or("The selected audio input is unavailable")?
            }
            None => host
                .default_input_device()
                .ok_or("No default audio input device")?,
        };
        let input_config = device
            .default_input_config()
            .map_err(|error| error.to_string())?;
        let config = input_config.config();
        let input_channels = config.channels as usize;
        let sample_rate = config.sample_rate;
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stream = build_input_stream(
            &device,
            &config,
            input_config.sample_format(),
            input_channels,
            samples.clone(),
        )?;

        stream.play().map_err(|error| error.to_string())?;
        tracing::info!(
            "Microphone recording started: host={}, device={}, sample_format={:?}, sample_rate={}, channels={}",
            host.id().name(),
            device,
            input_config.sample_format(),
            sample_rate,
            input_channels
        );

        Ok(Self {
            stream,
            samples,
            sample_rate,
        })
    }

    pub fn finish(self) -> Result<FinishedRecording, String> {
        let Self {
            stream,
            samples,
            sample_rate,
        } = self;
        drop(stream);

        let samples = samples
            .lock()
            .map_err(|_| "Recording buffer died".to_string())?;
        if samples.len() < CHANNELS {
            return Err("Recording captured no audio".to_string());
        }

        let directory = shrimply_path_core::recording_directory()?;
        let path = directory.join(format!("{}.opus", Uuid::new_v4()));
        publish_opus(&path, |staged| write_opus(staged, &samples, sample_rate))?;
        let frames = samples.len() / CHANNELS;
        let duration = Time::from_nanos(
            ((frames as u128 * 1_000_000_000_u128) / sample_rate as u128).min(u64::MAX as u128)
                as u64,
        );
        tracing::info!(
            "Microphone recording saved: {} frames={} sample_rate={}",
            path.display(),
            frames,
            sample_rate
        );

        Ok(FinishedRecording {
            path,
            duration,
            recorded_telemetry: RecordedFeatureTelemetry::new(),
        })
    }

    pub fn snapshot(&self) -> MicRecordingSnapshot {
        let samples = self
            .samples
            .lock()
            .map(|samples| samples.clone())
            .unwrap_or_default();
        MicRecordingSnapshot {
            samples,
            sample_rate: self.sample_rate,
        }
    }
}

pub fn transcode_to_opus(input_path: &Path, output_path: &Path) -> Result<Time, String> {
    let (samples, sample_rate) = decode_stereo(input_path, None, None)?;
    write_opus(output_path, &samples, sample_rate)?;
    let frames = i64::try_from(samples.len() / CHANNELS)
        .map_err(|_| "generated audio is too long".to_string())?;
    Ok(Time::from_fraction(frames, i64::from(sample_rate)))
}

pub fn save_wav_as_opus(wav: &[u8], output_path: &Path) -> Result<Time, String> {
    if !wav.starts_with(b"RIFF") || wav.get(8..12) != Some(b"WAVE") {
        return Err("Server returned invalid WAV audio".to_string());
    }
    if output_path.exists() {
        return Err(format!(
            "generated audio destination already exists: {}",
            output_path.display()
        ));
    }
    publish_opus(output_path, |staged| {
        let wav_path = staged.with_extension("wav");
        fs::write(&wav_path, wav)
            .map_err(|error| format!("Could not save generated audio: {error}"))?;
        let duration = transcode_to_opus(&wav_path, staged)?;
        if duration <= Time::ZERO {
            return Err("Generated file has no valid audio".to_string());
        }
        Ok(duration)
    })
}

/// Keep intermediates out of mirror scans and preserve the encoder's .opus muxer hint.
fn publish_opus<T>(
    path: &Path,
    encode: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let parent = path
        .parent()
        .ok_or("audio destination has no parent directory")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    let staging = tempfile::Builder::new()
        .prefix(&format!(".incoming-{}", Uuid::new_v4()))
        .rand_bytes(0)
        .tempdir_in(parent)
        .map_err(|error| format!("Could not stage audio: {error}"))?;
    let encoded = staging.path().join("audio.opus");
    let result = encode(&encoded)?;
    tempfile::TempPath::try_from_path(encoded)
        .map_err(|error| error.to_string())?
        .persist_noclobber(path)
        .map_err(|error| format!("Could not publish {}: {error}", path.display()))?;
    Ok(result)
}

pub fn transcode_to_wav(input_path: &Path) -> Result<Vec<u8>, String> {
    let source = Asset::new(input_path).snapshot()?;
    if let Some(wav) = TTS_REFERENCE_WAV_CACHE
        .lock()
        .expect("TTS reference WAV cache lock is poisoned")
        .cache_get(&source)
        .cloned()
    {
        tracing::debug!(path = %input_path.display(), wav_bytes = wav.len(), "Using cached TTS reference WAV");
        return Ok(wav);
    }
    let maximum_samples = TTS_REFERENCE_MAX_SECONDS * TTS_REFERENCE_RATE as usize * CHANNELS;
    let (stereo, _) = decode_stereo(input_path, Some(TTS_REFERENCE_RATE), Some(maximum_samples))?;
    let samples = stereo
        .as_chunks::<CHANNELS>()
        .0
        .iter()
        .map(|frame| (frame[0] + frame[1]) * 0.5)
        .collect::<Vec<_>>();
    let data_size = u32::try_from(samples.len().saturating_mul(size_of::<f32>()))
        .map_err(|_| "reference audio is too large".to_string())?;
    let riff_size = data_size
        .checked_add((WAV_HEADER_BYTES - 8) as u32)
        .ok_or_else(|| "reference audio is too large".to_string())?;
    let mut wav = Vec::with_capacity(WAV_HEADER_BYTES + data_size as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&WAV_FORMAT_FLOAT.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&TTS_REFERENCE_RATE.to_le_bytes());
    wav.extend_from_slice(&(TTS_REFERENCE_RATE * size_of::<f32>() as u32).to_le_bytes());
    wav.extend_from_slice(&(size_of::<f32>() as u16).to_le_bytes());
    wav.extend_from_slice(&WAV_BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    source.verify_current()?;
    TTS_REFERENCE_WAV_CACHE
        .lock()
        .expect("TTS reference WAV cache lock is poisoned")
        .cache_set(source, wav.clone());
    Ok(wav)
}

fn decode_stereo(
    input_path: &Path,
    output_rate: Option<u32>,
    maximum_samples: Option<usize>,
) -> Result<(Vec<f32>, u32), String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let mut input = shrimply_media_info::demux::open(input_path)
        .map_err(|error| format!("could not open {}: {error}", input_path.display()))?;
    let (stream_index, parameters) = {
        let stream = input
            .streams()
            .find(|stream| stream.parameters().medium() == ffmpeg::media::Type::Audio)
            .ok_or_else(|| format!("{} has no audio stream", input_path.display()))?;
        (stream.index(), stream.parameters())
    };
    let context = ffmpeg::codec::context::Context::from_parameters(parameters)
        .map_err(|error| error.to_string())?;
    let mut decoder = context
        .decoder()
        .audio()
        .map_err(|error| error.to_string())?;
    if decoder.channel_layout().is_empty() {
        decoder.set_channel_layout(ChannelLayout::default(decoder.channels() as i32));
    }
    let output_rate = output_rate.unwrap_or_else(|| decoder.rate().max(1));
    let mut resampler = decoder
        .resampler(
            format::Sample::F32(format::sample::Type::Packed),
            ChannelLayout::STEREO,
            output_rate,
        )
        .map_err(|error| error.to_string())?;
    let mut samples = Vec::new();

    for (stream, packet) in input.packets() {
        if stream.index() != stream_index {
            continue;
        }
        decoder
            .send_packet(&packet)
            .map_err(|error| error.to_string())?;
        receive_resampled_samples(&mut decoder, &mut resampler, &mut samples, maximum_samples)?;
        if maximum_samples.is_some_and(|maximum| samples.len() >= maximum) {
            break;
        }
    }
    if maximum_samples.is_none_or(|maximum| samples.len() < maximum) {
        decoder.send_eof().map_err(|error| error.to_string())?;
        receive_resampled_samples(&mut decoder, &mut resampler, &mut samples, maximum_samples)?;
    }
    while maximum_samples.is_none_or(|maximum| samples.len() < maximum) {
        let Some(delay_before) = resampler.delay() else {
            break;
        };
        let capacity = (delay_before.output as usize).max(1);
        let mut frame = frame::Audio::new(
            format::Sample::F32(format::sample::Type::Packed),
            capacity,
            ChannelLayout::STEREO,
        );
        frame.set_rate(output_rate);
        let delay = resampler
            .flush(&mut frame)
            .map_err(|error| format!("could not flush WAV resampler: {error}"))?;
        append_frame_f32(&frame, &mut samples)?;
        match delay {
            Some(remaining) if remaining.output < delay_before.output => {}
            Some(remaining) => {
                tracing::debug!(
                    before = delay_before.output,
                    after = remaining.output,
                    "WAV resampler retained a non-draining filter delay"
                );
                break;
            }
            None => break,
        }
    }
    if samples.is_empty() {
        return Err(format!("{} decoded no audio", input_path.display()));
    }
    if let Some(maximum) = maximum_samples {
        samples.truncate(maximum);
    }
    Ok((samples, output_rate))
}

fn receive_resampled_samples(
    decoder: &mut ffmpeg::decoder::Audio,
    resampler: &mut ffmpeg::software::resampling::Context,
    samples: &mut Vec<f32>,
    maximum_samples: Option<usize>,
) -> Result<(), String> {
    let mut decoded = frame::Audio::empty();
    while decoder.receive_frame(&mut decoded).is_ok() {
        if decoded.channel_layout().is_empty() {
            decoded.set_channel_layout(ChannelLayout::default(decoded.channels() as i32));
        }
        let mut stereo = frame::Audio::empty();
        resampler
            .run(&decoded, &mut stereo)
            .map_err(|error| format!("could not convert generated WAV: {error}"))?;
        append_frame_f32(&stereo, samples)?;
        if maximum_samples.is_some_and(|maximum| samples.len() >= maximum) {
            break;
        }
    }
    Ok(())
}

fn build_input_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    input_channels: usize,
    samples: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, String> {
    match sample_format {
        cpal::SampleFormat::F32 => {
            build_typed_input_stream::<f32>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::F64 => {
            build_typed_input_stream::<f64>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::I8 => {
            build_typed_input_stream::<i8>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::I16 => {
            build_typed_input_stream::<i16>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::I24 => {
            build_typed_input_stream::<cpal::I24>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::I32 => {
            build_typed_input_stream::<i32>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::I64 => {
            build_typed_input_stream::<i64>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::U8 => {
            build_typed_input_stream::<u8>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::U16 => {
            build_typed_input_stream::<u16>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::U32 => {
            build_typed_input_stream::<u32>(device, config, input_channels, samples)
        }
        cpal::SampleFormat::U64 => {
            build_typed_input_stream::<u64>(device, config, input_channels, samples)
        }
        other => Err(format!("Unsupported audio input sample format {other:?}")),
    }
}

fn build_typed_input_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    input_channels: usize,
    samples: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, String>
where
    T: Sample + SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    device
        .build_input_stream(
            *config,
            move |data: &[T], _| append_input_samples(data, input_channels, &samples),
            |error| tracing::error!("Microphone input stream error: {error}"),
            None,
        )
        .map_err(|error| error.to_string())
}

fn append_input_samples<T>(data: &[T], input_channels: usize, samples: &Arc<Mutex<Vec<f32>>>)
where
    T: Sample,
    f32: FromSample<T>,
{
    if input_channels == 0 {
        return;
    }
    let Ok(mut output) = samples.lock() else {
        return;
    };
    output.reserve(data.len() / input_channels * CHANNELS);
    for frame in data.chunks(input_channels) {
        let left = frame.first().copied().map(Sample::to_sample).unwrap_or(0.0);
        let right = frame.get(1).copied().map(Sample::to_sample).unwrap_or(left);
        output.push(left);
        output.push(right);
    }
}

fn write_opus(path: &Path, samples: &[f32], input_rate: u32) -> Result<(), String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let mut output = format::output(path)
        .map_err(|error| format!("could not create {}: {error}", path.display()))?;
    let codec = encoder::find_by_name("libopus")
        .ok_or_else(|| "FFmpeg libopus encoder not found".to_string())?
        .audio()
        .map_err(|error| error.to_string())?;
    let encoder_format = preferred_opus_format(codec)?;
    let encoder_rate = preferred_opus_rate(codec);
    let global = output
        .format()
        .flags()
        .contains(format::flag::Flags::GLOBAL_HEADER);

    let (stream_index, out_time_base, mut audio_encoder) = {
        let mut stream = output
            .add_stream(codec)
            .map_err(|error| format!("could not add Opus stream: {error}"))?;
        let context = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
            .map_err(|error| error.to_string())?;
        let mut audio_encoder = context
            .encoder()
            .audio()
            .map_err(|error| error.to_string())?;
        if global {
            audio_encoder.set_flags(codec::flag::Flags::GLOBAL_HEADER);
        }
        audio_encoder.set_rate(encoder_rate as i32);
        audio_encoder.set_channel_layout(ChannelLayout::STEREO);
        audio_encoder.set_format(encoder_format);
        audio_encoder.set_bit_rate(96_000);
        audio_encoder.set_time_base((1, encoder_rate as i32));
        stream.set_time_base((1, encoder_rate as i32));
        let audio_encoder = audio_encoder
            .open_as(codec)
            .map_err(|error| format!("could not open Opus encoder: {error}"))?;
        stream.set_parameters(&audio_encoder);
        (stream.index(), stream.time_base(), audio_encoder)
    };

    output
        .write_header()
        .map_err(|error| format!("could not write {} header: {error}", path.display()))?;

    let mut resampler = ffmpeg::software::resampling::Context::get(
        format::Sample::F32(format::sample::Type::Packed),
        ChannelLayout::STEREO,
        input_rate,
        encoder_format,
        ChannelLayout::STEREO,
        encoder_rate,
    )
    .map_err(|error| error.to_string())?;
    let frame_size = (audio_encoder.frame_size() as usize).max(960);
    let mut pending = Vec::new();
    let mut next_pts = 0_i64;

    for chunk in samples.chunks(frame_size * CHANNELS) {
        let mut input = frame::Audio::new(
            format::Sample::F32(format::sample::Type::Packed),
            chunk.len() / CHANNELS,
            ChannelLayout::STEREO,
        );
        input.set_rate(input_rate);
        fill_packed_f32_frame(&mut input, chunk);
        let mut resampled = frame::Audio::new(
            encoder_format,
            resampled_capacity(input.samples(), input_rate, encoder_rate),
            ChannelLayout::STEREO,
        );
        resampled.set_rate(encoder_rate);
        resampler
            .run(&input, &mut resampled)
            .map_err(|error| format!("could not resample microphone audio: {error}"))?;
        append_frame_f32(&resampled, &mut pending)?;
        encode_pending(
            &mut pending,
            frame_size,
            encoder_format,
            &mut audio_encoder,
            &mut output,
            stream_index,
            out_time_base,
            &mut next_pts,
            false,
        )?;
    }

    while let Some(delay_before) = resampler.delay() {
        let flush_samples = (delay_before.output as usize).max(frame_size);
        let mut resampled = frame::Audio::new(encoder_format, flush_samples, ChannelLayout::STEREO);
        resampled.set_rate(encoder_rate);
        let delay = resampler
            .flush(&mut resampled)
            .map_err(|error| format!("could not flush microphone resampler: {error}"))?;
        append_frame_f32(&resampled, &mut pending)?;
        match delay {
            Some(remaining) if remaining.output < delay_before.output => {}
            Some(remaining) => {
                tracing::debug!(
                    before = delay_before.output,
                    after = remaining.output,
                    "Opus resampler retained a non-draining filter delay"
                );
                break;
            }
            None => break,
        }
    }
    encode_pending(
        &mut pending,
        frame_size,
        encoder_format,
        &mut audio_encoder,
        &mut output,
        stream_index,
        out_time_base,
        &mut next_pts,
        true,
    )?;

    audio_encoder
        .send_eof()
        .map_err(|error| error.to_string())?;
    receive_packets(&mut audio_encoder, &mut output, stream_index, out_time_base)?;
    output
        .write_trailer()
        .map_err(|error| format!("could not write {} trailer: {error}", path.display()))
}

fn resampled_capacity(input_samples: usize, input_rate: u32, output_rate: u32) -> usize {
    let samples = input_samples as u128 * output_rate as u128;
    samples
        .div_ceil(input_rate.max(1) as u128)
        .saturating_add(256)
        .min(usize::MAX as u128) as usize
}

fn preferred_opus_format(codec: ffmpeg::codec::Audio) -> Result<format::Sample, String> {
    let formats = codec
        .formats()
        .ok_or_else(|| "Opus encoder did not report supported sample formats".to_string())?
        .collect::<Vec<_>>();
    [
        format::Sample::F32(format::sample::Type::Packed),
        format::Sample::F32(format::sample::Type::Planar),
        format::Sample::I16(format::sample::Type::Packed),
        format::Sample::I16(format::sample::Type::Planar),
    ]
    .into_iter()
    .find(|format| formats.contains(format))
    .ok_or_else(|| "Opus encoder does not support f32 or i16 audio".to_string())
}

fn preferred_opus_rate(codec: ffmpeg::codec::Audio) -> u32 {
    codec
        .rates()
        .and_then(|mut rates| rates.find(|rate| *rate == OPUS_RATE as i32))
        .map(|rate| rate as u32)
        .unwrap_or(OPUS_RATE)
}

fn fill_packed_f32_frame(frame: &mut frame::Audio, samples: &[f32]) {
    for (dst, src) in frame
        .plane_mut::<(f32, f32)>(0)
        .iter_mut()
        .zip(samples.as_chunks::<CHANNELS>().0.iter())
    {
        *dst = (src[0], src[1]);
    }
}

fn append_frame_f32(frame: &frame::Audio, samples: &mut Vec<f32>) -> Result<(), String> {
    match frame.format() {
        format::Sample::F32(format::sample::Type::Packed) => {
            for &(left, right) in frame.plane::<(f32, f32)>(0) {
                samples.push(left);
                samples.push(right);
            }
        }
        format::Sample::F32(format::sample::Type::Planar) => {
            let left = frame.plane::<f32>(0);
            let right = frame.plane::<f32>(1);
            for index in 0..frame.samples() {
                samples.push(left[index]);
                samples.push(right[index]);
            }
        }
        format::Sample::I16(format::sample::Type::Packed) => {
            for &(left, right) in frame.plane::<(i16, i16)>(0) {
                samples.push(left as f32 / i16::MAX as f32);
                samples.push(right as f32 / i16::MAX as f32);
            }
        }
        format::Sample::I16(format::sample::Type::Planar) => {
            let left = frame.plane::<i16>(0);
            let right = frame.plane::<i16>(1);
            for index in 0..frame.samples() {
                samples.push(left[index] as f32 / i16::MAX as f32);
                samples.push(right[index] as f32 / i16::MAX as f32);
            }
        }
        other => return Err(format!("Unsupported resampled recording format {other:?}")),
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn encode_pending(
    pending: &mut Vec<f32>,
    frame_size: usize,
    encoder_format: format::Sample,
    encoder: &mut ffmpeg::codec::encoder::audio::Encoder,
    output: &mut format::context::Output,
    stream_index: usize,
    out_time_base: ffmpeg::Rational,
    next_pts: &mut i64,
    finish: bool,
) -> Result<(), String> {
    while pending.len() >= frame_size * CHANNELS {
        encode_frame(
            &pending[..frame_size * CHANNELS],
            encoder_format,
            encoder,
            output,
            stream_index,
            out_time_base,
            next_pts,
        )?;
        pending.drain(..frame_size * CHANNELS);
    }

    if finish && !pending.is_empty() {
        let mut final_samples = std::mem::take(pending);
        final_samples.resize(frame_size * CHANNELS, 0.0);
        encode_frame(
            &final_samples,
            encoder_format,
            encoder,
            output,
            stream_index,
            out_time_base,
            next_pts,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn encode_frame(
    samples: &[f32],
    encoder_format: format::Sample,
    encoder: &mut ffmpeg::codec::encoder::audio::Encoder,
    output: &mut format::context::Output,
    stream_index: usize,
    out_time_base: ffmpeg::Rational,
    next_pts: &mut i64,
) -> Result<(), String> {
    let frame_samples = samples.len() / CHANNELS;
    let mut frame = frame::Audio::new(encoder_format, frame_samples, ChannelLayout::STEREO);
    frame.set_rate(encoder.rate());
    frame.set_pts(Some(*next_pts));
    fill_encoder_frame(&mut frame, samples)?;
    *next_pts += frame_samples as i64;
    encoder
        .send_frame(&frame)
        .map_err(|error| error.to_string())?;
    receive_packets(encoder, output, stream_index, out_time_base)
}

fn fill_encoder_frame(frame: &mut frame::Audio, samples: &[f32]) -> Result<(), String> {
    match frame.format() {
        format::Sample::F32(format::sample::Type::Packed) => {
            for (dst, src) in frame
                .plane_mut::<(f32, f32)>(0)
                .iter_mut()
                .zip(samples.as_chunks::<CHANNELS>().0.iter())
            {
                *dst = (src[0], src[1]);
            }
        }
        format::Sample::F32(format::sample::Type::Planar) => {
            for (index, src) in samples.as_chunks::<CHANNELS>().0.iter().enumerate() {
                frame.plane_mut::<f32>(0)[index] = src[0];
                frame.plane_mut::<f32>(1)[index] = src[1];
            }
        }
        format::Sample::I16(format::sample::Type::Packed) => {
            for (dst, src) in frame
                .plane_mut::<(i16, i16)>(0)
                .iter_mut()
                .zip(samples.as_chunks::<CHANNELS>().0.iter())
            {
                *dst = (f32_to_i16(src[0]), f32_to_i16(src[1]));
            }
        }
        format::Sample::I16(format::sample::Type::Planar) => {
            for (index, src) in samples.as_chunks::<CHANNELS>().0.iter().enumerate() {
                frame.plane_mut::<i16>(0)[index] = f32_to_i16(src[0]);
                frame.plane_mut::<i16>(1)[index] = f32_to_i16(src[1]);
            }
        }
        other => return Err(format!("Unsupported Opus encoder format {other:?}")),
    }
    Ok(())
}

fn f32_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

fn receive_packets(
    encoder: &mut ffmpeg::codec::encoder::audio::Encoder,
    output: &mut format::context::Output,
    stream_index: usize,
    out_time_base: ffmpeg::Rational,
) -> Result<(), String> {
    let mut packet = ffmpeg::Packet::empty();
    while encoder.receive_packet(&mut packet).is_ok() {
        packet.set_stream(stream_index);
        packet.rescale_ts((1, encoder.rate() as i32), out_time_base);
        packet
            .write_interleaved(output)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
