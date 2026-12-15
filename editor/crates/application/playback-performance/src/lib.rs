use async_channel::{Receiver, Sender, TrySendError};
use panko_core::{Fraction, Time, fraction_denominator, fraction_numerator};
use rangemap::{RangeMap, RangeSet};
use shrimply_project_document::project::{FoldedSequence, Project, VideoItem, VideoItemContent};
use std::collections::{BTreeMap, BTreeSet, hash_map::DefaultHasher};
use std::hash::Hasher;
use std::io::Write;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::{sync::mpsc, thread};
use uuid::Uuid;

pub use shrimply_profiling::RenderEvent;

const SLOW_FPS: u128 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PerformanceLevel {
    Fast,
    Low,
    Slow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimeRange {
    pub start: Time,
    pub end: Time,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PerformanceRange {
    pub start: Time,
    pub end: Time,
    pub level: PerformanceLevel,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub visual_ranges: Vec<TimeRange>,
    pub performance_ranges: Vec<PerformanceRange>,
}

#[derive(Clone)]
pub struct SharedCollector {
    #[cfg(not(target_arch = "wasm32"))]
    sender: mpsc::Sender<Command>,
    #[cfg(target_arch = "wasm32")]
    sender: Arc<dyn Fn(Command) + Send + Sync>,
    snapshot: Arc<RwLock<Arc<Snapshot>>>,
    subscribers: Arc<Mutex<Vec<Sender<()>>>>,
    active_session: Arc<AtomicU64>,
    next_session: Arc<AtomicU64>,
}

enum Command {
    Begin(u64, Time),
    Seek(u64, Time),
    End(u64, Time),
    Render(u64, RenderEvent),
    Project(Arc<Project>),
}

struct Session {
    id: u64,
    start: Option<u64>,
    end: Option<u64>,
    pending: Option<(u64, PerformanceLevel)>,
    requests: BTreeSet<u64>,
}

impl Session {
    fn new(id: u64, frame: u64) -> Self {
        Self {
            id,
            start: Some(frame),
            end: Some(frame.saturating_add(1)),
            pending: None,
            requests: BTreeSet::new(),
        }
    }

    fn finish(
        &mut self,
        end: u64,
        runs: &mut RangeMap<u64, PerformanceLevel>,
        coverage: &RangeSet<u64>,
    ) -> bool {
        let pending = self.pending.take().or_else(|| {
            (!self.requests.is_empty()).then(|| (self.start.unwrap_or(end), PerformanceLevel::Slow))
        });
        self.start = None;
        self.end = None;
        self.requests.clear();
        pending.is_some_and(|(start, level)| insert_clipped(runs, coverage, start..end, level))
    }
}

pub fn open(project: Arc<Project>) -> SharedCollector {
    #[cfg(not(target_arch = "wasm32"))]
    let (sender, receiver) = mpsc::channel();
    let snapshot = Arc::new(RwLock::new(Arc::new(Snapshot::default())));
    let subscribers = Arc::new(Mutex::new(Vec::new()));
    let (worker_snap, worker_subs) = (snapshot.clone(), subscribers.clone());
    #[cfg(not(target_arch = "wasm32"))]
    thread::Builder::new()
        .name("playback-performance".into())
        .spawn(move || {
            let mut process = collector(worker_snap, worker_subs, project);
            while let Ok(first) = receiver.recv() {
                process(&mut std::iter::once(first).chain(receiver.try_iter()));
            }
        })
        .expect("start playback performance worker");
    #[cfg(target_arch = "wasm32")]
    let sender = {
        // WebGPU completion callbacks run on the browser event loop.
        let process = Mutex::new(collector(worker_snap, worker_subs, project));
        Arc::new(move |command| {
            process.lock().expect("performance collector")(&mut std::iter::once(command));
        })
    };
    SharedCollector {
        sender,
        snapshot,
        subscribers,
        active_session: Arc::default(),
        next_session: Arc::default(),
    }
}

pub fn snapshot(c: &SharedCollector) -> Arc<Snapshot> {
    c.snapshot.read().expect("snapshot lock").clone()
}

pub fn subscribe(c: &SharedCollector) -> Receiver<()> {
    let (tx, rx) = async_channel::bounded(1);
    c.subscribers.lock().expect("subscriber lock").push(tx);
    rx
}

pub fn begin_playback(c: &SharedCollector, position: Time) {
    let session = c
        .next_session
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    c.active_session.store(session, Ordering::Release);
    send(c, Command::Begin(session, position));
}

pub fn end_playback(c: &SharedCollector, position: Time) {
    let session = c.active_session.swap(0, Ordering::AcqRel);
    if session != 0 {
        send(c, Command::End(session, position));
    }
}

pub fn seek_playback(c: &SharedCollector, position: Time) {
    let session = c.active_session.load(Ordering::Acquire);
    if session != 0 {
        send(c, Command::Seek(session, position));
    }
}

pub fn record_render_event(c: &SharedCollector, event: RenderEvent) {
    let session = c.active_session.load(Ordering::Acquire);
    if session != 0 {
        send(c, Command::Render(session, event));
    }
}

pub fn set_project(c: &SharedCollector, project: Arc<Project>) {
    send(c, Command::Project(project));
}

fn send(c: &SharedCollector, command: Command) {
    #[cfg(target_arch = "wasm32")]
    (c.sender)(command);
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = c.sender.send(command) {
        tracing::warn!(%error, "playback performance worker stopped");
    }
}

fn collector(
    snapshot: Arc<RwLock<Arc<Snapshot>>>,
    subscribers: Arc<Mutex<Vec<Sender<()>>>>,
    project: Arc<Project>,
) -> impl FnMut(&mut dyn Iterator<Item = Command>) {
    let mut fps = project.fps;
    let mut elements = visual_elements(&project);
    let mut ranges = merge_ranges(elements.values().map(|&(r, _)| r));
    let mut coverage = frame_ranges(&ranges, fps);
    let mut runs: RangeMap<u64, PerformanceLevel> = RangeMap::new();
    let mut session: Option<Session> = None;
    publish(&snapshot, &subscribers, fps, &ranges, &runs);

    move |commands| {
        let mut changed = false;
        for command in commands {
            match command {
                Command::Begin(id, pos) => session = Some(Session::new(id, frame_at(pos, fps))),
                Command::Seek(id, pos) => {
                    if let Some(s) = session.as_mut().filter(|s| s.id == id) {
                        let frame = frame_at(pos, fps);
                        let frame_end = frame.saturating_add(1);
                        let end = s.end.unwrap_or(frame_end);
                        changed |= s.finish(end, &mut runs, &coverage);
                        (s.start, s.end) = (Some(frame), Some(frame_end));
                    }
                }
                Command::End(id, pos) => {
                    if let Some(mut s) = session.take_if(|s| s.id == id) {
                        let pos_end = frame_at(pos, fps).saturating_add(1);
                        let end = s.end.unwrap_or(pos_end).max(pos_end);
                        changed |= s.finish(end, &mut runs, &coverage);
                    }
                }
                Command::Render(
                    id,
                    RenderEvent::Requested {
                        request_id,
                        position,
                    },
                ) => {
                    if let Some(s) = session.as_mut().filter(|s| s.id == id) {
                        let frame = frame_at(position, fps);
                        let frame_end = frame.saturating_add(1);
                        s.requests.insert(request_id);
                        s.start.get_or_insert(frame);
                        if let Some((start, level)) = s.pending {
                            changed |=
                                insert_clipped(&mut runs, &coverage, start..frame_end, level);
                        }
                        s.end = Some(frame_end);
                    }
                }
                Command::Render(
                    _,
                    RenderEvent::Completed {
                        request_id,
                        position,
                        elapsed,
                        project_fps,
                    },
                ) => {
                    let Some(s) = session.as_mut() else {
                        continue;
                    };
                    if !s.requests.remove(&request_id) {
                        continue;
                    }
                    let frame = frame_at(position, project_fps);
                    s.requests.retain(|id| *id > request_id);
                    let level = classify(elapsed, project_fps);
                    if let Some((start, previous)) =
                        s.pending.or_else(|| s.start.map(|start| (start, level)))
                    {
                        changed |= insert_clipped(&mut runs, &coverage, start..frame, previous);
                    }
                    changed |=
                        insert_clipped(&mut runs, &coverage, frame..frame.saturating_add(1), level);
                    s.pending = Some((frame, level));
                }
                Command::Project(next) => {
                    let next_elements = visual_elements(&next);
                    if next.fps == fps && next_elements == elements {
                        continue;
                    }
                    if next.fps == fps {
                        for &(r, _) in elements
                            .keys()
                            .chain(next_elements.keys())
                            .filter(|id| elements.get(id) != next_elements.get(id))
                            .flat_map(|id| [elements.get(id), next_elements.get(id)])
                            .flatten()
                        {
                            if let Some(span) = frame_span(r, fps) {
                                runs.remove(span);
                            }
                        }
                    } else {
                        runs.clear();
                    }
                    elements = next_elements;
                    ranges = merge_ranges(elements.values().map(|&(r, _)| r));
                    fps = next.fps;
                    coverage = frame_ranges(&ranges, fps);
                    let mut clipped = RangeMap::new();
                    for (run, &level) in runs.iter() {
                        insert_clipped(&mut clipped, &coverage, run.clone(), level);
                    }
                    runs = clipped;
                    if let Some(s) = &mut session {
                        (s.start, s.end, s.pending) = (None, None, None);
                        s.requests.clear();
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            publish(&snapshot, &subscribers, fps, &ranges, &runs);
        }
    }
}

fn publish(
    snapshot: &RwLock<Arc<Snapshot>>,
    subscribers: &Mutex<Vec<Sender<()>>>,
    fps: Fraction,
    visual_ranges: &[TimeRange],
    runs: &RangeMap<u64, PerformanceLevel>,
) {
    *snapshot.write().expect("snapshot lock") = Arc::new(Snapshot {
        visual_ranges: visual_ranges.to_vec(),
        performance_ranges: runs
            .iter()
            .map(|(r, &level)| PerformanceRange {
                start: panko_core::time_from_frame(r.start, fps).expect("positive fps"),
                end: panko_core::time_from_frame(r.end, fps).expect("positive fps"),
                level,
            })
            .collect(),
    });
    subscribers
        .lock()
        .expect("subscriber lock")
        .retain(|sub| !matches!(sub.try_send(()), Err(TrySendError::Closed(_))));
}

fn classify(elapsed: Duration, fps: Fraction) -> PerformanceLevel {
    let ns = elapsed.as_nanos();
    let (num, den) = (fraction_numerator(fps), fraction_denominator(fps));
    if num > 0
        && den > 0
        && ns.saturating_mul(num as u128) <= 1_000_000_000_u128.saturating_mul(den as u128)
    {
        PerformanceLevel::Fast
    } else if ns.saturating_mul(SLOW_FPS) > 1_000_000_000 {
        PerformanceLevel::Slow
    } else {
        PerformanceLevel::Low
    }
}

fn frame_at(position: Time, fps: Fraction) -> u64 {
    panko_core::frame_index(position, fps)
        .and_then(|f| u64::try_from(f).ok())
        .expect("positive fps and position")
}

fn visual_elements(project: &Project) -> BTreeMap<Uuid, (TimeRange, u64)> {
    project
        .video_tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.enabled)
        .flat_map(|(i, t)| {
            t.items.iter().map(move |item| {
                (
                    item.id,
                    (
                        TimeRange {
                            start: item.start,
                            end: item.end,
                        },
                        visual_signature(project, i, item),
                    ),
                )
            })
        })
        .collect()
}

struct HashWriter(DefaultHasher);
impl Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn visual_signature(project: &Project, track_index: usize, item: &VideoItem) -> u64 {
    let mut seqs = Vec::new();
    collect_folded_sequences(project, item, &mut seqs, &mut Vec::new());
    let assets: Vec<_> = std::iter::once(item)
        .chain(
            seqs.iter()
                .flat_map(|s| s.video_tracks.iter().flat_map(|t| &t.items)),
        )
        .map(asset_signature)
        .collect();
    let mut writer = HashWriter(DefaultHasher::new());
    serde_json::to_writer(
        &mut writer,
        &(
            fraction_numerator(project.fps),
            fraction_denominator(project.fps),
            project.canvas_size,
            track_index,
            item,
            seqs,
            assets,
        ),
    )
    .expect("signature serializable");
    writer.0.finish()
}

fn collect_folded_sequences<'a>(
    project: &'a Project,
    item: &'a VideoItem,
    seqs: &mut Vec<&'a FoldedSequence>,
    visited: &mut Vec<Uuid>,
) {
    let VideoItemContent::FoldedSequence(r) = &item.content else {
        return;
    };
    if visited.contains(&r.sequence_id) {
        return;
    }
    let Some(seq) = project.folded_sequence(r.sequence_id) else {
        return;
    };
    visited.push(r.sequence_id);
    seqs.push(seq);
    for child in seq.video_tracks.iter().flat_map(|t| &t.items) {
        collect_folded_sequences(project, child, seqs, visited);
    }
}

fn asset_signature(item: &VideoItem) -> (String, Option<(u64, u64, i128)>) {
    if !item.uses_file_asset() || item.file.as_os_str().is_empty() {
        return (String::new(), None);
    }
    match item.file.snapshot() {
        Ok(s) => (
            s.path().to_string_lossy().into_owned(),
            Some((s.revision(), s.len(), s.modified_ns())),
        ),
        Err(_) => (item.file.path().to_string_lossy().into_owned(), None),
    }
}

fn merge_ranges(iter: impl Iterator<Item = TimeRange>) -> Vec<TimeRange> {
    let mut ranges: Vec<_> = iter.filter(|r| r.end > r.start).collect();
    ranges.sort_by_key(|r| r.start);
    let mut merged: Vec<TimeRange> = Vec::new();
    for r in ranges {
        if let Some(prev) = merged.last_mut()
            && r.start <= prev.end
        {
            prev.end = prev.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}

fn frame_span(r: TimeRange, fps: Fraction) -> Option<Range<u64>> {
    if r.end <= r.start {
        return None;
    }
    let start = frame_at(r.start, fps);
    let end = panko_core::frame_count(r.end, fps)?;
    (end > start).then_some(start..end)
}

fn frame_ranges(ranges: &[TimeRange], fps: Fraction) -> RangeSet<u64> {
    ranges.iter().filter_map(|&r| frame_span(r, fps)).collect()
}

fn insert_clipped(
    runs: &mut RangeMap<u64, PerformanceLevel>,
    coverage: &RangeSet<u64>,
    range: Range<u64>,
    level: PerformanceLevel,
) -> bool {
    if range.end <= range.start {
        return false;
    }
    let mut changed = false;
    for v in coverage.overlapping(&range) {
        let (start, end) = (range.start.max(v.start), range.end.min(v.end));
        if end > start
            && !runs
                .get_key_value(&start)
                .is_some_and(|(span, &old)| old == level && span.end >= end)
        {
            runs.insert(start..end, level);
            changed = true;
        }
    }
    changed
}
