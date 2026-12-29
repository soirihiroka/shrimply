//! Ebi: a bounded, typed animation scripting language, independent of any editor.
#![recursion_limit = "256"]

mod analysis;
pub(crate) mod animation_plan;
mod animations;
pub mod ast;
mod cache;
mod charts;
mod checker;
mod code_view;
mod collections;
pub mod dataframe;
pub mod documentation;
pub mod editing;
mod eval;
pub mod expression;
#[cfg(all(test, feature = "native-text"))]
mod font_tests;
pub mod formatter;
mod latex;
mod lint;
mod list_functions;
mod lists;
mod math {
    pub(crate) mod random;
}
mod media;
mod native;
mod native_types;
pub mod parser;
pub mod prelude;
pub mod progress;
pub mod reflection;
mod scrolling;
pub mod source;
mod spatial;
mod textures;
mod timing;
mod type_algebra;
pub mod utilities;
pub mod watch;

pub use animation_plan::presentation::{PageStop, Presentation};
pub use checker::{Checked as CheckedModule, NativeMethod};
pub use ebi_core as core;
use ebi_core::{Animation, Diagnostic, ReflectedInput, Span, Type, Value, digest_json};
pub use eval::state::ExecutionState;
pub use lint::{AnalyzedModule, LintDiagnostic, LintReport, LintSeverity};
use serde::Serialize;
#[cfg(not(target_arch = "wasm32"))]
pub use source::FileSources;
use source::Snapshot;
pub use source::{ElementSource, SourceLocation};
pub use source::{MemorySources, SOURCE_EXTENSION, Sources, TextSources, is_source_extension};
use std::{collections::BTreeMap, sync::Arc};
pub use watch::{Reload, Session};
use web_time::Instant;

const MISSING_ENTRY_OUTPUT: &str =
    "place an element or animation in the entry script, or return an animation";

pub(crate) fn elapsed_micros(started: Instant) -> u64 {
    started.elapsed().as_micros().try_into().unwrap_or(u64::MAX)
}

fn diag(code: &str, message: impl Into<String>, source: &str) -> Diagnostic {
    Diagnostic::new(code, message, source, Span::default())
}

#[derive(Clone, Copy)]
pub(crate) enum Overrides<'a> {
    Typed(&'a BTreeMap<String, Value>),
    Json(&'a BTreeMap<String, serde_json::Value>),
}

fn layout_diagnostic(
    error: ebi_core::plan::LayoutError,
    plan: &ebi_core::plan::Animation,
    source: &str,
) -> Diagnostic {
    use ebi_core::plan::LayoutError;
    let code = match &error {
        LayoutError::MissingParent => "S138",
        LayoutError::CyclicParent => "S139",
        LayoutError::Invalid(_) | LayoutError::InvalidAt { .. } => "S304",
    };
    let location = if let LayoutError::InvalidAt { location, .. } = &error {
        Some(location)
    } else {
        plan.origin.as_ref().map(|origin| &origin.location)
    };
    let (source, span) = location.map_or((source, Span::default()), |location| {
        (location.source.as_ref(), location.span)
    });
    Diagnostic::new(code, error.to_string(), source, span)
}

#[derive(Clone, Debug, Serialize)]
pub struct Limits {
    pub max_source_bytes: usize,
    pub max_parse_steps: usize,
    pub max_modules: usize,
    pub max_type_bytes: usize,
    pub max_time_map_bytes: usize,
    pub max_operations: u64,
    /// Cumulative native algorithm work, independent of interpreted DSL operations.
    pub max_native_work: u64,
    pub max_iterations: usize,
    pub max_elements: usize,
    pub max_call_depth: usize,
    pub max_cache_entries: usize,
    pub max_cache_bytes: usize,
    pub warn_operations: u64,
    pub warn_prepare_micros: u64,
    pub data: ebi_data::Limits,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_source_bytes: 1024 * 1024,
            max_parse_steps: 200_000,
            max_modules: 128,
            max_type_bytes: 8 * 1024 * 1024,
            max_time_map_bytes: 16 * 1024 * 1024,
            max_operations: 1_000_000,
            max_native_work: ebi_core::math::texture::MAX_WORK as u64,
            max_iterations: 100_000,
            max_elements: 10_000,
            max_call_depth: 64,
            max_cache_entries: 8192,
            max_cache_bytes: 64 * 1024 * 1024,
            warn_operations: 10_000,
            warn_prepare_micros: 50_000,
            data: ebi_data::Limits::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Statistics {
    pub deferred_values: u64,
    pub forced_values: u64,
    pub parsed_modules: u64,
    pub reused_modules: u64,
    pub checked_modules: u64,
    pub reused_checks: u64,
    pub parse_micros: u64,
    pub check_micros: u64,
    pub compiler_cache_micros: u64,
    pub evaluated_expressions: u64,
    pub reused_expressions: u64,
    pub signal_evaluations: u64,
    pub signal_cache_hits: u64,
    pub signal_invalidations: u64,
    pub mutable_writes: u64,
    pub unchanged_writes: u64,
    pub decoded_assets: u64,
    pub reused_assets: u64,
    pub operations: u64,
    /// Executed interpreter/validation work, excluding native algorithm loops.
    pub interpreted_operations: u64,
    /// Executed native work units, also included in operations for profiling.
    pub native_work: u64,
    pub restored_statements: u64,
    pub restored_until: ebi_core::Fraction,
    pub checkpoint_count: usize,
    pub checkpoint_bytes: usize,
    pub prepare_micros: u64,
    pub executed_queries: u64,
    pub reused_queries: u64,
    pub reused_databases: u64,
    pub sql_instructions: u64,
    pub query_micros: u64,
    /// Time spent constructing eligible expression and function cache keys.
    pub cache_key_micros: u64,
    pub native_micros: u64,
    /// Time spent validating values that need more than a fixed-size budget charge.
    pub value_validation_micros: u64,
}
#[derive(Clone, Debug, Serialize)]
pub struct PerformanceWarning {
    pub code: String,
    pub message: String,
    pub source: String,
    pub span: Span,
    pub operations: u64,
}

#[derive(Clone, Debug)]
pub struct Prepared {
    /// Normalized animation entry path relative to its source root.
    pub source: String,
    pub animation: Animation,
    pub plan: Arc<ebi_core::plan::Animation>,
    pub temporal_layout: Arc<[ebi_core::plan::Receipt]>,
    plan_base: Arc<Animation>,
    plan_limits: Arc<Limits>,
    plan_fingerprint: String,
    pub time_map: ebi_core::TimeMap,
    /// Constructor provenance is editor metadata, independent of visual cache identity.
    pub element_sources: imbl::OrdMap<String, Arc<ElementSource>>,
    /// Immutable source bytes from this preparation, including imported modules.
    pub source_texts: BTreeMap<String, Arc<Vec<u8>>>,
    pub ports: Arc<reflection::Ports>,
    signal_inputs: BTreeMap<String, ebi_core::reactive::CellId>,
    output_nodes: BTreeMap<String, ebi_core::reactive::NodeId>,
    pub bindings: imbl::OrdMap<String, Value>,
    /// Value of the final expression or explicit return in entry result mode.
    pub result: Value,
    /// Values intentionally left unevaluated by demand preparation.
    pub deferred_bindings: Vec<DeferredBinding>,
    pub reflected: imbl::Vector<ReflectedInput>,
    pub types: BTreeMap<String, Type>,
    pub symbols: BTreeMap<String, Type>,
    pub checks: imbl::Vector<ebi_core::verify::Verification>,
    pub contracts: imbl::Vector<ebi_core::verify::Contract>,
    pub dependencies: BTreeMap<String, String>,
    pub fingerprint: String,
    pub statistics: Statistics,
    pub performance: Vec<PerformanceWarning>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeferredBinding {
    pub name: String,
    pub ty: Type,
    pub source: String,
    pub span: Span,
}

/// Full preparation validates every published binding. Demand preparation
/// evaluates only values needed to construct and verify the animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Preparation {
    #[default]
    Full,
    Demand,
}

impl Prepared {
    pub fn sample_outputs(
        &self,
        time: ebi_core::Fraction,
        inputs: &BTreeMap<String, Value>,
    ) -> Result<expression::Bindings, String> {
        let graph = self
            .animation
            .reactive
            .with_inputs(&self.signal_cells(inputs)?)?;
        let mut sampler = graph.sampler(time)?;
        self.output_nodes
            .iter()
            .map(|(name, node)| Ok((name.clone(), sampler.value(*node)?)))
            .collect()
    }

    pub fn signal_cells(
        &self,
        inputs: &BTreeMap<String, Value>,
    ) -> Result<ebi_core::reactive::CellInputs, String> {
        inputs
            .iter()
            .map(|(key, value)| {
                let id = self
                    .signal_inputs
                    .get(key)
                    .ok_or_else(|| format!("'{key}' is no longer a reflected signal"))?;
                Ok((*id, value.clone()))
            })
            .collect()
    }

    /// Verify that metadata still describes the current source/import/data bytes.
    /// This performs I/O; hosts should call it from their background API worker.
    pub fn validate_dependencies(&self, sources: &dyn Sources) -> Result<(), Diagnostic> {
        self.validate_dependencies_with(sources, |_, _, _| {})
    }
    fn validate_dependencies_with(
        &self,
        sources: &dyn Sources,
        mut observed: impl FnMut(u64, u64, &str),
    ) -> Result<(), Diagnostic> {
        let total = self.dependencies.len() as u64;
        for (index, (path, expected)) in self.dependencies.iter().enumerate() {
            let current =
                source::resource_snapshot(sources, path).map(|(_, fingerprint)| fingerprint);
            let path = source::dependency_path(path);
            let current = current.map_err(|error| {
                diag(
                    "S203",
                    format!("dependency '{path}' changed or disappeared: {error}; refresh the source before using this revision"),
                    &self.source,
                )
            })?;
            if &current != expected {
                return Err(diag(
                    "S203",
                    format!(
                        "dependency '{path}' changed; the prepared revision is stale. Refresh once the edit is complete."
                    ),
                    &self.source,
                ));
            }
            observed(index as u64 + 1, total, path);
        }
        Ok(())
    }
    pub fn natural_extent(&self) -> ebi_core::plan::Extent {
        self.temporal_layout
            .first()
            .expect("prepared root has a temporal receipt")
            .natural_extent()
    }
    pub fn natural_duration(&self) -> Option<ebi_core::Fraction> {
        natural_duration(&self.temporal_layout)
    }
    /// Infinite and parent-sized sources keep their own clock while the host crops a window.
    pub fn source_extent(&self) -> Option<ebi_core::Fraction> {
        self.natural_duration().map(|_| self.animation.duration)
    }
    /// Reuse the immutable built plan; no source read, parsing or language evaluation.
    pub fn relayout(
        &self,
        viewport: &ebi_core::Viewport,
        available: Option<ebi_core::Fraction>,
    ) -> Result<Self, Diagnostic> {
        viewport
            .validate()
            .map_err(|message| diag("S304", message, &self.source))?;
        let mut base = self.plan_base.as_ref().clone();
        base.width = viewport.width;
        base.height = viewport.height;
        base.dpi = viewport.dpi;
        base.rate = viewport.rate;
        let lowered = animation_plan::lower(&self.plan, &base, available, &self.plan_limits)
            .map_err(|error| layout_diagnostic(error, &self.plan, &self.source))?;
        let time_map = layout_time_map(
            &lowered.layout,
            &lowered.animation,
            &self.reflected,
            self.plan_limits.max_time_map_bytes,
            true,
        )
        .map_err(|message| diag("S303", message, &self.source))?;
        self.validate_contracts(&lowered.animation)?;
        let mut result = self.clone();
        result.animation = lowered.animation;
        result.plan_base = Arc::new(base);
        result.temporal_layout = lowered.layout;
        result.time_map = time_map;
        result.fingerprint = digest_json(&(&self.plan_fingerprint, viewport, available))
            .expect("layout inputs serialize");
        result.statistics = Statistics::default();
        Ok(result)
    }
    /// Reflow into an external viewport and revalidate required visual contracts.
    pub fn animation_for_viewport(&self, width: u32, height: u32) -> Result<Animation, Diagnostic> {
        if width == 0 || height == 0 {
            return Err(diag("S350", "viewport dimensions must be positive", ""));
        }
        let mut animation = self.animation.clone();
        animation.width = width;
        animation.height = height;
        self.validate_contracts(&animation)?;
        Ok(animation)
    }
    fn validate_contracts(&self, animation: &Animation) -> Result<(), Diagnostic> {
        for contract in &self.contracts {
            if !contract.required {
                continue;
            }
            validate_contract(animation, contract)?;
        }
        Ok(())
    }
}

fn validate_contract(
    animation: &Animation,
    contract: &ebi_core::verify::Contract,
) -> Result<ebi_core::verify::Verification, Diagnostic> {
    use ebi_core::verify;
    let verification = verify::evaluate_with(
        animation,
        &contract.predicate,
        contract.time,
        ebi_data::resolve_pending,
    );
    if contract.required && verification.evidence != verify::Evidence::Proved {
        return Err(Diagnostic::new(
            "S350",
            format!(
                "visual assertion {:?} for {} × {} viewport: {}{}",
                verification.evidence,
                animation.width,
                animation.height,
                verification.message,
                contract
                    .message
                    .as_ref()
                    .map(|message| format!(". {message}"))
                    .unwrap_or_default()
            ),
            &contract.module,
            contract.span,
        ));
    }
    Ok(verification)
}

fn natural_duration(layout: &[ebi_core::plan::Receipt]) -> Option<ebi_core::Fraction> {
    let root = layout
        .first()
        .expect("prepared root has a temporal receipt");
    match root.natural_extent() {
        ebi_core::plan::Extent::Finite(duration)
            if root.requested != ebi_core::plan::TimeDimension::MatchParent =>
        {
            Some(duration)
        }
        _ => None,
    }
}

fn layout_time_map(
    layout: &[ebi_core::plan::Receipt],
    animation: &Animation,
    reflected: &imbl::Vector<ReflectedInput>,
    budget: usize,
    frames: bool,
) -> Result<ebi_core::TimeMap, String> {
    let mut map = ebi_core::TimeMap::default();
    let source_end = natural_duration(layout).map(|_| animation.duration);
    // Both streams follow the entry sequence. Cues are never nested or repeated.
    let mut inputs = reflected
        .iter()
        .filter(|input| input.name == "wait_until")
        .peekable();
    let mut cues = Vec::new();
    for (index, receipt) in layout.iter().enumerate() {
        let Some(origin) = &receipt.origin else {
            continue;
        };
        if let Some(input) = inputs.next_if(|input| {
            input.span == origin.location.span && input.source == origin.location.source.as_ref()
        }) {
            cues.push(ebi_core::Cue {
                label: input.label.clone(),
                key: input.key.clone(),
                at: input.value.number()?.value,
                earliest: receipt.start,
            });
        }
        let (start, end) = if receipt.clip.is_none()
            && (receipt.resolved == ebi_core::plan::Extent::Infinite
                || index == 0 && source_end.is_none())
        {
            (receipt.start, None)
        } else {
            let Some((start, end)) = receipt.active_interval(animation.duration)? else {
                continue;
            };
            (start, Some(end))
        };
        map.push(
            ebi_core::TimeMapEntry {
                source: origin.location.source.to_string(),
                span: origin.location.span,
                start,
                end,
                statement: origin.checkpoint,
                call_path: Default::default(),
                clock: receipt.clock.clone(),
            },
            budget,
        )?;
    }
    map.index_with_cues(frames.then_some(animation.rate), source_end, budget, cues)?;
    Ok(map)
}

#[derive(Clone, Debug, Serialize)]
pub struct DurationReport {
    pub has_audio: bool,
    pub has_layers: bool,
    pub duration: ebi_core::Fraction,
    pub indefinite: bool,
    pub event_index: std::sync::Arc<ebi_core::EventIndex>,
    pub temporal_layout: Arc<[ebi_core::plan::Receipt]>,
    pub frames: u64,
    pub viewport: ebi_core::Viewport,
    pub dependencies: BTreeMap<String, String>,
    pub statistics: Statistics,
    pub performance: Vec<PerformanceWarning>,
}
impl DurationReport {
    pub fn natural_duration(&self) -> Option<ebi_core::Fraction> {
        natural_duration(&self.temporal_layout)
    }

    pub fn from_prepared(prepared: Prepared) -> Result<Self, Diagnostic> {
        let animation = prepared.animation;
        let frames = ebi_core::math::frame_count(animation.duration, animation.rate)
            .map_err(|e| diag("S304", e, ""))?;
        Ok(Self {
            has_audio: !animation.audio.is_empty(),
            has_layers: !animation.layers.is_empty(),
            duration: animation.duration,
            indefinite: animation.indefinite,
            event_index: prepared.time_map.event_index(),
            temporal_layout: prepared.temporal_layout,
            frames,
            viewport: ebi_core::Viewport {
                width: animation.width,
                height: animation.height,
                rate: animation.rate,
                dpi: animation.dpi,
            },
            dependencies: prepared.dependencies,
            statistics: prepared.statistics,
            performance: prepared.performance,
        })
    }
}

#[derive(Default)]
pub struct Engine {
    pub limits: Limits,
    pub preparation: Preparation,
    /// External temporal viewport; None measures the returned root intrinsically.
    pub available_duration: Option<ebi_core::Fraction>,
    pub viewport: ebi_core::Viewport,
    mode: checker::ModuleMode,
    parsed: ebi_core::cache::Cache<String, ast::Module>,
    checked: ebi_core::cache::Cache<String, cache::checked::Module>,
    values: cache::ValueCache,
    assets: cache::ValueCache,
    databases: ebi_data::sqlite::Databases,
    pub(crate) attempted: BTreeMap<String, String>,
    progress_observer: Option<progress::Observer>,
    states: eval::state::Store,
    font_environment: Option<ebi_data::font::FontEpoch>,
}

#[derive(Clone)]
pub(crate) struct Loaded {
    pub id: String,
    pub ast: Arc<ast::Module>,
    pub imports: BTreeMap<String, String>,
    pub checked: Arc<checker::Checked>,
    pub interface_key: String,
}

impl Engine {
    pub fn new(viewport: ebi_core::Viewport) -> Self {
        Self {
            viewport,
            ..Self::default()
        }
    }
    /// Playback evaluates only bindings needed by the clip. Validation keeps Full.
    pub fn configure_clip(
        &mut self,
        viewport: ebi_core::Viewport,
        duration: Option<ebi_core::Fraction>,
    ) {
        self.preparation = Preparation::Demand;
        self.viewport = viewport;
        self.available_duration = duration;
    }

    /// Allow the entry module to return an inspectable value.
    pub fn with_result(mut self) -> Self {
        self.mode = checker::ModuleMode::Result;
        self
    }
    /// Accept standalone expressions in the retained prefix of an interactive session.
    pub fn with_repl(mut self) -> Self {
        self.mode = checker::ModuleMode::Repl;
        self
    }
    pub fn set_progress_observer(&mut self, observer: Option<progress::Observer>) {
        self.progress_observer = observer;
    }
    fn with_progress<T>(
        &mut self,
        entry: &str,
        prepare: impl FnOnce(&mut Self, &progress::Reporter) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let entries = self
            .limits
            .max_cache_entries
            .min(self.limits.max_modules.saturating_mul(2));
        self.parsed.configure(self.limits.max_cache_bytes, entries);
        self.checked.configure(self.limits.max_cache_bytes, entries);
        let reporter = progress::Reporter::new(self.progress_observer.clone(), entry);
        let result = prepare(self, &reporter);
        reporter.finish(result.as_ref().err());
        result
    }
    /// O(1) access to a retained immutable execution root. Cloning it preserves shared storage.
    pub fn execution_state(&self, boundary: usize) -> Option<Arc<ExecutionState>> {
        self.states.get(boundary)
    }
    pub fn clear_cache(&mut self) {
        self.parsed.clear();
        self.checked.clear();
        self.invalidate_evaluation();
        self.assets.clear();
        self.databases.clear();
        self.font_environment = None;
    }
    fn invalidate_evaluation(&mut self) {
        self.values.clear();
        self.states.clear();
    }
    pub(crate) fn prepare_with(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: Overrides<'_>,
        measure_only: bool,
    ) -> Result<Prepared, Diagnostic> {
        let result = self.with_progress(entry, |engine, reporter| {
            engine.prepare_inputs(entry, sources, overrides, measure_only, reporter)
        });
        // A fallback (for example a system font) can yield a successful result
        // before the requested input arrives. Never resume from that checkpoint.
        #[cfg(not(target_arch = "wasm32"))]
        if shrimply_dependency_queue::pending() {
            self.invalidate_evaluation();
        }
        result
    }
    pub(crate) fn duration_with(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: Overrides<'_>,
    ) -> Result<DurationReport, Diagnostic> {
        self.prepare_with(entry, sources, overrides, true)
            .and_then(DurationReport::from_prepared)
    }
    pub fn prepare(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: &BTreeMap<String, Value>,
    ) -> Result<Prepared, Diagnostic> {
        self.prepare_with(entry, sources, Overrides::Typed(overrides), false)
    }
    pub fn prepare_json(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: &BTreeMap<String, serde_json::Value>,
    ) -> Result<Prepared, Diagnostic> {
        self.prepare_with(entry, sources, Overrides::Json(overrides), false)
    }
    /// Build the pure plan and resolve its temporal layout without lowering or rendering it.
    pub fn duration_json(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: &BTreeMap<String, serde_json::Value>,
    ) -> Result<DurationReport, Diagnostic> {
        self.duration_with(entry, sources, Overrides::Json(overrides))
    }
    pub fn duration(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: &BTreeMap<String, Value>,
    ) -> Result<DurationReport, Diagnostic> {
        self.duration_with(entry, sources, Overrides::Typed(overrides))
    }
    fn prepare_inputs(
        &mut self,
        entry: &str,
        sources: &dyn Sources,
        overrides: Overrides<'_>,
        measure_only: bool,
        reporter: &progress::Reporter,
    ) -> Result<Prepared, Diagnostic> {
        let started = reporter.started;
        let observed_sources = progress::ObservedSources {
            provider: sources,
            reporter,
        };
        let sources = &observed_sources;
        self.values
            .configure(self.limits.max_cache_bytes, self.limits.max_cache_entries);
        self.assets
            .configure(self.limits.max_cache_bytes, self.limits.max_cache_entries);
        self.databases
            .configure(self.limits.max_cache_bytes, self.limits.max_cache_entries);
        let mut snapshot = Snapshot::empty(sources);
        let mut statistics = Statistics::default();
        self.viewport
            .validate()
            .map_err(|e| diag("S300", e, entry))?;
        let mut loaded = vec![];
        let type_budget = std::cell::Cell::new(self.limits.max_type_bytes);
        let result = (|| {
            let entry = source::resolve("", entry).map_err(|e| diag("S201", e, entry))?;
            self.load(
                &entry,
                &mut snapshot,
                &mut loaded,
                &mut vec![],
                (&mut statistics, &type_budget, reporter),
            )?;
            if !self.mode.captures_result()
                && loaded
                    .last()
                    .is_none_or(|module| module.checked.output_type.is_none())
            {
                return Err(Diagnostic::new(
                    "S134",
                    MISSING_ENTRY_OUTPUT,
                    &entry,
                    loaded
                        .last()
                        .and_then(|module| module.ast.statements.last())
                        .map_or(Span::default(), |statement| statement.span),
                ));
            }
            let family_fonts = !measure_only
                && loaded.iter().any(|module| {
                    module.ast.statements.iter().any(|statement| {
                        let mut uses_family = false;
                        statement.visit_all_expressions(&mut |expression| {
                            if let ast::ExprKind::Call { callee, args, .. } = &expression.kind
                                && crate::timing::builtin_call(
                                    callee,
                                    module.checked.call_arguments(expression.span, args),
                                    &module.checked.native_methods,
                                )
                                .is_some_and(|call| call.builtin.uses_font_environment())
                            {
                                uses_family = true;
                            }
                        });
                        uses_family
                    })
                });
            if family_fonts {
                let epoch = ebi_data::font::system_font_epoch();
                if epoch.is_none()
                    || self.font_environment.is_some() && self.font_environment != epoch
                {
                    self.invalidate_evaluation();
                }
                self.font_environment = epoch;
            }
            reporter.emit(
                progress::Phase::Checking,
                Some(loaded.len() as u64),
                Some(loaded.len() as u64),
                Some(&entry),
            );
            let ports = reflection::Ports::compile(&loaded)?;
            let inputs = &ports.inputs;
            let converted = match overrides {
                Overrides::Json(json) => inputs.normalize(json, |ty, value| {
                    ebi_data::validate(value, ty, self.limits.data)
                })?,
                Overrides::Typed(overrides) => inputs.normalize(overrides, |ty, value| {
                    ebi_core::validate_value(ty, value)?;
                    Ok(value.clone())
                })?,
            };
            let mut prepared = eval::evaluate(
                &loaded,
                &mut snapshot,
                (ports, &converted),
                if measure_only {
                    Preparation::Demand
                } else {
                    self.preparation
                },
                (
                    &self.limits,
                    &self.viewport,
                    self.available_duration,
                    measure_only,
                    reporter,
                ),
                (
                    &mut self.values,
                    &mut self.assets,
                    &mut self.states,
                    &mut self.databases,
                ),
                &mut statistics,
            )?;
            if family_fonts {
                let after = ebi_data::font::system_font_epoch();
                // Lazy native face loading may change the map serial during
                // shaping. Preserve the starting registry revision so an app
                // font activated mid-prepare forces the next reload to rebuild.
                self.font_environment = after.map(|after| ebi_data::font::FontEpoch {
                    revision: self
                        .font_environment
                        .map_or(after.revision, |before| before.revision),
                    ..after
                });
                prepared.fingerprint = digest_json(&(&prepared.fingerprint, self.font_environment))
                    .expect("native font environment serializes");
            }
            prepared.plan_fingerprint = prepared.fingerprint.clone();
            prepared.dependencies = snapshot.fingerprints();
            prepared.statistics = statistics.clone();
            Ok(prepared)
        })();
        self.attempted = snapshot.fingerprints();
        let mut prepared = result?;
        let total = prepared.dependencies.len() as u64;
        reporter.emit(
            progress::Phase::Finalizing,
            Some(0),
            Some(total),
            Some(entry),
        );
        prepared.validate_dependencies_with(sources, |completed, total, path| {
            reporter.emit(
                progress::Phase::Finalizing,
                Some(completed),
                Some(total),
                Some(path),
            );
        })?;
        prepared.statistics.prepare_micros = elapsed_micros(started);
        if prepared.statistics.prepare_micros > self.limits.warn_prepare_micros {
            prepared.performance.push(PerformanceWarning{code:"P002".into(),message:format!("preparation took {}us (budget {}us); {} expressions evaluated, {} expression cache hits, {} assets decoded; {} statements restored. Inspect the reported source hotspots and cache-key/native/query timings.",prepared.statistics.prepare_micros,self.limits.warn_prepare_micros,prepared.statistics.evaluated_expressions,prepared.statistics.reused_expressions,prepared.statistics.decoded_assets,prepared.statistics.restored_statements),source:entry.into(),span:Span::default(),operations:prepared.statistics.operations});
        }
        Ok(prepared)
    }
    fn load(
        &mut self,
        id: &str,
        snapshot: &mut Snapshot<'_>,
        loaded: &mut Vec<Loaded>,
        active: &mut Vec<String>,
        (statistics, type_budget, reporter): (
            &mut Statistics,
            &std::cell::Cell<usize>,
            &progress::Reporter,
        ),
    ) -> Result<(), Diagnostic> {
        if loaded.iter().any(|v| v.id == id) {
            return Ok(());
        }
        if loaded.len() + active.len() >= self.limits.max_modules {
            return Err(diag("S202", "module count limit exceeded", id));
        }
        reporter.emit(
            progress::Phase::Sources,
            Some(statistics.parsed_modules + statistics.reused_modules),
            None,
            Some(id),
        );
        let bytes = snapshot.read(id).map_err(|e| diag("S201", e, id))?;
        if bytes.len() > self.limits.max_source_bytes {
            return Err(diag("S201", "source byte limit exceeded", id));
        }
        let hash = digest_json(&(snapshot.fingerprint(id), self.limits.max_parse_steps))
            .map_err(|e| diag("S201", e, id))?;
        let module = if let Some(module) = self.parsed.get(&hash) {
            statistics.reused_modules += 1;
            module.clone()
        } else {
            let text = std::str::from_utf8(&bytes).map_err(|e| diag("S201", e.to_string(), id))?;
            let started = Instant::now();
            let module = Arc::new(parser::parse(id, text, self.limits.max_parse_steps)?);
            statistics.parse_micros = statistics
                .parse_micros
                .saturating_add(elapsed_micros(started));
            if self.limits.max_cache_entries > 0
                && let Some(retained) = cache::parsed::retained_bytes(
                    &module,
                    bytes.len(),
                    hash.len(),
                    self.limits.max_cache_bytes,
                )
            {
                self.parsed.insert(hash.clone(), module.clone(), retained);
            }
            statistics.parsed_modules += 1;
            module
        };
        reporter.emit(
            progress::Phase::Sources,
            Some(statistics.parsed_modules + statistics.reused_modules),
            None,
            Some(id),
        );
        active.push(id.into());
        let mut imports = BTreeMap::new();
        let mut checks = BTreeMap::new();
        let mut import_keys = BTreeMap::new();
        for statement in &module.statements {
            if let ast::StatementKind::Import { path, alias } = &statement.kind {
                if prelude::protected(alias) {
                    return Err(Diagnostic::new(
                        "S101",
                        format!(
                            "'{alias}' is a protected Ebi name and cannot be used as a module alias"
                        ),
                        id,
                        statement.span,
                    ));
                }
                let path_resolved = source::resolve_module(id, path)
                    .map_err(|e| Diagnostic::new("S201", e, id, statement.span))?;
                if let Some(start) = active.iter().position(|path| path == &path_resolved) {
                    return Err(Diagnostic::new(
                        "S202",
                        format!(
                            "circular import: {} -> {path_resolved}. This import closes the cycle. Ebi requires acyclic module imports so top-level values have a defined preparation order. Move shared types and helpers into a third module imported by both files.",
                            active[start..].join(" -> ")
                        ),
                        id,
                        statement.span,
                    ));
                }
                self.load(
                    &path_resolved,
                    snapshot,
                    loaded,
                    active,
                    (&mut *statistics, type_budget, reporter),
                )?;
                let imported = loaded
                    .iter()
                    .find(|v| v.id == path_resolved)
                    .ok_or_else(|| {
                        Diagnostic::new("S201", "module resolution failed", id, statement.span)
                    })?;
                checks.insert(path.clone(), imported.checked.clone());
                import_keys.insert(path.clone(), imported.interface_key.clone());
                imports.insert(alias.clone(), path_resolved);
            }
        }
        reporter.emit(
            progress::Phase::Checking,
            Some(loaded.len() as u64),
            None,
            Some(id),
        );
        let mode = if active.len() != 1 {
            checker::ModuleMode::Import
        } else {
            self.mode
        };
        let check_key = digest_json(&(
            ebi_core::SEMANTICS_VERSION,
            id,
            &hash,
            &import_keys,
            mode,
            &self.limits,
        ))
        .expect("serializable compiler inputs");
        let cached = self
            .checked
            .get(&check_key)
            .filter(|entry| entry.type_bytes <= type_budget.get());
        let (checked, interface_key) = if let Some(cached) = cached {
            type_budget.set(type_budget.get() - cached.type_bytes);
            statistics.reused_checks += 1;
            (cached.checked.clone(), cached.interface_key.clone())
        } else {
            let before = type_budget.get();
            let started = Instant::now();
            let checked = Arc::new(checker::check(
                id,
                &module,
                &checks,
                mode,
                type_budget,
                &self.limits,
            )?);
            statistics.check_micros = statistics
                .check_micros
                .saturating_add(elapsed_micros(started));
            statistics.checked_modules += 1;
            let cache_started = Instant::now();
            let interface_key =
                digest_json(&(&checked.exports, &checked.dynamic_exports, &checked.schemas))
                    .expect("serializable module interface");
            if self.limits.max_cache_entries > 0
                && let Some(bytes) = cache::checked::retained_bytes(
                    &checked,
                    &check_key,
                    self.limits.max_cache_bytes,
                )
            {
                self.checked.insert(
                    check_key.clone(),
                    Arc::new(cache::checked::Module {
                        checked: checked.clone(),
                        type_bytes: before - type_budget.get(),
                        interface_key: interface_key.clone(),
                    }),
                    bytes,
                );
            }
            statistics.compiler_cache_micros = statistics
                .compiler_cache_micros
                .saturating_add(elapsed_micros(cache_started));
            (checked, interface_key)
        };
        active.pop();
        loaded.push(Loaded {
            id: id.into(),
            ast: module,
            imports,
            checked,
            interface_key,
        });
        reporter.emit(
            progress::Phase::Checking,
            Some(loaded.len() as u64),
            None,
            Some(id),
        );
        Ok(())
    }
}

mod templates;
