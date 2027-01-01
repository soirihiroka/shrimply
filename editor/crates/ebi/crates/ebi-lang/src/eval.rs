mod code_queries;
mod dataframe;
mod demand;
#[cfg(any(feature = "native-text", target_arch = "wasm32"))]
mod fonts;
mod functions;
mod list_functions;
mod lists;
mod measure;
mod native;
mod plans;
mod provenance;
mod pure;
mod reactive;
mod reactive_animation;
mod resources;
mod shader;
mod signals;
mod templates;
use reactive::Binding;
pub(crate) mod state;
use crate::ast::referenced_names as dependencies;
use crate::{
    Limits, Loaded, PerformanceWarning, Prepared, Statistics,
    ast::*,
    prelude,
    progress::{Phase, Reporter},
    source::{self, Snapshot},
};
use ebi_core::{
    verify::{Contract as Assertion, Verification},
    *,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use web_time::Instant;

// Arithmetic is centralized in ebi-core::math; the evaluator only dispatches operators.
type Values = imbl::OrdMap<String, Value>;
type Env = imbl::OrdMap<String, Binding>;
#[derive(Clone, Default)]
struct ObservedSignals {
    returned: BTreeMap<(String, usize, usize), ebi_core::SignalRef>,
    bound: bool,
    sampled: usize,
    fixed_children: BTreeSet<u64>,
}

impl ObservedSignals {
    fn is_empty(&self) -> bool {
        self.returned.is_empty() && !self.bound
    }
}
type TypeBindings = Arc<BTreeMap<String, Type>>;

#[derive(serde::Serialize)]
enum CacheDependency<'a> {
    Value(ebi_core::value_key::ValueKey<'a>),
    Font(String),
}
impl<'a> CacheDependency<'a> {
    fn of(value: &'a Value, fonts: &mut crate::cache::FontCache) -> Self {
        match value {
            Value::Font(font) => Self::Font(fonts.key(font)),
            value => Self::Value(ebi_core::value_key::ValueKey(value)),
        }
    }
}

use crate::ast::span_key;
fn zero_hold_plan() -> Arc<ebi_core::plan::Animation> {
    Arc::new(ebi_core::plan::Animation::new(ebi_core::plan::Node::Hold(
        Some(Fraction::from(0)),
    )))
}
fn zero_hold() -> Value {
    Value::Animation(zero_hold_plan())
}
fn executable_statements(module: &Loaded) -> impl Iterator<Item = &Statement> {
    module
        .ast
        .statements
        .iter()
        .filter(|s| state::executable(s))
}

#[derive(Clone, serde::Serialize)]
struct Function {
    capabilities: ebi_core::FnCapabilities,
    #[serde(skip)]
    references: BTreeSet<String>,
    module: String,
    name: String,
    parameters: Vec<Parameter>,
    body: Vec<Statement>,
    clause: usize,
    span: Span,
}
struct ClosureDefinition {
    function: Arc<Function>,
    fingerprint: String,
}
#[derive(Clone)]
struct FunctionGroup {
    clauses: Vec<Arc<Function>>,
    fingerprint: String,
    captures: Option<Env>,
    types: TypeBindings,
    bound: Values,
    definition: Option<String>,
}

pub(crate) fn evaluate(
    loaded: &[Loaded],
    snapshot: &mut Snapshot<'_>,
    (ports, overrides): (Arc<crate::reflection::Ports>, &BTreeMap<String, Value>),
    preparation: crate::Preparation,
    (limits, viewport, available, measure_only, progress): (
        &Limits,
        &Viewport,
        Option<Fraction>,
        bool,
        &Reporter,
    ),
    (values, assets, states, databases): (
        &mut crate::cache::ValueCache,
        &mut crate::cache::ValueCache,
        &mut state::Store,
        &mut ebi_data::sqlite::Databases,
    ),
    statistics: &mut Statistics,
) -> Result<Prepared, Diagnostic> {
    let total_statements = loaded.iter().flat_map(executable_statements).count() as u64;
    let mut runtime = Runtime::new(
        loaded,
        snapshot,
        limits,
        statistics,
        (values, assets, databases),
        (Animation::for_viewport(viewport), progress),
        None,
    );
    runtime.overrides = overrides;
    runtime.preparation = preparation;
    runtime.measure_only = measure_only;
    runtime.total_statements = total_statements;
    let root = loaded
        .last()
        .ok_or_else(|| runtime.error("S301", "no root module", Span::default()))?;
    let capture_entry_result = root.checked.mode.captures_result();
    let repl = root.checked.mode == crate::checker::ModuleMode::Repl;
    let mut result = Value::Unit;
    for module in loaded {
        runtime.module = module.id.clone();
        runtime.root_active = root.id == module.id;
        runtime.report_evaluation(None);
        let mut env = Env::new();
        for (alias, id) in &module.imports {
            if !runtime.globals.contains_key(id) {
                return Err(runtime.error(
                    "S301",
                    "imported module has no values",
                    Span::default(),
                ));
            }
            env.insert(alias.clone(), Binding::Module(id.clone()));
        }
        runtime.install_bindings(ModuleBindings::new(module, true), &mut env);
        runtime.globals.insert(module.id.clone(), env.clone());
        let restored = if runtime.root_active {
            let restored = states.begin(&mut runtime, &mut env, module);
            if restored == 0 {
                states.save(&runtime, &env, 0);
            }
            restored
        } else {
            0
        };
        runtime.sync_reactive_byte_limit(Span::default())?;
        for (index, statement) in executable_statements(module).enumerate() {
            if runtime.cp.entry_returned {
                break;
            }
            if index < restored {
                continue;
            }
            runtime.root_statement = index;
            runtime.report_evaluation(Some(statement.span));
            let tail = module.checked.is_result_expression(statement) && !measure_only;
            let output = runtime.block(std::slice::from_ref(statement), &mut env, tail)?;
            let captured = if runtime.root_active
                && let Some(value) = output
            {
                if !tail {
                    runtime.collect_output(&value, statement.span)?;
                    runtime.cp.entry_returned = true;
                }
                (capture_entry_result && !measure_only).then_some(value)
            } else {
                None
            };
            runtime.completed_statements += 1;
            runtime.report_evaluation(Some(statement.span));
            runtime.globals.insert(module.id.clone(), env.clone());
            if runtime.root_active
                && (!tail || repl)
                && !(capture_entry_result && runtime.cp.entry_returned)
            {
                states.save(&runtime, &env, index + 1);
            }
            if let Some(value) = captured {
                runtime.retain_binding_value(&value, statement.span)?;
                result = value;
            }
        }
    }
    if !measure_only
        && !capture_entry_result
        && let Some(key) = overrides
            .keys()
            .find(|key| !runtime.cp.used_overrides.contains(*key))
    {
        return Err(runtime.error(
            "S302",
            format!(
                "unknown reflected input '{key}'; available inputs: {}",
                runtime
                    .cp
                    .reflected
                    .iter()
                    .map(|v| v.key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Span::default(),
        ));
    }
    let scope = runtime.globals.get(&root.id).cloned().unwrap_or_default();
    let reactive_revision = runtime.cp.reactive.revision;
    let bindings = if measure_only {
        Values::new()
    } else if preparation == crate::Preparation::Demand {
        runtime.available_bindings(&scope)
    } else {
        runtime.materialize(&scope, Span::default())?
    };
    let mut output_nodes = BTreeMap::new();
    let mut signal_inputs = BTreeMap::new();
    if !measure_only {
        for decl in ports.inputs.iter().filter(|d| d.signal) {
            let id = runtime
                .globals
                .get(&decl.source)
                .and_then(|env| env.get(&decl.name))
                .and_then(Binding::reactive_id)
                .ok_or_else(|| {
                    runtime.error(
                        "S113",
                        format!("missing signal input '{}'", decl.name),
                        decl.span,
                    )
                })?;
            runtime.ensure_animated_cell(id, decl.span)?;
            signal_inputs.insert(decl.key.clone(), id);
        }
        for name in ports.outputs.keys() {
            let binding = scope.get(name).ok_or_else(|| {
                runtime.error(
                    "S110",
                    format!("return before export '{name}'"),
                    Span::default(),
                )
            })?;
            let node = runtime.lower_binding(binding, Span::default(), 0)?;
            output_nodes.insert(name.clone(), node);
        }
    }
    let deferred_bindings = runtime.deferred_bindings(&scope);
    if !measure_only
        && runtime.cp.reactive.revision != reactive_revision
        && !(capture_entry_result
            && (runtime.cp.entry_returned || root.checked.result_expression.is_some()))
    {
        states.save(&runtime, &scope, executable_statements(root).count());
    }
    let plan = match runtime.cp.outputs.len() {
        0 if capture_entry_result => zero_hold_plan(),
        0 => return Err(runtime.error("S134", crate::MISSING_ENTRY_OUTPUT, Span::default())),
        1 => runtime.cp.outputs[0].clone(),
        _ => {
            let mut plan = ebi_core::plan::Animation::new(ebi_core::plan::Node::Container(
                runtime.cp.outputs.clone(),
            ));
            plan.style.flow = ebi_core::plan::Flow::Sequence;
            Arc::new(plan)
        }
    };
    runtime.retain_binding_value(&Value::Animation(plan.clone()), Span::default())?;
    runtime.sync_reactive_byte_limit(Span::default())?;
    let plan_base = Arc::new(runtime.animation.clone());
    runtime
        .progress
        .emit(Phase::Duration, None, None, Some(&runtime.module));
    let temporal_layout = if measure_only {
        let (duration, indefinite, layout) =
            crate::animation_plan::measure(&plan, available, limits)
                .map_err(|error| crate::layout_diagnostic(error, &plan, &runtime.module))?;
        runtime.animation.duration = duration;
        runtime.animation.indefinite = indefinite;
        layout
    } else {
        let mut lower_limits = limits.clone();
        lower_limits.max_native_work = limits
            .max_native_work
            .saturating_sub(runtime.cp.logical_native_work);
        let lowered = crate::animation_plan::lower(&plan, &plan_base, available, &lower_limits)
            .map_err(|error| crate::layout_diagnostic(error, &plan, &runtime.module))?;
        runtime.charge_native_work(
            lowered.native_work,
            plan.origin
                .as_ref()
                .map_or(Span::default(), |origin| origin.location.span),
        )?;
        runtime.animation = lowered.animation;
        lowered.layout
    };
    let placements = temporal_layout.len() as u64;
    runtime.progress.emit(
        Phase::Duration,
        Some(placements),
        Some(placements),
        Some(&runtime.module),
    );
    let time_map = crate::layout_time_map(
        &temporal_layout,
        &runtime.animation,
        &runtime.cp.reflected,
        limits.max_time_map_bytes,
        !measure_only,
    )
    .map_err(|message| runtime.error("S303", message, Span::default()))?;
    let checks = runtime.cp.assertions.len() as u64;
    runtime
        .progress
        .emit(Phase::Verifying, Some(0), Some(checks), None);
    for (index, assertion) in runtime.cp.assertions.clone().into_iter().enumerate() {
        let verification = crate::validate_contract(&runtime.animation, &assertion)?;
        runtime.cp.checks.push_back(verification);
        runtime.progress.emit(
            Phase::Verifying,
            Some(index as u64 + 1),
            Some(checks),
            Some(&assertion.module),
        );
    }
    runtime.statistics.checkpoint_count = states.len();
    runtime.statistics.checkpoint_bytes = states.bytes;
    let types = root.checked.schemas.clone();
    // Determinism makes complete semantic inputs a revision identity. Do not serialize
    // the scene and bindings again: both can reference the same large payloads.
    let fingerprint = digest_json(&(
        SEMANTICS_VERSION,
        &root.id,
        runtime.snapshot.fingerprints(),
        overrides,
        limits,
        viewport,
        available,
        preparation,
    ))
    .map_err(|e| runtime.error("S301", e, Span::default()))?;
    let mut performance = Vec::new();
    for (module, statements) in runtime.hotspots {
        for ((start, line, column), operations) in statements {
            if operations >= limits.warn_operations {
                performance.push(PerformanceWarning {
                    code: "P001".into(),
                    message: format!("this statement performed {operations} interpreted preparation operations (warning budget {}). Hoist invariant work out of loops, reduce collection sizes, or split independent elements.", limits.warn_operations),
                    source: module.clone(),
                    span: Span { start, end: start, line, column },
                    operations,
                });
            }
        }
    }
    performance.extend(runtime.performance);
    Ok(Prepared {
        source: root.id.clone(),
        animation: runtime.animation,
        plan,
        temporal_layout,
        plan_base,
        plan_limits: Arc::new(limits.clone()),
        time_map,
        element_sources: runtime.element_sources,
        source_texts: loaded
            .iter()
            .filter_map(|module| {
                runtime.snapshot.reads.get(&module.id).and_then(|bytes| {
                    bytes
                        .as_ref()
                        .ok()
                        .map(|bytes| (module.id.clone(), bytes.clone()))
                })
            })
            .collect(),
        ports,
        output_nodes,
        signal_inputs,
        bindings,
        result,
        deferred_bindings,
        reflected: runtime.cp.reflected,
        types,
        symbols: root.checked.exports.clone(),
        checks: runtime.cp.checks,
        contracts: runtime.cp.assertions,
        dependencies: BTreeMap::new(),
        plan_fingerprint: fingerprint.clone(),
        fingerprint,
        statistics: Statistics::default(),
        performance,
    })
}

pub(crate) struct Runtime<'a, 's> {
    loaded: &'a [Loaded],
    host: Option<crate::expression::Host<'a>>,
    snapshot: &'a mut Snapshot<'s>,
    overrides: &'a BTreeMap<String, Value>,
    limits: &'a Limits,
    preparation: crate::Preparation,
    measure_only: bool,
    values: &'a mut crate::cache::ValueCache,
    assets: &'a mut crate::cache::ValueCache,
    databases: &'a mut ebi_data::sqlite::Databases,
    statistics: &'a mut Statistics,
    progress: &'a Reporter,
    completed_statements: u64,
    total_statements: u64,
    font_keys: crate::cache::FontCache,
    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
    default_sans_checked: bool,
    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
    default_monospace_checked: bool,
    expression_plans: ebi_core::cache::Cache<u64, plans::Plan>,
    cache_expressions: bool,
    globals: imbl::OrdMap<String, Env>,
    cp: state::CheckpointState,
    signal_frames: Vec<reactive::Frame>,
    signal_observations: Vec<(bool, ObservedSignals)>,
    // Intrinsic work observed during active calls, excluding their argument effects.
    active_calls: Vec<String>,
    named_constructor: Option<(usize, String)>,
    pub(super) list_edit: Option<crate::lists::EditReceipt>,
    instance_paths: BTreeMap<String, BTreeMap<usize, String>>,
    functions: BTreeMap<String, Arc<FunctionGroup>>,
    constructors: BTreeMap<String, Type>,
    pub(crate) animation: Animation,
    pub(crate) cursor: Fraction,
    module: String,
    identity: Vec<String>,
    depth: usize,
    root_active: bool,
    signal_return: Option<Type>,
    type_bindings: TypeBindings,
    hotspots: BTreeMap<String, BTreeMap<(usize, usize, usize), u64>>,
    performance: Vec<PerformanceWarning>,
    element_sources: imbl::OrdMap<String, Arc<crate::ElementSource>>,
    source_calls: imbl::Vector<crate::SourceLocation>,
    root_statement: usize,
}

pub(crate) struct ModuleBindings {
    env: Env,
    constructors: BTreeMap<String, Type>,
    functions: BTreeMap<String, Arc<FunctionGroup>>,
}

impl ModuleBindings {
    pub(crate) fn new(module: &Loaded, memoize: bool) -> Self {
        let mut env = Env::new();
        let mut constructors = BTreeMap::new();
        let mut functions = BTreeMap::new();
        for (name, ty) in &module.checked.schemas {
            if name.contains('.') {
                continue;
            }
            match (ty, module.checked.exports.get(name)) {
                (Type::Record(_), Some(export @ Type::Function(_))) => {
                    let key = format!("{}::{name}", module.id);
                    constructors.insert(key.clone(), ty.clone());
                    env.insert(
                        name.clone(),
                        Value::Function {
                            key,
                            ty: Arc::new(export.clone()),
                        }
                        .into(),
                    );
                }
                (Type::Enum { variants, .. }, Some(Type::Record(field_types))) => {
                    let mut fields = Values::new();
                    for (tag, types) in variants {
                        if types.is_empty() {
                            fields.insert(
                                tag.clone(),
                                Value::Variant {
                                    ty: ty.clone().into(),
                                    tag: tag.clone(),
                                    fields: vec![].into(),
                                },
                            );
                        } else {
                            let key = format!("{}::{name}.{tag}", module.id);
                            constructors.insert(key.clone(), ty.clone());
                            fields.insert(
                                tag.clone(),
                                Value::Function {
                                    key,
                                    ty: Arc::new(field_types[tag].clone()),
                                },
                            );
                        }
                    }
                    env.insert(name.clone(), Value::Record(fields).into());
                }
                _ => {}
            }
        }
        for statement in &module.ast.statements {
            if let StatementKind::Function { name, .. } = &statement.kind {
                let key = format!("{}::{name}", module.id);
                let group = functions.entry(key.clone()).or_insert_with(|| {
                    Arc::new(FunctionGroup {
                        clauses: Vec::new(),
                        fingerprint: String::new(),
                        captures: None,
                        types: TypeBindings::default(),
                        bound: Values::new(),
                        definition: None,
                    })
                });
                let clause = module
                    .checked
                    .function_clauses
                    .get(&statement.span.start)
                    .copied()
                    .expect("checked function clause");
                Arc::make_mut(group)
                    .clauses
                    .push(Arc::new(Function::from_statement(
                        module.id.clone(),
                        statement,
                        clause,
                    )));
                env.insert(
                    name.clone(),
                    Value::Function {
                        key,
                        ty: Arc::new(module.checked.exports[name].clone()),
                    }
                    .into(),
                );
            }
        }
        if memoize {
            for group in functions.values_mut() {
                let group = Arc::make_mut(group);
                group.fingerprint =
                    digest_json(&group.clauses).expect("serializable function clauses");
            }
        }

        Self {
            env,
            constructors,
            functions,
        }
    }
}

pub(crate) fn evaluate_expression(
    expression: &crate::expression::CheckedExpression,
    inputs: crate::expression::Bindings,
    overrides: &BTreeMap<String, Value>,
    call: &crate::expression::HostCall<'_>,
) -> Result<crate::expression::Evaluation, Diagnostic> {
    let files = crate::MemorySources::default();
    let mut snapshot = Snapshot::empty(&files);
    let mut values = crate::cache::ValueCache::default();
    let mut assets = crate::cache::ValueCache::default();
    let mut databases = ebi_data::sqlite::Databases::default();
    let mut statistics = Statistics::default();
    let progress = Reporter::new(None, "");
    static EMPTY_ANIMATION: std::sync::LazyLock<Animation> =
        std::sync::LazyLock::new(Animation::default);
    let module = &expression.module;
    let mut runtime = Runtime::new(
        std::slice::from_ref(module),
        &mut snapshot,
        &expression.limits,
        &mut statistics,
        (&mut values, &mut assets, &mut databases),
        (EMPTY_ANIMATION.clone(), &progress),
        Some(crate::expression::Host {
            interface: &expression.interface,
            call,
        }),
    );
    runtime.overrides = overrides;
    runtime.module.clone_from(&module.id);
    runtime.root_active = true;
    let mut env = expression.bindings.env.clone();
    runtime
        .constructors
        .clone_from(&expression.bindings.constructors);
    runtime.functions.clone_from(&expression.bindings.functions);
    if inputs.len() != expression.interface.inputs.len() {
        return Err(runtime.error(
            "S140",
            "expression input names do not match its interface",
            Span::default(),
        ));
    }
    for (name, value) in inputs {
        let ty = expression.interface.inputs.get(&name).ok_or_else(|| {
            runtime.error(
                "S140",
                format!("unknown expression input '{name}'"),
                Span::default(),
            )
        })?;
        runtime.retain_binding_value(&value, Span::default())?;
        ebi_core::validate_value(ty, &value).map_err(|error| {
            runtime.error("S140", format!("input '{name}': {error}"), Span::default())
        })?;
        env.insert(name, value.into());
    }
    if !runtime.functions.is_empty() {
        runtime.globals.insert(module.id.clone(), env.clone());
    }
    for statement in executable_statements(module) {
        let capture_result = module.checked.is_result_expression(statement);
        if let Some(value) =
            runtime.block(std::slice::from_ref(statement), &mut env, capture_result)?
        {
            runtime.retain_binding_value(&value, statement.span)?;
            let value =
                runtime.typed_value(&value, &expression.interface.result, statement.span)?;
            let mut outputs = Values::new();
            for name in expression.ports.outputs.keys() {
                let binding = env.get(name).ok_or_else(|| {
                    runtime.error(
                        "S110",
                        format!("return before export '{name}'"),
                        statement.span,
                    )
                })?;
                outputs.insert(
                    name.clone(),
                    runtime.binding_value(binding, statement.span)?,
                );
            }
            return Ok(crate::expression::Evaluation {
                value,
                outputs,
                reflected: runtime.cp.reflected,
            });
        }
        if !runtime.functions.is_empty() {
            runtime.globals.insert(module.id.clone(), env.clone());
        }
    }
    Err(runtime.error("S110", "expression must return a value", Span::default()))
}

impl<'a, 's> Runtime<'a, 's> {
    pub(super) fn module_by_id(&self, id: &str) -> Option<&'a Loaded> {
        self.loaded.iter().find(|module| module.id == id)
    }
    pub(super) fn current_module(&self) -> Option<&'a Loaded> {
        self.module_by_id(&self.module)
    }
    pub(super) fn checked(&self) -> Option<&'a crate::CheckedModule> {
        Some(self.current_module()?.checked.as_ref())
    }
    pub(super) fn checked_result_type(
        &self,
        span: Span,
        missing: &str,
    ) -> Result<Type, Diagnostic> {
        self.checked()
            .and_then(|c| c.result_types.get(&span_key(span)))
            .map(|ty| ty.substitute(&self.type_bindings))
            .ok_or_else(|| self.error("S301", missing, span))
    }
    pub(super) fn fail<T>(
        &self,
        code: &str,
        msg: impl Into<String>,
        span: Span,
    ) -> Result<T, Diagnostic> {
        Err(self.error(code, msg, span))
    }
    pub(super) fn err<M: Into<String>>(
        &self,
        code: &'static str,
        span: Span,
    ) -> impl FnOnce(M) -> Diagnostic + '_ {
        move |msg| self.error(code, msg, span)
    }
    pub(super) fn charge_type(&mut self, ty: &Type, span: Span) -> Result<(), Diagnostic> {
        ebi_core::type_budget::charge(ty, &mut self.cp.retained_bytes)
            .map_err(self.err("S303", span))
    }
    pub(super) fn sync_reactive_byte_limit(&mut self, span: Span) -> Result<(), Diagnostic> {
        self.animation
            .reactive
            .set_native_byte_limit(self.limits.data.max_bytes)
            .map_err(self.err("S140", span))
    }
    pub(super) fn with_reactive_scope<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let first = self.cp.reactive.next;
        let result = run(self);
        if first != self.cp.reactive.next {
            self.cp.reactive.remove_since(first);
        }
        result
    }
    pub(super) fn warn_slow(&mut self, code: &str, span: Span, operations: u64, message: String) {
        self.performance.push(PerformanceWarning {
            code: code.into(),
            message,
            source: self.module.clone(),
            span,
            operations,
        });
    }
    pub(super) fn with_phase<T>(
        &mut self,
        phase: Phase,
        span: Span,
        run: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let resource = format!("{}:{}", self.module, span.line);
        self.progress.emit(phase, None, None, Some(&resource));
        let value = run(self)?;
        self.report_evaluation(Some(span));
        Ok(value)
    }
    pub(super) fn with_module_types<T>(
        &mut self,
        module: String,
        type_bindings: TypeBindings,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let prev_module = std::mem::replace(&mut self.module, module);
        let prev_types = std::mem::replace(&mut self.type_bindings, type_bindings);
        let result = run(self);
        self.module = prev_module;
        self.type_bindings = prev_types;
        result
    }
    fn call_arguments<'e>(
        &self,
        module: &str,
        expr: &Expr,
        original: &'e [(Option<String>, Expr)],
    ) -> &'e [(Option<String>, Expr)]
    where
        'a: 'e,
    {
        if !matches!(
            expr.kind,
            ExprKind::Call {
                markup: Some(_),
                ..
            }
        ) {
            return original;
        }
        self.module_by_id(module).map_or(original, |loaded| {
            loaded.checked.call_arguments(expr.span, original)
        })
    }

    fn new(
        loaded: &'a [Loaded],
        snapshot: &'a mut Snapshot<'s>,
        limits: &'a Limits,
        statistics: &'a mut Statistics,
        (values, assets, databases): (
            &'a mut crate::cache::ValueCache,
            &'a mut crate::cache::ValueCache,
            &'a mut ebi_data::sqlite::Databases,
        ),
        (animation, progress): (Animation, &'a Reporter),
        host: Option<crate::expression::Host<'a>>,
    ) -> Self {
        static EMPTY_OVERRIDES: std::sync::OnceLock<BTreeMap<String, Value>> =
            std::sync::OnceLock::new();
        let instance_paths = if host.is_some() {
            BTreeMap::new()
        } else {
            loaded
                .iter()
                .map(|module| (module.id.clone(), reactive::instance_paths(&module.ast)))
                .collect()
        };
        Self {
            loaded,
            host,
            snapshot,
            overrides: EMPTY_OVERRIDES.get_or_init(BTreeMap::new),
            limits,
            values,
            assets,
            databases,
            font_keys: crate::cache::FontCache::new(
                limits.max_cache_bytes,
                limits.max_cache_entries,
            ),
            #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
            default_sans_checked: false,
            #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
            default_monospace_checked: false,
            expression_plans: ebi_core::cache::Cache::new(
                limits.max_cache_bytes,
                limits.max_cache_entries,
            ),
            cache_expressions: true,
            statistics,
            progress,
            completed_statements: 0,
            total_statements: 0,
            globals: imbl::OrdMap::new(),
            cp: state::CheckpointState::new(limits),
            signal_frames: Vec::new(),
            signal_observations: Vec::new(),
            active_calls: Vec::new(),
            named_constructor: None,
            list_edit: None,
            instance_paths,
            functions: BTreeMap::new(),
            constructors: BTreeMap::new(),
            animation,
            cursor: Fraction::from(0),
            module: String::new(),
            identity: vec![],
            depth: 0,
            root_active: false,
            preparation: crate::Preparation::Full,
            measure_only: false,
            signal_return: None,
            type_bindings: Arc::default(),
            hotspots: BTreeMap::new(),
            performance: Vec::new(),
            element_sources: imbl::OrdMap::new(),
            source_calls: imbl::Vector::new(),
            root_statement: 0,
        }
    }
    fn install_bindings(&mut self, bindings: ModuleBindings, env: &mut Env) {
        self.constructors.extend(bindings.constructors);
        self.functions.extend(bindings.functions);
        env.extend(bindings.env);
    }
    fn builtin(&self, name: &str) -> Option<&prelude::Builtin> {
        match &self.host {
            Some(host) => host.interface.builtin(name),
            None => prelude::builtin(name),
        }
    }

    fn report_evaluation(&self, span: Option<Span>) {
        if !self.progress.enabled() {
            return;
        }
        let resource = span.map_or_else(
            || self.module.clone(),
            |span| format!("{}:{}", self.module, span.line),
        );
        self.progress.emit(
            Phase::Evaluating,
            Some(self.completed_statements),
            Some(self.total_statements),
            Some(&resource),
        );
    }
    fn error(&self, code: &str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(code, message, &self.module, span)
    }
    fn work(&mut self, span: Span) -> Result<(), Diagnostic> {
        self.charge_work(1, span)
    }
    fn charge_work(&mut self, amount: u64, span: Span) -> Result<(), Diagnostic> {
        if amount == 0 {
            return Ok(());
        }
        self.statistics.operations = self.statistics.operations.saturating_add(amount);
        self.statistics.interpreted_operations = self
            .statistics
            .interpreted_operations
            .saturating_add(amount);
        self.cp.logical_operations = self.cp.logical_operations.saturating_add(amount);
        const PROGRESS_WORK_INTERVAL: u64 = 256;
        if self.progress.enabled()
            && self
                .statistics
                .operations
                .is_multiple_of(PROGRESS_WORK_INTERVAL)
        {
            self.report_evaluation(Some(span));
        }
        if self.cp.logical_operations > self.limits.max_operations {
            return self.fail("S303",format!("preparation exceeded {} operations. All loops are bounded, but their combined work is too large; reduce counts or move invariant work out of loops.",self.limits.max_operations),span);
        }
        Ok(())
    }
    fn charge_native_work(&mut self, amount: u64, span: Span) -> Result<(), Diagnostic> {
        self.cp.logical_native_work = self
            .cp
            .logical_native_work
            .checked_add(amount)
            .ok_or_else(|| self.error("S303", "native work counter overflow", span))?;
        self.statistics.native_work = self.statistics.native_work.saturating_add(amount);
        self.statistics.operations = self.statistics.operations.saturating_add(amount);
        if self.cp.logical_native_work > self.limits.max_native_work {
            return self.fail("S303", format!("preparation exceeded its native work budget: {} work units, limit {}. Reduce native samples, resolution, or repeated computation; the host can configure max_native_work independently of the DSL operation limit.", self.cp.logical_native_work, self.limits.max_native_work),span);
        }
        Ok(())
    }
    pub(super) fn charge_retained_bytes(
        &mut self,
        bytes: usize,
        message: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.cp.retained_bytes = self
            .cp
            .retained_bytes
            .checked_sub(bytes)
            .ok_or_else(|| self.error("S303", message, span))?;
        Ok(())
    }
    pub(super) fn charge_retained_items(
        &mut self,
        items: usize,
        message: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.cp.retained_items = self
            .cp
            .retained_items
            .checked_sub(items)
            .ok_or_else(|| self.error("S303", message, span))?;
        Ok(())
    }
    pub(super) fn record_resource(&mut self, key: String, version: String) {
        self.cp
            .used_resources
            .entry(key)
            .or_insert((version, self.root_statement));
    }
    pub(super) fn validated_value(
        &self,
        value: Value,
        ty: &Type,
        context: &str,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let value = value
            .with_type(ty)
            .map_err(|e| self.error("S140", e, span))?;
        validate_value(ty, &value)
            .map_err(|e| self.error("S140", format!("{context}: {e}"), span))?;
        Ok(value)
    }
    fn function_scope(&self, group: &FunctionGroup, module: &str) -> Env {
        group
            .captures
            .clone()
            .unwrap_or_else(|| self.globals.get(module).cloned().unwrap_or_default())
    }
    fn resolve_binding<'b>(&'b self, expr: &Expr, env: &'b Env) -> Option<&'b Binding> {
        match &expr.kind {
            ExprKind::Name(name) => env.get(name),
            ExprKind::Member(base, field) => {
                if let ExprKind::Name(alias) = &base.kind
                    && let Some(Binding::Module(module)) = env.get(alias)
                {
                    self.globals.get(module)?.get(field)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
    pub(super) fn plan_origin(
        &mut self,
        span: Span,
        binding: Option<Arc<str>>,
    ) -> ebi_core::plan::Origin {
        ebi_core::plan::Origin {
            checkpoint: self.root_statement,
            location: self.source_location(span),
            binding,
        }
    }
    fn collect_plan(
        &mut self,
        plan: Arc<ebi_core::plan::Animation>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.retain_binding_value(&Value::Animation(plan.clone()), span)?;
        self.charge_retained_bytes(
            std::mem::size_of::<Arc<ebi_core::plan::Animation>>(),
            "entry Animation collection exceeds its retained-data byte budget",
            span,
        )?;
        self.cp.outputs.push_back(plan);
        Ok(())
    }
    fn collect_output(&mut self, value: &Value, span: Span) -> Result<(), Diagnostic> {
        match value {
            Value::Animation(plan) => self.collect_plan(plan.clone(), span),
            Value::Element(element) => {
                self.collect_plan(crate::animation_plan::element_plan(element.clone()), span)
            }
            _ => Ok(()),
        }
    }

    fn block(
        &mut self,
        body: &[Statement],
        env: &mut Env,
        capture_result: bool,
    ) -> Result<Option<Value>, Diagnostic> {
        let mut result = None;
        for statement in body {
            self.work(statement.span)?;
            let before = self.statistics.interpreted_operations;
            match &statement.kind {
                StatementKind::Bind {
                    kind, name, value, ..
                } => {
                    let previous_name = self
                        .named_constructor
                        .replace((value.span.start, name.clone()));
                    let mut binding = if *kind == BindingKind::Let
                        && self.should_defer(value, env, statement.span)
                    {
                        self.defer_binding(name, value, env, statement.span)
                    } else if *kind == BindingKind::Let {
                        let ty = self.binding_type(statement.span)?;
                        let result = if let Type::Signal(inner) = &ty {
                            self.capture_signal(value, env, inner)
                        } else {
                            self.expression(value, env)
                        };
                        result.and_then(|value| {
                            let value = self.typed_value(&value, &ty, statement.span)?;
                            self.record_element_binding_name(&value, name, statement.span)?;
                            self.retain_binding_value(&value, statement.span)?;
                            Ok(Binding::Value(value))
                        })
                    } else {
                        self.declare_reactive(name, *kind, value, env, statement.span)
                    };
                    if let Ok(Binding::Value(Value::Animation(plan))) = &mut binding {
                        let plan = std::sync::Arc::make_mut(plan);
                        let origin = plan
                            .origin
                            .get_or_insert_with(|| self.plan_origin(value.span, None));
                        origin.binding = Some(name.as_str().into());
                    }
                    self.named_constructor = previous_name;
                    env.insert(name.clone(), binding?);
                }
                StatementKind::Assign { name, value } => {
                    self.assign(name, value, env, statement.span)?
                }
                StatementKind::Expr(expr) => {
                    let value = if self.root_active
                        && self.depth == 0
                        && self.measure_visual_slot(expr, env)
                    {
                        zero_hold()
                    } else {
                        self.expression(expr, env)?
                    };
                    if self.root_active && self.depth == 0 {
                        self.collect_output(&value, expr.span)?;
                    }
                    if capture_result {
                        result = Some(value);
                    }
                }
                StatementKind::Return(expr) => {
                    let Some(expr) = expr else {
                        return Ok(Some(Value::Unit));
                    };
                    return if let Some(ty) = self.signal_return.clone() {
                        let value = self.capture_signal(expr, env, &ty)?;
                        self.retain_binding_value(&value, expr.span)?;
                        Ok(Some(value))
                    } else {
                        self.expression(expr, env).map(Some)
                    };
                }
                StatementKind::If { condition, yes, no } => {
                    let selected = if self
                        .expression(condition, env)?
                        .boolean()
                        .map_err(self.err("S301", condition.span))?
                    {
                        yes
                    } else {
                        no
                    };
                    if let Some(value) = self.scoped_block(selected, &mut env.clone())? {
                        return Ok(Some(value));
                    }
                }
                StatementKind::For {
                    name,
                    iterable,
                    body,
                } => {
                    let collection = self.expression(iterable, env)?;
                    let values = collection.list().map_err(self.err("S301", iterable.span))?;
                    if let Some(value) =
                        self.run_bounded_loop("for", values.len(), statement.span, body, |i| {
                            let mut scope = env.clone();
                            scope.insert(name.clone(), values[i].clone().into());
                            scope
                        })?
                    {
                        return Ok(Some(value));
                    }
                }
                StatementKind::Repeat { count, body } => {
                    let count = self
                        .expression(count, env)?
                        .number()
                        .and_then(Number::usize)
                        .map_err(|e| {
                            self.error("S303", format!("repeat count: {e}"), count.span)
                        })?;
                    if let Some(value) =
                        self.run_bounded_loop("repeat", count, statement.span, body, |_| {
                            env.clone()
                        })?
                    {
                        return Ok(Some(value));
                    }
                }
                StatementKind::Match { value, cases } => {
                    let matched = self.expression(value, env)?;
                    let (case, fields) = cases
                        .iter()
                        .find_map(|case| match (&case.pattern, &matched) {
                            (
                                Pattern::Variant { tag: expected, .. },
                                Value::Variant { tag, fields, .. },
                            ) if expected == tag => Some((case, fields.as_ref())),
                            (Pattern::String(expected), Value::String(text))
                                if expected == text.as_ref() =>
                            {
                                Some((case, &[][..]))
                            }
                            (Pattern::Wildcard, _) => Some((case, &[][..])),
                            _ => None,
                        })
                        .ok_or_else(|| self.error("S301", "missing match case", value.span))?;
                    let mut scope = env.clone();
                    for (name, value) in case.bindings.iter().zip(fields) {
                        scope.insert(name.clone(), value.clone().into());
                    }
                    if let Some(value) = self.scoped_block(&case.body, &mut scope)? {
                        return Ok(Some(value));
                    }
                }
                _ => {
                    return self.fail("S301", "definition in executable block", statement.span);
                }
            }
            let count = self.statistics.interpreted_operations - before;
            let statements = match self.hotspots.get_mut(&self.module) {
                Some(statements) => statements,
                None => self.hotspots.entry(self.module.clone()).or_default(),
            };
            *statements
                .entry((
                    statement.span.start,
                    statement.span.line,
                    statement.span.column,
                ))
                .or_default() += count;
        }
        Ok(result)
    }
    fn run_bounded_loop(
        &mut self,
        tag: &str,
        count: usize,
        span: Span,
        body: &[Statement],
        scope_for: impl Fn(usize) -> Env,
    ) -> Result<Option<Value>, Diagnostic> {
        if count > self.limits.max_iterations {
            return self.fail(
                "S303",
                format!(
                    "{tag} count {count} exceeds iteration limit {}",
                    self.limits.max_iterations
                ),
                span,
            );
        }
        let site = self.instance_site(span);
        for index in 0..count {
            let mut scope = scope_for(index);
            self.identity.push(format!("{tag}{site}:{index}"));
            let result = self.scoped_block(body, &mut scope);
            self.identity.pop();
            if let Some(value) = result? {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    fn expression_cache_key(
        &mut self,
        expr: &Expr,
        env: &Env,
    ) -> Result<Option<String>, Diagnostic> {
        if !self.cache_expressions
            || matches!(
                expr.kind,
                ExprKind::Number(_) | ExprKind::Bool(_) | ExprKind::None
            )
            || self.limits.max_cache_entries == 0
            || self.limits.max_cache_bytes == 0
            || plans::cheap_numeric_expression(expr, env)
            || self
                .checked()
                .and_then(|c| c.result_types.get(&span_key(expr.span)))
                .is_some_and(Type::contains_animation)
        {
            return Ok(None);
        }
        let plan = self.expression_plan(expr)?;
        // Resolving reactive reads remains execution work; never hide them behind a value hit.
        let Some(fingerprint) = &plan.fingerprint else {
            return Ok(None);
        };
        if plan.names.iter().any(|name| {
            env.get(name).is_some_and(|b| {
                // Function values hold a lookup key. Their bodies and captures are
                // tracked by invocation, and are absent from a plain expression key.
                b.is_dynamic() || matches!(b, Binding::Value(v) if pure::requires_invocation(v))
            })
        }) {
            return Ok(None);
        }
        let started = Instant::now();
        let identity = plan.element_identity.then_some(&self.identity);
        let limits = plan.iteration_limit.then_some(self.limits.max_iterations);
        let deps: BTreeMap<_, _> = plan
            .names
            .iter()
            .filter_map(|name| match env.get(name) {
                Some(Binding::Value(v)) => {
                    Some((name, CacheDependency::of(v, &mut self.font_keys)))
                }
                _ => None,
            })
            .collect();
        let key = digest_json(&(
            SEMANTICS_VERSION,
            self.measure_only,
            &self.type_bindings,
            limits,
            self.limits.data,
            &self.module,
            identity,
            self.named_constructor
                .as_ref()
                .filter(|_| identity.is_some()),
            fingerprint,
            plan.names
                .iter()
                .any(|n| prelude::builtin(n).is_some_and(prelude::Builtin::uses_font_environment))
                .then(ebi_data::font::system_font_epoch),
            deps,
        ))
        .map_err(self.err("S301", expr.span))?;
        self.statistics.cache_key_micros = self
            .statistics
            .cache_key_micros
            .saturating_add(crate::elapsed_micros(started));
        Ok(Some(key))
    }

    fn expression_raw(&mut self, expr: &Expr, env: &Env) -> Result<Value, Diagnostic> {
        self.work(expr.span)?;
        if matches!(expr.kind, ExprKind::Name(_)) {
            self.statistics.evaluated_expressions += 1;
            return self.expression_inner(expr, env);
        }
        let key = self.expression_cache_key(expr, env)?;
        if let Some(key) = &key
            && let Some(entry) = self.values.get_entry(key)
        {
            self.restore_element_sources(&entry, expr.span)?;
            self.statistics.reused_expressions += 1;
            return Ok(entry.value.clone());
        }
        let previous_sources = key.as_ref().map(|_| self.element_sources.clone());
        self.statistics.evaluated_expressions += 1;
        self.depth += 1;
        if self.depth > self.limits.max_call_depth * 4 {
            return self.fail("S303", "expression evaluation depth exceeded", expr.span);
        }
        let result = self.expression_inner(expr, env);
        self.depth -= 1;
        let value = result?;
        if let Value::Signal(signal) = &value
            && let Some((true, observed)) = self.signal_observations.last_mut()
        {
            observed.returned.insert(
                (self.module.clone(), expr.span.start, expr.span.end),
                signal.clone(),
            );
        }
        let mut bytes = self.limits.data.max_bytes;
        let mut items = self.limits.data.max_values;
        if let Some(result) = ebi_core::value_budget::charge_inline(
            &value,
            &mut bytes,
            &mut items,
            self.limits.data.max_depth,
        ) {
            result.map_err(|e| self.error("S303", e, expr.span))?;
        } else {
            let validation_started = Instant::now();
            if let Some(delta) = self.proven_list_edit_result(expr, &value) {
                crate::lists::charge_delta(delta, &mut bytes, &mut items)
            } else {
                ebi_core::value_budget::charge_with_budget(
                    &value,
                    &mut bytes,
                    &mut items,
                    self.limits.data.max_depth,
                    &mut ebi_core::value_budget::Budget::default(),
                )
            }
            .map_err(|e| self.error("S303", e, expr.span))?;
            self.statistics.value_validation_micros = self
                .statistics
                .value_validation_micros
                .saturating_add(crate::elapsed_micros(validation_started));
        }
        if let Some(key) = key.filter(|_| !value.ty().contains_signal()) {
            let sources = previous_sources
                .expect("cached expression provenance root")
                .diff(&self.element_sources)
                .filter_map(|change| match change {
                    imbl::ordmap::DiffItem::Add(id, source) => Some((id.clone(), source.clone())),
                    _ => None,
                })
                .collect();
            self.values.insert_measured(
                key,
                value.clone(),
                self.limits.data.max_bytes - bytes,
                sources,
            );
        }
        Ok(value)
    }
    fn reflected_value(
        &mut self,
        default: Value,
        span: Span,
        default_span: Span,
    ) -> Result<Value, Diagnostic> {
        let declaration = self
            .current_module()
            .and_then(|module| module.checked.reflected.get(&span.start))
            .cloned()
            .ok_or_else(|| self.error("S301", "missing reflected expression declaration", span))?;
        let default = default
            .with_type(&declaration.ty)
            .map_err(|e| self.error("S140", e, default_span))?;
        let key = &declaration.key;
        let supplied = self.overrides.get(key);
        let current = match supplied {
            Some(value) => value
                .with_type(&declaration.ty)
                .map_err(|e| self.error("S140", e, span))?,
            None => default.clone(),
        };
        if supplied.is_some() {
            self.cp.used_overrides.insert(key.clone());
        }
        self.cp
            .input_versions
            .insert(key.clone(), (supplied.cloned(), self.root_statement));
        // Inline defaults/current values live in reflection metadata even when the
        // enclosing expression only retains a small projection of them.
        for retained in std::iter::once(&default).chain(supplied) {
            ebi_core::value_budget::charge(
                retained,
                &mut self.cp.retained_bytes,
                &mut self.cp.retained_items,
                self.limits.data.max_depth,
            )
            .map_err(|message| {
                self.error(
                    "S303",
                    format!("reflected input '{key}' storage budget: {message}"),
                    span,
                )
            })?;
        }
        self.cp.reflected.push_back(ReflectedInput {
            declaration,
            default,
            value: current.clone(),
        });
        Ok(current)
    }
    fn expression_inner(&mut self, expr: &Expr, env: &Env) -> Result<Value, Diagnostic> {
        match &expr.kind {
            ExprKind::Function(declaration) => self.closure(declaration, env, expr.span),
            ExprKind::Number(v) => Number::parse(v)
                .map(Value::Number)
                .map_err(self.err("S305", expr.span)),
            ExprKind::String(v) if self.template_expected(expr.span) => {
                Ok(Value::Template(Arc::new(ebi_core::Template {
                    parts: vec![ebi_core::TemplatePart::Text(v.clone().into())].into(),
                })))
            }
            ExprKind::String(v) => Ok(Value::String(v.clone().into())),
            ExprKind::Template(parts) => self.template(expr, parts, env),
            ExprKind::Bool(v) => Ok(Value::Bool(*v)),
            ExprKind::None => Ok(Value::None),
            ExprKind::Reflect { value, .. } => {
                let default = self.expression(value, env)?;
                self.reflected_value(default, expr.span, value.span)
            }
            ExprKind::Name(name) => {
                if let Some(builtin) = prelude::values().get(name.as_str()) {
                    return Ok(builtin.value.clone());
                }
                let binding = env.get(name).cloned().ok_or_else(|| {
                    self.error(
                        "S120",
                        format!("name '{name}' is not available in this preparation scope"),
                        expr.span,
                    )
                })?;
                self.binding_value(&binding, expr.span)
            }
            ExprKind::List(items) => Ok(Value::List(
                items
                    .iter()
                    .map(|v| self.expression(v, env))
                    .collect::<Result<_, _>>()?,
            )),
            ExprKind::Record(fields) => Ok(Value::Record(
                fields
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), self.expression(v, env)?)))
                    .collect::<Result<_, Diagnostic>>()?,
            )),
            ExprKind::Dict(entries) => {
                let mut out = ebi_core::Dict::new();
                for (key, value) in entries {
                    let key_value = self.expression(key, env)?;
                    let name = key_value.string().map_err(self.err("S305", key.span))?;
                    let value = self.expression(value, env)?;
                    if out
                        .insert(
                            name.to_string(),
                            ebi_data::to_shared_json(&value)
                                .map_err(self.err("S305", expr.span))?,
                        )
                        .is_some()
                    {
                        return self.fail(
                            "S305",
                            format!("duplicate dictionary key {name:?}"),
                            key.span,
                        );
                    }
                }
                Ok(Value::Dict(out))
            }
            ExprKind::Unary(op, value) => {
                let value = self.expression(value, env)?;
                math::operations::unary(op, value).map_err(self.err("S305", expr.span))
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.expression(a, env)?;
                if op == "and" && matches!(left, Value::Bool(false)) {
                    return Ok(Value::Bool(false));
                }
                if op == "or" && matches!(left, Value::Bool(true)) {
                    return Ok(Value::Bool(true));
                }
                let right = self.expression(b, env)?;
                // Preflight concatenation before it can double a large allocation.
                if op == "+" && matches!(left, Value::String(_) | Value::List(_)) {
                    let (mut bytes, mut items) =
                        (self.limits.data.max_bytes, self.limits.data.max_values);
                    for operand in [&left, &right] {
                        ebi_core::value_budget::charge(
                            operand,
                            &mut bytes,
                            &mut items,
                            self.limits.data.max_depth,
                        )
                        .map_err(self.err("S303", expr.span))?;
                    }
                }
                self.charge_work(
                    math::operations::binary_work(op, &left, &right) as u64,
                    expr.span,
                )?;
                math::operations::binary(op, left, right).map_err(self.err("S305", expr.span))
            }
            ExprKind::Conditional { condition, yes, no } => {
                let condition_value = self
                    .expression(condition, env)?
                    .boolean()
                    .map_err(|error| self.error("S301", error, condition.span))?;
                self.expression(if condition_value { yes } else { no }, env)
            }
            ExprKind::Member(base, name) => {
                if let ExprKind::Name(alias) = &base.kind
                    && let Some(Binding::Module(module)) = env.get(alias)
                {
                    let binding = self
                        .globals
                        .get(module)
                        .and_then(|scope| scope.get(name))
                        .cloned()
                        .ok_or_else(|| {
                            self.error(
                                "S120",
                                format!("module '{alias}' has no export '{name}'"),
                                expr.span,
                            )
                        })?;
                    return self.binding_value(&binding, expr.span);
                }
                let value = self.expression(base, env)?;
                match value {
                    Value::DataFrame(frame) if name == "columns" => {
                        Ok(Value::List(ebi_core::List::typed(
                            Type::String,
                            frame
                                .schema
                                .keys()
                                .map(|name| Value::String(name.clone().into()))
                                .collect(),
                        )))
                    }
                    Value::Record(fields) => fields.get(name).cloned().ok_or_else(|| {
                        self.error("S305", format!("missing field '{name}'"), expr.span)
                    }),
                    Value::Fraction(value) => {
                        let magnitude = if name == "numerator" {
                            *value
                                .numer()
                                .ok_or_else(|| self.error("S305", "invalid fraction", expr.span))?
                        } else {
                            *value
                                .denom()
                                .ok_or_else(|| self.error("S305", "invalid fraction", expr.span))?
                        };
                        let mut n = Fraction::from(magnitude);
                        if name == "numerator" && value < Fraction::from(0) {
                            n = -n;
                        }
                        Ok(Value::scalar(n))
                    }
                    Value::Element(element) => {
                        if name == "id" {
                            return Ok(Value::String(element.id.clone().into()));
                        }
                        let property = Property::from_name(name).ok_or_else(|| {
                            self.error(
                                "S305",
                                format!("unknown element property '{name}'"),
                                expr.span,
                            )
                        })?;
                        self.observe_signal_sample();
                        if let Some(node) = self.animation.reactive.binding(&element.id, property) {
                            let cells = self
                                .animation
                                .reactive
                                .cell_dependencies(node)
                                .map_err(|error| self.error("S140", error, expr.span))?;
                            for cell in &cells {
                                self.refresh_cell(*cell, expr.span)?;
                            }
                            if let Some(frame) = self.signal_frames.last_mut() {
                                frame.dependencies.extend(cells);
                            }
                        }
                        if let Some(frame) = self.signal_frames.last_mut() {
                            frame.temporal = true;
                        }
                        self.animation
                            .sample_property(&element, property, self.cursor)
                            .map_err(self.err("S305", expr.span))
                    }
                    Value::Array { shape, .. } if name == "shape" => Ok(Value::List(
                        shape.into_iter().map(|n| Value::scalar(n as u64)).collect(),
                    )),
                    _ => Err(self.error("S305", format!("value has no field '{name}'"), expr.span)),
                }
            }
            ExprKind::Index(base, index) => {
                let value = self.expression(base, env)?;
                if let Value::DataFrame(frame) = &value {
                    let index = self.expression(index, env)?;
                    return self.frame_index(frame, index, expr.span);
                }
                if matches!(value, Value::Dict(_) | Value::Data(_)) {
                    let key = self.expression(index, env)?;
                    let result = value.lookup(&key).map_err(|e| {
                        self.error("S308", format!("{}: {e}", access_path(expr)), index.span)
                    })?;
                    return if let Value::Some(value) = result {
                        Ok(value.as_ref().clone())
                    } else {
                        let format_keys = |keys: Vec<&String>| {
                            format!(
                                "available keys: {}",
                                keys.into_iter()
                                    .take(12)
                                    .map(|k| format!("{k:?}"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        let available = match &value {
                            Value::Dict(entries) => format_keys(entries.keys().collect()),
                            Value::Data(data) if data.is_object() => {
                                format_keys(data.as_object().expect("object").keys().collect())
                            }
                            Value::Data(data) if data.is_array() => {
                                format!("array has {} items", data.as_array().expect("array").len())
                            }
                            _ => String::new(),
                        };
                        Err(self.error("S308",format!("{}: missing key or index {}; {available}. Use get(value, key) for an optional lookup.",access_path(expr),ebi_data::to_json(&key).map_err(|e|self.error("S305",e,index.span))?),index.span))
                    };
                }
                let direct = crate::list_functions::constant_count(Some(index), None)
                    .and_then(|index| {
                        self.current_module()
                            .and_then(|module| {
                                module
                                    .checked
                                    .result_types
                                    .get(&(base.span.start, base.span.end))
                            })
                            .and_then(|ty| ty.fixed_index(index).ok().flatten())
                    })
                    .is_some();
                let index = self
                    .expression(index, env)?
                    .number()
                    .and_then(Number::usize)
                    .map_err(self.err("S305", expr.span))?;
                let item = value
                    .list()
                    .map_err(self.err("S305", expr.span))?
                    .get(index)
                    .cloned();
                if direct {
                    item.ok_or_else(|| {
                        self.error(
                            "S305",
                            "fixed List cardinality changed after type checking",
                            expr.span,
                        )
                    })
                } else {
                    Ok(Value::opt(item))
                }
            }
            ExprKind::Call {
                callee,
                args,
                markup,
                ..
            } => {
                let authored_args = args;
                let args = self.call_arguments(&self.module, expr, args);
                if let Some(value) = self.measure_animation_call(callee, args, env, expr.span)? {
                    return Ok(value);
                }
                if let Some(value) = self.staged_code_range(expr, env)? {
                    return Ok(value);
                }
                let mut receiver = None;
                let native = if let Some(builtin) = prelude::qualified_builtin(callee) {
                    Some(builtin.name.to_owned())
                } else {
                    match &callee.kind {
                        ExprKind::Name(name) if self.builtin(name).is_some() => Some(name.clone()),
                        ExprKind::Member(base, _)
                            if self.checked_native_method(callee.span).is_some() =>
                        {
                            let name = self
                                .checked_native_method(callee.span)
                                .expect("checked method")
                                .name
                                .clone();
                            receiver = Some(self.expression(base, env)?);
                            Some(name)
                        }
                        ExprKind::Member(base, name)
                            if prelude::builtin(name)
                                .is_some_and(|v| v.result == Type::Predicate) =>
                        {
                            let value = self.expression(base, env)?;
                            if matches!(value, Value::Element(_)) {
                                receiver = Some(value);
                                Some(name.clone())
                            } else {
                                None
                            }
                        }
                        _ => None,
                    }
                };
                if let Some(name) = native {
                    if let Some(builtin) = prelude::builtin(&name).filter(|builtin| {
                        matches!(builtin.execute, prelude::Execution::CellAnimation)
                    }) {
                        return self.cell_animation(builtin, args, env, expr.span);
                    }
                    let receiver_expr = match &callee.kind {
                        ExprKind::Member(base, _) if receiver.is_some() => Some(base.as_ref()),
                        _ => None,
                    };
                    let has_receiver = receiver.is_some();
                    let mut evaluated = vec![];
                    if let Some(receiver) = receiver {
                        evaluated.push((None, receiver));
                    }
                    let background = self.host.is_none() && name == "bg";
                    let retaining = background
                        || prelude::builtin(&name)
                            .is_some_and(|builtin| builtin.result == Type::Element);
                    let mut observed = Vec::with_capacity(if retaining { args.len() } else { 0 });
                    for (label, argument) in args {
                        let value = if retaining {
                            self.signal_observations
                                .push((true, ObservedSignals::default()));
                            let result = self.expression(argument, env);
                            observed.push(
                                self.signal_observations
                                    .pop()
                                    .expect("active argument observations")
                                    .1,
                            );
                            result?
                        } else {
                            self.expression(argument, env)?
                        };
                        evaluated.push((label.clone(), value));
                    }
                    self.infer_constructor_id(&name, args, &mut evaluated, expr.span);
                    let metadata = (retaining && !background).then(|| {
                        let binding_name = self
                            .named_constructor
                            .as_ref()
                            .filter(|(offset, _)| *offset == expr.span.start)
                            .map(|(_, binding)| binding.as_str());
                        Self::extract_element_metadata(
                            &name,
                            authored_args,
                            &evaluated,
                            has_receiver,
                            markup.as_deref(),
                            binding_name,
                        )
                    });
                    let (value, static_args) = self.native(&name, evaluated, expr.span)?;
                    if let Some(metadata) = metadata {
                        self.record_element_metadata(&value, metadata, expr.span)?;
                    }
                    if background {
                        self.retain_background_signal(&args[0].1, &observed[0], env)?;
                    } else if retaining {
                        self.retain_constructor_signals(
                            &name,
                            &value,
                            args,
                            &observed,
                            env,
                            reactive_animation::Constructor {
                                receiver: receiver_expr,
                                static_args,
                                span: expr.span,
                            },
                        )?;
                    }
                    return Ok(value);
                }
                // Signals sampled by a native element property are observed in
                // that constructor's argument scope. Samples here can instead
                // choose which element the factory returns.
                let sampled_before = self
                    .signal_observations
                    .last()
                    .map(|(_, scope)| scope.sampled);
                let Value::Function { key, .. } = self.expression(callee, env)? else {
                    return self.fail("S305", "expected callable function", expr.span);
                };

                let result = self.with_reactive_scope(|rt| {
                    let group = rt.function_group(&key).cloned();
                    let partial = rt
                        .checked()
                        .is_some_and(|c| c.partial_calls.contains(&span_key(expr.span)));
                    if partial && group.is_none() {
                        return Err(rt.error(
                            "S124",
                            "partial application requires a declared function",
                            expr.span,
                        ));
                    }
                    let parameters: Vec<_> =
                        group.iter().flat_map(|g| g.unbound_parameters()).collect();
                    let mut evaluated = Vec::with_capacity(args.len());
                    for (index, (label, value)) in args.iter().enumerate() {
                        let param = match label {
                            Some(l) => parameters.iter().copied().find(|p| &p.name == l),
                            None => parameters.get(index).copied(),
                        };
                        let value = if let Some(p) = param.filter(|p| p.kind == BindingKind::Sig) {
                            let ty = rt.parameter_type(&key, &p.name, expr.span)?;
                            rt.capture_signal(value, env, &ty)?
                        } else {
                            rt.expression(value, env)?
                        };
                        evaluated.push((label.clone(), value));
                    }
                    if let Some(ty) = rt.constructors.get(&key).cloned() {
                        return rt.eval_constructor(&key, ty, &evaluated, expr.span);
                    }
                    if partial {
                        rt.partial_application(
                            &key,
                            &group.expect("checked function group"),
                            evaluated,
                            expr.span,
                        )
                    } else {
                        rt.invoke(&key, &evaluated, expr.span)
                    }
                });
                if matches!(&result, Ok(Value::Element(_)))
                    && let Some((true, scope)) = self.signal_observations.last_mut()
                    && sampled_before == Some(scope.sampled)
                {
                    scope.fixed_children.insert(expr.cache_id);
                }
                result
            }
        }
    }
    fn eval_constructor(
        &self,
        key: &str,
        ty: Type,
        evaluated: &[(Option<String>, Value)],
        span: Span,
    ) -> Result<Value, Diagnostic> {
        match ty {
            Type::Record(fields) => {
                let ordered = order_values(evaluated, fields.keys());
                let out = fields
                    .into_iter()
                    .map(|(name, ty)| {
                        let val = ordered.get(&name).ok_or_else(|| {
                            self.error("S305", format!("missing field '{name}'"), span)
                        })?;
                        Ok((name, self.typed_value(val, &ty, span)?))
                    })
                    .collect::<Result<Values, Diagnostic>>()?;
                Ok(Value::Record(out))
            }
            Type::Enum { ref variants, .. } => {
                let tag = key
                    .rsplit('.')
                    .next()
                    .ok_or_else(|| self.error("S305", "invalid variant constructor", span))?
                    .to_string();
                let names: Vec<_> = (0..variants[&tag].len())
                    .map(|i| format!("value{i}"))
                    .collect();
                let mut ordered = order_values(evaluated, &names);
                let fields = names
                    .iter()
                    .zip(&variants[&tag])
                    .map(|(name, ty)| {
                        let val = ordered.remove(name).expect("checked enum argument");
                        self.typed_value(&val, ty, span)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Value::Variant {
                    ty: ty.into(),
                    tag,
                    fields: fields.into(),
                })
            }
            _ => Err(self.error("S305", "type is not constructible", span)),
        }
    }
    fn invoke_sample(
        &mut self,
        key: &str,
        values: &[Value],
        span: Span,
        operation: &str,
        index: usize,
    ) -> Result<Value, Diagnostic> {
        let evaluated: Vec<_> = values.iter().cloned().map(|v| (None, v)).collect();
        self.with_reactive_scope(|rt| {
            rt.identity
                .push(format!("{operation}{}:{index}", rt.instance_site(span)));
            let result = rt.invoke(key, &evaluated, span);
            rt.identity.pop();
            result
        })
    }

    fn invoke(
        &mut self,
        key: &str,
        evaluated: &[(Option<String>, Value)],
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let group = self
            .function_group(key)
            .cloned()
            .ok_or_else(|| self.error("S305", format!("unknown function '{key}'"), span))?;
        self.observe_bound_signals(&group.bound);
        let active_key = group.definition.as_deref().unwrap_or(key);
        if self.active_calls.iter().any(|active| active == active_key) {
            return self.fail(
                "S111",
                format!("recursive call to '{key}' is forbidden; use bounded for/repeat"),
                span,
            );
        }
        if self.depth >= self.limits.max_call_depth {
            return self.fail("S303", "bounded function call depth exceeded", span);
        }
        let mut ordered = order_values(
            evaluated,
            group.unbound_parameters().map(|p| p.name.as_str()),
        );
        ordered.extend(
            group
                .bound
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        );
        let bindings = self.call_type_bindings(span, &group.types);
        let (function, implicit_arguments) =
            self.select_function(&group, &ordered, &bindings, span)?;
        self.record_function(key, &group);
        let call_site = self.instance_site(span);
        let caller = self.source_location(span);
        let mut scope = self.function_scope(&group, &function.module);
        let result = self.with_module_types(function.module.clone(), bindings, |rt| {
            rt.depth += 1;
            rt.identity.push(format!("{}@{}", function.name, call_site));
            rt.source_calls.push_back(caller);
            let inner = (|| -> Result<Option<Value>, Diagnostic> {
                let sig = rt.function_signature(&function).cloned();
                for parameter in &function.parameters {
                    let name = &parameter.name;
                    let parameter_type = sig
                        .as_ref()
                        .and_then(|s| s.parameters.iter().find(|p| p.name == *name))
                        .map(|p| p.ty.substitute(&rt.type_bindings));
                    let value = if let Some(value) = ordered.get(name) {
                        value.clone()
                    } else if let Some(default) = &parameter.default {
                        if parameter.kind == BindingKind::Sig {
                            let ty = parameter_type.as_ref().ok_or_else(|| {
                                rt.error("S140", "missing checked sig parameter", span)
                            })?;
                            rt.capture_signal(default, &scope, ty)?
                        } else {
                            rt.expression(default, &scope)?
                        }
                    } else {
                        return Err(rt.error("S305", format!("missing argument '{name}'"), span));
                    };
                    if parameter.kind == BindingKind::Sig {
                        let Value::Signal(signal) = value else {
                            return Err(rt.error(
                                "S140",
                                "sig parameter requires a captured signal",
                                span,
                            ));
                        };
                        scope.insert(name.clone(), Binding::Reactive(signal.id));
                        continue;
                    }
                    let value = rt.sample_signal(value, span)?;
                    let converted = implicit_arguments.iter().find(|(arg, _)| arg == name);
                    let value = if let Some((_, converted)) = converted {
                        converted.clone()
                    } else if let Some(ty) = &parameter_type
                        && group.clauses.len() == 1
                        && ordered.contains_key(name)
                    {
                        math::cast::coerce_value(ty, value, math::cast::CastContext::Argument)
                            .map_err(rt.err("S305", span))?
                    } else {
                        value
                    };
                    let value = match &parameter_type {
                        Some(ty) => rt.typed_value(&value, ty, span)?,
                        None => value,
                    };
                    if parameter.kind == BindingKind::Mut {
                        let ty = parameter_type.unwrap_or_else(|| value.ty());
                        let id = rt.insert_cell(name, &ty, value, span)?;
                        scope.insert(name.clone(), Binding::Reactive(id));
                    } else {
                        scope.insert(name.clone(), value.into());
                    }
                }
                let live_return = sig.as_ref().and_then(|s| match s.result.as_ref() {
                    Type::Signal(inner) => Some(inner.substitute(&rt.type_bindings)),
                    _ => None,
                });
                let previous_signal_return = std::mem::replace(&mut rt.signal_return, live_return);
                let (memo_scope, memo_marker, memo_key, memo_hit) =
                    rt.memo_probe(&function, &group, &scope)?;
                let body_operations = rt.statistics.operations;
                rt.active_calls.push(active_key.to_owned());
                let result = if let Some(value) = memo_hit {
                    rt.statistics.reused_expressions += 1;
                    Ok(Some(value))
                } else {
                    rt.scoped_block(&function.body, &mut scope)
                };
                rt.active_calls.pop();
                rt.signal_return = previous_signal_return;
                let result = result.and_then(|value| {
                    let ty = sig.as_ref().map(|s| s.result.substitute(&rt.type_bindings));
                    value
                        .map(|v| match &ty {
                            Some(ty) => rt.typed_value(&v, ty, span),
                            None => Ok(v),
                        })
                        .transpose()
                })?;
                rt.memo_store(
                    &function,
                    &group,
                    (memo_scope, memo_marker, memo_key),
                    result.as_ref(),
                    body_operations,
                )?;
                Ok(result)
            })();
            rt.depth -= 1;
            rt.identity.pop();
            rt.source_calls.pop_back();
            inner
        })?;
        Ok(result.unwrap_or(Value::Unit))
    }
    fn check_elements(&self, span: Span) -> Result<(), Diagnostic> {
        let count = self.animation.element_count();
        if count > self.limits.max_elements {
            Err(self.error(
                "S303",
                format!(
                    "scene contains {} elements; limit {}",
                    count, self.limits.max_elements
                ),
                span,
            ))
        } else {
            Ok(())
        }
    }
}

fn order_values<S: AsRef<str>>(
    args: &[(Option<String>, Value)],
    parameters: impl IntoIterator<Item = S>,
) -> Values {
    let mut out = Values::new();
    let mut positional = parameters.into_iter();
    for (name, value) in args {
        if let Some(name) = name {
            out.insert(name.clone(), value.clone());
        } else if let Some(name) = positional.next() {
            out.insert(name.as_ref().to_owned(), value.clone());
        }
    }
    out
}

fn cacheable(expr: &Expr) -> bool {
    let mut ok = true;
    expr.visit_while(&mut |node| {
        ok &= match &node.kind {
            ExprKind::Call { callee, .. } => matches!(
                &callee.kind,
                ExprKind::Name(name) if prelude::builtin(name).is_some_and(|v| {
                    v.capabilities().is_pure()
                        && v.result != Type::Animation
                        && matches!(v.execute, prelude::Execution::Native(_))
                })
            ),
            // Recording metadata and override dependencies is part of evaluating an input.
            // Cache its pure default, but never skip this boundary or an enclosing expression.
            ExprKind::Function(_)
            | ExprKind::Reflect { .. }
            | ExprKind::Member(_, _)
            | ExprKind::Index(_, _) => false,
            _ => true,
        };
        ok
    });
    ok
}
fn access_path(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Name(name) => name.clone(),
        ExprKind::Index(base, key) => format!(
            "{}[{}]",
            access_path(base),
            match &key.kind {
                ExprKind::String(s) => format!("{s:?}"),
                ExprKind::Number(n) => n.clone(),
                _ => "key".into(),
            }
        ),
        _ => "data".into(),
    }
}
