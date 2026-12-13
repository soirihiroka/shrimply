use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use cpal::traits::DeviceTrait;
use panko_core::{Fraction, Time, time_from_sample_frame};
use shrimply_project_document::project::scaled_time_delta;

use super::CHANNELS;
use super::SharedAudioLevels;

const RECOVERABLE_ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);
const STREAM_INIT_TIMEOUT: Duration = Duration::from_secs(2);
// Give the mixer one chunk to prime. A stream that opened successfully
// may never get callbacks (e.g. an unlinked PipeWire node).
const PREROLL: Duration = Duration::from_millis(super::worker::CHUNK_MS);

#[derive(Clone)]
pub(super) struct PlaybackWindow {
    transport: Option<Arc<Transport>>,
    start_frame: u64,
    samples: Vec<f32>,
}

pub(super) type SharedPlaybackWindow = Arc<RwLock<Arc<PlaybackWindow>>>;

#[derive(Clone)]
pub(super) struct PlaybackFailure {
    pub(super) message: String,
    pub(super) requested: bool,
    pub(super) render_error: bool,
}

#[derive(Clone)]
pub(super) struct OutputState {
    pub(super) window: SharedPlaybackWindow,
    pub(super) shutting_down: Arc<AtomicBool>,
    pub(super) transport: Arc<Mutex<Option<Arc<Transport>>>>,
    pub(super) duration_frames: Arc<AtomicU64>,
    pub(super) output_channels: usize,
    pub(super) levels: SharedAudioLevels,
    pub(super) failure: Arc<Mutex<Option<PlaybackFailure>>>,
    pub(super) recoverable_error_log: Arc<Mutex<Option<Instant>>>,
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
    pub(super) fn new(
        duration_frames: u64,
        output_channels: usize,
        levels: SharedAudioLevels,
    ) -> Self {
        Self {
            window: Arc::new(RwLock::new(Arc::new(PlaybackWindow::new()))),
            shutting_down: Arc::default(),
            transport: Arc::default(),
            duration_frames: Arc::new(AtomicU64::new(duration_frames)),
            output_channels,
            levels,
            failure: Arc::default(),
            recoverable_error_log: Arc::default(),
        }
    }

    pub(super) fn observe_failure(&self, report_render_error: bool) -> Option<PlaybackFailure> {
        let mut failure = self.failure.lock().expect("audio failure lock poisoned");
        if failure.as_ref().is_some_and(|failure| failure.render_error) {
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
        if failure.as_ref().is_some_and(|failure| failure.render_error) {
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
        let mut current = self
            .transport
            .lock()
            .expect("audio transport lock poisoned");
        if let Some(old) = current.replace(transport.clone()) {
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
        // The newest submitted buffer may still be queued in the device.
        // Between callbacks the clock keeps running, even if the graph
        // disconnects. On reconnection write_output skips the silent gap.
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
            samples: Vec::new(),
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
        if samples.is_empty() {
            return;
        }

        if self
            .transport
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, transport))
        {
            self.transport = Some(transport.clone());
            self.start_frame = start_frame;
            self.samples = samples;
        } else {
            self.merge_chunk(start_frame, samples);
        }

        self.trim_before(keep_before_frame);
        self.trim_to_max_frames(max_frames);
    }

    fn merge_chunk(&mut self, start_frame: u64, samples: Vec<f32>) {
        let current_end = self.end_frame();
        if start_frame == current_end {
            self.samples.extend(samples);
            return;
        }
        if start_frame > current_end || start_frame < self.start_frame {
            self.start_frame = start_frame;
            self.samples = samples;
            return;
        }

        let overlap_samples = start_frame.saturating_sub(self.start_frame) as usize * CHANNELS;
        let replace_len = samples
            .len()
            .min(self.samples.len().saturating_sub(overlap_samples));
        self.samples[overlap_samples..overlap_samples + replace_len]
            .copy_from_slice(&samples[..replace_len]);
        if replace_len < samples.len() {
            self.samples.extend_from_slice(&samples[replace_len..]);
        }
    }

    fn sample_at(&self, frame: u64) -> Option<(f32, f32)> {
        if frame < self.start_frame || frame >= self.end_frame() {
            return None;
        }
        let index = frame.saturating_sub(self.start_frame) as usize * CHANNELS;
        Some((
            self.samples.get(index).copied().unwrap_or(0.0),
            self.samples.get(index + 1).copied().unwrap_or(0.0),
        ))
    }

    fn end_frame(&self) -> u64 {
        self.start_frame
            .saturating_add((self.samples.len() / CHANNELS) as u64)
    }

    fn trim_before(&mut self, frame: u64) {
        if frame <= self.start_frame {
            return;
        }
        let drain_frames = frame
            .saturating_sub(self.start_frame)
            .min((self.samples.len() / CHANNELS) as u64) as usize;
        self.samples.drain(..drain_frames * CHANNELS);
        self.start_frame = self.start_frame.saturating_add(drain_frames as u64);
    }

    fn trim_to_max_frames(&mut self, max_frames: usize) {
        let frame_count = self.samples.len() / CHANNELS;
        if frame_count <= max_frames {
            return;
        }
        let drain_frames = frame_count - max_frames;
        self.samples.drain(..drain_frames * CHANNELS);
        self.start_frame = self.start_frame.saturating_add(drain_frames as u64);
    }
}

pub(super) fn build_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    output_state: OutputState,
) -> Result<cpal::Stream, String> {
    match sample_format {
        cpal::SampleFormat::F32 => {
            build_output_stream(device, *config, output_state, |sample| sample)
        }
        cpal::SampleFormat::I16 => build_output_stream(device, *config, output_state, |sample| {
            (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
        }),
        cpal::SampleFormat::U16 => build_output_stream(device, *config, output_state, |sample| {
            ((sample.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16
        }),
        other => Err(format!("Unsupported audio output sample format {other:?}")),
    }
}

fn build_output_stream<T: cpal::SizedSample + Copy>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    output_state: OutputState,
    convert: impl Fn(f32) -> T + Send + 'static,
) -> Result<cpal::Stream, String> {
    let error_state = output_state.clone();
    device
        .build_output_stream(
            config,
            move |data, info| {
                let now = Instant::now();
                let timestamp = info.timestamp();
                let latency = timestamp.playback.duration_since(timestamp.callback);
                let playback_at = now.checked_add(latency).unwrap_or(now);
                write_output(
                    data,
                    &output_state,
                    now,
                    playback_at,
                    config.sample_rate,
                    &convert,
                );
            },
            move |error| handle_output_error(error, &error_state),
            Some(STREAM_INIT_TIMEOUT),
        )
        .map_err(|error| error.to_string())
}

fn write_output<T: Copy>(
    output: &mut [T],
    output_state: &OutputState,
    now: Instant,
    playback_at: Instant,
    sample_rate: u32,
    convert: impl Fn(f32) -> T,
) {
    let window = playback_window(output_state);
    let current = output_state
        .transport
        .try_lock()
        .ok()
        .and_then(|transport| transport.clone());
    let Some(transport) = current
        .as_ref()
        .or(window.transport.as_ref())
        .filter(|t| t.active.load(Ordering::Acquire))
    else {
        output.fill(convert(0.));
        return;
    };
    let samples = window
        .transport
        .as_ref()
        .filter(|owner| Arc::ptr_eq(owner, transport))
        .map(|_| window.as_ref());
    let mut cursor = transport.cursor_frame.load(Ordering::Acquire);
    if matches!(transport.kind, TransportKind::Playback { .. }) {
        // Check and publish in one nonblocking operation, before mixing.
        // A late callback cannot overwrite the clock with a stale cursor.
        let Ok(mut anchor) = transport.clock.try_lock() else {
            output.fill(convert(0.));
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
            // Skip a disconnected interval, including queued device latency.
            let elapsed =
                Time::from_duration(playback_at.saturating_duration_since(anchor.playback_at));
            cursor = anchor
                .frame
                .saturating_add(elapsed.as_sample_frame(sample_rate))
                .min(transport.end_frame);
        } else if starting && samples.and_then(|w| w.sample_at(cursor)).is_none() {
            // Callbacks are arriving but the first mix is still pending.
            // Keep the original sample even when decoding takes several chunks.
            anchor.playback_at = now + PREROLL;
            output.fill(convert(0.));
            return;
        }
        if cursor < transport.end_frame {
            *anchor = OutputAnchor {
                frame: cursor,
                playback_at,
            };
        }
    }
    let mut peaks = [0.; CHANNELS];
    for frame in output.chunks_mut(output_state.output_channels) {
        let (left, right) = next_frame(transport, samples, &mut cursor);
        write_frame(frame, left, right, &convert);
        for (peak, sample) in peaks.iter_mut().zip([left, right]) {
            let sample = sample.abs();
            if sample.is_finite() && sample > *peak {
                *peak = sample;
            }
        }
    }
    transport.cursor_frame.store(cursor, Ordering::Release);
    if cursor >= transport.end_frame {
        transport.active.store(false, Ordering::Release);
    }
    output_state.levels.record(peaks);
}

fn playback_window(output_state: &OutputState) -> Arc<PlaybackWindow> {
    match output_state.window.read() {
        Ok(window) => window.clone(),
        Err(error) => error.into_inner().clone(),
    }
}

fn next_frame(
    transport: &Transport,
    window: Option<&PlaybackWindow>,
    cursor: &mut u64,
) -> (f32, f32) {
    if !transport.active.load(Ordering::Acquire) || *cursor >= transport.end_frame {
        return (0., 0.);
    }
    let samples = window.and_then(|window| window.sample_at(*cursor));
    // Playback underruns occupy device time. Audition waits for the mix.
    if samples.is_some() || matches!(transport.kind, TransportKind::Playback { .. }) {
        *cursor += 1;
    }
    samples.unwrap_or((0., 0.))
}

fn write_frame<T: Copy>(frame: &mut [T], left: f32, right: f32, convert: impl Fn(f32) -> T) {
    match frame {
        [] => {}
        [mono] => *mono = convert((left + right) * 0.5),
        [output_left, output_right, rest @ ..] => {
            *output_left = convert(left);
            *output_right = convert(right);
            rest.fill(convert(0.));
        }
    }
}

fn handle_output_error(error: cpal::Error, output_state: &OutputState) {
    if output_state.shutting_down.load(Ordering::SeqCst) {
        return;
    }
    if matches!(
        error.kind(),
        cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged
    ) {
        let now = Instant::now();
        let mut last_log = match output_state.recoverable_error_log.lock() {
            Ok(last_log) => last_log,
            Err(error) => error.into_inner(),
        };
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
            .is_some_and(|failure| !failure.render_error || expected.is_some())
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
        .is_some_and(|transport| transport.active.swap(false, Ordering::AcqRel));
    let requested = active || failure.as_ref().is_some_and(|failure| failure.requested);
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
            let state = OutputState::new(6, 2, Arc::default());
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
            write_output(&mut pending, &state, now, now, 1_000, |sample| sample);
            assert_eq!(pending, [0.; 2 * CHANNELS]);
            assert_eq!(active.cursor_frame.load(Ordering::Acquire), 0);

            window.store_chunk(&active, 0, vec![0.5; CHANNELS], 0, 12);
            *state.window.write().unwrap() = Arc::new(window.clone());
            write_output(&mut pending, &state, now, playback_at, 1_000, |sample| {
                sample
            });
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
                &state,
                now + Duration::from_millis(2),
                playback_at + Duration::from_millis(2),
                1_000,
                |sample| sample,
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
        let state = OutputState::new(2_000, 2, Arc::default());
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
            write_output(&mut samples, &state, ms(198), ms(210), 1_000, |s| s);
            assert_eq!(samples, [0.; 2 * CHANNELS]);
        }
        write_output(&mut samples, &state, ms(200), ms(212), 1_000, |s| s);
        assert_eq!(samples, [212., 212., 213., 213.]);
        assert_eq!(
            state.playback_time_at(ms(200), 1_000),
            Some(Time::from_fraction(1, 2))
        );
        // Device latency jitter alone must not drop audio.
        write_output(&mut samples, &state, ms(202), ms(216), 1_000, |s| s);
        assert_eq!(samples, [214., 214., 215., 215.]);
        assert_eq!(
            state.playback_time_at(ms(502), 1_000),
            Some(Time::from_fraction(11, 10))
        );
        write_output(&mut samples, &state, ms(502), ms(512), 1_000, |s| s);
        assert_eq!(samples, [510., 510., 511., 511.]);
        state.stop_transport();
        assert_eq!(state.playback_time_at(ms(600), 1_000), None);
    }

    #[test]
    fn playback_keeps_first_sample_while_mixer_is_busy() {
        let state = OutputState::new(10, 2, Arc::default());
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
            write_output(&mut output, &state, now, now + PREROLL, 1_000, |s| s);
            assert_eq!(output, [0.; CHANNELS]);
            assert_eq!(state.playback_time_at(now, 1_000), Some(Time::ZERO));
            now += PREROLL / 2;
        }
        let mut window = PlaybackWindow::new();
        window.store_chunk(&transport, 0, vec![0.75; CHANNELS], 0, 10);
        *state.window.write().unwrap() = Arc::new(window);
        write_output(&mut output, &state, now, now + PREROLL, 1_000, |s| s);
        assert_eq!(output, [0.75; CHANNELS]);
    }

    #[test]
    fn playback_audition_waits_for_audio_and_routes_stereo_to_the_device() {
        let state = OutputState::new(12, 2, Arc::default());
        let audition = state.begin_transport(TransportKind::Audition, 10, 12);
        let mut cursor = 10;
        assert_eq!(next_frame(&audition, None, &mut cursor), (0., 0.));
        assert_eq!(cursor, 10);

        let mut mono = [0.];
        write_frame(&mut mono, 0.25, 0.75, |sample| sample);
        assert_eq!(mono, [0.5]);
        let mut surround = [f32::NAN; 6];
        write_frame(&mut surround, 0.25, 0.75, |sample| sample);
        assert_eq!(surround, [0.25, 0.75, 0., 0., 0., 0.]);
    }
}
