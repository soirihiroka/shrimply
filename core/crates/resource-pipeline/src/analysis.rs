use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::CancelToken;

static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RunId(u64);

impl RunId {
    fn next() -> Self {
        Self(NEXT_RUN_ID.fetch_add(1, Ordering::Relaxed))
    }
}

pub struct ActiveJob<S, M = ()> {
    pub run_id: RunId,
    pub status: S,
    pub cancel: CancelToken,
    pub meta: M,
}

struct TerminalJob<S, M> {
    run_id: RunId,
    status: S,
    meta: M,
}

pub enum Transition<S> {
    Unchanged,
    Keep(S),
    Finish(S),
}

struct RegistryState<K, S, M> {
    active: HashMap<K, ActiveJob<S, M>>,
    terminal: HashMap<K, TerminalJob<S, M>>,
    terminal_order: VecDeque<K>,
    max_terminal: Option<usize>,
}

impl<K, S, M> RegistryState<K, S, M>
where
    K: Clone + Eq + Hash,
{
    fn new(max_terminal: Option<usize>) -> Self {
        Self {
            active: HashMap::new(),
            terminal: HashMap::new(),
            terminal_order: VecDeque::new(),
            max_terminal,
        }
    }

    fn insert_active(&mut self, key: K, status: S, meta: M) -> (RunId, CancelToken) {
        let run_id = RunId::next();
        let cancel = CancelToken::default();
        self.remove_terminal_entry(&key);
        if let Some(replaced) = self.active.insert(
            key,
            ActiveJob {
                run_id,
                status,
                cancel: cancel.clone(),
                meta,
            },
        ) {
            replaced.cancel.cancel();
        }
        (run_id, cancel)
    }

    fn remove_active_cancelled(&mut self, key: &K) -> Option<ActiveJob<S, M>> {
        let removed = self.active.remove(key)?;
        removed.cancel.cancel();
        Some(removed)
    }

    fn insert_terminal(&mut self, key: K, run_id: RunId, status: S, meta: M) {
        self.terminal.insert(
            key.clone(),
            TerminalJob {
                run_id,
                status,
                meta,
            },
        );
        let Some(max_terminal) = self.max_terminal else {
            return;
        };
        self.touch_terminal(&key);
        while self.terminal.len() > max_terminal {
            let oldest = self
                .terminal_order
                .pop_front()
                .expect("terminal analysis order must track every retained job");
            self.terminal.remove(&oldest);
        }
    }

    fn remove_terminal_entry(&mut self, key: &K) -> Option<TerminalJob<S, M>> {
        let removed = self.terminal.remove(key)?;
        if self.max_terminal.is_some() {
            self.terminal_order.retain(|stored| stored != key);
        }
        Some(removed)
    }

    fn touch_terminal(&mut self, key: &K) {
        if self.max_terminal.is_some() {
            self.terminal_order.retain(|stored| stored != key);
            self.terminal_order.push_back(key.clone());
        }
    }
}

pub struct AnalysisRegistry<K, S, M = ()> {
    state: Mutex<RegistryState<K, S, M>>,
}

impl<K, S, M> AnalysisRegistry<K, S, M>
where
    K: Clone + Eq + Hash,
{
    pub fn new() -> Self {
        Self {
            state: Mutex::new(RegistryState::new(None)),
        }
    }

    pub fn with_max_terminal(max_terminal: usize) -> Self {
        Self {
            state: Mutex::new(RegistryState::new(Some(max_terminal))),
        }
    }

    fn lock(&self) -> MutexGuard<'_, RegistryState<K, S, M>> {
        self.state.lock().expect("analysis registry lock poisoned")
    }

    pub fn start(
        &self,
        key: K,
        status: S,
        meta: M,
    ) -> (RunId, CancelToken, Option<ActiveJob<S, M>>) {
        let result = {
            let mut state = self.lock();
            let replaced = state.remove_active_cancelled(&key);
            let (run_id, cancel) = state.insert_active(key, status, meta);
            (run_id, cancel, replaced)
        };
        crate::process::notify_change();
        result
    }

    pub fn insert_terminal(&self, key: K, status: S, meta: M) -> Option<ActiveJob<S, M>> {
        let replaced = {
            let mut state = self.lock();
            let replaced = state.remove_active_cancelled(&key);
            state.insert_terminal(key, RunId::next(), status, meta);
            replaced
        };
        crate::process::notify_change();
        replaced
    }

    pub fn try_start(&self, key: K, status: S, meta: M) -> Option<(RunId, CancelToken)> {
        let started = {
            let mut state = self.lock();
            if state.active.contains_key(&key) {
                return None;
            }
            state.insert_active(key, status, meta)
        };
        crate::process::notify_change();
        Some(started)
    }

    pub fn try_start_without_conflict(
        &self,
        key: K,
        status: S,
        meta: M,
        mut conflicts: impl FnMut(&K, &ActiveJob<S, M>) -> bool,
    ) -> Option<(RunId, CancelToken)> {
        let started = {
            let mut state = self.lock();
            if state.active.iter().any(|(k, job)| conflicts(k, job)) {
                return None;
            }
            state.insert_active(key, status, meta)
        };
        crate::process::notify_change();
        Some(started)
    }

    pub fn status(&self, key: &K) -> Option<S>
    where
        S: Clone,
    {
        self.status_where(key, |_| true)
    }

    pub fn status_where(&self, key: &K, mut matches: impl FnMut(&M) -> bool) -> Option<S>
    where
        S: Clone,
    {
        let mut state = self.lock();
        if let Some(job) = state.active.get(key)
            && matches(&job.meta)
        {
            return Some(job.status.clone());
        }
        let status = state
            .terminal
            .get(key)
            .filter(|entry| matches(&entry.meta))?
            .status
            .clone();
        state.touch_terminal(key);
        Some(status)
    }

    pub fn status_for_run(&self, run_id: RunId) -> Option<S>
    where
        S: Clone,
    {
        let mut state = self.lock();
        if let Some(job) = state.active.values().find(|job| job.run_id == run_id) {
            return Some(job.status.clone());
        }
        let (key, status) = state.terminal.iter().find_map(|(key, entry)| {
            (entry.run_id == run_id).then(|| (key.clone(), entry.status.clone()))
        })?;
        state.touch_terminal(&key);
        Some(status)
    }

    pub fn active_run<T>(
        &self,
        key: &K,
        map: impl FnOnce(&ActiveJob<S, M>) -> Option<T>,
    ) -> Option<T> {
        let state = self.lock();
        map(state.active.get(key)?)
    }

    pub fn any_active(&self, mut predicate: impl FnMut(&K, &ActiveJob<S, M>) -> bool) -> bool {
        self.lock()
            .active
            .iter()
            .any(|(key, job)| predicate(key, job))
    }

    pub fn any_terminal_key(&self, mut predicate: impl FnMut(&K) -> bool) -> bool {
        self.lock().terminal.keys().any(|key| predicate(key))
    }

    pub fn update_active<R>(
        &self,
        key: &K,
        run_id: RunId,
        update: impl FnOnce(&mut ActiveJob<S, M>) -> R,
    ) -> Option<R> {
        let result = {
            let mut state = self.lock();
            let job = state
                .active
                .get_mut(key)
                .filter(|job| job.run_id == run_id)?;
            update(job)
        };
        crate::process::notify_change();
        Some(result)
    }

    pub fn transition_active<T>(
        &self,
        key: &K,
        transition: impl FnOnce(&mut ActiveJob<S, M>) -> Option<(Transition<S>, T)>,
    ) -> Option<T> {
        let (changed, output) = {
            let mut state = self.lock();
            let (action, output) = {
                let job = state.active.get_mut(key)?;
                transition(job)?
            };
            let changed = !matches!(action, Transition::Unchanged);
            match action {
                Transition::Unchanged => {}
                Transition::Keep(status) => {
                    state
                        .active
                        .get_mut(key)
                        .expect("active analysis job disappeared")
                        .status = status;
                }
                Transition::Finish(status) => {
                    let job = state
                        .active
                        .remove(key)
                        .expect("active analysis job disappeared");
                    state.insert_terminal(key.clone(), job.run_id, status, job.meta);
                }
            }
            (changed, output)
        };
        if changed {
            crate::process::notify_change();
        }
        Some(output)
    }

    pub fn finish(
        &self,
        key: &K,
        run_id: RunId,
        terminal: impl FnOnce(ActiveJob<S, M>) -> Option<(S, M)>,
    ) -> bool {
        {
            let mut state = self.lock();
            if state
                .active
                .get(key)
                .is_none_or(|job| job.run_id != run_id)
            {
                return false;
            }
            let job = state
                .active
                .remove(key)
                .expect("checked active analysis job must exist");
            if let Some((status, meta)) = terminal(job) {
                state.insert_terminal(key.clone(), run_id, status, meta);
            }
        }
        crate::process::notify_change();
        true
    }

    pub fn cancel_run(
        &self,
        run_id: RunId,
        should_cancel: impl FnOnce(&ActiveJob<S, M>) -> bool,
        cancelled: impl FnOnce(ActiveJob<S, M>) -> Option<(S, M)>,
    ) -> bool {
        {
            let mut state = self.lock();
            let Some(key) = state
                .active
                .iter()
                .find_map(|(key, job)| (job.run_id == run_id).then(|| key.clone()))
            else {
                return false;
            };
            if !should_cancel(
                state
                    .active
                    .get(&key)
                    .expect("located active analysis job must exist"),
            ) {
                return false;
            }
            let job = state
                .remove_active_cancelled(&key)
                .expect("located active analysis job must exist");
            if let Some((status, meta)) = cancelled(job) {
                state.insert_terminal(key, run_id, status, meta);
            }
        }
        crate::process::notify_change();
        true
    }

    pub fn cancel_where<T>(
        &self,
        mut matches: impl FnMut(&K, &ActiveJob<S, M>) -> Option<T>,
    ) -> Vec<T> {
        let state = self.lock();
        let mut cancelled = Vec::new();
        for (key, job) in &state.active {
            if let Some(value) = matches(key, job) {
                job.cancel.cancel();
                cancelled.push(value);
            }
        }
        cancelled
    }

    pub fn remove_terminal(&self, key: &K) {
        self.lock().remove_terminal_entry(key);
    }

    pub fn remove_if<T>(
        &self,
        key: &K,
        mut predicate: impl FnMut(&M) -> bool,
        extract: impl FnOnce(M) -> T,
    ) -> Option<T> {
        let mut state = self.lock();
        if state
            .active
            .get(key)
            .is_some_and(|job| predicate(&job.meta))
        {
            let job = state
                .remove_active_cancelled(key)
                .expect("checked active analysis job must exist");
            return Some(extract(job.meta));
        }
        if state
            .terminal
            .get(key)
            .is_some_and(|entry| predicate(&entry.meta))
        {
            let entry = state
                .remove_terminal_entry(key)
                .expect("checked terminal analysis job must exist");
            return Some(extract(entry.meta));
        }
        None
    }

    pub fn clear<T>(&self, mut extract: impl FnMut(M) -> Option<T>) -> Vec<T> {
        let mut state = self.lock();
        let mut extracted = Vec::new();
        for (_, job) in state.active.drain() {
            job.cancel.cancel();
            if let Some(value) = extract(job.meta) {
                extracted.push(value);
            }
        }
        for (_, entry) in state.terminal.drain() {
            if let Some(value) = extract(entry.meta) {
                extracted.push(value);
            }
        }
        state.terminal_order.clear();
        extracted
    }
}
