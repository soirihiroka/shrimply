//! Playback benchmark protocol and production-worker throughput.
use crate::{
    CompositeAccuracy,
    worker::{
        EventReceiver, PlaybackRenderEvent, PlaybackRenderObserver, VideoCommand,
        VideoCommandSender, VideoEvent,
    },
};
use panko_core::{Fraction, Time, frame_rate_from_duration, percentile, time_from_frame};
use serde::Serialize;
use shrimply_project_document::Project;
use std::{
    fmt::Write,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

pub const EDITOR_BENCHMARK_ENV: &str = "SHRIMPLY_NORI_BENCHMARK";

#[derive(serde::Deserialize, Serialize)]
pub struct EditorBenchmark {
    pub frames: u64,
    pub replays: u32,
    pub content_revision: String,
}

const WORKER_TIMEOUT: Duration = Duration::from_secs(180);
const DEFAULT_FRAMES: u64 = 120;
const MAX_SCRUB_FRAMES: u64 = 120;

fn scrub_schedule(count: u64) -> Vec<u64> {
    let n = count.min(MAX_SCRUB_FRAMES) as usize;
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut order = Vec::with_capacity(n);
    let mut prev = u64::MAX;
    for _ in 0..n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut target = (state >> 16) % count;
        if target == prev {
            target = (target + 1) % count;
        }
        prev = target;
        order.push(target);
    }
    order
}

pub struct Report<F> {
    pub text: String,
    pub passes: Vec<Pass>,
    pub first_play: Option<Replay>,
    pub replays: Vec<Replay>,
    pub frame: Option<F>,
}

#[derive(Serialize)]
pub struct DeliveryOverrun {
    pub frame: u64,
    pub interval_ns: u128,
}

#[derive(Serialize)]
pub struct Pass {
    pub pass: &'static str,
    pub frames: u64,
    pub cleared_frames: u64,
    pub elapsed_ns: u128,
    pub fps: String,
    pub steady_fps: String,
    pub first_frame_ns: u128,
    /// Request to completion in schedule order, including startup at index zero.
    pub frame_times_ns: Box<[u128]>,
    pub p50_ns: u128,
    pub p95_ns: u128,
    pub p95_delivery_interval_ns: u128,
    pub max_delivery_interval_ns: u128,
    /// Unpaced delivery gaps longer than a project frame, excluding startup and seeks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_overruns: Option<Box<[DeliveryOverrun]>>,
    pub max_ns: u128,
    pub profile: serde_json::Value,
}

pub fn frame_count(project: &Project, requested: Option<u64>) -> Result<u64, String> {
    let available = panko_core::frame_count(project.duration(), project.fps)
        .ok_or("Invalid project duration or frame rate")?;
    let count = requested.unwrap_or(available.min(DEFAULT_FRAMES));
    if count < 2 {
        return Err("Benchmark needs at least two frames".into());
    }
    if count > available {
        return Err("Benchmark exceeds project duration".into());
    }
    Ok(count)
}

enum Event<F> {
    Submitted(Time),
    MediaPrepared(uuid::Uuid, Instant),
    Render(VideoEvent<F>),
}

#[derive(Serialize)]
pub struct Replay {
    pub frames: u64,
    /// Scheduled tick to first on-time delivery. A missed deadline has no sample.
    pub frame_times_ns: Box<[Option<u128>]>,
    pub missed_frames: Box<[u64]>,
    pub clip_starts: Box<[ClipStart]>,
    pub profile: serde_json::Value,
}

#[derive(Serialize)]
pub struct ClipStart {
    pub item_id: uuid::Uuid,
    pub frame: u64,
    /// None if playback never caught up within this clip and pass.
    pub first_on_time_frame: Option<u64>,
    /// Lead time for the decoded first video frame or uploaded still image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_ready_before_start_ns: Option<u128>,
}

fn profile_snapshot() -> serde_json::Value {
    serde_json::to_value(shrimply_profiling::report()).expect("serialized profiling report")
}

fn replay<F>(
    commands: &VideoCommandSender,
    events: &mpsc::Receiver<Event<F>>,
    count: u64,
    fps: Fraction,
    clips: &[(uuid::Uuid, u64, u64)],
) -> Result<Replay, String> {
    shrimply_profiling::clear();
    let mut ready = std::collections::HashMap::new();
    let mut frame_times = Vec::with_capacity(count as usize);
    let started = Instant::now();
    let mut deadline = started;
    for frame in 0..count {
        let tick = deadline;
        let position = time_from_frame(frame, fps).ok_or("Invalid frame position")?;
        deadline = started
            + time_from_frame(frame + 1, fps)
                .ok_or("Invalid frame deadline")?
                .as_nonnegative_duration_ceil();
        if Instant::now() >= deadline {
            frame_times.push(None);
            continue;
        }
        commands
            .send(VideoCommand::Render {
                position,
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .map_err(|e| e.to_string())?;
        let mut delivered = None;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match events.recv_timeout(remaining) {
                Ok(Event::MediaPrepared(id, at)) if at >= started => {
                    ready.entry(id).or_insert(at);
                }
                Ok(Event::Render(
                    VideoEvent::Frame {
                        position: shown,
                        playback: Some(timing),
                        ..
                    }
                    | VideoEvent::Clear {
                        position: shown,
                        playback: Some(timing),
                        ..
                    },
                )) if delivered.is_none() && timing.requested >= started && shown == position => {
                    let now = Instant::now();
                    if now <= deadline {
                        delivered = Some(now.duration_since(tick).as_nanos());
                    }
                }
                Ok(Event::Render(
                    VideoEvent::Error(error) | VideoEvent::RenderError { error, .. },
                )) => return Err(error),
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(error) => return Err(error.to_string()),
            }
        }
        frame_times.push(delivered);
    }
    let missed_frames: Box<[_]> = frame_times
        .iter()
        .enumerate()
        .filter_map(|(frame, time)| time.is_none().then_some(frame as u64))
        .collect();
    let clip_starts = clips
        .iter()
        .map(|&(item_id, frame, end)| {
            let first_on_time_frame = (frame..end).find(|&f| frame_times[f as usize].is_some());
            let media_ready_before_start_ns = ready.get(&item_id).and_then(|at| {
                let entry = started + time_from_frame(frame, fps)?.as_nonnegative_duration_ceil();
                entry
                    .checked_duration_since(*at)
                    .map(|lead| lead.as_nanos())
            });
            ClipStart {
                item_id,
                frame,
                first_on_time_frame,
                media_ready_before_start_ns,
            }
        })
        .collect();
    Ok(Replay {
        frames: count,
        clip_starts,
        profile: profile_snapshot(),
        frame_times_ns: frame_times.into_boxed_slice(),
        missed_frames,
    })
}

pub fn run<F: Send + 'static>(
    project: Project,
    count: u64,
    replay_count: u32,
    preview_extent: Option<[u32; 2]>,
    spawn: impl FnOnce(
        Project,
        PlaybackRenderObserver,
    ) -> (VideoCommandSender, EventReceiver<VideoEvent<F>>),
) -> Result<Report<F>, String> {
    frame_count(&project, Some(count))?;
    let fps = project.fps;
    let frame_budget = time_from_frame(1, fps).ok_or("Invalid frame rate")?;
    let mut clips = Vec::new();
    if replay_count > 0 {
        for track in project.video_tracks.iter().filter(|t| t.enabled) {
            for (index, item) in track.items.iter().enumerate() {
                let start = crate::math::clip_entry(&track.items, index).as_frame_ceil(fps);
                let end = item.end.as_frame_ceil(fps).min(count);
                if start < end {
                    clips.push((item.id, start, end));
                }
            }
        }
        clips.sort_by_key(|(_, frame, _)| *frame);
    }
    let (sender, events) = mpsc::channel();
    let submitted_tx = sender.clone();
    let observer = Arc::new(move |event| {
        let event = match event {
            PlaybackRenderEvent::Submitted { position, .. } => Event::Submitted(position),
            PlaybackRenderEvent::MediaPrepared { item_id } => {
                Event::MediaPrepared(uuid::Uuid::from_u128(item_id), Instant::now())
            }
            _ => return,
        };
        let _ = submitted_tx.send(event);
    });
    let (commands, rendered) = spawn(project, observer);
    let forwarding = std::thread::spawn(move || {
        while let Ok(event) = rendered.recv() {
            if sender.send(Event::Render(event)).is_err() {
                break;
            }
        }
    });
    let mut result = (|| {
        let mut report = String::new();
        let mut passes = Vec::new();
        if let Some(extent) = preview_extent {
            commands.send(VideoCommand::SetPreviewExtent(Some(extent)))?;
        }
        // Measure first contact with each source before throughput passes warm it.
        let first_play = (replay_count > 0)
            .then(|| replay(&commands, &events, count, fps, &clips))
            .transpose()?;
        let mut replays = Vec::new();
        for _ in 0..replay_count {
            replays.push(replay(&commands, &events, count, fps, &clips)?);
        }
        let mut completed_frame = None;
        for (pass, accuracy, schedule) in [
            (
                if first_play.is_some() {
                    "AfterReplay"
                } else {
                    "Cold"
                },
                CompositeAccuracy::CONTINUOUS_FULLY_ACCURATE,
                (0..count).collect::<Vec<_>>(),
            ),
            (
                "Warm",
                CompositeAccuracy::CONTINUOUS_FULLY_ACCURATE,
                (0..count).collect::<Vec<_>>(),
            ),
            (
                "Scrub",
                CompositeAccuracy::TIME_ACCURATE,
                scrub_schedule(count),
            ),
        ] {
            let pass_frames = schedule.len() as u64;
            shrimply_profiling::clear();
            let mut samples = Vec::with_capacity(schedule.len());
            let mut intervals = Vec::with_capacity(schedule.len() - 1);
            let started = Instant::now();
            let mut overruns = accuracy.continuous_playback().then(Vec::new);
            let mut last_completed = None;
            let mut first_frame = Duration::ZERO;
            let mut cleared_frames = 0;
            let mut submitted = None;
            let send_frame = |frame_index| {
                let position = time_from_frame(frame_index, fps).ok_or("Invalid frame position")?;
                commands
                    .send(VideoCommand::Render { position, accuracy })
                    .map_err(|e| e.to_string())
            };
            let mut frame_started = Instant::now();
            send_frame(schedule[0])?;
            for (step, &frame_index) in schedule.iter().enumerate() {
                let position = time_from_frame(frame_index, fps).ok_or("Invalid frame position")?;
                let next_index = schedule.get(step + 1).copied();
                let deadline = frame_started + WORKER_TIMEOUT;
                let mut next_started = None;
                let mut notification = submitted.take();
                loop {
                    let event = if let Some(pos) = notification.take() {
                        Event::Submitted(pos)
                    } else {
                        let timeout = deadline
                            .checked_duration_since(Instant::now())
                            .ok_or_else(|| format!("{pass} frame {frame_index} timed out"))?;
                        events
                            .recv_timeout(timeout)
                            .map_err(|e| format!("{pass} frame {frame_index}: {e}"))?
                    };
                    match event {
                        Event::Submitted(_) if !accuracy.continuous_playback() => {}
                        Event::Render(
                            VideoEvent::Frame {
                                render_generation, ..
                            }
                            | VideoEvent::Clear {
                                render_generation, ..
                            },
                        ) if !commands.render_generation_is_current(render_generation) => {}
                        Event::Submitted(rendered) if rendered == position => {
                            if let Some(next) = next_index
                                && next_started.is_none()
                            {
                                next_started = Some(Instant::now());
                                send_frame(next)?;
                            }
                        }
                        Event::Submitted(rendered)
                            if rendered > position && next_started.is_some() =>
                        {
                            submitted = Some(rendered);
                        }
                        Event::Render(
                            VideoEvent::Error(e) | VideoEvent::RenderError { error: e, .. },
                        ) => {
                            return Err(e);
                        }
                        Event::Render(VideoEvent::Frame {
                            position: rendered,
                            settled: false,
                            loading: false,
                            ..
                        }) if rendered == position => return Err("Benchmark media offline".into()),
                        Event::Render(VideoEvent::Frame {
                            position: rendered,
                            frame,
                            settled: true,
                            ..
                        }) if rendered == position => {
                            completed_frame = Some(frame);
                            break;
                        }
                        Event::Render(VideoEvent::Clear {
                            position: rendered, ..
                        }) if rendered == position => {
                            cleared_frames += 1;
                            completed_frame = None;
                            break;
                        }
                        _ => {}
                    }
                }
                let completed = Instant::now();
                samples.push(completed.duration_since(frame_started).as_nanos());
                if let Some(previous) = last_completed.replace(completed) {
                    let interval = completed.duration_since(previous);
                    intervals.push(interval.as_nanos());
                    if let Some(overruns) = &mut overruns
                        && Time::from_duration(interval) > frame_budget
                    {
                        overruns.push(DeliveryOverrun {
                            frame: frame_index,
                            interval_ns: interval.as_nanos(),
                        });
                    }
                } else {
                    first_frame = completed.duration_since(started);
                }
                if let Some(next) = next_index {
                    frame_started = match next_started {
                        Some(started) => started,
                        None => {
                            let started = Instant::now();
                            send_frame(next)?;
                            started
                        }
                    };
                }
            }
            let elapsed = started.elapsed();
            let steady = elapsed.saturating_sub(first_frame);
            let frame_times_ns = samples.into_boxed_slice();
            let mut samples = frame_times_ns[1..].to_vec();
            samples.sort_unstable();
            intervals.sort_unstable();
            let rate = frame_rate_from_duration(elapsed).ok_or("Empty benchmark duration")?
                * Fraction::from(pass_frames);
            let steady_rate = frame_rate_from_duration(steady).ok_or("Empty steady duration")?
                * Fraction::from(pass_frames - 1);
            let m = Pass {
                pass,
                frames: pass_frames,
                cleared_frames,
                elapsed_ns: elapsed.as_nanos(),
                fps: rate.to_string(),
                steady_fps: steady_rate.to_string(),
                first_frame_ns: first_frame.as_nanos(),
                frame_times_ns,
                p50_ns: percentile(&samples, 50),
                p95_ns: percentile(&samples, 95),
                p95_delivery_interval_ns: percentile(&intervals, 95),
                max_delivery_interval_ns: *intervals.last().expect("delivery intervals"),
                delivery_overruns: overruns.map(Vec::into_boxed_slice),
                max_ns: *samples.last().expect("frame samples"),
                profile: profile_snapshot(),
            };
            writeln!(
                report,
                "pipeline pass={pass} frames={pass_frames} elapsed_ns={} fps={rate} steady_fps={steady_rate} first_frame_ns={} p50_ns={} p95_ns={} p95_delivery_interval_ns={} max_delivery_interval_ns={} max_ns={} cleared_frames={cleared_frames}",
                m.elapsed_ns, m.first_frame_ns, m.p50_ns, m.p95_ns, m.p95_delivery_interval_ns, m.max_delivery_interval_ns, m.max_ns
            )
            .expect("write benchmark report");
            if let Some(overruns) = &m.delivery_overruns {
                writeln!(
                    report,
                    "delivery_overruns pass={pass} {}",
                    serde_json::to_string(overruns).expect("serialize delivery overruns")
                )
                .expect("write benchmark report");
            }
            writeln!(report, "profile pass={pass} {}", m.profile).expect("write profile");
            passes.push(m);
        }
        Ok(Report {
            text: report,
            passes,
            first_play,
            replays,
            frame: completed_frame,
        })
    })();
    let _ = commands.send(VideoCommand::Stop);
    drop(commands);
    let deadline = Instant::now() + WORKER_TIMEOUT;
    loop {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or("GPU worker shutdown timed out")?;
        match events.recv_timeout(timeout) {
            Ok(Event::Render(VideoEvent::Error(e) | VideoEvent::RenderError { error: e, .. }))
                if result.is_ok() =>
            {
                result = Err(e);
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => return Err(format!("GPU worker shutdown: {error}")),
        }
    }
    forwarding
        .join()
        .expect("benchmark event forwarding panicked");
    result
}
