//! Persistent lexical cells and memoized, dynamically tracked signal values.
use super::*;
pub(super) type Id = u64;
#[derive(Clone, serde::Serialize)]
pub(super) enum Binding {
    Value(Value),
    Reactive(Id),
    Deferred(Id),
    Module(String),
}
impl Binding {
    pub(super) fn reactive_id(&self) -> Option<Id> {
        match self {
            Self::Reactive(id) | Self::Deferred(id) => Some(*id),
            Self::Value(Value::Signal(signal)) => Some(signal.id),
            _ => None,
        }
    }
    pub(super) fn is_dynamic(&self) -> bool {
        match self {
            Self::Reactive(_) | Self::Deferred(_) | Self::Module(_) => true,
            Self::Value(value) => value.ty().contains_signal(),
        }
    }
}
impl From<Value> for Binding {
    fn from(value: Value) -> Self {
        Self::Value(value)
    }
}
#[derive(Clone, serde::Serialize)]
pub(super) struct Cell {
    pub value: Value,
    pub ty: Arc<Type>,
    pub name: String,
    pub module: String,
    pub span: Span,
    pub sampled_at: Option<Fraction>,
}
#[derive(Clone, serde::Serialize)]
pub(super) struct Signal {
    pub frozen_at: Option<Fraction>,
    pub expression: Arc<Expr>,
    pub scope: Env,
    pub module: String,
    pub name: String,
    pub span: Span,
    pub ty: Arc<Type>,
    pub types: TypeBindings,
    pub identity: Vec<String>,
    #[serde(skip)]
    pub source_calls: imbl::Vector<crate::SourceLocation>,
    pub cached: Option<Value>,
    pub dependencies: imbl::OrdSet<Id>,
    pub dirty: bool,
    pub temporal: bool,
    pub sampled_at: Option<Fraction>,
}
impl Signal {
    pub(super) fn fresh_value(&self, time: Fraction) -> Option<&Value> {
        (!self.dirty && (!self.temporal || self.sampled_at == Some(time)))
            .then_some(self.cached.as_ref())
            .flatten()
    }
}
#[derive(Clone, serde::Serialize)]
pub(super) enum Node {
    Cell(Cell),
    Signal(Signal),
}
impl Node {
    pub(super) fn ty(&self) -> &Arc<Type> {
        match self {
            Self::Cell(cell) => &cell.ty,
            Self::Signal(signal) => &signal.ty,
        }
    }
    pub(super) fn meta(&self) -> (&Arc<Type>, &String, Span) {
        match self {
            Self::Cell(cell) => (&cell.ty, &cell.module, cell.span),
            Self::Signal(signal) => (&signal.ty, &signal.module, signal.span),
        }
    }
}
#[derive(Clone, Default, serde::Serialize)]
pub(super) struct Store {
    pub next: Id,
    pub revision: u64,
    pub nodes: imbl::OrdMap<Id, Node>,
    dependents: imbl::OrdMap<Id, imbl::OrdSet<Id>>,
    edges: usize,
    retained: imbl::OrdSet<Id>,
    pub lowered: imbl::OrdMap<Id, usize>,
}
pub(super) struct Frame {
    pub id: Id,
    pub dependencies: imbl::OrdSet<Id>,
    pub temporal: bool,
}
impl Store {
    pub fn cached(
        &self,
        id: Id,
        time: Fraction,
        graph: &ebi_core::reactive::ReactiveGraph,
    ) -> Option<&Value> {
        let clean = |id: &Id| matches!(self.nodes.get(id), Some(Node::Cell(c)) if !graph.has_cell(*id) || c.sampled_at == Some(time));
        match self.nodes.get(&id)? {
            Node::Cell(cell) if clean(&id) => Some(&cell.value),
            Node::Signal(sig) if sig.dependencies.iter().all(clean) => sig.fresh_value(time),
            _ => None,
        }
    }
    pub fn cached_binding<'b>(
        &'b self,
        binding: &'b Binding,
        time: Fraction,
        graph: &ebi_core::reactive::ReactiveGraph,
    ) -> Option<&'b Value> {
        if let Some(id) = binding.reactive_id() {
            return self.cached(id, time, graph);
        }
        match binding {
            Binding::Value(value) => Some(value),
            _ => None,
        }
    }
    fn expect_cell(&self, id: Id) -> &Cell {
        match self.nodes.get(&id) {
            Some(Node::Cell(cell)) => cell,
            _ => unreachable!("live cell"),
        }
    }
    fn expect_cell_mut(&mut self, id: Id) -> &mut Cell {
        match self.nodes.get_mut(&id) {
            Some(Node::Cell(cell)) => cell,
            _ => unreachable!("live cell"),
        }
    }
    pub fn retain(&mut self, id: Id) {
        self.touch();
        let mut pending = vec![id];
        while let Some(id) = pending.pop() {
            if self.retained.contains(&id) {
                continue;
            }
            self.retained.insert(id);
            if let Some(Node::Signal(signal)) = self.nodes.get(&id) {
                pending.extend(signal.dependencies.iter().copied());
                pending.extend(signal.scope.values().filter_map(Binding::reactive_id));
            }
        }
    }
    pub fn touch(&mut self) {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("reactive revision counter overflow");
    }
    pub fn overhead(&self) -> usize {
        use std::mem::size_of;
        self.nodes
            .len()
            .saturating_mul(size_of::<Node>() + size_of::<Id>())
            + self.edges.saturating_mul(size_of::<Id>())
            + self
                .lowered
                .len()
                .saturating_mul(size_of::<Id>() + size_of::<usize>())
    }
    fn link(&mut self, id: Id, dependencies: imbl::OrdSet<Id>) {
        let previous = match self.nodes.get(&id) {
            Some(Node::Signal(signal)) => signal.dependencies.clone(),
            _ => return,
        };
        for cell in previous.iter().filter(|&c| !dependencies.contains(c)) {
            self.unlink(*cell, id);
        }
        for cell in dependencies.iter().filter(|&c| !previous.contains(c)) {
            self.dependents.entry(*cell).or_default().insert(id);
            self.edges += 1;
        }
        if let Some(Node::Signal(signal)) = self.nodes.get_mut(&id) {
            signal.dependencies = dependencies;
        }
    }
    fn unlink(&mut self, cell: Id, signal: Id) {
        if let Some(ids) = self.dependents.get_mut(&cell) {
            if ids.remove(&signal).is_some() {
                self.edges -= 1;
            }
            if ids.is_empty() {
                self.dependents.remove(&cell);
            }
        }
    }
    pub(super) fn remove_since(&mut self, first: Id) {
        let dead: Vec<_> = self
            .nodes
            .range(first..)
            .filter_map(|(id, _)| (!self.retained.contains(id)).then_some(*id))
            .collect();
        if !dead.is_empty() {
            self.touch();
        }
        for id in dead {
            if let Some(Node::Signal(signal)) = self.nodes.remove(&id) {
                for cell in &signal.dependencies {
                    self.unlink(*cell, id);
                }
            }
            if let Some(ids) = self.dependents.remove(&id) {
                self.edges -= ids.len();
            }
            self.lowered.remove(&id);
        }
    }
}
impl Runtime<'_, '_> {
    pub(super) fn check_reactive_capacity(
        &self,
        message: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if self.cp.reactive.nodes.len() >= self.limits.data.max_values {
            return self.fail("S303", message, span);
        }
        Ok(())
    }
    pub(super) fn binding_type_of(&self, binding: &Binding) -> Option<Type> {
        match binding {
            Binding::Value(value) => Some(value.ty()),
            Binding::Deferred(id) | Binding::Reactive(id) => self
                .cp
                .reactive
                .nodes
                .get(id)
                .map(|n| n.ty().as_ref().clone()),
            Binding::Module(_) => None,
        }
    }
    pub(super) fn binding_value(
        &mut self,
        binding: &Binding,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        match binding {
            Binding::Value(value) => self.sample_signal(value.clone(), span),
            Binding::Reactive(id) | Binding::Deferred(id) => self.read_reactive(*id, span),
            Binding::Module(module) => {
                let scope = self
                    .globals
                    .get(module)
                    .cloned()
                    .ok_or_else(|| self.error("S301", "imported module has no values", span))?;
                self.materialize(&scope, span).map(Value::Record)
            }
        }
    }
    pub(super) fn materialize(&mut self, env: &Env, span: Span) -> Result<Values, Diagnostic> {
        let mut values = Values::new();
        for (name, binding) in env {
            values.insert(name.clone(), self.binding_value(binding, span)?);
        }
        Ok(values)
    }
    pub(super) fn read_reactive(&mut self, id: Id, span: Span) -> Result<Value, Diagnostic> {
        self.observe_signal_sample();
        let node = self.cp.reactive.nodes.get(&id).ok_or_else(|| {
            self.error("S140", "reactive binding escaped its lexical scope", span)
        })?;
        match node {
            Node::Cell(_) => {
                self.refresh_cell(id, span)?;
                let value = self.cp.reactive.expect_cell(id).value.clone();
                if let Some(frame) = self.signal_frames.last_mut() {
                    frame.dependencies.insert(id);
                }
                Ok(value)
            }
            Node::Signal(signal) => {
                for dep in signal.dependencies.clone() {
                    self.refresh_cell(dep, span)?;
                }
                let Some(Node::Signal(signal)) = self.cp.reactive.nodes.get(&id).cloned() else {
                    unreachable!("live signal")
                };
                if self.signal_frames.iter().any(|f| f.id == id) {
                    let chain = self
                        .signal_frames
                        .iter()
                        .filter_map(|f| match self.cp.reactive.nodes.get(&f.id) {
                            Some(Node::Signal(s)) => Some(s.name.as_str()),
                            _ => None,
                        })
                        .chain(std::iter::once(signal.name.as_str()))
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    return self.fail("S141", format!("reactive dependency cycle: {chain}; remove the signal's dependency on itself, including through helper calls"), span);
                }
                let propagate = |frames: &mut [Frame], deps: imbl::OrdSet<Id>, temporal: bool| {
                    if let Some(parent) = frames.last_mut() {
                        parent.dependencies.extend(deps);
                        parent.temporal |= temporal;
                    }
                };
                if let Some(value) = signal.fresh_value(self.cursor) {
                    self.statistics.signal_cache_hits += 1;
                    propagate(
                        &mut self.signal_frames,
                        signal.dependencies.clone(),
                        signal.temporal,
                    );
                    return Ok(value.clone());
                }
                if self.signal_frames.len() >= self.limits.max_call_depth {
                    return self.fail(
                        "S303",
                        "signal dependency depth exceeds the bounded call-depth limit",
                        span,
                    );
                }
                self.signal_frames.push(Frame {
                    id,
                    dependencies: Default::default(),
                    temporal: false,
                });
                let prev_identity = std::mem::replace(&mut self.identity, signal.identity.clone());
                let prev_calls =
                    std::mem::replace(&mut self.source_calls, signal.source_calls.clone());
                let prev_name = self
                    .named_constructor
                    .replace((signal.expression.span.start, signal.name.clone()));
                let prev_time = self.cursor;
                if let Some(time) = signal.frozen_at {
                    self.cursor = time;
                }
                let result =
                    self.with_module_types(signal.module.clone(), signal.types.clone(), |rt| {
                        rt.expression(&signal.expression, &signal.scope)
                    });
                self.cursor = prev_time;
                self.identity = prev_identity;
                self.source_calls = prev_calls;
                self.named_constructor = prev_name;
                let mut frame = self.signal_frames.pop().expect("active signal frame");
                let value = self.validated_value(
                    result?,
                    &signal.ty,
                    &format!("signal '{}'", signal.name),
                    signal.span,
                )?;
                self.record_element_binding_name(&value, &signal.name, signal.span)?;
                frame.dependencies = frame
                    .dependencies
                    .into_iter()
                    .filter(|id| matches!(self.cp.reactive.nodes.get(id), Some(Node::Cell(_))))
                    .collect();
                self.cp.reactive.link(id, frame.dependencies.clone());
                self.retain_binding_value(&value, signal.span)?;
                if let Some(Node::Signal(current)) = self.cp.reactive.nodes.get_mut(&id) {
                    current.cached = Some(value.clone());
                    current.dirty = false;
                    current.temporal = frame.temporal;
                    current.sampled_at = Some(self.cursor);
                }
                propagate(&mut self.signal_frames, frame.dependencies, frame.temporal);
                self.cp.reactive.touch();
                if signal.frozen_at.is_some() {
                    self.statistics.forced_values += 1;
                } else {
                    self.statistics.signal_evaluations += 1;
                }
                Ok(value)
            }
        }
    }
    pub(super) fn declare_reactive(
        &mut self,
        name: &str,
        kind: BindingKind,
        expr: &Expr,
        env: &Env,
        span: Span,
    ) -> Result<Binding, Diagnostic> {
        self.check_reactive_capacity(
            "live reactive bindings exceed the configured data-value limit; reduce retained signals/cells or loop output",
            span,
        )?;
        let ty = self.binding_type(span)?;
        if kind == BindingKind::Sig && self.call_returns_signal(expr) {
            let Value::Signal(signal) = self.capture_signal(expr, env, &ty)? else {
                unreachable!("checked signal factory")
            };
            return Ok(Binding::Reactive(signal.id));
        }
        let id = if kind == BindingKind::Mut || matches!(expr.kind, ExprKind::Reflect { .. }) {
            let value = self.expression(expr, env)?;
            let value =
                self.validated_value(value, &ty, &format!("mutable binding '{name}'"), span)?;
            self.record_element_binding_name(&value, name, span)?;
            self.insert_cell(name, &ty, value, span)?
        } else {
            let scope = signals::capture_scope(expr, env);
            self.insert_signal(name, expr, scope, ty, None, span)?
        };
        Ok(Binding::Reactive(id))
    }
    pub(super) fn assign(
        &mut self,
        name: &str,
        expr: &Expr,
        env: &Env,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let binding = env.get(name).cloned().ok_or_else(|| {
            self.error("S120", format!("unknown assignment target '{name}'"), span)
        })?;
        let Binding::Reactive(id) = binding else {
            return self.fail(
                "S140",
                format!("'{name}' is immutable; declare it with mut to allow assignment"),
                span,
            );
        };
        self.refresh_cell(id, span)?;
        let Some(Node::Cell(cell)) = self.cp.reactive.nodes.get(&id) else {
            return self.fail(
                "S140",
                format!("'{name}' is a read-only signal; assign to its mut inputs instead"),
                span,
            );
        };
        let list = matches!(cell.value, Value::List(_));
        let ty = cell.ty.clone();
        let timed = self.animation.reactive.has_cell(id) || self.animation.list_views.has_cell(id);
        if timed {
            if list {
                self.ensure_list_cell(id, span)?;
            } else if !self.animation.reactive.has_cell(id) {
                self.ensure_animated_cell(id, span)?;
            }
        }
        // Fully evaluate and validate against the old store before committing the write.
        let value = self
            .expression(expr, env)?
            .with_type(&ty)
            .map_err(self.err("S140", span))?;
        self.refresh_cell(id, span)?;
        let delta = if self.list_edit.is_some() {
            let current = self.cp.reactive.expect_cell(id).value.clone();
            self.take_list_edit(name, expr, &current, &value, &ty)
        } else {
            None
        };
        if delta.is_none() {
            validate_value(&ty, &value)
                .map_err(|e| self.error("S140", format!("cannot assign '{name}': {e}"), span))?;
        }
        let unchanged = match (self.cp.reactive.nodes.get(&id), &value, &delta) {
            (Some(Node::Cell(c)), Value::List(v), Some(d)) if d.cow_bytes == 0 => {
                matches!(&c.value, Value::List(cur) if cur.values.ptr_eq(&v.values) || cur == v)
            }
            (_, _, Some(_)) => false,
            (Some(Node::Cell(c)), value, None) => c.value == *value,
            _ => false,
        };
        // Entry animations are laid out after evaluation. Put writes to live
        // scalar inputs in that sequence while keeping eager reads up to date.
        let planned = !list
            && self.animation.reactive.has_cell(id)
            && self.root_active
            && !self.cp.outputs.is_empty();
        // Earlier animation values can change the cell by the time this
        // assignment runs, even when its eager value already matches.
        if unchanged && !planned {
            self.statistics.unchanged_writes += 1;
            return Ok(());
        }
        if let Some(delta) = &delta {
            self.retain_list_edit(delta, span)?;
        } else {
            self.retain_binding_value(&value, span)?;
        }
        if list && timed {
            self.write_list_assignment(id, &value, delta.as_ref().map(|d| &d.edit), span)?;
        } else if planned {
            let plan = self.cell_plan(id, value.clone(), 0.into(), Easing::Linear, None, span);
            self.collect_plan(plan, span)?;
        } else if self.animation.reactive.has_cell(id) {
            self.animation
                .reactive
                .write_cell(id, self.cursor, value.clone())
                .map_err(self.err("S140", span))?;
        }
        let current = self.cp.reactive.expect_cell_mut(id);
        current.value = value;
        current.sampled_at = Some(self.cursor);
        self.invalidate_cell(id);
        self.cp.reactive.touch();
        self.statistics.mutable_writes += 1;
        Ok(())
    }
    pub(super) fn binding_type(&self, span: Span) -> Result<Type, Diagnostic> {
        self.checked()
            .and_then(|c| c.binding_types.get(&span.start))
            .map(|ty| ty.substitute(&self.type_bindings))
            .ok_or_else(|| self.error("S140", "binding is missing its checked static type", span))
    }
    pub(super) fn refresh_cell(&mut self, id: Id, span: Span) -> Result<(), Diagnostic> {
        let Some(Node::Cell(cell)) = self.cp.reactive.nodes.get(&id) else {
            return Ok(());
        };
        if cell.sampled_at == Some(self.cursor) {
            return Ok(());
        }
        let value = if self.animation.list_views.has_cell(id) {
            Value::List(
                self.animation
                    .sample_list(id, self.cursor)
                    .map_err(self.err("S140", span))?
                    .expect("registered list channel"),
            )
        } else if self.animation.reactive.has_cell(id) {
            self.animation
                .reactive
                .sample_cell(id, self.cursor)
                .map_err(self.err("S140", span))?
        } else {
            return Ok(());
        };
        let cell = self.cp.reactive.expect_cell_mut(id);
        let changed = cell.value != value;
        cell.value = value;
        cell.sampled_at = Some(self.cursor);
        self.cp.reactive.touch();
        if changed {
            self.invalidate_cell(id);
        }
        Ok(())
    }
    fn invalidate_cell(&mut self, id: Id) {
        if let Some(dependents) = self.cp.reactive.dependents.get(&id).cloned() {
            for signal in dependents {
                if let Some(Node::Signal(s)) = self.cp.reactive.nodes.get_mut(&signal)
                    && !s.dirty
                {
                    s.dirty = true;
                    self.statistics.signal_invalidations += 1;
                }
            }
        }
    }
    pub(super) fn retain_binding_value(
        &mut self,
        value: &Value,
        span: Span,
    ) -> Result<(), Diagnostic> {
        match value {
            Value::Signal(signal) => self.cp.reactive.retain(signal.id),
            Value::DataFrame(frame) => {
                return frame
                    .retain(
                        &mut self.cp.retained_frames,
                        &mut self.cp.retained_bytes,
                        &mut self.cp.retained_items,
                    )
                    .map_err(self.err("S303", span));
            }
            Value::Series(series) => {
                series
                    .frame
                    .retain(
                        &mut self.cp.retained_frames,
                        &mut self.cp.retained_bytes,
                        &mut self.cp.retained_items,
                    )
                    .map_err(self.err("S303", span))?;
                self.charge_retained_bytes(
                    series.expression_bytes,
                    "retained Series byte budget exceeded",
                    span,
                )?;
                return self.charge_retained_items(
                    series.nodes,
                    "retained Series value budget exceeded",
                    span,
                );
            }
            _ => {}
        }
        ebi_core::value_budget::charge_with_budget(
            value,
            &mut self.cp.retained_bytes,
            &mut self.cp.retained_items,
            self.limits.data.max_depth,
            &mut self.cp.retained_resources,
        )
        .map_err(|e| self.error("S303", format!("preparation binding budget: {e}"), span))
    }
    pub(super) fn scoped_block(
        &mut self,
        body: &[Statement],
        env: &mut Env,
    ) -> Result<Option<Value>, Diagnostic> {
        self.with_reactive_scope(|rt| rt.block(body, env, false))
    }
    pub(super) fn instance_site(&self, span: Span) -> String {
        self.instance_paths
            .get(&self.module)
            .and_then(|paths| paths.get(&span.start))
            .map_or_else(
                || format!("{}::expression", self.module),
                |path| format!("{}::{path}", self.module),
            )
    }
    pub(super) fn expression_mutates(&self, expr: &Expr) -> bool {
        let Some(checked) = self.checked() else {
            return true;
        };
        let mut mutates = false;
        expr.visit_while(&mut |expr| {
            if self.observed_signal(expr).is_some() {
                return false;
            }
            if let ExprKind::Call { callee, args, .. } = &expr.kind
                && !checked.partial_calls.contains(&span_key(expr.span))
            {
                let args = checked.call_arguments(expr.span, args);
                mutates |= crate::analysis::lookup(callee, checked)
                    .is_some_and(|ty| ty.signatures().iter().any(|s| s.mutates))
                    || crate::timing::builtin_call(callee, args, &checked.native_methods)
                        .is_some_and(|call| {
                            call.capabilities(checked)
                                .contains(ebi_core::FnCapability::Mut)
                                || crate::list_functions::callback_type(&call, checked)
                                    .is_some_and(|ty| ty.signatures().iter().any(|s| s.mutates))
                        });
            }
            !mutates
        });
        mutates
    }
}

pub(super) fn instance_paths(module: &Module) -> BTreeMap<usize, String> {
    fn expression(expr: &Expr, path: &str, out: &mut BTreeMap<usize, String>) {
        let mut index = 0;
        expr.visit_while(&mut |expr| {
            if let ExprKind::Function(decl) = &expr.kind {
                function(decl, &format!("{path}.closure{index}"), out);
                index += 1;
            }
            if matches!(expr.kind, ExprKind::Call { .. }) {
                out.insert(expr.span.start, format!("{path}.call{index}"));
                index += 1;
            }
            true
        });
    }
    fn function(statement: &Statement, path: &str, out: &mut BTreeMap<usize, String>) {
        let StatementKind::Function {
            parameters, body, ..
        } = &statement.kind
        else {
            unreachable!("function AST")
        };
        for p in parameters {
            if let Some(value) = &p.default {
                expression(value, &format!("{path}.{}", p.name), out);
            }
        }
        block(body, path, out);
    }
    fn block(body: &[Statement], parent: &str, out: &mut BTreeMap<usize, String>) {
        for (index, statement) in body.iter().enumerate() {
            let path = format!("{parent}.{index}");
            match &statement.kind {
                StatementKind::Bind { value, .. }
                | StatementKind::Assign { value, .. }
                | StatementKind::Expr(value)
                | StatementKind::Return(Some(value)) => expression(value, &path, out),
                StatementKind::Function { name, .. } => {
                    function(statement, &format!("fn.{name}"), out);
                }
                StatementKind::If { condition, yes, no } => {
                    expression(condition, &path, out);
                    block(yes, &format!("{path}.yes"), out);
                    block(no, &format!("{path}.no"), out);
                }
                StatementKind::For { iterable, body, .. } => {
                    out.insert(statement.span.start, path.clone());
                    expression(iterable, &format!("{path}.items"), out);
                    block(body, &path, out);
                }
                StatementKind::Repeat { count, body } => {
                    out.insert(statement.span.start, path.clone());
                    expression(count, &format!("{path}.count"), out);
                    block(body, &path, out);
                }
                StatementKind::Match { value, cases } => {
                    expression(value, &path, out);
                    for (i, case) in cases.iter().enumerate() {
                        block(&case.body, &format!("{path}.case{i}"), out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = BTreeMap::new();
    block(&module.statements, "root", &mut out);
    out
}
