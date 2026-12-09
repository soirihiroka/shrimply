//! Unpaced production-worker throughput: each requested frame must finish on the GPU.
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

const WORKER_TIMEOUT: Duration = Duration::from_secs(180);
const DEFAULT_FRAMES: u64 = 120;

pub struct Report<F> {
    pub text: String,
    pub passes: Vec<Pass>,
    pub frame: Option<F>,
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
    pub p50_ns: u128,
    pub p95_ns: u128,
    pub p95_delivery_interval_ns: u128,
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
    Render(VideoEvent<F>),
}

/// Real native clips, kept in memory: benchmark fixtures never edit project files.
pub fn scene(mut project: Project, kind: &str) -> Result<Project, String> {
    use shrimply_project_document::{Time, VideoItem, VisualTrack};
    use shrimply_property_model::timeline_value::{
        TimelineBase, TimelineCurveKeyframe, TimelineValue,
    };
    let (animated, kind) = kind
        .strip_prefix("animated-")
        .map_or((false, kind), |kind| (true, kind));
    let (video, text, shape) = match kind {
        "project" => return Ok(project),
        "text" => (false, true, false),
        "shape" => (false, false, true),
        "video-text" => (true, true, false),
        "video-shape" => (true, false, true),
        "text-shape" => (false, true, true),
        _ => {
            return Err(
                "Scene must be project, text, shape, video-text, video-shape or text-shape".into(),
            );
        }
    };
    let end = project.duration();
    project.audio_tracks.clear();
    project.caption_tracks.clear();
    if !video {
        project.video_tracks.clear();
    }
    let first_generated = project.video_tracks.len();
    if text {
        project.video_tracks.push(VisualTrack {
            items: vec![VideoItem::text_item(project.canvas_size, Time::ZERO, end)],
            ..Default::default()
        });
    }
    if shape {
        project.video_tracks.push(VisualTrack {
            items: vec![VideoItem::shape_item(project.canvas_size, Time::ZERO, end)],
            ..Default::default()
        });
    }
    for (index, track) in project.video_tracks[first_generated..]
        .iter_mut()
        .enumerate()
    {
        let item = &mut track.items[0];
        if text && shape {
            item.transform.position = TimelineValue::new_const(panko::vec2(
                (index + 1) as f32 * project.canvas_size.width as f32 / 3.0,
                project.canvas_size.height as f32 / 2.0,
            ));
        }
        if animated {
            item.transform.rotation_degrees.base = TimelineBase::Keyframes(
                [(Time::ZERO, 0.0), (end, 360.0)]
                    .into_iter()
                    .map(|(time, value)| TimelineCurveKeyframe {
                        id: uuid::Uuid::new_v4(),
                        time,
                        value,
                        interpolation_to_next: shrimply_project_document::Interpolation::Linear,
                    })
                    .collect(),
            );
        }
    }
    project.ensure_ids();
    project.validate()?;
    Ok(project)
}

pub fn run<F: Send + 'static>(
    project: Project,
    count: u64,
    spawn: impl FnOnce(
        Project,
        PlaybackRenderObserver,
    ) -> (VideoCommandSender, EventReceiver<VideoEvent<F>>),
) -> Result<Report<F>, String> {
    frame_count(&project, Some(count))?;
    let fps = project.fps;
    let (sender, events) = mpsc::channel();
    let submitted_tx = sender.clone();
    let observer = Arc::new(move |event| {
        if let PlaybackRenderEvent::Submitted { position, .. } = event {
            let _ = submitted_tx.send(Event::Submitted(position));
        }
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
        let mut completed_frame = None;
        for pass in ["Cold", "Warm"] {
            shrimply_profiling::clear();
            let started = Instant::now();
            let mut samples = Vec::new();
            let mut intervals = Vec::new();
            let mut last_completed = None;
            let mut first_frame = Duration::ZERO;
            let mut cleared_frames = 0;
            let mut submitted = None;
            let send_frame = |index| {
                let position = time_from_frame(index, fps).ok_or("Invalid frame position")?;
                commands
                    .send(VideoCommand::Render {
                        position,
                        accuracy: CompositeAccuracy::CONTINUOUS_FULLY_ACCURATE,
                    })
                    .map_err(|e| e.to_string())
            };
            let mut frame_started = Instant::now();
            send_frame(0)?;
            for index in 0..count {
                let position = time_from_frame(index, fps).ok_or("Invalid frame position")?;
                let deadline = frame_started + WORKER_TIMEOUT;
                let mut next_started = None;
                let mut notification = submitted.take();
                loop {
                    let event = if let Some(position) = notification.take() {
                        Event::Submitted(position)
                    } else {
                        let timeout = deadline
                            .checked_duration_since(Instant::now())
                            .ok_or_else(|| format!("{pass} frame {index} timed out"))?;
                        events
                            .recv_timeout(timeout)
                            .map_err(|error| format!("{pass} frame {index}: {error}"))?
                    };
                    match event {
                        Event::Submitted(rendered) if rendered == position => {
                            // Keep one successor in flight without superseding the current render.
                            if index + 1 < count && next_started.is_none() {
                                next_started = Some(Instant::now());
                                send_frame(index + 1)?;
                            }
                        }
                        Event::Submitted(rendered)
                            if rendered > position && next_started.is_some() =>
                        {
                            submitted = Some(rendered);
                        }
                        Event::Render(
                            VideoEvent::Error(error) | VideoEvent::RenderError { error, .. },
                        ) => return Err(error),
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
                if let Some(previous) = last_completed.replace(completed) {
                    samples.push(completed.duration_since(frame_started).as_nanos());
                    intervals.push(completed.duration_since(previous).as_nanos());
                } else {
                    first_frame = completed.duration_since(started);
                }
                if index + 1 < count {
                    frame_started = if let Some(started) = next_started {
                        started
                    } else {
                        let started = Instant::now();
                        send_frame(index + 1)?;
                        started
                    };
                }
            }
            let elapsed = started.elapsed();
            let steady = elapsed.saturating_sub(first_frame);
            samples.sort_unstable();
            intervals.sort_unstable();
            let rate = frame_rate_from_duration(elapsed).ok_or("Empty benchmark duration")?
                * Fraction::from(count);
            let steady_rate = frame_rate_from_duration(steady).ok_or("Empty steady duration")?
                * Fraction::from(count - 1);
            let profile = shrimply_profiling::report_json();
            let measurement = Pass {
                pass,
                frames: count,
                cleared_frames,
                elapsed_ns: elapsed.as_nanos(),
                fps: rate.to_string(),
                steady_fps: steady_rate.to_string(),
                first_frame_ns: first_frame.as_nanos(),
                p50_ns: percentile(&samples, 50),
                p95_ns: percentile(&samples, 95),
                p95_delivery_interval_ns: percentile(&intervals, 95),
                max_ns: *samples.last().expect("frame samples"),
                profile: serde_json::from_str(&profile).expect("serialized profiling report"),
            };
            writeln!(report, "pipeline pass={pass} frames={count} elapsed_ns={} fps={rate} steady_fps={steady_rate} first_frame_ns={} p50_ns={} p95_ns={} p95_delivery_interval_ns={} max_ns={} cleared_frames={cleared_frames}",
                measurement.elapsed_ns, measurement.first_frame_ns, measurement.p50_ns, measurement.p95_ns, measurement.p95_delivery_interval_ns, measurement.max_ns).expect("write benchmark report");
            writeln!(report, "profile pass={pass} {profile}").expect("write profile");
            passes.push(measurement);
        }
        Ok(Report {
            text: report,
            passes,
            frame: completed_frame,
        })
    })();
    // Stop on errors as well; never leave a benchmark renderer running in the app.
    let _ = commands.send(VideoCommand::Stop);
    drop(commands);
    let deadline = Instant::now() + WORKER_TIMEOUT;
    loop {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or("GPU worker shutdown timed out")?;
        match events.recv_timeout(timeout) {
            Ok(Event::Render(VideoEvent::Error(error) | VideoEvent::RenderError { error, .. }))
                if result.is_ok() =>
            {
                result = Err(error)
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(error) => return Err(format!("GPU worker shutdown: {error}")),
        }
    }
    forwarding
        .join()
        .expect("benchmark event forwarding panicked");
    result
}
