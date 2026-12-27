use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use web_time::{Duration, Instant};

use hashbrown::HashMap;
use panko_core::Time;
use serde::Serialize;

pub const SAMPLE_LIMIT: usize = 120;
pub const PREVIEW_FRAME_RENDER: &str = "Preview / Frame render";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ClipCacheState {
    Warming,
    Cached,
    Active,
}

pub fn normalize_clip_cache(states: &mut Vec<(u128, ClipCacheState)>) {
    states.sort_unstable_by_key(|&(id, _)| id);
    let mut write = 0;
    for read in 0..states.len() {
        let (id, state) = states[read];
        if write > 0 && states[write - 1].0 == id {
            states[write - 1].1 = states[write - 1].1.max(state);
        } else {
            states[write] = (id, state);
            write += 1;
        }
    }
    states.truncate(write);
}

#[derive(Clone, Debug)]
pub enum RenderEvent {
    MediaPrepared {
        item_id: u128,
    },
    ClipCacheUpdated {
        states: Arc<[(u128, ClipCacheState)]>,
    },
    Requested {
        request_id: u64,
        position: Time,
    },
    Submitted {
        request_id: u64,
        position: Time,
    },
    Completed {
        request_id: u64,
        position: Time,
        elapsed: Duration,
    },
}

pub type RenderObserver = Arc<dyn Fn(RenderEvent) + Send + Sync>;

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

impl Drop for Measurement {
    fn drop(&mut self) {
        record(self.name, self.started.elapsed());
    }
}

#[derive(Clone, Default)]
struct Registry {
    timings: HashMap<&'static str, VecDeque<Duration>>,
    counters: HashMap<&'static str, u64>,
}

fn with_registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    let mut guard = REGISTRY
        .get_or_init(Default::default)
        .lock()
        .expect("benchmark registry mutex poisoned");
    f(&mut guard)
}

pub fn measure(name: &'static str) -> Measurement {
    Measurement {
        name,
        started: Instant::now(),
    }
}

pub fn record(name: &'static str, elapsed: Duration) {
    with_registry(|registry| {
        let samples = registry.timings.entry(name).or_default();
        if samples.len() == SAMPLE_LIMIT {
            samples.pop_front();
        }
        samples.push_back(elapsed);
    });
}

pub fn increment(name: &'static str) {
    add_to_counter(name, 1);
}

pub fn add_to_counter(name: &'static str, amount: u64) {
    with_registry(|registry| {
        let value = registry.counters.entry(name).or_default();
        *value = value.saturating_add(amount);
    });
}

pub fn snapshot() -> BenchmarkSnapshot {
    let registry = with_registry(|registry| registry.clone());
    BenchmarkSnapshot {
        timings: registry
            .timings
            .into_iter()
            .filter_map(|(name, mut samples)| {
                let last = *samples.back()?;
                let count = samples.len();
                let (total_ns, minimum, maximum) = samples.iter().fold(
                    (0_u128, Duration::MAX, Duration::ZERO),
                    |(sum, min, max), &s| {
                        (sum.saturating_add(s.as_nanos()), min.min(s), max.max(s))
                    },
                );
                let rank = |p| panko_core::nearest_rank_index(count, p).expect("non-empty");
                let (below_p99, &mut p99, _) =
                    samples.make_contiguous().select_nth_unstable(rank(99));
                let p95_idx = rank(95);
                let p95 = if p95_idx < below_p99.len() {
                    *below_p99.select_nth_unstable(p95_idx).1
                } else {
                    p99
                };
                Some(TimingSnapshot {
                    name,
                    samples: count,
                    last,
                    average: Duration::from_nanos(
                        (total_ns / count as u128).min(u64::MAX as u128) as u64
                    ),
                    minimum,
                    maximum,
                    p95,
                    p99,
                })
            })
            .collect(),
        counters: registry
            .counters
            .into_iter()
            .map(|(name, value)| CounterSnapshot { name, value })
            .collect(),
    }
}

pub fn clear() {
    with_registry(|registry| *registry = Registry::default());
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
            .map(|t| {
                (
                    t.name,
                    [
                        t.samples as u128,
                        t.last.as_nanos(),
                        t.average.as_nanos(),
                        t.minimum.as_nanos(),
                        t.maximum.as_nanos(),
                        t.p95.as_nanos(),
                        t.p99.as_nanos(),
                    ],
                )
            })
            .collect(),
        counters: snapshot
            .counters
            .into_iter()
            .map(|c| (c.name, c.value))
            .collect(),
    }
}
