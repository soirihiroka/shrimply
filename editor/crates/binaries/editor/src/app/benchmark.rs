//! Drive the normal transport and observe settled frames after the window presents.
use super::{Editor, Screen, playback_state};
use panko_core::{Fraction, Time, nearest_rank_index, time_from_frame};
use serde::Serialize;
use serde_json::{Value, json};
use shrimply_preview_render::{
    benchmark::{EDITOR_BENCHMARK_ENV, EditorBenchmark, frame_count},
    worker::PlaybackTiming,
};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Serialize)]
struct Presentation {
    texture_extent: Option<[u32; 2]>,
    request_ns: u128,
    ready_ns: u128,
    present_ns: u128,
    latency_ns: u128,
}

pub(super) struct Run {
    options: EditorBenchmark,
    pub deadline: Instant,
    started: Option<Instant>,
    extent: Option<[u32; 2]>,
    samples: Vec<Option<Presentation>>,
    window_presents: usize,
    focused_presents: usize,
    passes: Vec<Value>,
}

impl Run {
    pub fn from_env() -> Result<Option<Box<Self>>, String> {
        let Some(value) = std::env::var_os(EDITOR_BENCHMARK_ENV) else {
            return Ok(None);
        };
        let options = serde_json::from_str(&value.to_string_lossy())
            .map_err(|e| format!("Invalid editor benchmark: {e}"))?;
        Ok(Some(Box::new(Self {
            options,
            deadline: Instant::now() + TIMEOUT,
            started: None,
            extent: None,
            samples: Vec::new(),
            window_presents: 0,
            focused_presents: 0,
            passes: Vec::new(),
        })))
    }

    pub fn present(
        &mut self,
        editor: &Editor,
        frame: Option<(PlaybackTiming, Time)>,
        focused: bool,
    ) {
        let Some(start) = self.started else { return };
        self.window_presents += 1;
        self.focused_presents += usize::from(focused);
        let Some((timing, position)) = frame else {
            return;
        };
        let now = Instant::now();
        let state = &editor.session.playback_state;
        let Some(clock) = playback_state::playback_clock(state, now) else {
            return;
        };
        let fps = playback_state::snapshot(state).frame_rate;
        let Some(slot) = self.samples.get_mut(position.as_frame(fps) as usize) else {
            return;
        };
        if slot.is_some() || timing.requested < start {
            return;
        }
        // The nearest-frame transport changes position half a frame before its timestamp.
        let half = Time {
            seconds: editor.session.project.borrow().frame_step().seconds / Fraction::from(2_u64),
        };
        let age = clock.saturating_sub(position.signed_sub(half));
        let latency = age
            .as_nonnegative_duration_ceil()
            .max(now - timing.requested);
        *slot = Some(Presentation {
            texture_extent: editor
                .frame
                .as_ref()
                .map(|image| [image.width, image.height]),
            request_ns: (timing.requested - start).as_nanos(),
            ready_ns: (timing.ready - start).as_nanos(),
            present_ns: (now - start).as_nanos(),
            latency_ns: latency.as_nanos(),
        });
    }

    pub fn tick(&mut self, screen: &Screen, dialog: Option<&str>) -> Result<bool, String> {
        if let Some(message) = dialog {
            return Err(format!("Editor benchmark blocked by dialog: {message}"));
        }
        if Instant::now() >= self.deadline {
            return Err("Editor benchmark timed out".into());
        }
        let Screen::Editor(editor) = screen else {
            return Ok(false);
        };
        let state = &editor.session.playback_state;
        let snap = playback_state::snapshot(state);
        let fps = snap.frame_rate;
        let count = self.options.frames;
        if let Some(start) = self.started {
            if editor.media.preview_extent() != self.extent
                || snap.scrubbing
                || snap.playback_speed != Fraction::from(1_u64)
            {
                return Err("Preview size or transport changed during benchmark".into());
            }
            if snap.position.as_frame(fps) < count {
                if snap.playing {
                    return Ok(false);
                }
                if snap.position.as_frame(fps) + 1 != count
                    || snap.duration.as_frame_ceil(fps) != count
                {
                    return Err("Editor playback interrupted".into());
                }
            }
            playback_state::set_playing(state, false);
            self.finish_pass(
                editor.session.project.borrow().frame_step(),
                start.elapsed(),
            );
        } else {
            if !editor.layers.preview_drawn {
                return Ok(false);
            }
            self.extent = editor.media.preview_extent();
            frame_count(&editor.session.project.borrow(), Some(count))?;
        }
        if shrimply_editing_api::preview::revision(&editor.session.project.borrow())?
            != self.options.content_revision
        {
            return Err("Editor project revision changed".into());
        }
        if self.passes.len() > self.options.replays as usize {
            println!(
                "{}",
                json!({
                    "measurement": "editor_presentation",
                    "content_revision": self.options.content_revision,
                    "preview_extent": self.extent,
                    "fps": fps.to_string(),
                    "first_play": self.passes[0],
                    "replays": self.passes[1..],
                })
            );
            return Ok(true);
        }
        self.samples.clear();
        self.samples.resize_with(count as usize, || None);
        self.window_presents = 0;
        self.focused_presents = 0;
        playback_state::seek_time(state, Time::ZERO);
        shrimply_profiling::clear();
        let start = Instant::now();
        self.started = Some(start);
        self.deadline = start
            + time_from_frame(count, fps)
                .unwrap()
                .as_nonnegative_duration_ceil()
            + TIMEOUT;
        playback_state::set_playing(state, true);
        Ok(false)
    }

    fn finish_pass(&mut self, step: Time, elapsed: Duration) {
        let budget = step.as_nonnegative_duration_ceil().as_nanos();
        let mut missed = Vec::new();
        let mut consecutive = 0;
        let mut longest = 0;
        let frames = self.samples.len();
        let mut times = Vec::with_capacity(frames);
        let mut intervals = Vec::with_capacity(frames);
        let mut previous = None;
        for (frame, sample) in self.samples.iter().enumerate() {
            if let Some(sample) = sample {
                times.push(sample.latency_ns);
                if let Some(last) = previous.replace(sample.present_ns) {
                    intervals.push(sample.present_ns.saturating_sub(last));
                }
                if sample.latency_ns <= budget {
                    consecutive = 0;
                    continue;
                }
            }
            missed.push(frame);
            consecutive += 1;
            longest = longest.max(consecutive);
        }
        // Rank over every scheduled position. A rank beyond the measured
        // latencies belongs to an unpresented frame and has no finite value.
        times.sort_unstable();
        intervals.sort_unstable();
        let p95 = nearest_rank_index(frames, 95).and_then(|i| times.get(i));
        let gap_p95 = nearest_rank_index(intervals.len(), 95).and_then(|i| intervals.get(i));
        self.passes.push(json!({
            "frames": frames,
            "elapsed_ns": elapsed.as_nanos(),
            "window_presents": self.window_presents,
            "focused_presents": self.focused_presents,
            "unpresented": frames - times.len(),
            "missed_frames": missed,
            "max_consecutive_misses": longest,
            "p95_ns": p95,
            "p95_delivery_interval_ns": gap_p95,
            "max_delivery_interval_ns": intervals.last(),
            "presentations": self.samples,
            "profile": shrimply_profiling::report(),
        }));
    }
}
