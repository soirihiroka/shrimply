use std::time::Duration;

use shrimply_profiling::{PREVIEW_FRAME_RENDER, SAMPLE_LIMIT};

pub const REFRESH_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PerformanceRow {
    pub title: String,
    pub subtitle: String,
}

#[derive(Default)]
pub struct PerformanceRows {
    rows: Vec<PerformanceRow>,
}

impl PerformanceRows {
    pub fn refresh(&mut self) -> bool {
        let rows = rows();
        if rows == self.rows {
            return false;
        }
        self.rows = rows;
        true
    }

    pub fn rows(&self) -> &[PerformanceRow] {
        &self.rows
    }
}

pub fn rows() -> Vec<PerformanceRow> {
    let mut snapshot = shrimply_profiling::snapshot();
    snapshot.timings.sort_by_key(|timing| {
        (
            timing.name != PREVIEW_FRAME_RENDER,
            std::cmp::Reverse(timing.average),
        )
    });
    snapshot.counters.sort_by_key(|counter| counter.name);
    let mut rows = Vec::with_capacity(snapshot.timings.len() + snapshot.counters.len());
    for timing in snapshot.timings {
        rows.push(PerformanceRow {
            title: shrimply_i18n::text(timing.name).into_owned(),
            subtitle: shrimply_i18n::text_args(
                "Avg %{average} · P95 %{p95} · P99 %{p99} · %{samples}/%{window} samples",
                &[
                    ("average", duration_label(timing.average)),
                    ("p95", duration_label(timing.p95)),
                    ("p99", duration_label(timing.p99)),
                    ("samples", timing.samples.to_string()),
                    ("window", SAMPLE_LIMIT.to_string()),
                ],
            ),
        });
    }
    rows.extend(snapshot.counters.into_iter().map(|counter| PerformanceRow {
        title: shrimply_i18n::text(counter.name).into_owned(),
        subtitle: counter.value.to_string(),
    }));
    rows
}

pub fn clear() {
    shrimply_profiling::clear();
}

pub fn report_json() -> String {
    shrimply_profiling::report_json()
}

fn duration_label(duration: Duration) -> String {
    let micros = duration.as_micros();
    if micros >= 1_000_000 {
        format!(
            "{}.{:02} s",
            micros / 1_000_000,
            micros % 1_000_000 / 10_000
        )
    } else if micros >= 1_000 {
        format!("{}.{:02} ms", micros / 1_000, micros % 1_000 / 10)
    } else {
        format!("{micros} µs")
    }
}
