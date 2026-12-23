use async_channel::{Receiver, Sender, TrySendError};
use panko_core::{Fraction, Time, fraction_denominator, fraction_numerator};
use rangemap::{RangeMap, RangeSet};
use shrimply_project_document::project::{FoldedSequence, Project, VideoItem, VideoItemContent};
use std::collections::BTreeMap;
use std::hash::Hasher;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::{sync::mpsc, thread};
use uuid::Uuid;

pub use shrimply_profiling::{ClipCacheState, RenderEvent};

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
    pub clip_cache: Arc<[(u128, ClipCacheState)]>,
}

impl Snapshot {
    pub fn clip_cache_state(&self, item_id: Uuid) -> Option<ClipCacheState> {
        let key = item_id.as_u128();
        self.clip_cache
            .binary_search_by_key(&key, |&(id, _)| id)
            .ok()
            .map(|index| self.clip_cache[index].1)
    }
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
    Begin(u64, Option<Time>, bool),
    End(u64, Time),
    Render(u64, RenderEvent),
    ClipCache(Arc<[(u128, ClipCacheState)]>),
    Project(Arc<Project>),
}

struct Session {
    id: u64,
    normal_speed: bool,
    next: Option<u64>,
    // Playback requests have increasing IDs. Ignore callbacks from older sessions
    // and from pictures superseded by a more recent presentation.
    first_pending: Option<u64>,
    last_presented: Option<u64>,
}

impl Session {
    // At normal speed every position before the new playhead was due.
    // A late presentation can distinguish a delay from a skipped picture.
    fn advance(
        &mut self,
        frame: u64,
        runs: &mut RangeMap<u64, PerformanceLevel>,
        coverage: &RangeSet<u64>,
    ) -> bool {
        if !self.normal_speed {
            return false;
        }
        let next = self.next.get_or_insert(frame);
        if frame <= *next {
            return false;
        }
        let missed = *next..frame;
        shrimply_profiling::add_to_counter("Preview / Missed playback deadlines", frame - *next);
        *next = frame;
        insert_clipped(runs, coverage, missed, PerformanceLevel::Slow)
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

pub fn begin_playback(c: &SharedCollector, position: Option<Time>, speed: Fraction) {
    let session = c
        .next_session
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    c.active_session.store(session, Ordering::Release);
    send(
        c,
        Command::Begin(
            session,
            position,
            speed == shrimply_project_document::project::default_playback_speed(),
        ),
    );
}

pub fn end_playback(c: &SharedCollector, position: Time) {
    let session = c.active_session.swap(0, Ordering::AcqRel);
    if session != 0 {
        send(c, Command::End(session, position));
    }
}

pub fn record_render_event(c: &SharedCollector, event: RenderEvent) {
    if let RenderEvent::ClipCacheUpdated { states } = event {
        send(c, Command::ClipCache(states));
        return;
    }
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
    let mut clip_cache: Arc<[(u128, ClipCacheState)]> = Arc::default();
    let mut session: Option<Session> = None;
    publish(&snapshot, &subscribers, fps, &ranges, &runs, &clip_cache);

    move |commands| {
        let mut changed = false;
        for command in commands {
            match command {
                Command::Begin(id, position, normal_speed) => {
                    session = Some(Session {
                        id,
                        normal_speed,
                        next: position.map(|pos| frame_at(pos, fps)),
                        first_pending: None,
                        last_presented: None,
                    });
                }
                Command::End(id, pos) => {
                    if let Some(mut s) = session.take_if(|s| s.id == id) {
                        changed |= s.advance(frame_at(pos, fps), &mut runs, &coverage);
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
                        changed |= s.advance(frame_at(position, fps), &mut runs, &coverage);
                        s.first_pending.get_or_insert(request_id);
                    }
                }
                Command::Render(
                    id,
                    RenderEvent::Completed {
                        request_id,
                        position,
                        elapsed,
                    },
                ) => {
                    let Some(s) = session.as_mut().filter(|s| s.id == id) else {
                        continue;
                    };
                    if s.first_pending.is_none_or(|first| request_id < first) {
                        continue;
                    }
                    s.first_pending = request_id.checked_add(1);
                    let frame = frame_at(position, fps);
                    if s.last_presented.replace(frame) == Some(frame) {
                        continue;
                    }
                    shrimply_profiling::record("Preview / Request to presentation", elapsed);
                    let expired = s.normal_speed && s.next.is_some_and(|next| frame < next);
                    let mut level = classify(elapsed, fps);
                    if expired && level == PerformanceLevel::Fast {
                        level = PerformanceLevel::Low;
                    }
                    if level != PerformanceLevel::Fast {
                        shrimply_profiling::increment("Preview / Late presentations");
                        if !expired && s.normal_speed {
                            shrimply_profiling::increment("Preview / Missed playback deadlines");
                        }
                    }
                    let end = frame.saturating_add(1);
                    changed |= insert_clipped(&mut runs, &coverage, frame..end, level);
                    if let Some(next) = &mut s.next {
                        *next = (*next).max(end);
                    }
                }
                Command::ClipCache(next) => {
                    let next = normalize_clip_cache(next);
                    if clip_cache != next {
                        clip_cache = next;
                        changed = true;
                    }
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
                        s.next = None;
                        s.first_pending = None;
                        s.last_presented = None;
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            publish(&snapshot, &subscribers, fps, &ranges, &runs, &clip_cache);
        }
    }
}

fn normalize_clip_cache(states: Arc<[(u128, ClipCacheState)]>) -> Arc<[(u128, ClipCacheState)]> {
    if states.windows(2).all(|pair| pair[0].0 < pair[1].0) {
        return states;
    }
    let mut entries = states.to_vec();
    shrimply_profiling::normalize_clip_cache(&mut entries);
    entries.into()
}

fn publish(
    snapshot: &RwLock<Arc<Snapshot>>,
    subscribers: &Mutex<Vec<Sender<()>>>,
    fps: Fraction,
    visual_ranges: &[TimeRange],
    runs: &RangeMap<u64, PerformanceLevel>,
    clip_cache: &Arc<[(u128, ClipCacheState)]>,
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
        clip_cache: Arc::clone(clip_cache),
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
    shrimply_project_document::settings_hasher(&(
        fraction_numerator(project.fps),
        fraction_denominator(project.fps),
        project.canvas_size,
        track_index,
        item,
        seqs,
        assets,
    ))
    .finish()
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
