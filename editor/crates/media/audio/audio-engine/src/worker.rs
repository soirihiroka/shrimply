use hashbrown::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use panko_core::Fraction;

use shrimply_project_document::project::{
    Project, default_playback_speed, fraction_denominator, fraction_numerator,
};

use super::output::{self, OutputState, Transport};
use super::streaming::{self, AudioRenderSession, AudioSourceKey};

pub(super) const CHUNK_MS: u64 = 80;
const LOOKAHEAD_MS: u64 = 1_500;
const LOOKBEHIND_MS: u64 = 250;
const MAX_WINDOW_MS: u64 = 2_500;
const IDLE_WAIT_MS: u64 = 20;

pub(super) enum AudioCommand {
    SetProject(Box<Project>),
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

#[derive(Clone, Copy)]
enum FillMode {
    Idle,
    Play {
        next_output_frame: u64,
        next_timeline_frame: u64,
    },
    Preview {
        frame: u64,
    },
}

struct WorkerState {
    project: Project,
    sessions: HashMap<AudioSourceKey, AudioRenderSession>,
    transport: Option<Arc<Transport>>,
    mode: FillMode,
    sample_rate: u32,
    playback_speed: Fraction,
    tempo: Option<streaming::TempoFilter>,
}

pub(super) fn spawn(
    project: Project,
    sample_rate: u32,
    shared: OutputState,
) -> (Sender<AudioCommand>, JoinHandle<()>) {
    let (command_tx, command_rx) = mpsc::channel();
    let worker = thread::spawn(move || worker_loop(project, sample_rate, shared, command_rx));
    (command_tx, worker)
}

fn worker_loop(
    project: Project,
    sample_rate: u32,
    shared: OutputState,
    command_rx: Receiver<AudioCommand>,
) {
    let mut state = WorkerState {
        project,
        sessions: HashMap::new(),
        transport: None,
        mode: FillMode::Idle,
        sample_rate,
        playback_speed: default_playback_speed(),
        tempo: None,
    };

    loop {
        if matches!(state.mode, FillMode::Idle) {
            match command_rx.recv() {
                Ok(command) => {
                    if handle_command(command, &mut state) {
                        return;
                    }
                }
                Err(_) => return,
            }
        }

        while let Ok(command) = command_rx.try_recv() {
            if handle_command(command, &mut state) {
                return;
            }
        }

        match state.mode {
            FillMode::Idle => {}
            FillMode::Preview { frame } => match fill_preview(&mut state, &shared, frame) {
                Ok(()) => state.mode = FillMode::Idle,
                Err(error) => fail_playback(&mut state, &shared, error),
            },
            FillMode::Play {
                next_output_frame,
                next_timeline_frame,
            } => {
                match fill_play(
                    &mut state,
                    &shared,
                    next_output_frame,
                    next_timeline_frame,
                    &command_rx,
                ) {
                    Ok(ControlFlow::Continue(mode)) => state.mode = mode,
                    Ok(ControlFlow::Break(())) => return,
                    Err(error) => fail_playback(&mut state, &shared, error),
                }
            }
        }
    }
}

fn handle_command(command: AudioCommand, state: &mut WorkerState) -> bool {
    match command {
        AudioCommand::SetProject(project) => {
            state.project = *project;
            streaming::retain_project_sessions(&state.project, &mut state.sessions);
            state.transport = None;
            state.tempo = None;
            state.mode = FillMode::Idle;
            false
        }
        AudioCommand::PlayFrom {
            frame,
            speed,
            transport,
        } => {
            state.transport = Some(transport);
            state.tempo = None;
            state.playback_speed = speed;
            state.mode = FillMode::Play {
                next_output_frame: frame,
                next_timeline_frame: frame,
            };
            false
        }
        AudioCommand::Preview { frame, transport } => {
            state.transport = Some(transport);
            state.tempo = None;
            state.mode = FillMode::Preview { frame };
            false
        }
        AudioCommand::Pause => {
            state.transport = None;
            state.tempo = None;
            state.mode = FillMode::Idle;
            false
        }
        AudioCommand::Stop => true,
    }
}

fn fill_preview(state: &mut WorkerState, shared: &OutputState, frame: u64) -> Result<(), String> {
    let transport = state.transport.as_ref().expect("active audio preview");
    if !transport.active.load(Ordering::Acquire) {
        return Ok(());
    }
    let samples = streaming::mix_project_range_result(
        &state.project,
        &mut state.sessions,
        frame,
        transport.end_frame.saturating_sub(frame) as usize,
        state.sample_rate,
    )?;
    store_chunk(state.sample_rate, shared, transport, frame, samples);
    Ok(())
}

fn fill_play(
    state: &mut WorkerState,
    shared: &OutputState,
    mut next_output_frame: u64,
    mut next_timeline_frame: u64,
    command_rx: &Receiver<AudioCommand>,
) -> Result<ControlFlow<(), FillMode>, String> {
    let transport = state.transport.as_ref().expect("active audio playback");
    if !transport.active.load(Ordering::Acquire) {
        return Ok(ControlFlow::Continue(FillMode::Idle));
    }

    let cursor = transport.cursor_frame.load(Ordering::Acquire);
    let lookahead_frames = frames_for_ms(state.sample_rate, LOOKAHEAD_MS) as u64;
    let playback_end = transport.end_frame;
    let fill_until = cursor.saturating_add(lookahead_frames).min(playback_end);
    let duration_frames = shared.duration_frames.load(Ordering::SeqCst);
    let chunk_frames = frames_for_ms(state.sample_rate, CHUNK_MS);
    let behind = cursor.saturating_sub(next_output_frame);
    if behind >= chunk_frames as u64 || (behind > 0 && state.tempo.is_none()) {
        // Re-anchor from the transport origin after an underrun. The next
        // resampler window starts at the position the device now needs.
        let offset = cursor.saturating_sub(transport.start_frame) as usize;
        next_timeline_frame = transport
            .start_frame
            .saturating_add(scaled_frame_count(offset, state.playback_speed) as u64);
        next_output_frame = cursor;
        state.tempo = None;
        state.mode = FillMode::Play {
            next_output_frame,
            next_timeline_frame,
        };
    }
    if next_output_frame >= fill_until || next_timeline_frame >= duration_frames {
        match command_rx.recv_timeout(Duration::from_millis(IDLE_WAIT_MS)) {
            Ok(command) => {
                if handle_command(command, state) {
                    return Ok(ControlFlow::Break(()));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(ControlFlow::Break(())),
        }
        return Ok(ControlFlow::Continue(state.mode));
    }

    let frames = chunk_frames.min(fill_until.saturating_sub(next_output_frame) as usize);
    let timeline_frames = scaled_frame_count(frames, state.playback_speed)
        .min(duration_frames.saturating_sub(next_timeline_frame) as usize);
    let next_timeline = next_timeline_frame.saturating_add(timeline_frames as u64);
    let at_end = next_timeline == duration_frames;
    let source = streaming::mix_project_range_result(
        &state.project,
        &mut state.sessions,
        next_timeline_frame,
        timeline_frames,
        state.sample_rate,
    )?;
    let mut samples = if state.playback_speed == default_playback_speed() {
        source
    } else {
        if state.tempo.is_none() {
            state.tempo = Some(streaming::TempoFilter::new(
                state.playback_speed,
                state.sample_rate,
            )?);
        }
        state
            .tempo
            .as_mut()
            .expect("audio tempo filter initialized")
            .process(&source, at_end)?
    };
    let remaining_samples =
        (playback_end.saturating_sub(next_output_frame) as usize).saturating_mul(super::CHANNELS);
    samples.truncate(remaining_samples);
    if at_end {
        samples.resize(remaining_samples, 0.0);
        state.tempo = None;
    }
    let delivered = (samples.len() / super::CHANNELS) as u64;
    store_chunk(
        state.sample_rate,
        shared,
        transport,
        next_output_frame,
        samples,
    );

    Ok(ControlFlow::Continue(FillMode::Play {
        next_output_frame: next_output_frame.saturating_add(delivered),
        next_timeline_frame: next_timeline,
    }))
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
    let current = match shared.window.read() {
        Ok(window) => window.clone(),
        Err(error) => error.into_inner().clone(),
    };
    let mut next = (*current).clone();
    next.store_chunk(transport, start_frame, samples, keep_before, max_frames);
    match shared.window.write() {
        Ok(mut window) => *window = Arc::new(next),
        Err(error) => *error.into_inner() = Arc::new(next),
    }
}

fn fail_playback(state: &mut WorkerState, shared: &OutputState, error: String) {
    if let Some(transport) = state.transport.take() {
        output::fail_output(
            format!("Audio rendering failed: {error}"),
            shared,
            Some(&transport),
        );
    }
    state.tempo = None;
    state.mode = FillMode::Idle;
}

fn frames_for_ms(sample_rate: u32, milliseconds: u64) -> usize {
    (sample_rate as u64 * milliseconds / 1_000) as usize
}

fn scaled_frame_count(frames: usize, playback_speed: Fraction) -> usize {
    let numerator = fraction_numerator(playback_speed).max(1) as u128;
    let denominator = fraction_denominator(playback_speed).max(1) as u128;
    let frames = frames as u128;
    frames
        .saturating_mul(numerator)
        .saturating_add(denominator.saturating_sub(1))
        .saturating_div(denominator)
        .min(usize::MAX as u128) as usize
}

#[cfg(test)]
#[test]
fn playback_worker_reanchors_tempo_after_missing_device_buffers() {
    use super::output::TransportKind;

    ffmpeg_next::init().expect("FFmpeg");
    let sample_rate = 48_000;
    let start = 4_800;
    let cursor = 9_600;
    let output = OutputState::new(48_000, 2, Arc::default());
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
        sessions: HashMap::new(),
        transport: Some(transport),
        mode: FillMode::Play {
            next_output_frame: start,
            next_timeline_frame: start,
        },
        sample_rate,
        playback_speed: speed,
        tempo: None,
    };
    let (_sender, receiver) = mpsc::channel();
    let result = fill_play(&mut state, &output, start, start, &receiver).unwrap();
    let ControlFlow::Continue(FillMode::Play {
        next_output_frame,
        next_timeline_frame,
    }) = result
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
