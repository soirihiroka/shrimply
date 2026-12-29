//! Labels, progress and exact-time ETA shared by the native export dialogs.
use super::ExportProgress;
use crate::media::Timing;
use panko_media::{completed_fraction, duration_for_frames_at_millifps, frames_per_second_milli};
use serde::Serialize;
use shrimply_dependency_queue::Status;
use shrimply_i18n::{text, text_args};
use shrimply_project_document::time_format::{human_duration, playback_readout};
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

pub use crate::media::ProgressRow as Row;

pub fn rows(event: ExportProgress) -> Vec<Row> {
    match event {
        ExportProgress::SettingUp(msg) => vec![Row {
            label: text(msg).into_owned(),
            ..Row::default()
        }],
        ExportProgress::Finalizing => vec![Row {
            label: text("Finishing").into_owned(),
            fraction: Some(1.0),
            ..Row::default()
        }],
        ExportProgress::EncodingAudio {
            samples,
            sample_rate,
        } => vec![Row {
            label: text("Encoding audio").into_owned(),
            ..audio_progress(samples, sample_rate)
        }],
        ExportProgress::Jobs(jobs) => jobs
            .into_iter()
            .map(|job| {
                let mut row = match job.value {
                    Some(Work::Video { encoded, .. }) => timed_progress(
                        encoded,
                        format!("{}/{}", encoded.current, encoded.total),
                        format!("{} fps", speed(encoded.rate_milli)),
                        true,
                    ),
                    Some(Work::Audio {
                        samples,
                        sample_rate,
                    }) => audio_progress(samples, sample_rate),
                    Some(Work::Items { current, total }) => Row {
                        fraction: Some(completed_fraction(current, total)),
                        ..Row::default()
                    },
                    None => Row::default(),
                };
                row.label = text(job.label).into_owned();
                let (status, fraction) = match job.status {
                    Status::Complete => (text("Complete").into_owned(), Some(1.)),
                    Status::Failed => (text("Could not export").into_owned(), row.fraction),
                    Status::Waiting => (waiting_for(&job.waiting_for), Some(0.)),
                    Status::Running => match row.fraction {
                        Some(f) if f >= 1. => (text("Finishing").into_owned(), Some(1.)),
                        Some(_) => return row,
                        None => (text("Preparing").into_owned(), None),
                    },
                };
                Row {
                    label: row.label,
                    detail: status,
                    fraction,
                    ..Row::default()
                }
            })
            .collect(),
    }
}

fn waiting_for(stages: &[&str]) -> String {
    let Some((last, earlier)) = stages.split_last() else {
        return text("Preparing").into_owned();
    };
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
}

fn audio_progress(count: Count, sample_rate: u32) -> Row {
    let total = panko_core::time_from_sample_frame(count.total, sample_rate);
    let current = panko_core::time_from_sample_frame(count.current, sample_rate);
    timed_progress(
        count,
        playback_readout(current, total, true),
        format!("{}×", speed(count.rate_milli / u64::from(sample_rate))),
        false,
    )
}

fn timed_progress(count: Count, detail: String, speed: String, video: bool) -> Row {
    let (speed, remaining) = if count.rate_milli == 0 {
        (String::new(), String::new())
    } else {
        let eta = human_duration(duration_for_frames_at_millifps(
            count.total.saturating_sub(count.current),
            count.rate_milli,
        ));
        (speed, text_args("%{eta} left", &[("eta", eta)]))
    };
    Row {
        detail,
        fraction: Some(completed_fraction(count.current, count.total)),
        timing: Some(Timing {
            video,
            speed,
            remaining,
        }),
        ..Row::default()
    }
}

fn speed(rate_milli: u64) -> String {
    format!("{}.{}", rate_milli / 1_000, rate_milli % 1_000 / 100)
}
