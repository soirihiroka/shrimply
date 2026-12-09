use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use hashbrown::HashMap;
use serde::Serialize;

mod render;
pub use render::{RenderEvent, RenderObserver, SourceFrameTracker};

pub const SAMPLE_LIMIT: usize = 120;
pub const PREVIEW_FRAME_RENDER: &str = "Preview / Frame render";

#[derive(Clone, Debug)]
pub struct TimingSnapshot {
    pub name: &'static str,
    pub samples: usize,
    pub last: Duration,
    pub average: Duration,
    pub minimum: Duration,
    pub maximum: Duration,
    pub p95: Duration,
    pub p99: Duration,
}

#[derive(Clone, Debug)]
pub struct CounterSnapshot {
    pub name: &'static str,
    pub value: u64,
}

#[derive(Clone, Debug, Default)]
pub struct BenchmarkSnapshot {
    pub timings: Vec<TimingSnapshot>,
    pub counters: Vec<CounterSnapshot>,
}

#[must_use]
pub struct Measurement {
    name: &'static str,
    started: Instant,
}

#[derive(Clone, Default)]
struct Registry {
    timings: HashMap<&'static str, VecDeque<Duration>>,
    counters: HashMap<&'static str, u64>,
}

pub fn measure(name: &'static str) -> Measurement {
    Measurement {
        name,
        started: Instant::now(),
    }
}

pub fn record(name: &'static str, elapsed: Duration) {
    let mut registry = registry()
        .lock()
        .expect("benchmark registry mutex poisoned");
    let samples = registry.timings.entry(name).or_default();
    if samples.len() == SAMPLE_LIMIT {
        samples.pop_front();
    }
    samples.push_back(elapsed);
}

pub fn increment(name: &'static str) {
    add_to_counter(name, 1);
}

pub fn add_to_counter(name: &'static str, amount: u64) {
    let mut registry = registry()
        .lock()
        .expect("benchmark registry mutex poisoned");
    let value = registry.counters.entry(name).or_default();
    *value = value.saturating_add(amount);
}

pub fn set_counter(name: &'static str, value: u64) {
    registry()
        .lock()
        .expect("benchmark registry mutex poisoned")
        .counters
        .insert(name, value);
}

pub fn snapshot() -> BenchmarkSnapshot {
    let registry = registry()
        .lock()
        .expect("benchmark registry mutex poisoned")
        .clone();
    BenchmarkSnapshot {
        timings: registry
            .timings
            .into_iter()
            .filter_map(|(name, mut samples)| {
                let last = samples.back().copied()?;
                let count = samples.len();
                let total_ns = samples.iter().fold(0_u128, |total, sample| {
                    total.saturating_add(sample.as_nanos())
                });
                let average_ns = total_ns / count as u128;
                let minimum = *samples.iter().min().expect("samples are not empty");
                let maximum = *samples.iter().max().expect("samples are not empty");
                let rank = |percentile| {
                    panko_core::nearest_rank_index(count, percentile)
                        .expect("samples are not empty")
                };
                let (below_p99, p99, _) = samples.make_contiguous().select_nth_unstable(rank(99));
                let p99 = *p99;
                let p95_index = rank(95);
                let p95 = if p95_index < below_p99.len() {
                    *below_p99.select_nth_unstable(p95_index).1
                } else {
                    p99
                };
                Some(TimingSnapshot {
                    name,
                    samples: count,
                    last,
                    average: Duration::from_nanos(average_ns.min(u128::from(u64::MAX)) as u64),
                    minimum,
                    maximum,
                    p95,
                    p99,
                })
            })
            .collect(),
        counters: registry
            .counters
            .iter()
            .map(|(&name, &value)| CounterSnapshot { name, value })
            .collect(),
    }
}

pub fn clear() {
    *registry()
        .lock()
        .expect("benchmark registry mutex poisoned") = Registry::default();
}

pub fn report_json() -> String {
    serde_json::to_string(&report()).expect("benchmark report is serializable")
}

pub fn report() -> impl Serialize {
    #[derive(Serialize)]
    struct Report {
        window_samples: usize,
        timing_columns: [&'static str; 7],
        timings_ns: BTreeMap<&'static str, [u128; 7]>,
        counters: BTreeMap<&'static str, u64>,
    }

    let snapshot = snapshot();
    Report {
        window_samples: SAMPLE_LIMIT,
        timing_columns: [
            "samples", "last", "average", "minimum", "maximum", "p95", "p99",
        ],
        timings_ns: snapshot
            .timings
            .into_iter()
            .map(|timing| {
                (
                    timing.name,
                    [
                        timing.samples as u128,
                        timing.last.as_nanos(),
                        timing.average.as_nanos(),
                        timing.minimum.as_nanos(),
                        timing.maximum.as_nanos(),
                        timing.p95.as_nanos(),
                        timing.p99.as_nanos(),
                    ],
                )
            })
            .collect(),
        counters: snapshot
            .counters
            .into_iter()
            .map(|counter| (counter.name, counter.value))
            .collect(),
    }
}

impl Drop for Measurement {
    fn drop(&mut self) {
        record(self.name, self.started.elapsed());
    }
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Registry::default()))
}
