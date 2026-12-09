use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use panko_core::{Fraction, Time, time_from_sample_frame};
use shrimply_project_document::project::{Project, unscaled_time_delta};

use super::SharedAudioLevels;
use super::output::{self, OutputState, PlaybackWindow};
use super::worker::{self, AudioCommand};

pub(super) struct AudioRuntime {
    stream: cpal::Stream,
    started: Cell<bool>,
    command_tx: Sender<AudioCommand>,
    worker: Option<thread::JoinHandle<()>>,
    pub(super) sample_rate: u32,
    pub(super) output: OutputState,
}

impl AudioRuntime {
    pub(super) fn new(project: &Project, levels: SharedAudioLevels) -> Result<Self, String> {
        let host = super::host::connect()?;
        let device = host
            .default_output_device()
            .ok_or_else(|| "No default audio output device".to_string())?;
        let default_config = device
            .default_output_config()
            .map_err(|error| error.to_string())?;
        let output_config = device
            .supported_output_configs()
            .map_err(|error| error.to_string())?
            .find(|range| {
                range.channels() == default_config.channels()
                    && range.sample_format() == default_config.sample_format()
                    && range.min_sample_rate() <= 48_000
                    && range.max_sample_rate() >= 48_000
            })
            .map(|range| range.with_sample_rate(48_000))
            .unwrap_or(default_config);
        let config = output_config.config();
        let output_channels = config.channels as usize;
        let sample_rate = config.sample_rate;
        tracing::info!(
            "Building streaming audio output: host={}, device={}, sample_format={:?}, sample_rate={}, channels={}, buffer_size={:?}",
            host.id().name(),
            device,
            output_config.sample_format(),
            sample_rate,
            output_channels,
            config.buffer_size,
        );

        let window = Arc::new(RwLock::new(Arc::new(PlaybackWindow::new())));
        let playing = Arc::new(AtomicBool::new(false));
        let previewing = Arc::new(AtomicBool::new(false));
        let cursor_frame = Arc::new(AtomicU64::new(0));
        let preview_end_frame = Arc::new(AtomicU64::new(0));
        let duration_frames = Arc::new(AtomicU64::new(
            project.duration().as_sample_frame(sample_rate),
        ));
        let failure = Arc::new(Mutex::new(None));
        let recoverable_error_log = Arc::new(Mutex::new(None));
        let output_state = OutputState {
            window,
            shutting_down: Arc::new(AtomicBool::new(false)),
            requested: Arc::new(AtomicBool::new(true)),
            playing,
            previewing,
            cursor_frame,
            preview_end_frame,
            duration_frames,
            playback_end_frame: Arc::new(AtomicU64::new(0)),
            generation: Arc::new(AtomicU64::new(0)),
            output_channels,
            levels,
            failure,
            recoverable_error_log,
        };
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

    pub(super) fn send(&self, command: AudioCommand) {
        self.command_tx
            .send(command)
            .expect("streaming audio worker disconnected");
    }

    pub(super) fn play_from(&self, position: Time, speed: Fraction) {
        let duration = self.output.duration_frames.load(Ordering::SeqCst);
        let frame = position.as_sample_frame(self.sample_rate).min(duration);
        let remaining = time_from_sample_frame(duration - frame, self.sample_rate);
        let output_frames =
            unscaled_time_delta(remaining, speed).as_frame_ceil(Fraction::from(self.sample_rate));
        let generation = self.output.begin_transport();
        self.output
            .playback_end_frame
            .store(frame.saturating_add(output_frames), Ordering::SeqCst);
        self.output.cursor_frame.store(frame, Ordering::SeqCst);
        self.output.previewing.store(false, Ordering::SeqCst);
        self.output.playing.store(true, Ordering::SeqCst);
        self.output.requested.store(true, Ordering::SeqCst);
        self.send(AudioCommand::PlayFrom {
            frame,
            speed,
            generation,
        });
    }

    pub(super) fn start_output(&self) {
        {
            let mut failure = self
                .output
                .failure
                .lock()
                .expect("audio failure lock poisoned");
            if let Some(failure) = failure.as_mut() {
                // A device can fail between checking the runtime and requesting playback.
                failure.requested = true;
                self.output.requested.store(false, Ordering::SeqCst);
                self.output.playing.store(false, Ordering::SeqCst);
                self.output.previewing.store(false, Ordering::SeqCst);
                return;
            }
        }
        // The stream stays running and emits silence while transport is paused.
        // Native hosts need not accept another start request on a running stream.
        if !self.started.get() {
            match self.stream.play() {
                Ok(()) => self.started.set(true),
                Err(error) => {
                    output::fail_output(format!("Audio output failed: {error}"), &self.output);
                }
            }
        }
    }
}

impl Drop for AudioRuntime {
    fn drop(&mut self) {
        // Closing a server stream can race with its outstanding timing callbacks.
        self.output.shutting_down.store(true, Ordering::SeqCst);
        self.output.requested.store(false, Ordering::SeqCst);
        self.output.playing.store(false, Ordering::SeqCst);
        self.output.previewing.store(false, Ordering::SeqCst);
        // The receiver may already be gone if the worker panicked; join reports that failure.
        let _ = self.command_tx.send(AudioCommand::Stop);
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .expect("streaming audio worker panicked during shutdown");
        }
    }
}
