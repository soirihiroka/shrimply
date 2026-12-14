//! Background preparation and dependency watching, independent of any editor.
#[path = "pending.rs"]
mod pending;
#[path = "watcher.rs"]
mod watcher;

use super::{Progress, Reload, Session, State};
use ebi_core::{Diagnostic, Viewport};
use ebi_lang::{Limits, Prepared, Sources};
use pending::{FONTS, Pending, REFRESH, SOURCE, STOP};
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

pub type Wake = Arc<dyn Fn() + Send + Sync>;
type Shared = Arc<(Mutex<Snapshot>, Condvar)>;

struct Hub {
    pending: Pending,
    shared: Shared,
    waker: Mutex<Option<Wake>>,
    stopping: AtomicBool,
}

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.shared.0.lock().expect("Ebi runtime state poisoned")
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
    fn publish(&self, update: impl FnOnce(&mut Snapshot)) {
        let mut state = self.lock();
        update(&mut state);
        state.generation += 1;
        self.shared.1.notify_all();
        drop(state);
        self.wake();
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

/// Read-only published state with no worker ownership or blocking shutdown on drop.
#[derive(Clone)]
pub struct Observation {
    shared: Shared,
}
impl Observation {
    pub fn snapshot(&self) -> Snapshot {
        self.shared
            .0
            .lock()
            .expect("Ebi runtime state poisoned")
            .clone()
    }
}

pub struct Runtime {
    hub: Arc<Hub>,
    worker: Option<thread::JoinHandle<()>>,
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
            hub: Arc::new(Hub {
                pending: Pending::new(Configuration::default()),
                shared: Arc::new((Mutex::new(snapshot), Condvar::new())),
                waker: Mutex::new(None),
                stopping: AtomicBool::new(true),
            }),
            worker: None,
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
        let hub = Arc::new(Hub {
            pending: Pending::new(configuration.clone()),
            shared: Arc::new((
                Mutex::new(Snapshot {
                    preparing: true,
                    progress: Progress {
                        resource: Some(entry.clone()),
                        ..Progress::default()
                    },
                    ..Snapshot::default()
                }),
                Condvar::new(),
            )),
            waker: Mutex::new(None),
            stopping: AtomicBool::new(false),
        });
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
        let worker = thread::Builder::new()
            .name("ebi-runtime".into())
            .spawn({
                let hub = hub.clone();
                move || run_worker(entry, sources, limits, configuration, hub)
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            hub,
            worker: Some(worker),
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
        let mut pending = self
            .hub
            .pending
            .state
            .lock()
            .expect("Ebi pending state poisoned");
        if self.hub.stopping.load(Ordering::Acquire) {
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
            let mut state = self.hub.lock();
            state.requested_inputs = pending.serial;
            state.preparing = true;
            state.progress.state = State::Running;
            state.reloading = state.prepared.is_some();
        }
        drop(pending);
        self.hub.pending.wake.notify_one();
        Ok(())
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
        self.hub.pending.mark(STOP);
        if let Some(worker) = self.worker.take()
            && worker.thread().id() != thread::current().id()
        {
            worker.join().expect("Ebi runtime worker panicked");
        }
    }
}

fn run_worker(
    entry: String,
    watched: Option<WatchedSources>,
    limits: Limits,
    mut raw: Configuration,
    hub: Arc<Hub>,
) {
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
        if watched.is_some()
            && !batch.has(STOP)
            && batch.error.is_none()
            && batch.has(SOURCE)
            && batch.configuration.is_none()
        {
            let limit = Instant::now() + Duration::from_millis(100);
            while let Some(timeout) =
                Some(Duration::from_millis(25).min(limit.saturating_duration_since(Instant::now())))
                    .filter(|t| !t.is_zero())
            {
                let Some(next) = hub.pending.take(input_serial, Some(timeout)) else {
                    break;
                };
                batch.merge(next);
                if batch.has(STOP) || batch.error.is_some() || batch.configuration.is_some() {
                    break;
                }
            }
        }
        if batch.has(STOP) || hub.stopping.load(Ordering::Acquire) {
            return;
        }
        if let Some(error) = batch.error {
            hub.stopping.store(true, Ordering::Release);
            hub.publish(|s| {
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
        let source_dirty = batch.has(SOURCE)
            || batch.has(REFRESH)
            || raw.project_sources != applied.project_sources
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
                {
                    let mut s = hub.lock();
                    (s.preparing, s.progress, s.reloading) = (true, progress, s.prepared.is_some());
                    if notify {
                        s.generation += 1;
                        hub.shared.1.notify_all();
                    }
                }
                if notify {
                    hub.wake();
                }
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
                if hub.lock().planned_duration != Some(duration) {
                    hub.publish(|s| s.planned_duration = Some(duration));
                }
            })
        };
        applied = raw.clone();
        if hub.stopping.load(Ordering::Acquire) {
            return;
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
        let mut s = self.lock();
        let (changed, update_progress, failed) = match outcome {
            Reload::Updated {
                revision,
                prepared,
                changed_elements,
            } => {
                s.planned_duration = Some(prepared.animation.duration);
                s.indefinite = prepared.natural_extent() == ebi_core::plan::Extent::Infinite;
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
                    s.indefinite = session
                        .current()
                        .is_some_and(|p| p.natural_extent() == ebi_core::plan::Extent::Infinite);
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
        if changed {
            s.generation += 1;
            self.shared.1.notify_all();
        }
        drop(s);
        if changed {
            self.wake();
        }
    }
}
