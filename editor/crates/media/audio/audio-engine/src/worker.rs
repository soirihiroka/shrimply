use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hashbrown::HashMap;
use panko_core::Fraction;
use shrimply_project_document::project::{Project, default_playback_speed};

use super::frames_for_ms;
use super::output::{self, OutputState, Transport};
use super::streaming::{self, AudioRenderSession, AudioSourceKey, scaled_frame_count};

pub(super) const CHUNK_MS: u64 = 80;
const LOOKAHEAD_MS: u64 = 1_500;
const LOOKBEHIND_MS: u64 = 250;
const MAX_WINDOW_MS: u64 = 2_500;
const IDLE_WAIT_MS: u64 = 20;

pub(super) enum AudioCommand {
    SetProject(Box<Project>),
    SourcesReady,
    PlayFrom {
        frame: u64,
        speed: Fraction,
        transport: Arc<Transport>,
    },
    Preview {
        frame: u64,
        transport: Arc<Transport>,
    },
    Pause,
    Stop,
}

enum FillMode {
    Idle,
    Play {
        transport: Arc<Transport>,
        speed: Fraction,
        next_output_frame: u64,
        next_timeline_frame: u64,
    },
    Preview {
        transport: Arc<Transport>,
        frame: u64,
    },
}

impl FillMode {
    fn transport(&self) -> Option<&Arc<Transport>> {
        match self {
            Self::Idle => None,
            Self::Play { transport, .. } | Self::Preview { transport, .. } => Some(transport),
        }
    }
}

struct WorkerState {
    project: Project,
    dependencies: shrimply_dependency_queue::Inputs,
    sessions: HashMap<AudioSourceKey, AudioRenderSession>,
    scratch: streaming::MixScratch,
    mode: FillMode,
    sample_rate: u32,
    tempo: Option<streaming::TempoFilter>,
}

impl WorkerState {
    fn reset_transport(&mut self) {
        self.tempo = None;
        self.mode = FillMode::Idle;
    }

    fn handle_command(&mut self, command: AudioCommand) -> bool {
        match command {
            AudioCommand::SourcesReady => {}
            AudioCommand::SetProject(project) => {
                self.dependencies = Default::default();
                self.project = *project;
                self.scratch = Default::default();
                streaming::retain_project_sessions(&self.project, &mut self.sessions);
                self.reset_transport();
            }
            AudioCommand::PlayFrom {
                frame,
                speed,
                transport,
            } => {
                self.tempo = None;
                self.mode = FillMode::Play {
                    transport,
                    speed,
                    next_output_frame: frame,
                    next_timeline_frame: frame,
                };
            }
            AudioCommand::Preview { frame, transport } => {
                self.tempo = None;
                self.mode = FillMode::Preview { transport, frame };
            }
            AudioCommand::Pause => self.reset_transport(),
            AudioCommand::Stop => return true,
        }
        false
    }
}

pub(super) fn spawn(
    project: Project,
    sample_rate: u32,
    shared: OutputState,
) -> (Sender<AudioCommand>, JoinHandle<()>) {
    let (command_tx, command_rx) = mpsc::channel();
    let notify = command_tx.clone();
    let wake = Arc::new(move || {
        let _ = notify.send(AudioCommand::SourcesReady);
    });
    let worker = thread::spawn(move || worker_loop(project, sample_rate, shared, command_rx, wake));
    (command_tx, worker)
}

fn drain_commands(
    state: &mut WorkerState,
    command_rx: &Receiver<AudioCommand>,
    wait: Option<Option<Duration>>,
) -> bool {
    let first = match wait {
        None => None,
        Some(None) => match command_rx.recv() {
            Ok(cmd) => Some(cmd),
            Err(_) => return true,
        },
        Some(Some(d)) => match command_rx.recv_timeout(d) {
            Ok(cmd) => Some(cmd),
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => return true,
        },
    };
    first
        .into_iter()
        .chain(command_rx.try_iter())
        .any(|cmd| state.handle_command(cmd))
}

fn worker_loop(
    project: Project,
    sample_rate: u32,
    shared: OutputState,
    command_rx: Receiver<AudioCommand>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let mut state = WorkerState {
        project,
        dependencies: Default::default(),
        sessions: HashMap::new(),
        scratch: streaming::MixScratch::default(),
        mode: FillMode::Idle,
        sample_rate,
        tempo: None,
    };
    let mut wait = Some(None);
    while !drain_commands(&mut state, &command_rx, wait) {
        let dependencies = state.dependencies.clone();
        let (result, pending) = dependencies.with_wake(wake.clone(), || step(&mut state, &shared));
        // A range miss can look like decoder EOF. Never commit that chunk or
        // fail the transport. A completion, seek or stop wakes this same loop.
        wait = if pending {
            Some(None)
        } else {
            match result {
                Ok(_) if matches!(state.mode, FillMode::Idle) => Some(None),
                Ok(timeout) => timeout.map(Some),
                Err(error) => {
                    fail_playback(&mut state, &shared, error);
                    Some(None)
                }
            }
        };
    }
}

fn step(state: &mut WorkerState, shared: &OutputState) -> Result<Option<Duration>, String> {
    match &mut state.mode {
        FillMode::Idle => Ok(None),
        FillMode::Preview { transport, frame } => {
            let transport = Arc::clone(transport);
            let frame = *frame;
            if transport.active.load(Ordering::Acquire) {
                let samples = streaming::mix_project_range_result(
                    &state.project,
                    &mut state.sessions,
                    frame,
                    transport.end_frame.saturating_sub(frame) as usize,
                    state.sample_rate,
                    &mut state.scratch,
                )?;
                store_chunk(state.sample_rate, shared, &transport, frame, samples);
            }
            state.mode = FillMode::Idle;
            Ok(None)
        }
        FillMode::Play {
            transport,
            speed,
            next_output_frame,
            next_timeline_frame,
        } => {
            if !transport.active.load(Ordering::Acquire) {
                state.mode = FillMode::Idle;
                return Ok(None);
            }
            let cursor = transport.cursor_frame.load(Ordering::Acquire);
            let lookahead = frames_for_ms(state.sample_rate, LOOKAHEAD_MS) as u64;
            let playback_end = transport.end_frame;
            let fill_until = cursor.saturating_add(lookahead).min(playback_end);
            let duration_frames = shared.duration_frames.load(Ordering::SeqCst);
            let chunk_frames = frames_for_ms(state.sample_rate, CHUNK_MS);
            let reverse = shrimply_project_document::project::playback_speed_is_negative(*speed);
            let abs_speed = speed.abs();
            let behind = cursor.saturating_sub(*next_output_frame);
            if behind >= chunk_frames as u64 || (behind > 0 && state.tempo.is_none()) {
                let offset = cursor.saturating_sub(transport.start_frame) as usize;
                let scaled = scaled_frame_count(offset, abs_speed) as u64;
                *next_timeline_frame = if reverse {
                    transport.start_frame.saturating_sub(scaled)
                } else {
                    transport.start_frame.saturating_add(scaled)
                };
                *next_output_frame = cursor;
                state.tempo = None;
            }
            let exhausted = if reverse {
                *next_timeline_frame == 0
            } else {
                *next_timeline_frame >= duration_frames
            };
            if *next_output_frame >= fill_until || exhausted {
                return Ok(Some(Duration::from_millis(IDLE_WAIT_MS)));
            }

            let frames = chunk_frames.min(fill_until.saturating_sub(*next_output_frame) as usize);
            let (mix_start, timeline_frames, next_timeline, at_end) = if reverse {
                let timeline_frames =
                    scaled_frame_count(frames, abs_speed).min(*next_timeline_frame as usize);
                let mix_start = next_timeline_frame.saturating_sub(timeline_frames as u64);
                (mix_start, timeline_frames, mix_start, mix_start == 0)
            } else {
                let timeline_frames = scaled_frame_count(frames, abs_speed)
                    .min(duration_frames.saturating_sub(*next_timeline_frame) as usize);
                let next_timeline = next_timeline_frame.saturating_add(timeline_frames as u64);
                (
                    *next_timeline_frame,
                    timeline_frames,
                    next_timeline,
                    next_timeline == duration_frames,
                )
            };
            let mut source = streaming::mix_project_range_result(
                &state.project,
                &mut state.sessions,
                mix_start,
                timeline_frames,
                state.sample_rate,
                &mut state.scratch,
            )?;
            if reverse {
                streaming::reverse_stereo_frames(&mut source);
            }
            let mut samples = if abs_speed == default_playback_speed() {
                source
            } else {
                if state.tempo.is_none() {
                    state.tempo = Some(streaming::TempoFilter::new(abs_speed, state.sample_rate)?);
                }
                state.tempo.as_mut().unwrap().process(&source, at_end)?
            };
            let remaining = (playback_end.saturating_sub(*next_output_frame) as usize)
                .saturating_mul(super::CHANNELS);
            samples.truncate(remaining);
            if at_end {
                samples.resize(remaining, 0.0);
                state.tempo = None;
            }
            let delivered = (samples.len() / super::CHANNELS) as u64;
            store_chunk(
                state.sample_rate,
                shared,
                transport,
                *next_output_frame,
                samples,
            );
            *next_output_frame = next_output_frame.saturating_add(delivered);
            *next_timeline_frame = next_timeline;
            Ok(None)
        }
    }
}

fn store_chunk(
    sample_rate: u32,
    shared: &OutputState,
    transport: &Arc<Transport>,
    start_frame: u64,
    samples: Vec<f32>,
) {
    if samples.is_empty() || !transport.active.load(Ordering::Acquire) {
        return;
    }
    let cursor = transport.cursor_frame.load(Ordering::Acquire);
    let keep_before = cursor.saturating_sub(frames_for_ms(sample_rate, LOOKBEHIND_MS) as u64);
    let max_frames = frames_for_ms(sample_rate, MAX_WINDOW_MS);
    shared.update_window(|window| {
        window.store_chunk(transport, start_frame, samples, keep_before, max_frames);
    });
}

fn fail_playback(state: &mut WorkerState, shared: &OutputState, error: String) {
    if let Some(transport) = state.mode.transport().cloned() {
        output::fail_output(
            format!("Audio rendering failed: {error}"),
            shared,
            Some(&transport),
        );
    }
    state.reset_transport();
}

#[cfg(test)]
#[test]
fn playback_worker_reanchors_tempo_after_missing_device_buffers() {
    use super::output::TransportKind;

    ffmpeg_next::init().expect("FFmpeg");
    let sample_rate = 48_000;
    let start = 4_800;
    let cursor = 9_600;
    let output = OutputState::new(48_000, Arc::default());
    let speed = Fraction::from(2_u64);
    let transport = output.begin_transport(
        TransportKind::Playback {
            position: panko_core::time_from_sample_frame(start, sample_rate),
            speed,
        },
        start,
        26_400,
    );
    transport.cursor_frame.store(cursor, Ordering::Release);
    let mut state = WorkerState {
        project: Project::default(),
        dependencies: Default::default(),
        sessions: HashMap::new(),
        scratch: streaming::MixScratch::default(),
        mode: FillMode::Play {
            transport,
            speed,
            next_output_frame: start,
            next_timeline_frame: start,
        },
        sample_rate,
        tempo: None,
    };
    step(&mut state, &output).unwrap();
    let FillMode::Play {
        next_output_frame,
        next_timeline_frame,
        ..
    } = state.mode
    else {
        panic!("playback should resume after the underrun");
    };
    let elapsed_output = (cursor - start) as usize + frames_for_ms(sample_rate, CHUNK_MS);
    assert_eq!(
        next_timeline_frame,
        start + scaled_frame_count(elapsed_output, speed) as u64
    );
    assert!(next_output_frame >= cursor);
}
