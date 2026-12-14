use std::collections::VecDeque;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use cpal::traits::DeviceTrait;
use cpal::{FromSample, Sample, SizedSample};
use panko_core::{Fraction, Time, time_from_sample_frame};
use shrimply_project_document::project::scaled_time_delta;

use super::{CHANNELS, SharedAudioLevels};

const RECOVERABLE_ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);
const STREAM_INIT_TIMEOUT: Duration = Duration::from_secs(2);
// Give the mixer one chunk to prime. A stream that opened successfully
// may never get callbacks (e.g. an unlinked PipeWire node).
const PREROLL: Duration = Duration::from_millis(super::worker::CHUNK_MS);

#[derive(Clone)]
pub(super) struct PlaybackWindow {
    transport: Option<Arc<Transport>>,
    start_frame: u64,
    chunks: VecDeque<(u64, Arc<[f32]>)>,
}

#[derive(Clone)]
pub(super) struct PlaybackFailure {
    pub(super) message: String,
    pub(super) requested: bool,
    pub(super) render_error: bool,
}

pub(super) struct OutputShared {
    pub(super) window: RwLock<Arc<PlaybackWindow>>,
    pub(super) shutting_down: AtomicBool,
    pub(super) transport: Mutex<Option<Arc<Transport>>>,
    pub(super) duration_frames: AtomicU64,
    pub(super) levels: SharedAudioLevels,
    pub(super) failure: Mutex<Option<PlaybackFailure>>,
}

#[derive(Clone)]
pub(super) struct OutputState(Arc<OutputShared>);

impl Deref for OutputState {
    type Target = OutputShared;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Clone, Copy)]
pub(super) enum TransportKind {
    Playback { position: Time, speed: Fraction },
    Audition,
}

#[derive(Clone, Copy)]
struct OutputAnchor {
    frame: u64,
    playback_at: Instant,
}

/// Each playback or audition owns its output cursor. A callback from a
/// previous window can only advance or stop that window's transport.
pub(super) struct Transport {
    kind: TransportKind,
    clock: Mutex<OutputAnchor>,
    pub(super) active: AtomicBool,
    pub(super) start_frame: u64,
    pub(super) cursor_frame: AtomicU64,
    pub(super) end_frame: u64,
}

impl OutputState {
    pub(super) fn new(duration_frames: u64, levels: SharedAudioLevels) -> Self {
        Self(Arc::new(OutputShared {
            window: RwLock::new(Arc::new(PlaybackWindow::new())),
            shutting_down: AtomicBool::new(false),
            transport: Mutex::new(None),
            duration_frames: AtomicU64::new(duration_frames),
            levels,
            failure: Mutex::new(None),
        }))
    }

    pub(super) fn read_window(&self) -> Arc<PlaybackWindow> {
        self.window
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(super) fn update_window(&self, f: impl FnOnce(&mut PlaybackWindow)) {
        let mut next = (*self.read_window()).clone();
        f(&mut next);
        *self.window.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(next);
    }

    pub(super) fn observe_failure(&self, report_render_error: bool) -> Option<PlaybackFailure> {
        let mut failure = self.failure.lock().expect("audio failure lock poisoned");
        if failure.as_ref().is_some_and(|f| f.render_error) {
            // Starting another transport can recover from a decode or mix error.
            return report_render_error.then(|| failure.take()).flatten();
        }
        // Keep native stream failures latched until its callbacks have stopped.
        failure.clone()
    }

    pub(super) fn begin_transport(
        &self,
        kind: TransportKind,
        start_frame: u64,
        end_frame: u64,
    ) -> Arc<Transport> {
        let mut failure = self.failure.lock().expect("audio failure lock poisoned");
        if failure.as_ref().is_some_and(|f| f.render_error) {
            *failure = None;
        }
        let transport = Arc::new(Transport {
            kind,
            clock: Mutex::new(OutputAnchor {
                frame: start_frame,
                playback_at: Instant::now() + PREROLL,
            }),
            active: AtomicBool::new(true),
            start_frame,
            cursor_frame: AtomicU64::new(start_frame),
            end_frame,
        });
        if let Some(old) = self
            .transport
            .lock()
            .expect("audio transport lock poisoned")
            .replace(transport.clone())
        {
            old.active.store(false, Ordering::Release);
        }
        transport
    }

    pub(super) fn stop_transport(&self) {
        if let Some(transport) = self
            .transport
            .lock()
            .expect("audio transport lock poisoned")
            .take()
        {
            transport.active.store(false, Ordering::Release);
        }
    }

    pub(super) fn playback_time_at(&self, now: Instant, sample_rate: u32) -> Option<Time> {
        let transport = self
            .transport
            .lock()
            .expect("audio transport lock poisoned")
            .clone()?;
        let TransportKind::Playback { position, speed } = transport.kind else {
            return None;
        };
        let anchor = *transport
            .clock
            .lock()
            .expect("audio playback clock poisoned");
        let offset = time_from_sample_frame(anchor.frame - transport.start_frame, sample_rate);
        let elapsed = offset
            .saturating_add(Time::from_duration(
                now.saturating_duration_since(anchor.playback_at),
            ))
            .saturating_sub(Time::from_duration(
                anchor.playback_at.saturating_duration_since(now),
            ));
        Some(position.saturating_add(scaled_time_delta(elapsed, speed)))
    }
}

impl PlaybackWindow {
    pub(super) fn new() -> Self {
        Self {
            transport: None,
            start_frame: 0,
            chunks: VecDeque::new(),
        }
    }

    pub(super) fn store_chunk(
        &mut self,
        transport: &Arc<Transport>,
        start_frame: u64,
        samples: Vec<f32>,
        keep_before_frame: u64,
        max_frames: usize,
    ) {
        if samples.len() < CHANNELS {
            return;
        }
        let new_end = start_frame.saturating_add((samples.len() / CHANNELS) as u64);
        let new_chunk = (start_frame, Arc::<[f32]>::from(samples));
        if self
            .transport
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, transport))
            || self.chunks.is_empty()
        {
            self.transport = Some(transport.clone());
            self.chunks.clear();
            self.chunks.push_back(new_chunk);
            self.start_frame = start_frame;
        } else {
            let current_end = self.end_frame();
            if start_frame == current_end {
                self.chunks.push_back(new_chunk);
            } else if start_frame > current_end || start_frame < self.start_frame {
                self.chunks.clear();
                self.chunks.push_back(new_chunk);
                self.start_frame = start_frame;
            } else {
                let mut tail = Vec::new();
                while let Some((c_start, c_data)) = self.chunks.pop_back() {
                    let c_end = c_start + (c_data.len() / CHANNELS) as u64;
                    if c_end <= start_frame {
                        self.chunks.push_back((c_start, c_data));
                        break;
                    }
                    if c_end > new_end {
                        let tail_start = new_end.max(c_start);
                        let off = (tail_start - c_start) as usize * CHANNELS;
                        tail.push((tail_start, Arc::<[f32]>::from(&c_data[off..])));
                    }
                    if c_start < start_frame {
                        let keep = (start_frame - c_start) as usize * CHANNELS;
                        self.chunks
                            .push_back((c_start, Arc::<[f32]>::from(&c_data[..keep])));
                        break;
                    }
                }
                self.chunks.push_back(new_chunk);
                for chunk in tail.into_iter().rev() {
                    self.chunks.push_back(chunk);
                }
            }
        }
        let end = self.end_frame();
        let min_start = keep_before_frame
            .max(end.saturating_sub(max_frames as u64))
            .min(end);
        if min_start > self.start_frame {
            self.start_frame = min_start;
            while let Some((c_start, c_data)) = self.chunks.front() {
                if c_start + (c_data.len() / CHANNELS) as u64 <= self.start_frame {
                    self.chunks.pop_front();
                } else {
                    break;
                }
            }
        }
    }

    fn sample_at(&self, frame: u64) -> Option<(f32, f32)> {
        if frame < self.start_frame {
            return None;
        }
        let idx = self.chunks.partition_point(|(start, _)| *start <= frame);
        let (c_start, data) = self.chunks.get(idx.checked_sub(1)?)?;
        let offset = usize::try_from(frame - *c_start)
            .ok()?
            .checked_mul(CHANNELS)?;
        Some((*data.get(offset)?, *data.get(offset + 1)?))
    }

    fn end_frame(&self) -> u64 {
        self.chunks
            .back()
            .map_or(self.start_frame, |(start, data)| {
                start.saturating_add((data.len() / CHANNELS) as u64)
            })
    }
}

pub(super) fn build_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    output_state: OutputState,
) -> Result<cpal::Stream, String> {
    match sample_format {
        cpal::SampleFormat::F32 => build_output_stream::<f32>(device, *config, output_state),
        cpal::SampleFormat::I16 => build_output_stream::<i16>(device, *config, output_state),
        cpal::SampleFormat::U16 => build_output_stream::<u16>(device, *config, output_state),
        other => Err(format!("Unsupported audio output sample format {other:?}")),
    }
}

fn build_output_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    output_state: OutputState,
) -> Result<cpal::Stream, String>
where
    T: Sample + SizedSample + FromSample<f32>,
{
    let error_state = output_state.clone();
    let channels = (config.channels as usize).max(1);
    let mut last_recoverable_log = None;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info| {
                let now = Instant::now();
                let ts = info.timestamp();
                let latency = ts.playback.duration_since(ts.callback);
                let playback_at = now.checked_add(latency).unwrap_or(now);
                write_output(
                    data,
                    channels,
                    &output_state,
                    now,
                    playback_at,
                    config.sample_rate,
                );
            },
            move |error| handle_output_error(error, &error_state, &mut last_recoverable_log),
            Some(STREAM_INIT_TIMEOUT),
        )
        .map_err(|e| e.to_string())
}

fn write_output<T: Sample + FromSample<f32>>(
    output: &mut [T],
    channels: usize,
    output_state: &OutputState,
    now: Instant,
    playback_at: Instant,
    sample_rate: u32,
) {
    let silence = T::from_sample(0.0);
    let window = output_state.read_window();
    let current = output_state
        .transport
        .try_lock()
        .ok()
        .and_then(|t| t.clone());
    let Some(transport) = current
        .as_ref()
        .or(window.transport.as_ref())
        .filter(|t| t.active.load(Ordering::Acquire))
    else {
        output.fill(silence);
        return;
    };
    let samples = window
        .transport
        .as_ref()
        .filter(|owner| Arc::ptr_eq(owner, transport))
        .map(|_| window.as_ref());
    let mut cursor = transport.cursor_frame.load(Ordering::Acquire);
    if matches!(transport.kind, TransportKind::Playback { .. }) {
        let Ok(mut anchor) = transport.clock.try_lock() else {
            output.fill(silence);
            return;
        };
        let starting = cursor == transport.start_frame;
        let grace = if starting { Duration::ZERO } else { PREROLL };
        let late = now
            .saturating_duration_since(anchor.playback_at)
            .saturating_sub(grace);
        if !late.is_zero()
            && Time::from_duration(late).as_sample_frame(sample_rate) > cursor - anchor.frame
        {
            let elapsed =
                Time::from_duration(playback_at.saturating_duration_since(anchor.playback_at));
            cursor = anchor
                .frame
                .saturating_add(elapsed.as_sample_frame(sample_rate))
                .min(transport.end_frame);
        } else if starting && samples.and_then(|w| w.sample_at(cursor)).is_none() {
            anchor.playback_at = now + PREROLL;
            output.fill(silence);
            return;
        }
        if cursor < transport.end_frame {
            *anchor = OutputAnchor {
                frame: cursor,
                playback_at,
            };
        }
    }
    let mut peaks = [0.0; CHANNELS];
    let is_playback = matches!(transport.kind, TransportKind::Playback { .. });
    let mut chunk_idx = samples.map_or(0, |w| {
        if cursor < w.start_frame {
            0
        } else {
            w.chunks
                .partition_point(|(start, _)| *start <= cursor)
                .saturating_sub(1)
        }
    });
    for frame in output.chunks_mut(channels) {
        let (left, right) = if cursor >= transport.end_frame {
            (0.0, 0.0)
        } else {
            let sample = samples.and_then(|w| {
                if cursor < w.start_frame {
                    return None;
                }
                while let Some((c_start, data)) = w.chunks.get(chunk_idx) {
                    let c_end = c_start.saturating_add((data.len() / CHANNELS) as u64);
                    if cursor < *c_start {
                        return None;
                    }
                    if cursor < c_end {
                        let off = (cursor - *c_start) as usize * CHANNELS;
                        return Some((data[off], data[off + 1]));
                    }
                    chunk_idx += 1;
                }
                None
            });
            // Playback underruns occupy device time. Audition waits for the mix.
            if sample.is_some() || is_playback {
                cursor += 1;
            }
            sample.unwrap_or((0.0, 0.0))
        };
        write_frame(frame, left, right);
        for (peak, sample) in peaks.iter_mut().zip([left, right]) {
            let amp = sample.abs();
            if amp.is_finite() && amp > *peak {
                *peak = amp;
            }
        }
    }
    transport.cursor_frame.store(cursor, Ordering::Release);
    if cursor >= transport.end_frame {
        transport.active.store(false, Ordering::Release);
    }
    output_state.levels.record(peaks);
}

#[cfg(test)]
fn next_frame(
    transport: &Transport,
    window: Option<&PlaybackWindow>,
    cursor: &mut u64,
) -> (f32, f32) {
    if !transport.active.load(Ordering::Acquire) || *cursor >= transport.end_frame {
        return (0.0, 0.0);
    }
    let samples = window.and_then(|w| w.sample_at(*cursor));
    if samples.is_some() || matches!(transport.kind, TransportKind::Playback { .. }) {
        *cursor += 1;
    }
    samples.unwrap_or((0.0, 0.0))
}

pub(super) fn write_frame<T: Sample + FromSample<f32>>(frame: &mut [T], left: f32, right: f32) {
    match frame {
        [] => {}
        [mono] => *mono = T::from_sample((left + right) * 0.5),
        [output_left, output_right, rest @ ..] => {
            *output_left = T::from_sample(left);
            *output_right = T::from_sample(right);
            rest.fill(T::from_sample(0.0));
        }
    }
}

fn handle_output_error(
    error: cpal::Error,
    output_state: &OutputState,
    last_log: &mut Option<Instant>,
) {
    if output_state.shutting_down.load(Ordering::SeqCst) {
        return;
    }
    if matches!(
        error.kind(),
        cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged
    ) {
        let now = Instant::now();
        if last_log
            .as_ref()
            .is_none_or(|last| now.duration_since(*last) >= RECOVERABLE_ERROR_LOG_INTERVAL)
        {
            tracing::warn!("Streaming audio output recovered from: {error}");
            *last_log = Some(now);
        }
        return;
    }
    fail_output(format!("Audio output failed: {error}"), output_state, None);
}

pub(super) fn fail_output(
    message: String,
    output_state: &OutputState,
    expected: Option<&Arc<Transport>>,
) {
    let mut failure = output_state
        .failure
        .lock()
        .expect("audio failure lock poisoned");
    if output_state.shutting_down.load(Ordering::Acquire)
        || failure
            .as_ref()
            .is_some_and(|f| !f.render_error || expected.is_some())
    {
        return;
    }
    let mut current = output_state
        .transport
        .lock()
        .expect("audio transport lock poisoned");
    if let Some(expected) = expected
        && current
            .as_ref()
            .is_none_or(|active| !Arc::ptr_eq(expected, active))
    {
        return;
    }
    tracing::error!("{message}");
    let active = current
        .take()
        .is_some_and(|t| t.active.swap(false, Ordering::AcqRel));
    let requested = active || failure.as_ref().is_some_and(|f| f.requested);
    *failure = Some(PlaybackFailure {
        message,
        requested,
        render_error: expected.is_some(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_output_stops_at_its_own_endpoint_and_discards_old_audio() {
        let playback = TransportKind::Playback {
            position: Time::from_seconds(1),
            speed: Fraction::from(2_u64),
        };
        let now = Instant::now();
        let playback_at = now + Duration::from_millis(20);
        for end in [3, 12] {
            let state = OutputState::new(6, Arc::default());
            let old = state.begin_transport(playback, 0, 3);
            let mut window = PlaybackWindow::new();
            window.store_chunk(&old, 0, vec![1.0; 6], 0, 12);
            fail_output("worker error before the seek".into(), &state, Some(&old));
            assert!(state.failure.lock().unwrap().is_some());
            assert!(state.observe_failure(false).is_none());
            let active = state.begin_transport(playback, 0, end);
            fail_output("worker error after the seek".into(), &state, Some(&old));
            assert!(state.failure.lock().unwrap().is_none());
            let mut cursor = 0;
            assert_eq!(next_frame(&old, Some(&window), &mut cursor), (0.0, 0.0));
            assert_eq!(cursor, 0);
            assert_eq!(active.cursor_frame.load(Ordering::Acquire), 0);

            let mut pending = [f32::NAN; 2 * CHANNELS];
            write_output(&mut pending, CHANNELS, &state, now, now, 1_000);
            assert_eq!(pending, [0.; 2 * CHANNELS]);
            assert_eq!(active.cursor_frame.load(Ordering::Acquire), 0);

            window.store_chunk(&active, 0, vec![0.5; CHANNELS], 0, 12);
            *state.window.write().unwrap() = Arc::new(window.clone());
            write_output(&mut pending, CHANNELS, &state, now, playback_at, 1_000);
            assert_eq!(pending, [0.5, 0.5, 0., 0.]);
            assert_eq!(active.cursor_frame.load(Ordering::Acquire), 2);
            assert_eq!(
                state.playback_time_at(now, 1_000),
                Some(Time::from_seconds(1))
            );

            window.store_chunk(&active, 0, vec![0.5; end as usize * CHANNELS], 0, 12);
            *state.window.write().unwrap() = Arc::new(window);
            let audio_samples = (end as usize - 2) * CHANNELS;
            let mut hardware = vec![f32::NAN; audio_samples + CHANNELS];
            write_output(
                &mut hardware,
                CHANNELS,
                &state,
                now + Duration::from_millis(2),
                playback_at + Duration::from_millis(2),
                1_000,
            );
            assert_eq!(
                state.playback_time_at(playback_at + Duration::from_millis(1), 1_000),
                Some(Time::from_fraction(1_002, 1_000)),
            );
            assert_eq!(hardware[audio_samples..], [0.0, 0.0]);
            assert!(
                hardware[..audio_samples]
                    .iter()
                    .all(|sample| *sample == 0.5)
            );
            assert_eq!(active.cursor_frame.load(Ordering::Acquire), end);
            assert!(!active.active.load(Ordering::Acquire));

            let failing = state.begin_transport(playback, 0, 3);
            fail_output("mix error".into(), &state, Some(&failing));
            assert_eq!(state.observe_failure(true).unwrap().message, "mix error");
            assert!(state.observe_failure(true).is_none());

            let failing = state.begin_transport(playback, 0, 3);
            fail_output("mix error".into(), &state, Some(&failing));
            fail_output("device disconnected".into(), &state, None);
            let failure = state.observe_failure(false).unwrap();
            assert!(failure.requested);
            assert!(!failure.render_error);
            assert_eq!(failure.message, "device disconnected");
            assert!(state.observe_failure(true).is_some());
        }
    }

    #[test]
    fn playback_without_callbacks_advances_and_rejoins_at_the_audible_sample() {
        let state = OutputState::new(2_000, Arc::default());
        let playback = TransportKind::Playback {
            position: Time::from_fraction(1, 10),
            speed: Fraction::from(2_u64),
        };
        let transport = state.begin_transport(playback, 100, 1_000);
        let start = transport.clock.lock().unwrap().playback_at;
        let ms = |t| start + Duration::from_millis(t);
        assert_eq!(
            state.playback_time_at(start - PREROLL, 1_000),
            Some(Time::from_fraction(1, 10))
        );
        assert_eq!(
            state.playback_time_at(ms(200), 1_000),
            Some(Time::from_fraction(1, 2))
        );
        let mut window = PlaybackWindow::new();
        let audio = (0..900).flat_map(|i| [i as f32; CHANNELS]).collect();
        window.store_chunk(&transport, 100, audio, 0, 900);
        *state.window.write().unwrap() = Arc::new(window);
        let mut samples = [0.; 2 * CHANNELS];
        {
            let _reading = transport.clock.lock().unwrap();
            samples.fill(1.);
            write_output(&mut samples, CHANNELS, &state, ms(198), ms(210), 1_000);
            assert_eq!(samples, [0.; 2 * CHANNELS]);
        }
        write_output(&mut samples, CHANNELS, &state, ms(200), ms(212), 1_000);
        assert_eq!(samples, [212., 212., 213., 213.]);
        assert_eq!(
            state.playback_time_at(ms(200), 1_000),
            Some(Time::from_fraction(1, 2))
        );
        // Device latency jitter alone must not drop audio.
        write_output(&mut samples, CHANNELS, &state, ms(202), ms(216), 1_000);
        assert_eq!(samples, [214., 214., 215., 215.]);
        assert_eq!(
            state.playback_time_at(ms(502), 1_000),
            Some(Time::from_fraction(11, 10))
        );
        write_output(&mut samples, CHANNELS, &state, ms(502), ms(512), 1_000);
        assert_eq!(samples, [510., 510., 511., 511.]);
        state.stop_transport();
        assert_eq!(state.playback_time_at(ms(600), 1_000), None);
    }

    #[test]
    fn playback_keeps_first_sample_while_mixer_is_busy() {
        let state = OutputState::new(10, Arc::default());
        let transport = state.begin_transport(
            TransportKind::Playback {
                position: Time::ZERO,
                speed: Fraction::from(1_u64),
            },
            0,
            10,
        );
        let mut now = transport.clock.lock().unwrap().playback_at - PREROLL;
        let mut output = [1.; CHANNELS];
        for _ in 0..12 {
            write_output(&mut output, CHANNELS, &state, now, now + PREROLL, 1_000);
            assert_eq!(output, [0.; CHANNELS]);
            assert_eq!(state.playback_time_at(now, 1_000), Some(Time::ZERO));
            now += PREROLL / 2;
        }
        let mut window = PlaybackWindow::new();
        window.store_chunk(&transport, 0, vec![0.75; CHANNELS], 0, 10);
        *state.window.write().unwrap() = Arc::new(window);
        write_output(&mut output, CHANNELS, &state, now, now + PREROLL, 1_000);
        assert_eq!(output, [0.75; CHANNELS]);
    }

    #[test]
    fn playback_audition_waits_for_audio_and_routes_stereo_to_the_device() {
        let state = OutputState::new(12, Arc::default());
        let audition = state.begin_transport(TransportKind::Audition, 10, 12);
        let mut cursor = 10;
        assert_eq!(next_frame(&audition, None, &mut cursor), (0., 0.));
        assert_eq!(cursor, 10);

        let mut mono = [0.];
        write_frame(&mut mono, 0.25, 0.75);
        assert_eq!(mono, [0.5]);
        let mut surround = [f32::NAN; 6];
        write_frame(&mut surround, 0.25, 0.75);
        assert_eq!(surround, [0.25, 0.75, 0., 0., 0., 0.]);
    }
}
