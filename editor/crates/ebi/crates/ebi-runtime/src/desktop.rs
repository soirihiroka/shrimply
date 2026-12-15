//! Background preparation and dependency watching, independent of any editor.
#[path = "watcher.rs"]
mod watcher;

use super::{Progress, Reload, Session, State};
use ebi_core::{Diagnostic, Viewport};
use ebi_lang::{Limits, Prepared, Sources};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use watcher::WatchedSources;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(50);
const DEBOUNCE_WINDOW: Duration = Duration::from_millis(100);
const DEBOUNCE_SLICE: Duration = Duration::from_millis(25);

const SOURCE: u8 = 1 << 0;
const REFRESH: u8 = 1 << 1;
const FONTS: u8 = 1 << 2;
const STOP: u8 = 1 << 3;
const REMOTE: u8 = 1 << 4;

#[derive(Clone, Default)]
pub struct Snapshot {
    pub generation: u64,
    pub revision: u64,
    pub planned_duration: Option<ebi_core::Fraction>,
    pub indefinite: bool,
    pub prepared: Option<Arc<Prepared>>,
    pub diagnostic: Option<Diagnostic>,
    pub changed_elements: Arc<[String]>,
    pub preparing: bool,
    pub progress: Progress,
    pub reloading: bool,
    pub requested_inputs: u64,
    pub applied_inputs: u64,
}

#[derive(Clone, Default)]
struct Configuration {
    inputs: Arc<BTreeMap<String, serde_json::Value>>,
    viewport: Viewport,
    available_duration: Option<ebi_core::Fraction>,
    project_sources: Option<shrimply_asset::ProjectSources>,
}

#[derive(Default)]
struct Batch {
    flags: u8,
    error: Option<String>,
    configuration: Option<(u64, Configuration)>,
}

impl Batch {
    fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    fn is_empty(&self) -> bool {
        self.flags == 0 && self.error.is_none()
    }
    fn merge(&mut self, next: Self) {
        self.flags |= next.flags;
        if next.error.is_some() {
            self.error = next.error;
        }
        if next.configuration.is_some() {
            self.configuration = next.configuration;
        }
    }
}

struct PendingState {
    configuration: Configuration,
    serial: u64,
    changes: Batch,
}

struct Pending {
    state: Mutex<PendingState>,
    wake: Condvar,
}

impl Pending {
    fn new(configuration: Configuration) -> Self {
        Self {
            state: Mutex::new(PendingState {
                configuration,
                serial: 0,
                changes: Batch {
                    flags: SOURCE,
                    ..Default::default()
                },
            }),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, PendingState> {
        self.state.lock().expect("Ebi pending state poisoned")
    }

    fn mark(&self, flags: u8) {
        self.lock().changes.flags |= flags;
        self.wake.notify_one();
    }

    fn fail(&self, error: String) {
        self.lock().changes.error = Some(error);
        self.wake.notify_one();
    }

    fn configure(
        &self,
        stopping: &AtomicBool,
        change: impl FnOnce(&mut Configuration) -> bool,
        on_change: impl FnOnce(u64),
    ) -> Result<(), String> {
        let mut pending = self.lock();
        if stopping.load(Ordering::Acquire) {
            return Err("Ebi runtime stopped".into());
        }
        if !change(&mut pending.configuration) {
            return Ok(());
        }
        pending.serial = pending
            .serial
            .checked_add(1)
            .expect("Ebi input generation overflow");
        on_change(pending.serial);
        drop(pending);
        self.wake.notify_one();
        Ok(())
    }

    fn take(&self, serial: u64, timeout: Option<Duration>) -> Option<Batch> {
        let state = self.lock();
        let idle = |s: &mut PendingState| s.changes.is_empty() && s.serial <= serial;
        let mut state = match timeout {
            Some(t) => {
                self.wake
                    .wait_timeout_while(state, t, idle)
                    .expect("Ebi pending state poisoned")
                    .0
            }
            None => self
                .wake
                .wait_while(state, idle)
                .expect("Ebi pending state poisoned"),
        };
        if state.changes.is_empty() && state.serial <= serial {
            return None;
        }
        let mut batch = std::mem::take(&mut state.changes);
        if state.serial > serial {
            batch.configuration = Some((state.serial, state.configuration.clone()));
        }
        Some(batch)
    }
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;
type Shared = Arc<(Mutex<Snapshot>, Condvar)>;

struct Hub {
    pending: Pending,
    shared: Shared,
    waker: Mutex<Option<Wake>>,
    stopping: AtomicBool,
}

impl Hub {
    fn new(configuration: Configuration, snapshot: Snapshot, stopping: bool) -> Arc<Self> {
        Arc::new(Self {
            pending: Pending::new(configuration),
            shared: Arc::new((Mutex::new(snapshot), Condvar::new())),
            waker: Mutex::new(None),
            stopping: AtomicBool::new(stopping),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        lock_shared(&self.shared)
    }

    fn wake(&self) {
        let wake = self
            .waker
            .lock()
            .expect("Ebi runtime waker poisoned")
            .clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    fn update_snapshot(&self, update: impl FnOnce(&mut Snapshot) -> bool) {
        let notify = {
            let mut state = self.lock();
            let notify = update(&mut state);
            if notify {
                state.generation += 1;
                self.shared.1.notify_all();
            }
            notify
        };
        if notify {
            self.wake();
        }
    }
}

fn elapsed_micros(started: Instant) -> u64 {
    started.elapsed().as_micros().try_into().unwrap_or(u64::MAX)
}

fn set_if_changed<T: PartialEq>(slot: &mut T, next: T) -> bool {
    let changed = *slot != next;
    if changed {
        *slot = next;
    }
    changed
}

fn is_indefinite(prepared: &Prepared) -> bool {
    prepared.natural_extent() == ebi_core::plan::Extent::Infinite
}

/// Read-only published state with no worker ownership or blocking shutdown on drop.
#[derive(Clone)]
pub struct Observation {
    shared: Shared,
}
fn lock_shared(shared: &Shared) -> MutexGuard<'_, Snapshot> {
    shared.0.lock().expect("Ebi runtime state poisoned")
}

impl Observation {
    pub fn snapshot(&self) -> Snapshot {
        lock_shared(&self.shared).clone()
    }
}

pub struct Runtime {
    hub: Arc<Hub>,
    _font_changes: Option<ebi_data::font::FontChange>,
}

impl Runtime {
    pub fn from_prepared(prepared: Arc<Prepared>) -> Self {
        let snapshot = Snapshot {
            generation: 1,
            revision: 1,
            planned_duration: Some(prepared.animation.duration),
            indefinite: prepared.animation.indefinite,
            prepared: Some(prepared),
            ..Snapshot::default()
        };
        Self {
            hub: Hub::new(Configuration::default(), snapshot, true),
            _font_changes: None,
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::with_limits(path, Limits::default())
    }
    pub fn with_limits(path: impl AsRef<Path>, limits: Limits) -> Result<Self, String> {
        Self::with_viewport(path, Viewport::default(), limits)
    }

    pub fn with_viewport(
        path: impl AsRef<Path>,
        viewport: Viewport,
        limits: Limits,
    ) -> Result<Self, String> {
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let root = match parent.canonicalize() {
            Ok(root) => root,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::path::absolute(parent).map_err(|e| format!("Ebi source directory: {e}"))?
            }
            Err(e) => return Err(format!("Ebi source directory: {e}")),
        };
        let entry = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Ebi filename must be UTF-8")?
            .to_owned();
        Self::start(
            entry,
            Some(root),
            Configuration {
                viewport,
                ..Default::default()
            },
            limits,
        )
    }

    pub fn with_project_files(
        entry: String,
        sources: shrimply_asset::ProjectSources,
        viewport: Viewport,
        limits: Limits,
    ) -> Result<Self, String> {
        Self::start(
            entry,
            None,
            Configuration {
                viewport,
                project_sources: Some(sources),
                ..Default::default()
            },
            limits,
        )
    }

    fn start(
        entry: String,
        root: Option<PathBuf>,
        configuration: Configuration,
        limits: Limits,
    ) -> Result<Self, String> {
        configuration.viewport.validate()?;
        let snapshot = Snapshot {
            preparing: true,
            progress: Progress {
                resource: Some(entry.clone()),
                ..Progress::default()
            },
            ..Snapshot::default()
        };
        let hub = Hub::new(configuration.clone(), snapshot, false);
        let font_changes = ebi_data::font::subscribe(Arc::new({
            let hub = hub.clone();
            move || hub.pending.mark(FONTS)
        }));
        let sources = root
            .map(|root| {
                let hub = hub.clone();
                WatchedSources::new(root, &entry, move |err| match err {
                    Some(e) => hub.pending.fail(e),
                    None => hub.pending.mark(SOURCE),
                })
            })
            .transpose()?;
        // The worker owns its inputs and exits on STOP. Replacing a preview
        // source must not wait for an in-flight parser to finish.
        thread::Builder::new()
            .name("ebi-runtime".into())
            .spawn({
                let hub = hub.clone();
                move || run_worker(entry, sources, limits, configuration, hub)
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            hub,
            _font_changes: Some(font_changes),
        })
    }

    pub fn set_waker(&self, wake: Option<Wake>) {
        *self.hub.waker.lock().expect("Ebi runtime waker poisoned") = wake;
        self.hub.wake();
    }
    pub fn snapshot(&self) -> Snapshot {
        self.hub.lock().clone()
    }
    pub fn observe(&self) -> Observation {
        Observation {
            shared: self.hub.shared.clone(),
        }
    }

    pub fn reload(&self) -> Result<(), String> {
        if self.hub.stopping.load(Ordering::Acquire) {
            return Err("Ebi runtime stopped".into());
        }
        self.hub.pending.mark(REFRESH);
        Ok(())
    }

    pub fn set_inputs(&self, inputs: BTreeMap<String, serde_json::Value>) -> Result<(), String> {
        self.configure(|c| {
            if c.inputs.as_ref() == &inputs {
                return false;
            }
            c.inputs = Arc::new(inputs);
            true
        })
    }
    pub fn set_project_files(&self, sources: shrimply_asset::ProjectSources) -> Result<(), String> {
        self.configure(|c| {
            c.project_sources
                .as_mut()
                .is_some_and(|p| set_if_changed(p, sources))
        })
    }
    pub fn set_viewport(&self, viewport: Viewport) -> Result<(), String> {
        viewport.validate()?;
        self.configure(|c| set_if_changed(&mut c.viewport, viewport))
    }
    pub fn set_time_extent(&self, duration: Option<ebi_core::Fraction>) -> Result<(), String> {
        if let Some(d) = duration {
            ebi_core::math::temporal::viewport(d)?;
        }
        self.configure(|c| set_if_changed(&mut c.available_duration, duration))
    }

    fn configure(&self, change: impl FnOnce(&mut Configuration) -> bool) -> Result<(), String> {
        self.hub
            .pending
            .configure(&self.hub.stopping, change, |serial| {
                self.hub.update_snapshot(|state| {
                    state.requested_inputs = serial;
                    state.preparing = true;
                    state.progress.state = State::Running;
                    state.reloading = state.prepared.is_some();
                    false
                });
            })
    }

    pub fn wait_for_change(&self, generation: u64, timeout: Duration) -> Snapshot {
        self.hub
            .shared
            .1
            .wait_timeout_while(self.hub.lock(), timeout, |s| s.generation <= generation)
            .expect("Ebi runtime state poisoned")
            .0
            .clone()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.hub.stopping.store(true, Ordering::Release);
        self.set_waker(None);
        self.hub.pending.mark(STOP);
    }
}

fn run_worker(
    entry: String,
    watched: Option<WatchedSources>,
    limits: Limits,
    mut raw: Configuration,
    hub: Arc<Hub>,
) {
    let mut dependencies = shrimply_dependency_queue::Inputs::default();
    let mut waiting = false;
    let wake: Wake = Arc::new({
        let hub = Arc::downgrade(&hub);
        move || {
            if let Some(hub) = hub.upgrade() {
                hub.pending.mark(REMOTE);
            }
        }
    });
    let mut session = Session::new(&entry);
    session.engine.preparation = ebi_lang::Preparation::Demand;
    session.engine.limits = limits;
    session.engine.viewport = raw.viewport.clone();
    let (mut applied, mut input_serial) = (raw.clone(), 0);
    loop {
        let mut batch = hub
            .pending
            .take(input_serial, None)
            .expect("blocking pending receive");
        let urgent = |b: &Batch| b.has(STOP) || b.error.is_some() || b.configuration.is_some();
        if watched.is_some() && batch.has(SOURCE) && !urgent(&batch) {
            let limit = Instant::now() + DEBOUNCE_WINDOW;
            while let Some(timeout) =
                Some(DEBOUNCE_SLICE.min(limit.saturating_duration_since(Instant::now())))
                    .filter(|t| !t.is_zero())
            {
                let Some(next) = hub.pending.take(input_serial, Some(timeout)) else {
                    break;
                };
                batch.merge(next);
                if urgent(&batch) {
                    break;
                }
            }
        }
        if batch.has(STOP) || hub.stopping.load(Ordering::Acquire) {
            return;
        }
        if let Some(error) = batch.error {
            hub.stopping.store(true, Ordering::Release);
            hub.update_snapshot(|s| {
                s.preparing = false;
                s.progress.state = State::Failed;
                s.diagnostic = Some(Diagnostic::new(
                    "S405",
                    format!("file watcher failed: {error}; reopen the source to restore watching"),
                    &entry,
                    Default::default(),
                ));
                true
            });
            return;
        }
        if batch.has(REFRESH) {
            if let Some(watched) = &watched {
                watched.invalidate_all();
            }
            if let Some(prepared) = hub.lock().prepared.clone() {
                for url in prepared
                    .dependencies
                    .keys()
                    .map(|p| ebi_lang::source::dependency_path(p))
                    .filter(|p| ebi_lang::source::is_remote(p))
                {
                    let _ = ebi_lang::source::invalidate_remote(url);
                }
            }
        }
        let input_dirty = batch.configuration.is_some();
        if let Some((serial, configuration)) = batch.configuration.take() {
            (input_serial, raw) = (serial, configuration);
        }
        if batch.has(REFRESH)
            || raw
                .project_sources
                .as_ref()
                .zip(applied.project_sources.as_ref())
                .is_some_and(|(new, old)| {
                    new.asset_revision != old.asset_revision || new.http != old.http
                })
        {
            dependencies = Default::default();
        }
        let source_dirty = batch.has(SOURCE)
            || batch.has(REFRESH)
            || raw.project_sources != applied.project_sources
            || waiting && (batch.has(REMOTE) || input_dirty)
            || batch.has(FONTS) && session.font_environment_changed();
        if !source_dirty && !input_dirty {
            continue;
        }
        let started = Instant::now();
        let prev = {
            let s = hub.lock();
            (s.progress.clone(), s.reloading, s.generation)
        };
        let observed = Arc::new(AtomicBool::new(false));
        let last_wake = Mutex::new(None::<Instant>);
        session.engine.set_progress_observer(Some(Arc::new({
            let (hub, observed) = (hub.clone(), observed.clone());
            move |mut progress: Progress| {
                if hub.stopping.load(Ordering::Acquire) {
                    return;
                }
                observed.store(true, Ordering::Relaxed);
                progress.state = State::Running;
                progress.elapsed_micros = elapsed_micros(started);
                let mut last = last_wake.lock().expect("Ebi progress throttle poisoned");
                let notify = last.is_none_or(|t| t.elapsed() >= PROGRESS_INTERVAL);
                if notify {
                    *last = Some(Instant::now());
                }
                drop(last);
                hub.update_snapshot(|s| {
                    (s.preparing, s.progress, s.reloading) = (true, progress, s.prepared.is_some());
                    notify
                });
            }
        })));
        let inputs_changed =
            !Arc::ptr_eq(&raw.inputs, &applied.inputs) && raw.inputs != applied.inputs;
        let layout_only =
            input_dirty && !source_dirty && session.current().is_some() && !inputs_changed;
        if input_dirty {
            session.engine.available_duration = raw.available_duration;
            session.engine.viewport = raw.viewport.clone();
            if inputs_changed {
                session.set_json_inputs(raw.inputs.as_ref().clone());
            }
        }
        let outcome = if layout_only {
            session.relayout(&raw.viewport, raw.available_duration)
        } else {
            let sources: &dyn Sources = match &raw.project_sources {
                Some(text) => text,
                None => watched.as_ref().expect("filesystem runtime has a watcher"),
            };
            let (outcome, pending) = dependencies.with_wake(wake.clone(), || {
                session.poll_with_duration(sources, |duration| {
                    if !hub.stopping.load(Ordering::Acquire) {
                        hub.update_snapshot(|s| {
                            set_if_changed(&mut s.planned_duration, Some(duration))
                        });
                    }
                })
            });
            waiting = pending;
            outcome
        };
        applied = raw.clone();
        if hub.stopping.load(Ordering::Acquire) {
            return;
        }
        if waiting {
            hub.update_snapshot(|s| {
                s.progress.state = State::Running;
                s.reloading = s.prepared.is_some();
                set_if_changed(&mut s.preparing, true)
            });
            continue;
        }
        hub.commit(
            &entry,
            &session,
            outcome,
            (input_serial, started, observed.load(Ordering::Relaxed)),
            prev,
        );
        if let Some(watched) = &watched {
            watched.retain(session.dependencies());
        }
    }
}

impl Hub {
    fn commit(
        &self,
        entry: &str,
        session: &Session,
        outcome: Reload,
        (input_serial, started, observed): (u64, Instant, bool),
        (prev_progress, prev_reloading, prev_generation): (Progress, bool, u64),
    ) {
        self.update_snapshot(|s| {
            let (changed, update_progress, failed) = match outcome {
                Reload::Updated {
                    revision,
                    prepared,
                    changed_elements,
                } => {
                    s.planned_duration = Some(prepared.animation.duration);
                    s.indefinite = is_indefinite(&prepared);
                    s.revision = revision;
                    s.prepared = Some(prepared);
                    s.diagnostic = session.last_error().cloned();
                    s.changed_elements = changed_elements.into();
                    (true, true, false)
                }
                Reload::Failed { mut diagnostic, .. } => {
                    if diagnostic.source.is_empty() {
                        diagnostic.source = entry.to_owned();
                    }
                    s.diagnostic = Some(diagnostic);
                    (true, true, true)
                }
                Reload::Unchanged => {
                    let diagnostic = session.last_error().cloned();
                    let duration = if diagnostic.is_none() {
                        session.current().map(|p| p.animation.duration)
                    } else {
                        s.planned_duration
                    };
                    let changed = s.diagnostic != diagnostic
                        || s.applied_inputs != input_serial
                        || s.planned_duration != duration
                        || s.generation != prev_generation
                        || observed;
                    s.diagnostic = diagnostic;
                    s.planned_duration = duration;
                    if s.diagnostic.is_none() {
                        s.indefinite = session.current().is_some_and(|p| is_indefinite(p.as_ref()));
                        s.prepared = session.current().cloned();
                    }
                    s.changed_elements = Arc::from([]);
                    (changed, observed, s.diagnostic.is_some())
                }
            };
            s.applied_inputs = input_serial;
            s.preparing = input_serial < s.requested_inputs;
            if update_progress {
                s.progress.state = if s.preparing {
                    State::Running
                } else if failed {
                    State::Failed
                } else {
                    State::Ready
                };
                s.progress.elapsed_micros = elapsed_micros(started);
                s.reloading = s.prepared.is_some() && (s.preparing || failed);
            } else {
                s.progress = prev_progress;
                s.reloading = prev_reloading;
            }
            changed
        });
    }
}

#[cfg(test)]
mod pending_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn source_and_failure_flags_survive_coalesced_configuration_bursts() {
        let pending = Pending::new(Configuration::default());
        pending.take(0, Some(Duration::ZERO)).unwrap();
        for serial in 1..=10_000 {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            pending.mark(SOURCE);
        }
        pending.mark(FONTS);
        pending.mark(REFRESH);
        pending.fail("watch failed".into());
        let batch = pending.take(0, Some(Duration::ZERO)).unwrap();
        assert!(batch.has(SOURCE) && batch.has(FONTS) && batch.has(REFRESH));
        assert_eq!(batch.error.as_deref(), Some("watch failed"));
        let (serial, configuration) = batch.configuration.unwrap();
        assert_eq!(serial, 10_000);
        assert_eq!(configuration.available_duration, Some(10_000.into()));
        assert!(pending.take(serial, Some(Duration::ZERO)).is_none());
        // A notification during preparation belongs to the next batch, even
        // when there is no subsequent configuration or filesystem event.
        pending.mark(SOURCE);
        let next = pending.take(serial, Some(Duration::ZERO)).unwrap();
        assert!(next.has(SOURCE));
        assert!(next.configuration.is_none());
    }

    #[test]
    fn configuration_batches_share_large_input_snapshots() {
        let inputs = std::sync::Arc::new(std::collections::BTreeMap::from([(
            "data".into(),
            serde_json::json!((0..32_768).collect::<Vec<_>>()),
        )]));
        let pending = Pending::new(Configuration {
            inputs: inputs.clone(),
            ..Default::default()
        });
        for serial in 1..=128 {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            let batch = pending.take(serial - 1, Some(Duration::ZERO)).unwrap();
            assert!(std::sync::Arc::ptr_eq(
                &inputs,
                &batch.configuration.unwrap().1.inputs
            ));
        }
        assert_eq!(std::sync::Arc::strong_count(&inputs), 2);
    }

    #[test]
    #[ignore = "release coalesced runtime notification benchmark"]
    fn pending_event_benchmark() {
        const EVENTS: u64 = 100_000;
        let pending = Pending::new(Configuration::default());
        let started = Instant::now();
        for serial in 1..=EVENTS {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            pending.mark(SOURCE);
        }
        let batch = pending.take(0, Some(Duration::ZERO)).unwrap();
        assert!(batch.has(SOURCE));
        assert_eq!(batch.configuration.unwrap().0, EVENTS);
        println!(
            "{EVENTS} sticky source/configuration updates coalesced into one batch in {}us",
            started.elapsed().as_micros()
        );
    }
}
