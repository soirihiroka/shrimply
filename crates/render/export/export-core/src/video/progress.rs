//! Labels, progress and exact-time ETA shared by the native export dialogs.
use super::ExportProgress;
use serde::Serialize;
use shrimply_dependency_queue::{Progress, Status};
use shrimply_i18n::{text, text_args};
use shrimply_math_media::completed_fraction;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Count {
    pub current: u64,
    pub total: u64,
    pub fps_milli: Option<u64>,
}

#[derive(Serialize)]
pub struct Row {
    pub text: String,
    pub fraction: Option<f64>,
}

pub fn localized(event: ExportProgress) -> serde_json::Value {
    serde_json::json!(rows(event))
}

pub fn rows(event: ExportProgress) -> Vec<Row> {
    let (message, fraction) = match event {
        ExportProgress::Jobs(jobs) => return jobs.into_iter().map(job_row).collect(),
        ExportProgress::SettingUp(message) => (text(message).into_owned(), None),
        ExportProgress::Finalizing => (text("Finishing").into_owned(), Some(1.0)),
        ExportProgress::MixingAudio {
            current_frame,
            total_frames,
        }
        | ExportProgress::EncodingAudio {
            current_frame,
            total_frames,
        } => {
            let fraction = completed_fraction(current_frame, total_frames);
            let message = if matches!(event, ExportProgress::MixingAudio { .. }) {
                "Preparing audio (%{percent}%)"
            } else {
                "Encoding audio (%{percent}%)"
            };
            (
                text_args(message, &[("percent", format!("{:.0}", fraction * 100.0))]),
                Some(fraction),
            )
        }
    };
    vec![Row {
        text: message,
        fraction,
    }]
}

fn job_row(job: Progress<Count>) -> Row {
    let (detail, fraction) = match (job.status, job.value) {
        (Status::Complete, _) => (text("Complete").into_owned(), Some(1.0)),
        (Status::Failed, value) => (
            text("Could not export").into_owned(),
            value.map(|count| completed_fraction(count.current, count.total)),
        ),
        (Status::Waiting, _) if job.label == "Remux" => {
            (text("Waiting for encoders").into_owned(), Some(0.0))
        }
        (Status::Waiting, _) => (text("Preparing").into_owned(), Some(0.0)),
        (Status::Running, None) => (text("Preparing").into_owned(), None),
        (
            Status::Running,
            Some(Count {
                current,
                total,
                fps_milli,
            }),
        ) => {
            let fraction = completed_fraction(current, total);
            let detail = if current == total {
                text("Finishing").into_owned()
            } else if let Some(fps) = fps_milli {
                video_text(current, total, fps)
            } else {
                format!("{:.0}%", fraction * 100.0)
            };
            (detail, Some(fraction))
        }
    };
    Row {
        text: format!("{} · {detail}", text(job.label)),
        fraction,
    }
}

fn video_text(current: u64, total: u64, fps_milli: u64) -> String {
    let mut arguments = vec![
        ("current", current.to_string()),
        ("total", total.to_string()),
        (
            "percent",
            format!("{:.0}", completed_fraction(current, total) * 100.0),
        ),
    ];
    let message = if fps_milli > 0 {
        arguments.push((
            "fps",
            format!("{}.{}", fps_milli / 1_000, fps_milli % 1_000 / 100),
        ));
        arguments.push((
            "eta",
            shrimply_project_document::time_format::human_duration(
                shrimply_math_media::duration_for_frames_at_millifps(
                    total.saturating_sub(current),
                    fps_milli,
                ),
            ),
        ));
        "%{current} of %{total} frames (%{percent}%) - %{fps} fps - %{eta} left"
    } else {
        "%{current} of %{total} frames (%{percent}%)"
    };
    text_args(message, &arguments)
}
