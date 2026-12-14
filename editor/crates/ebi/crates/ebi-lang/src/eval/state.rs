//! Restorable execution prefixes. Payloads and timeline nodes are persistent/COW values.
use super::*;
use std::sync::Arc;

#[derive(Clone, Default)]
pub(super) struct CheckpointState {
    pub closures: imbl::OrdMap<String, Arc<FunctionGroup>>,
    pub anonymous_definitions: imbl::OrdMap<(String, usize, usize), Arc<ClosureDefinition>>,
    pub next_closure: u64,
    pub source_ids: imbl::OrdMap<String, Arc<str>>,
    pub reactive: reactive::Store,
    pub outputs: imbl::Vector<Arc<ebi_core::plan::Animation>>,
    pub entry_returned: bool,
    pub reflected: imbl::Vector<ReflectedInput>,
    pub assertions: imbl::Vector<Assertion>,
    pub checks: imbl::Vector<Verification>,
    pub used_overrides: imbl::OrdSet<String>,
    pub used_functions: imbl::OrdMap<String, (String, usize)>,
    pub input_versions: imbl::OrdMap<String, (Option<Value>, usize)>,
    pub used_resources: imbl::OrdMap<String, (String, usize)>,
    pub retained_bytes: usize,
    pub retained_items: usize,
    pub retained_frames: imbl::OrdSet<String>,
    pub retained_resources: ebi_core::value_budget::Budget,
    pub logical_operations: u64,
    pub logical_native_work: u64,
}
impl CheckpointState {
    pub fn new(limits: &Limits) -> Self {
        Self {
            retained_bytes: limits.data.max_bytes,
            retained_items: limits.data.max_values,
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub struct ExecutionState {
    scope: Env,
    cp: CheckpointState,
    pub animation: Animation,
    pub cursor: Fraction,
    pub element_sources: imbl::OrdMap<String, Arc<crate::ElementSource>>,
    pub statements: usize,
    declarations: imbl::OrdSet<String>,
    overhead: usize,
    payload: usize,
    age: u64,
}

impl ExecutionState {
    /// Snapshot value without executing code: dirty or unread signals have no cached value.
    pub fn binding(&self, name: &str) -> Option<&Value> {
        self.cp.reactive.cached_binding(
            self.scope.get(name)?,
            self.cursor,
            &self.animation.reactive,
        )
    }
}

#[derive(Default)]
pub(crate) struct Store {
    context: String,
    prefixes: Vec<[u8; 32]>,
    states: Vec<Option<Arc<ExecutionState>>>,
    active: BTreeSet<usize>,
    order: BTreeSet<(u64, usize)>,
    age: u64,
    declarations: imbl::OrdSet<String>,
    overhead: usize,
    fixed_bytes: usize,
    pub bytes: usize,
}
impl Store {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn get(&self, statement: usize) -> Option<Arc<ExecutionState>> {
        self.states.get(statement)?.clone()
    }
    pub fn len(&self) -> usize {
        self.active.len()
    }
    pub(super) fn begin(
        &mut self,
        runtime: &mut Runtime<'_, '_>,
        env: &mut Env,
        root: &Loaded,
    ) -> usize {
        use std::mem::size_of;
        let index_bytes = root
            .ast
            .statements
            .len()
            .saturating_add(1)
            .saturating_mul(size_of::<[u8; 32]>() + size_of::<Option<Arc<ExecutionState>>>());
        if runtime.limits.max_cache_entries == 0 || index_bytes > runtime.limits.max_cache_bytes {
            self.clear();
            return 0;
        }
        let other_modules: Vec<_> = runtime
            .loaded
            .iter()
            .filter(|m| m.id != root.id)
            .map(|m| {
                (
                    &m.id,
                    &m.imports,
                    &m.checked.schemas,
                    executable_statements(m).collect::<Vec<_>>(),
                )
            })
            .collect();
        let other_globals: Vec<_> = runtime
            .globals
            .iter()
            .filter(|(id, _)| *id != &root.id)
            .map(|(id, env)| {
                let cells: Vec<_> = env
                    .iter()
                    .filter_map(|(n, b)| match b {
                        Binding::Reactive(c) | Binding::Deferred(c) => Some((n, *c)),
                        _ => None,
                    })
                    .collect();
                (id, cells)
            })
            .collect();
        let context = digest_json(&(
            SEMANTICS_VERSION,
            (&root.id, root.checked.mode),
            &root.imports,
            &root.checked.schemas,
            other_modules,
            other_globals,
            &runtime.cp.used_resources,
            &runtime.cp.input_versions,
            (
                runtime.cp.reactive.next,
                runtime.cp.reactive.revision,
                runtime.cp.next_closure,
            ),
            runtime.limits,
            runtime.preparation,
            runtime.measure_only,
            runtime.animation.dpi,
            runtime.animation.width,
            runtime.animation.height,
            runtime.animation.rate,
        ))
        .expect("serializable state context");
        if self.context != context {
            self.clear();
            self.context = context;
        }
        self.declarations = env.keys().cloned().collect();
        let mut hash = digest_bytes(self.context.as_bytes());
        let prefixes: Vec<_> = executable_statements(root)
            .map(|stmt| {
                hash = digest_bytes(
                    &serde_json::to_vec(&(&hash, stmt)).expect("serializable statement"),
                );
                hash
            })
            .collect();
        let common = prefixes
            .iter()
            .zip(&self.prefixes)
            .position(|(a, b)| a != b)
            .unwrap_or(prefixes.len().min(self.prefixes.len()));
        self.prefixes = prefixes;
        // Changed suffixes are discarded, including states from failed attempts. Valid prefixes survive.
        self.evict_after(common);
        self.states.resize_with(self.prefixes.len() + 1, || None);
        self.fixed_bytes = self.prefixes.capacity() * size_of::<[u8; 32]>()
            + self.states.capacity() * size_of::<Option<Arc<ExecutionState>>>();
        if self.fixed_bytes > runtime.limits.max_cache_bytes {
            self.clear();
            return 0;
        }
        self.recount();
        self.evict_oldest(|s| s.bytes > runtime.limits.max_cache_bytes);
        // Rejected candidates must not add obsolete/missing files to the new execution's dependencies.
        let mut probes = Snapshot::empty(runtime.snapshot.provider);
        // A former non-tail statement can become the result after deleting later source.
        let restorable = if root.checked.result_expression.is_some() {
            common.min(self.prefixes.len().saturating_sub(1))
        } else {
            common
        };
        let mut candidate = self.active.range(..=restorable).next_back().copied();
        while let Some(index) = candidate {
            let saved = self.get(index).expect("active state checkpoint");
            let mut invalid_at: Option<usize> = None;
            let invalidate = |slot: &mut Option<usize>, first_use: usize| {
                *slot = Some(slot.map_or(first_use, |prev| prev.min(first_use)));
            };
            for (key, (version, first_use)) in &saved.cp.used_functions {
                if runtime
                    .functions
                    .get(key)
                    .or_else(|| saved.cp.closures.get(key))
                    .is_none_or(|function| &function.fingerprint != version)
                {
                    invalidate(&mut invalid_at, *first_use);
                }
            }
            for (key, (value, first_use)) in &saved.cp.input_versions {
                if runtime.overrides.get(key) != value.as_ref() {
                    invalidate(&mut invalid_at, *first_use);
                }
            }
            for (path, (version, first_use)) in &saved.cp.used_resources {
                if invalid_at.is_some_and(|cutoff| *first_use >= cutoff) {
                    continue;
                }
                let current = if runtime.snapshot.reads.contains_key(path) {
                    runtime.snapshot.fingerprint(path)
                } else {
                    let _ = probes.read(path);
                    probes.fingerprint(path)
                };
                if current != *version {
                    invalidate(&mut invalid_at, *first_use);
                }
            }
            if let Some(first_use) = invalid_at {
                candidate = self
                    .active
                    .range(..=first_use)
                    .next_back()
                    .copied()
                    .filter(|&next| next < index);
                continue;
            }
            for (path, (version, _)) in &saved.cp.used_resources {
                if !runtime.snapshot.reads.contains_key(path) {
                    runtime
                        .snapshot
                        .reads
                        .insert(path.clone(), probes.reads[path].clone());
                    runtime
                        .snapshot
                        .hashes
                        .insert(path.clone(), version.clone());
                }
            }
            let declarations = env.clone();
            *env = saved.scope.clone();
            for name in &saved.declarations {
                env.remove(name);
            }
            env.extend(declarations);
            runtime.cp = saved.cp.clone();
            runtime.animation = saved.animation.clone();
            runtime.cursor = saved.cursor;
            runtime.element_sources = saved.element_sources.clone();
            runtime.completed_statements += index as u64;
            runtime.statistics.restored_statements = index as u64;
            runtime.statistics.restored_until = saved.cursor;
            runtime.progress.emit(
                Phase::Restoring,
                Some(index as u64),
                Some(runtime.total_statements),
                Some(&root.id),
            );
            runtime.globals.insert(root.id.clone(), env.clone());
            self.evict_after(index);
            return index;
        }
        self.clear_states();
        0
    }
    pub(super) fn save(&mut self, runtime: &Runtime<'_, '_>, env: &Env, statements: usize) {
        if self.states.is_empty() {
            return;
        }
        use std::mem::size_of;
        let payload = runtime.limits.data.max_bytes - runtime.cp.retained_bytes;
        // Charge an upper estimate of each root's metadata, plus shared retained payload once.
        let code_view_bytes: usize = runtime
            .animation
            .code_views
            .iter()
            .map(|(id, state)| {
                id.len()
                    + size_of::<String>()
                    + size_of::<Arc<ebi_core::code::view::State>>()
                    + state.metadata_bytes()
            })
            .sum();
        let overhead = size_of::<ExecutionState>()
            + runtime.cp.reactive.overhead()
            + runtime.cp.outputs.len() * size_of::<Arc<ebi_core::plan::Animation>>()
            + runtime.animation.reactive.metadata_bytes()
            + env.len() * (size_of::<Value>() + size_of::<String>() * 2)
            + runtime.animation.element_count() * (size_of::<String>() + size_of::<Vec<usize>>())
            + runtime.animation.layers.len() * size_of::<Layer>()
            + code_view_bytes
            + runtime.element_sources.len()
                * (size_of::<String>() + size_of::<Arc<crate::ElementSource>>())
            + runtime.cp.used_functions.len() * 128
            + runtime.cp.assertions.len()
                * (size_of::<Assertion>() + size_of::<ebi_core::verify::Predicate>())
            + runtime.cp.checks.len() * size_of::<Verification>()
            + runtime.cp.reflected.len() * size_of::<ReflectedInput>();
        let limit = runtime.limits.max_cache_bytes;
        if runtime.limits.max_cache_entries == 0
            || payload
                .saturating_add(overhead)
                .saturating_add(self.fixed_bytes)
                > limit
        {
            return;
        }
        if self.active.contains(&statements) {
            self.remove(statements);
        }
        self.evict_oldest(|s| {
            s.active.len() >= runtime.limits.max_cache_entries
                || payload
                    .saturating_add(s.overhead)
                    .saturating_add(overhead)
                    .saturating_add(s.fixed_bytes)
                    > limit
        });
        self.age = self.age.saturating_add(1);
        let saved = Arc::new(ExecutionState {
            scope: env.clone(),
            cp: runtime.cp.clone(),
            animation: runtime.animation.clone(),
            cursor: runtime.cursor,
            element_sources: runtime.element_sources.clone(),
            statements,
            declarations: self.declarations.clone(),
            overhead,
            payload,
            age: self.age,
        });
        self.overhead += overhead;
        self.bytes = self.fixed_bytes + payload + self.overhead;
        self.states[statements] = Some(saved);
        self.active.insert(statements);
        self.order.insert((self.age, statements));
    }
    fn evict_after(&mut self, cutoff: usize) {
        let stale: Vec<_> = self.active.range((cutoff + 1)..).copied().collect();
        for index in stale {
            self.remove(index);
        }
    }
    fn evict_oldest(&mut self, mut too_large: impl FnMut(&Self) -> bool) {
        while too_large(self) {
            let Some((_, oldest)) = self.order.pop_first() else {
                break;
            };
            self.remove(oldest);
        }
    }
    fn remove(&mut self, index: usize) {
        if let Some(saved) = self.states.get_mut(index).and_then(Option::take) {
            self.overhead -= saved.overhead;
            self.order.remove(&(saved.age, index));
        }
        self.active.remove(&index);
        self.recount();
    }
    fn recount(&mut self) {
        self.bytes = self.fixed_bytes
            + self
                .active
                .last()
                .and_then(|&index| self.get(index))
                .map_or(0, |saved| saved.payload)
            + self.overhead;
    }
    fn clear_states(&mut self) {
        self.states.fill(None);
        self.active.clear();
        self.order.clear();
        self.overhead = 0;
        self.bytes = self.fixed_bytes;
    }
}

pub(super) fn executable(statement: &Statement) -> bool {
    !matches!(
        statement.kind,
        StatementKind::Function { .. }
            | StatementKind::Alias { .. }
            | StatementKind::Enum { .. }
            | StatementKind::Import { .. }
    )
}

#[cfg(test)]
mod tests {
    use crate::{Engine, MemorySources};
    use std::collections::BTreeMap;
    #[test]
    fn disabled_or_tiny_cache_retains_no_prefix_or_slot_allocations() {
        let mut files = MemorySources::default();
        files.insert("main.ebi", "wait(1s)\n".repeat(100));
        for (bytes, entries) in [(0, 8192), (128, 8192), (64 * 1024 * 1024, 0)] {
            let mut engine = Engine::default();
            engine.limits.max_cache_bytes = bytes;
            engine.limits.max_cache_entries = entries;
            let prepared = engine
                .prepare("main.ebi", &files, &BTreeMap::new())
                .unwrap();
            assert_eq!(prepared.statistics.checkpoint_bytes, 0);
            assert_eq!(engine.states.prefixes.capacity(), 0);
            assert_eq!(engine.states.states.capacity(), 0);
        }
    }
}
