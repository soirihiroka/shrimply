//! Background preparation and dependency watching, independent of any editor.
#[path = "notifications.rs"]
mod notifications;
#[path = "pending.rs"]
mod pending;
#[path = "watcher.rs"]
mod watcher;

use super::{Progress, Reload, Session, State};
use ebi_core::{Diagnostic, Viewport};
use ebi_lang::{Limits, Prepared, Sources};
use pending::Pending;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use watcher::WatchedSources;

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

enum Command {
    Changed,
    Refresh,
    FontsChanged,
    WatchError(String),
    Stop,
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;
type Waker = Arc<Mutex<Option<Wake>>>;
type Shared = Arc<(Mutex<Snapshot>, Condvar)>;

fn lock_state(shared: &Shared) -> MutexGuard<'_, Snapshot> {
    shared.0.lock().expect("Ebi runtime state poisoned")
}
fn elapsed_micros(started: Instant) -> u64 {
    started.elapsed().as_micros().try_into().unwrap_or(u64::MAX)
}
fn set_if_changed<T: PartialEq>(slot: &mut T, next: T) -> bool {
    if *slot == next {
        return false;
    }
    *slot = next;
    true
}

/// Read-only published state with no worker ownership or blocking shutdown on drop.
#[derive(Clone)]
pub struct Observation {
    shared: Shared,
}
impl Observation {
    pub fn snapshot(&self) -> Snapshot {
        Self::read(&self.shared)
    }
    fn read(shared: &Shared) -> Snapshot {
        lock_state(shared).clone()
    }
}

pub struct Runtime {
    pending: Arc<Pending>,
    shared: Shared,
    worker: Option<thread::JoinHandle<()>>,
    progress_worker: Option<thread::JoinHandle<()>>,
    waker: Waker,
    stopping: Arc<AtomicBool>,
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
            pending: Arc::new(Pending::new(Configuration::default())),
            shared: Arc::new((Mutex::new(snapshot), Condvar::new())),
            worker: None,
            progress_worker: None,
            waker: Waker::default(),
            stopping: Arc::new(AtomicBool::new(true)),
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
        let shared = Arc::new((
            Mutex::new(Snapshot {
                preparing: true,
                progress: Progress {
                    resource: Some(entry.clone()),
                    ..Progress::default()
                },
                ..Snapshot::default()
            }),
            Condvar::new(),
        ));
        let pending = Arc::new(Pending::new(configuration.clone()));
        let font_changes = ebi_data::font::subscribe(Arc::new({
            let pending = pending.clone();
            move || pending.event(Command::FontsChanged)
        }));
        let sources = root
            .map(|root| {
                let pending = pending.clone();
                WatchedSources::new(root, &entry, move |event| pending.event(event))
            })
            .transpose()?;
        let waker = Waker::default();
        let (progress_changes, progress_receiver) = mpsc::sync_channel(1);
        let progress_worker = thread::Builder::new()
            .name("ebi-progress".into())
            .spawn({
                let (shared, waker) = (shared.clone(), waker.clone());
                move || notifications::run(shared, waker, progress_receiver)
            })
            .map_err(|e| e.to_string())?;
        let stopping = Arc::new(AtomicBool::new(false));
        let worker = thread::Builder::new()
            .name("ebi-runtime".into())
            .spawn({
                let (shared, waker, stopping, pending) = (
                    shared.clone(),
                    waker.clone(),
                    stopping.clone(),
                    pending.clone(),
                );
                move || {
                    worker(
                        entry,
                        sources,
                        (limits, configuration, stopping),
                        pending,
                        (shared, waker, progress_changes),
                    )
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            pending,
            shared,
            worker: Some(worker),
            progress_worker: Some(progress_worker),
            waker,
            stopping,
            _font_changes: Some(font_changes),
        })
    }

    pub fn set_waker(&self, wake: Option<Wake>) {
        *self.waker.lock().expect("Ebi runtime waker poisoned") = wake;
        wake_host(&self.waker);
    }
    pub fn snapshot(&self) -> Snapshot {
        Observation::read(&self.shared)
    }
    pub fn observe(&self) -> Observation {
        Observation {
            shared: self.shared.clone(),
        }
    }

    pub fn reload(&self) -> Result<(), String> {
        if self.stopping.load(Ordering::Acquire) {
            return Err("Ebi runtime stopped".into());
        }
        self.pending.event(Command::Refresh);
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
                .is_some_and(|prev| set_if_changed(prev, sources))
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
        let mut pending = self
            .pending
            .state
            .lock()
            .expect("Ebi pending state poisoned");
        if self.stopping.load(Ordering::Acquire) {
            return Err("Ebi runtime stopped".into());
        }
        if !change(&mut pending.configuration) {
            return Ok(());
        }
        pending.serial = pending
            .serial
            .checked_add(1)
            .expect("Ebi input generation overflow");
        {
            let mut state = lock_state(&self.shared);
            state.requested_inputs = pending.serial;
            state.preparing = true;
            state.progress.state = State::Running;
            state.reloading = state.prepared.is_some();
        }
        drop(pending);
        self.pending.wake.notify_one();
        Ok(())
    }

    pub fn wait_for_change(&self, generation: u64, timeout: Duration) -> Snapshot {
        self.shared
            .1
            .wait_timeout_while(lock_state(&self.shared), timeout, |s| {
                s.generation <= generation
            })
            .expect("Ebi runtime state poisoned")
            .0
            .clone()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.pending.event(Command::Stop);
        let workers = [self.worker.take(), self.progress_worker.take()];
        if !workers
            .iter()
            .flatten()
            .any(|w| w.thread().id() == thread::current().id())
        {
            for worker in workers.into_iter().flatten() {
                worker.join().expect("Ebi runtime worker panicked");
            }
        }
    }
}

fn publish(shared: &Shared, waker: &Waker, update: impl FnOnce(&mut Snapshot)) {
    let mut state = lock_state(shared);
    update(&mut state);
    state.generation += 1;
    shared.1.notify_all();
    drop(state);
    wake_host(waker);
}

fn wake_host(waker: &Waker) {
    let wake = waker.lock().expect("Ebi runtime waker poisoned").clone();
    if let Some(wake) = wake {
        wake();
    }
}

fn finish_progress(
    s: &mut Snapshot,
    input_serial: u64,
    started: Instant,
    done_state: State,
    reloading: bool,
) {
    s.applied_inputs = input_serial;
    s.preparing = s.applied_inputs < s.requested_inputs;
    s.progress.state = if s.preparing {
        State::Running
    } else {
        done_state
    };
    s.progress.elapsed_micros = elapsed_micros(started);
    s.reloading = reloading;
}

fn worker(
    entry: String,
    watched: Option<WatchedSources>,
    (limits, mut raw, stopping): (Limits, Configuration, Arc<AtomicBool>),
    pending: Arc<Pending>,
    (shared, waker, progress_changes): (Shared, Waker, mpsc::SyncSender<()>),
) {
    let mut session = Session::new(&entry);
    session.engine.preparation = ebi_lang::Preparation::Demand;
    session.engine.limits = limits;
    session.engine.viewport = raw.viewport.clone();
    let (mut applied, mut input_serial) = (raw.clone(), 0);
    loop {
        let mut batch = pending
            .take(input_serial, None)
            .expect("blocking pending receive");
        if watched.is_some()
            && !batch.stop
            && batch.error.is_none()
            && batch.source
            && batch.configuration.is_none()
        {
            const QUIET: Duration = Duration::from_millis(25);
            const MAX_DEBOUNCE: Duration = Duration::from_millis(100);
            let limit = Instant::now() + MAX_DEBOUNCE;
            while let Some(timeout) =
                Some(QUIET.min(limit.saturating_duration_since(Instant::now())))
                    .filter(|t| !t.is_zero())
            {
                let Some(next) = pending.take(input_serial, Some(timeout)) else {
                    break;
                };
                batch.merge(next);
                if batch.stop || batch.error.is_some() || batch.configuration.is_some() {
                    break;
                }
            }
        }
        if batch.stop || stopping.load(Ordering::Acquire) {
            return;
        }
        if let Some(error) = batch.error {
            stopping.store(true, Ordering::Release);
            publish(&shared, &waker, |s| {
                s.preparing = false;
                s.progress.state = State::Failed;
                s.diagnostic = Some(Diagnostic::new(
                    "S405",
                    format!("file watcher failed: {error}; reopen the source to restore watching"),
                    &entry,
                    Default::default(),
                ));
            });
            return;
        }
        if batch.refresh {
            if let Some(watched) = &watched {
                watched.invalidate_all();
            }
            if let Some(prepared) = Observation::read(&shared).prepared {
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
        if let Some((serial, configuration)) = batch.configuration {
            (input_serial, raw) = (serial, configuration);
        }
        let source_dirty = batch.source
            || batch.refresh
            || raw.project_sources != applied.project_sources
            || batch.fonts && session.font_environment_changed();
        if !source_dirty && !input_dirty {
            continue;
        }
        let started = Instant::now();
        let (prev_progress, prev_reloading, prev_generation) = {
            let s = lock_state(&shared);
            (s.progress.clone(), s.reloading, s.generation)
        };
        let engine_progress = Arc::new(AtomicBool::new(false));
        session.engine.set_progress_observer(Some(Arc::new({
            let (shared, progress_changes, engine_progress, stopping) = (
                shared.clone(),
                progress_changes.clone(),
                engine_progress.clone(),
                stopping.clone(),
            );
            move |mut progress: Progress| {
                if stopping.load(Ordering::Acquire) {
                    return;
                }
                engine_progress.store(true, Ordering::Relaxed);
                progress.state = State::Running;
                progress.elapsed_micros = elapsed_micros(started);
                {
                    let mut s = lock_state(&shared);
                    s.preparing = true;
                    s.progress = progress;
                    s.reloading = s.prepared.is_some();
                }
                let _ = progress_changes.try_send(());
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
            session.poll_with_duration(sources, |duration| {
                if lock_state(&shared).planned_duration != Some(duration) {
                    publish(&shared, &waker, |s| s.planned_duration = Some(duration));
                }
            })
        };
        applied = raw.clone();
        if stopping.load(Ordering::Acquire) {
            return;
        }
        match outcome {
            Reload::Updated {
                revision,
                prepared,
                changed_elements,
            } => publish(&shared, &waker, |s| {
                s.planned_duration = Some(prepared.animation.duration);
                s.indefinite = prepared.natural_extent() == ebi_core::plan::Extent::Infinite;
                s.revision = revision;
                s.prepared = Some(prepared);
                s.diagnostic = session.last_error().cloned();
                s.changed_elements = changed_elements.into();
                let preparing = input_serial < s.requested_inputs;
                finish_progress(s, input_serial, started, State::Ready, preparing);
            }),
            Reload::Failed { mut diagnostic, .. } => {
                if diagnostic.source.is_empty() {
                    diagnostic.source = entry.clone();
                }
                publish(&shared, &waker, |s| {
                    s.diagnostic = Some(diagnostic);
                    let reloading = s.prepared.is_some();
                    finish_progress(s, input_serial, started, State::Failed, reloading);
                });
            }
            Reload::Unchanged => {
                let mut s = lock_state(&shared);
                let diagnostic = session.last_error().cloned();
                let duration = if diagnostic.is_none() {
                    session.current().map(|p| p.animation.duration)
                } else {
                    s.planned_duration
                };
                let observed = engine_progress.load(Ordering::Relaxed);
                let changed = s.diagnostic != diagnostic
                    || s.applied_inputs != input_serial
                    || s.planned_duration != duration
                    || s.generation != prev_generation
                    || observed;
                if changed {
                    s.generation += 1;
                    shared.1.notify_all();
                }
                s.diagnostic = diagnostic;
                s.planned_duration = duration;
                if s.diagnostic.is_none() {
                    s.indefinite = session
                        .current()
                        .is_some_and(|p| p.natural_extent() == ebi_core::plan::Extent::Infinite);
                    s.prepared = session.current().cloned();
                }
                s.changed_elements = Arc::from([]);
                if observed {
                    let done = if s.diagnostic.is_some() {
                        State::Failed
                    } else {
                        State::Ready
                    };
                    let reloading = s.prepared.is_some()
                        && (input_serial < s.requested_inputs || s.diagnostic.is_some());
                    finish_progress(&mut s, input_serial, started, done, reloading);
                } else {
                    s.applied_inputs = input_serial;
                    s.preparing = s.applied_inputs < s.requested_inputs;
                    s.progress = prev_progress;
                    s.reloading = prev_reloading;
                }
                drop(s);
                if changed {
                    wake_host(&waker);
                }
            }
        }
        if let Some(watched) = &watched {
            watched.retain(session.dependencies());
        }
    }
}
