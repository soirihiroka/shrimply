//! Labels, progress and exact-time ETA shared by the native export dialogs.
use super::ExportProgress;
use serde::Serialize;
use shrimply_dependency_queue::Status;
use shrimply_i18n::{text, text_args};
use shrimply_math_media::{
    completed_fraction, duration_for_frames_at_millifps, frames_per_second_milli,
};
use shrimply_project_document::time_format::human_duration;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub(super) const VIDEO: &str = "Video encoding";

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Count {
    pub current: u64,
    pub total: u64,
    pub rate_milli: u64,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "unit", rename_all = "snake_case")]
pub enum Work {
    Video { rendered: Count, encoded: Count },
    Audio { samples: Count, sample_rate: u32 },
    Items { current: u64, total: u64 },
}

pub(crate) struct Rate(VecDeque<(u64, Instant)>);

impl Rate {
    pub(crate) fn new() -> Self {
        Self(VecDeque::from([(0, Instant::now())]))
    }

    pub(crate) fn count(&mut self, current: u64, total: u64) -> Count {
        let now = Instant::now();
        self.0.push_back((current, now));
        while self.0.len() > 2 && now.duration_since(self.0[1].1) >= Duration::from_secs(1) {
            self.0.pop_front();
        }
        let &(previous, started) = self.0.front().expect("progress rate sample");
        Count {
            current,
            total,
            rate_milli: frames_per_second_milli(current - previous, now.duration_since(started)),
        }
    }
}

#[derive(Serialize)]
pub struct Row {
    pub text: String,
    pub fraction: Option<f64>,
}

pub fn rows(event: ExportProgress) -> Vec<Row> {
    match event {
        ExportProgress::SettingUp(message) => vec![Row {
            text: text(message).into_owned(),
            fraction: None,
        }],
        ExportProgress::Finalizing => vec![Row {
            text: text("Finishing").into_owned(),
            fraction: Some(1.0),
        }],
        ExportProgress::EncodingAudio {
            samples,
            sample_rate,
        } => {
            let (text, fraction) = audio_progress(samples, sample_rate);
            vec![Row {
                text,
                fraction: Some(fraction),
            }]
        }
        ExportProgress::Jobs(jobs) => {
            let mut rows = Vec::new();
            for job in jobs {
                if job.label == VIDEO {
                    let (rendered, encoded) = match job.value {
                        Some(Work::Video { rendered, encoded }) => (Some(rendered), Some(encoded)),
                        _ => (None, None),
                    };
                    let render_status =
                        if rendered.is_some_and(|count| count.current == count.total) {
                            Status::Complete
                        } else {
                            job.status
                        };
                    rows.push(stage_row(
                        "Video rendering",
                        render_status,
                        &job.waiting_for,
                        rendered.map(video_progress),
                    ));
                    rows.push(stage_row(
                        job.label,
                        job.status,
                        &job.waiting_for,
                        encoded.map(video_progress),
                    ));
                    continue;
                }
                let progress = match job.value {
                    Some(Work::Audio {
                        samples,
                        sample_rate,
                    }) => Some(audio_progress(samples, sample_rate)),
                    Some(Work::Items { current, total }) => {
                        let fraction = completed_fraction(current, total);
                        Some((format!("{:.0}%", fraction * 100.0), fraction))
                    }
                    _ => None,
                };
                rows.push(stage_row(job.label, job.status, &job.waiting_for, progress));
            }
            rows
        }
    }
}

fn stage_row(
    label: &str,
    status: Status,
    waiting_for: &[&str],
    progress: Option<(String, f64)>,
) -> Row {
    let (detail, fraction) = match status {
        Status::Complete => (text("Complete").into_owned(), Some(1.0)),
        Status::Failed => (
            text("Could not export").into_owned(),
            progress.map(|(_, fraction)| fraction),
        ),
        Status::Waiting => {
            let waiting = waiting_for.split_last().map_or_else(
                || text("Preparing").into_owned(),
                |(last, earlier)| {
                    let last = text(last).into_owned();
                    let stages = if earlier.is_empty() {
                        last
                    } else {
                        let earlier = earlier
                            .iter()
                            .map(|label| text(label))
                            .collect::<Vec<_>>()
                            .join(", ");
                        text_args(
                            "%{earlier} and %{last}",
                            &[("earlier", earlier), ("last", last)],
                        )
                    };
                    text_args("Waiting for %{stages}", &[("stages", stages)])
                },
            );
            (waiting, Some(0.0))
        }
        Status::Running => match progress {
            Some((_, fraction)) if fraction >= 1.0 => (text("Finishing").into_owned(), Some(1.0)),
            Some((detail, fraction)) => (detail, Some(fraction)),
            None => (text("Preparing").into_owned(), None),
        },
    };
    Row {
        text: format!("{} · {detail}", text(label)),
        fraction,
    }
}

fn video_progress(count: Count) -> (String, f64) {
    timed_progress(
        count,
        count.current.to_string(),
        count.total.to_string(),
        speed(count.rate_milli),
        "%{current}/%{total} frames (%{percent}%)",
        "%{current}/%{total} frames (%{percent}%) · %{speed} fps · %{eta} left",
    )
}

fn audio_progress(count: Count, sample_rate: u32) -> (String, f64) {
    let sample_rate = u64::from(sample_rate);
    let time = |frames| {
        let duration = duration_for_frames_at_millifps(frames, sample_rate * 1_000);
        if duration.as_secs() == 0 {
            "0s".to_owned()
        } else {
            human_duration(duration)
        }
    };
    timed_progress(
        count,
        time(count.current),
        time(count.total),
        speed(count.rate_milli / sample_rate),
        "%{current}/%{total} (%{percent}%)",
        "%{current}/%{total} (%{percent}%) · %{speed}× realtime · %{eta} left",
    )
}

fn timed_progress(
    count: Count,
    current: String,
    total: String,
    speed: String,
    untimed: &str,
    timed: &str,
) -> (String, f64) {
    let fraction = completed_fraction(count.current, count.total);
    let arguments = [
        ("current", current),
        ("total", total),
        ("percent", format!("{:.0}", fraction * 100.0)),
    ];
    let detail = if count.rate_milli == 0 {
        text_args(untimed, &arguments)
    } else {
        let eta = human_duration(duration_for_frames_at_millifps(
            count.total.saturating_sub(count.current),
            count.rate_milli,
        ));
        let [current, total, percent] = arguments;
        text_args(
            timed,
            &[current, total, percent, ("speed", speed), ("eta", eta)],
        )
    };
    (detail, fraction)
}

fn speed(rate_milli: u64) -> String {
    format!("{}.{}", rate_milli / 1_000, rate_milli % 1_000 / 100)
}
