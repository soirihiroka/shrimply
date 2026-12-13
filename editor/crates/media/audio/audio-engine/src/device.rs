use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use panko_core::{Fraction, Time, time_from_sample_frame};
use shrimply_project_document::project::{Project, unscaled_time_delta};

use super::output::{self, OutputState, TransportKind};
use super::worker::{self, AudioCommand};
use super::{AtomicF32, CHANNELS, frames_for_ms};

const SCRUB_PREVIEW_MS: u64 = 120;

/// Initialize the application resources used by CPAL's native AAudio host.
///
/// # Safety
/// Both pointers must belong to this process and remain valid for its lifetime.
/// `context` must be a retained global reference to the Android application.
#[cfg(target_os = "android")]
pub unsafe fn initialize_android_context(
    vm: *mut std::ffi::c_void,
    context: *mut std::ffi::c_void,
) {
    static INITIALIZED: std::sync::Once = std::sync::Once::new();
    assert!(
        !vm.is_null() && !context.is_null(),
        "Android audio host requires live application resources"
    );
    INITIALIZED.call_once(|| unsafe { ndk_context::initialize_android_context(vm, context) });
    assert_eq!(
        ndk_context::android_context().vm(),
        vm,
        "Android audio VM changed"
    );
}

pub(super) fn connect_host() -> Result<cpal::Host, String> {
    #[cfg(target_os = "linux")]
    {
        // Prefer native PipeWire, then direct PulseAudio (including pipewire-pulse).
        // Never fall through to ALSA: its PulseAudio plugin can fail while timing
        // information is unavailable: https://github.com/alsa-project/alsa-plugins/issues/65
        let mut errors = Vec::new();
        for id in [cpal::HostId::PipeWire, cpal::HostId::PulseAudio] {
            match cpal::host_from_id(id) {
                Ok(host) => return Ok(host),
                Err(error) => {
                    tracing::warn!(host = id.name(), %error, "Audio backend unavailable");
                    errors.push(format!("{}: {error}", id.name()));
                }
            }
        }
        Err(format!(
            "Could not connect to an audio server: {}",
            errors.join("; ")
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(cpal::default_host())
    }
}

pub(super) fn select_rate_config(
    default_config: cpal::SupportedStreamConfig,
    supported: impl IntoIterator<Item = cpal::SupportedStreamConfigRange>,
    preferred_rate: u32,
) -> cpal::SupportedStreamConfig {
    supported
        .into_iter()
        .find(|r| {
            r.channels() == default_config.channels()
                && r.sample_format() == default_config.sample_format()
                && (r.min_sample_rate()..=r.max_sample_rate()).contains(&preferred_rate)
        })
        .map(|r| r.with_sample_rate(preferred_rate))
        .unwrap_or(default_config)
}

#[derive(Default)]
pub struct AudioLevels {
    peaks: [AtomicF32; CHANNELS],
}

pub type SharedAudioLevels = Arc<AudioLevels>;

impl AudioLevels {
    pub fn take_peaks(&self) -> [f32; CHANNELS] {
        self.peaks
            .each_ref()
            .map(|peak| peak.swap(0.0, Ordering::Relaxed))
    }

    pub(super) fn record(&self, peaks: [f32; CHANNELS]) {
        for (peak, sample) in self.peaks.iter().zip(peaks) {
            peak.fetch_max_nonneg(sample, Ordering::Relaxed);
        }
    }
}

struct AudioRuntime {
    stream: cpal::Stream,
    started: Cell<bool>,
    command_tx: Sender<AudioCommand>,
    worker: Option<thread::JoinHandle<()>>,
    sample_rate: u32,
    output: OutputState,
}

impl AudioRuntime {
    fn new(project: &Project, levels: SharedAudioLevels) -> Result<Self, String> {
        let host = connect_host()?;
        let device = host
            .default_output_device()
            .ok_or_else(|| "No default audio output device".to_string())?;
        let default_config = device.default_output_config().map_err(|e| e.to_string())?;
        let supported = device
            .supported_output_configs()
            .map_err(|e| e.to_string())?;
        let output_config = select_rate_config(default_config, supported, 48_000);
        let config = output_config.config();
        let sample_rate = config.sample_rate;
        tracing::info!(
            "Building streaming audio output: host={}, device={}, sample_format={:?}, sample_rate={}, channels={}, buffer_size={:?}",
            host.id().name(),
            device,
            output_config.sample_format(),
            sample_rate,
            config.channels,
            config.buffer_size,
        );

        let output_state =
            OutputState::new(project.duration().as_sample_frame(sample_rate), levels);
        let stream = output::build_stream(
            &device,
            &config,
            output_config.sample_format(),
            output_state.clone(),
        )?;
        let (command_tx, worker) =
            worker::spawn(project.clone(), sample_rate, output_state.clone());
        Ok(Self {
            stream,
            started: Cell::new(false),
            command_tx,
            worker: Some(worker),
            sample_rate,
            output: output_state,
        })
    }

    fn send(&self, command: AudioCommand) {
        self.command_tx
            .send(command)
            .expect("streaming audio worker disconnected");
    }

    fn start_transport(&self, position: Time, speed: Option<Fraction>) {
        let duration = self.output.duration_frames.load(Ordering::SeqCst);
        let frame = position.as_sample_frame(self.sample_rate).min(duration);
        let (kind, end_frame) = match speed {
            Some(speed) => {
                let remaining = time_from_sample_frame(duration - frame, self.sample_rate);
                let output_frames = unscaled_time_delta(remaining, speed)
                    .as_frame_ceil(Fraction::from(self.sample_rate));
                (
                    TransportKind::Playback { position, speed },
                    frame.saturating_add(output_frames),
                )
            }
            None => (
                TransportKind::Audition,
                frame
                    .saturating_add(frames_for_ms(self.sample_rate, SCRUB_PREVIEW_MS) as u64)
                    .min(duration),
            ),
        };
        if frame >= end_frame {
            self.output.stop_transport();
            return;
        }
        let transport = self.output.begin_transport(kind, frame, end_frame);
        let command = match speed {
            Some(speed) => AudioCommand::PlayFrom {
                frame,
                speed,
                transport,
            },
            None => AudioCommand::Preview { frame, transport },
        };
        self.send(command);
        self.start_output();
    }

    fn start_output(&self) {
        {
            let mut failure = self
                .output
                .failure
                .lock()
                .expect("audio failure lock poisoned");
            if let Some(failure) = failure.as_mut() {
                failure.requested = true;
                self.output.stop_transport();
                return;
            }
        }
        if !self.started.get() {
            match self.stream.play() {
                Ok(()) => self.started.set(true),
                Err(error) => {
                    output::fail_output(format!("Audio output failed: {error}"), &self.output, None)
                }
            }
        }
    }
}

impl Drop for AudioRuntime {
    fn drop(&mut self) {
        self.output.shutting_down.store(true, Ordering::SeqCst);
        self.output.stop_transport();
        let _ = self.command_tx.send(AudioCommand::Stop);
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .expect("streaming audio worker panicked during shutdown");
        }
    }
}

pub struct AudioPlayer {
    state: RefCell<PlayerState>,
    levels: SharedAudioLevels,
}

struct PlayerState {
    project: Project,
    runtime: Option<AudioRuntime>,
    failure: Option<String>,
    stopped: bool,
}

impl PlayerState {
    fn collect_failure(&mut self, report_render_error: bool) {
        if let Some(failure) = self
            .runtime
            .as_ref()
            .and_then(|r| r.output.observe_failure(report_render_error))
        {
            if !failure.render_error {
                self.runtime = None;
            }
            if failure.requested {
                self.failure.get_or_insert(failure.message);
            }
        }
    }

    fn runtime(&mut self, levels: &SharedAudioLevels) -> Option<&AudioRuntime> {
        self.collect_failure(false);
        if self.stopped || self.failure.is_some() {
            return None;
        }
        if self.runtime.is_none() {
            match AudioRuntime::new(&self.project, levels.clone()) {
                Ok(runtime) => self.runtime = Some(runtime),
                Err(error) => {
                    tracing::error!(%error, "Could not initialize audio playback");
                    self.failure = Some(error);
                    return None;
                }
            }
        }
        self.runtime.as_ref()
    }
}

impl AudioPlayer {
    pub fn new(project: &Project, levels: SharedAudioLevels) -> Result<Self, String> {
        Ok(Self {
            state: RefCell::new(PlayerState {
                project: project.clone(),
                runtime: None,
                failure: None,
                stopped: false,
            }),
            levels,
        })
    }

    pub fn set_project(&self, project: &Project) {
        let mut state = self.state.borrow_mut();
        state.project = project.clone();
        if let Some(runtime) = &state.runtime {
            runtime.output.stop_transport();
            runtime.output.duration_frames.store(
                project.duration().as_sample_frame(runtime.sample_rate),
                Ordering::SeqCst,
            );
            runtime.send(AudioCommand::SetProject(Box::new(project.clone())));
        }
    }

    pub fn preview_from(&self, position: Time) {
        let mut state = self.state.borrow_mut();
        if position >= state.project.duration() {
            if let Some(runtime) = &state.runtime {
                runtime.output.stop_transport();
            }
            return;
        }
        if let Some(runtime) = state.runtime(&self.levels) {
            runtime.start_transport(position, None);
        }
    }

    pub fn set_playing(&self, playing: bool, position: Time, speed: Fraction) {
        let mut state = self.state.borrow_mut();
        if playing {
            if let Some(runtime) = state.runtime(&self.levels) {
                runtime.start_transport(position, Some(speed));
            }
        } else if let Some(runtime) = &state.runtime {
            runtime.output.stop_transport();
            runtime.send(AudioCommand::Pause);
        }
    }

    pub fn playback_time_at(&self, now: Instant) -> Option<Time> {
        let state = self.state.borrow();
        let runtime = state.runtime.as_ref()?;
        runtime.output.playback_time_at(now, runtime.sample_rate)
    }

    pub fn stop(&self) {
        let mut state = self.state.borrow_mut();
        state.stopped = true;
        state.runtime = None;
    }

    pub fn take_failure(&self) -> Option<String> {
        let mut state = self.state.borrow_mut();
        state.collect_failure(true);
        state.failure.take()
    }
}
