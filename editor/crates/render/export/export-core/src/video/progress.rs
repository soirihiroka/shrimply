//! Labels, progress and exact-time ETA shared by the native export dialogs.
use super::ExportProgress;
use panko_media::{completed_fraction, duration_for_frames_at_millifps, frames_per_second_milli};
use serde::Serialize;
use shrimply_dependency_queue::Status;
use shrimply_i18n::{text, text_args};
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
        let &(prev, started) = self.0.front().expect("progress rate sample");
        Count {
            current,
            total,
            rate_milli: frames_per_second_milli(current - prev, now.duration_since(started)),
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
        ExportProgress::SettingUp(msg) => vec![Row {
            text: text(msg).into_owned(),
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
        ExportProgress::Jobs(jobs) => jobs
            .into_iter()
            .map(|job| {
                let progress = job.value.map(|w| match w {
                    Work::Video { encoded, .. } => timed_progress(
                        encoded,
                        encoded.current.to_string(),
                        encoded.total.to_string(),
                        speed(encoded.rate_milli),
                        "%{current}/%{total} frames (%{percent}%)",
                        "%{current}/%{total} frames (%{percent}%) · %{speed} fps · %{eta} left",
                    ),
                    Work::Audio {
                        samples,
                        sample_rate,
                    } => audio_progress(samples, sample_rate),
                    Work::Items { current, total } => {
                        let f = completed_fraction(current, total);
                        (format!("{:.0}%", f * 100.0), f)
                    }
                });
                stage_row(job.label, job.status, &job.waiting_for, progress)
            })
            .collect(),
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
        Status::Failed => (text("Could not export").into_owned(), progress.map(|p| p.1)),
        Status::Waiting => {
            let msg = waiting_for.split_last().map_or_else(
                || text("Preparing").into_owned(),
                |(last, earlier)| {
                    let last = text(last).into_owned();
                    let stages = if earlier.is_empty() {
                        last
                    } else {
                        let earlier = earlier
                            .iter()
                            .map(|l| text(l))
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
            (msg, Some(0.0))
        }
        Status::Running => match progress {
            Some((_, f)) if f >= 1.0 => (text("Finishing").into_owned(), Some(1.0)),
            Some((d, f)) => (d, Some(f)),
            None => (text("Preparing").into_owned(), None),
        },
    };
    Row {
        text: format!("{} · {detail}", text(label)),
        fraction,
    }
}

fn audio_progress(count: Count, sample_rate: u32) -> (String, f64) {
    let sr = u64::from(sample_rate);
    let fmt = |frames| {
        let d = duration_for_frames_at_millifps(frames, sr * 1_000);
        if d.as_secs() == 0 {
            "0s".into()
        } else {
            human_duration(d)
        }
    };
    timed_progress(
        count,
        fmt(count.current),
        fmt(count.total),
        speed(count.rate_milli / sr),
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
    let args = [
        ("current", current),
        ("total", total),
        ("percent", format!("{:.0}", fraction * 100.0)),
    ];
    let detail = if count.rate_milli == 0 {
        text_args(untimed, &args)
    } else {
        let eta = human_duration(duration_for_frames_at_millifps(
            count.total.saturating_sub(count.current),
            count.rate_milli,
        ));
        let [c, t, p] = args;
        text_args(timed, &[c, t, p, ("speed", speed), ("eta", eta)])
    };
    (detail, fraction)
}

fn speed(rate_milli: u64) -> String {
    format!("{}.{}", rate_milli / 1_000, rate_milli % 1_000 / 100)
}
