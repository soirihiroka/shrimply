//! Read-only, structurally shared signal arguments and escaping return values.
use super::*;
use reactive::{Cell, Node as Stored, Signal};

impl Runtime<'_, '_> {
    fn charge_signal_metadata(
        &mut self,
        name: &str,
        expr: &Expr,
        scope: &Env,
        ty: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        use std::mem::size_of;
        self.charge_capture_types(span)?;
        self.charge_type(ty, span)?;
        let metadata = serde_json::to_vec(expr)
            .map_err(|e| self.error("S303", e.to_string(), span))?
            .len()
            .saturating_add(
                scope
                    .len()
                    .saturating_mul(size_of::<Binding>() + size_of::<String>()),
            )
            .saturating_add(scope.keys().map(String::len).sum::<usize>())
            .saturating_add(
                self.identity
                    .iter()
                    .map(|p| p.len() + size_of::<String>())
                    .sum::<usize>(),
            )
            .saturating_add(name.len() + self.module.len())
            .saturating_add(self.source_calls.len() * size_of::<crate::SourceLocation>())
            .saturating_add(size_of::<Signal>());
        self.charge_retained_bytes(
            metadata,
            "signal metadata exceeds the configured retained-data budget",
            span,
        )?;
        self.charge_retained_items(
            1,
            "signal metadata exceeds the configured retained-value budget",
            span,
        )
    }
    pub(super) fn observed_signal(&self, expr: &Expr) -> Option<ebi_core::SignalRef> {
        let (false, observed) = self.signal_observations.last()? else {
            return None;
        };
        observed
            .returned
            .get(&(self.module.clone(), expr.span.start, expr.span.end))
            .cloned()
    }
    pub(super) fn observe_bound_signals(&mut self, bound: &Values) {
        if let Some((true, observed)) = self.signal_observations.last_mut() {
            observed.bound |= bound.values().any(|v| matches!(v, Value::Signal(_)));
        }
    }
    pub(super) fn observe_signal_sample(&mut self) {
        if let Some((true, observed)) = self.signal_observations.last_mut() {
            observed.sampled += 1;
        }
    }
    pub(super) fn has_live_observation(&self, expr: &Expr) -> bool {
        let mut live = false;
        expr.visit_while(&mut |expr| {
            if let Some(signal) = self.observed_signal(expr) {
                live |= match self.cp.reactive.nodes.get(&signal.id) {
                    Some(Stored::Signal(s)) => {
                        s.temporal || !s.dependencies.is_empty() || s.cached.is_none()
                    }
                    _ => true,
                };
                return false;
            }
            !live
        });
        live
    }
    pub(super) fn sample_signal(
        &mut self,
        mut value: Value,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        for _ in 0..self.limits.max_call_depth {
            let Value::Signal(signal) = value else {
                return Ok(value);
            };
            value = self.read_reactive(signal.id, span)?;
        }
        Err(self.error(
            "S140",
            "signal handle dependency depth exceeds the configured call-depth limit",
            span,
        ))
    }
    pub(super) fn expression(&mut self, expr: &Expr, env: &Env) -> Result<Value, Diagnostic> {
        let value = match self.observed_signal(expr) {
            Some(signal) => Value::Signal(signal),
            None => self.expression_raw(expr, env)?,
        };
        let value = self.sample_signal(value, expr.span)?;
        self.contextual_value(value, expr.span)
    }
    pub(super) fn parameter_type(
        &self,
        key: &str,
        name: &str,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let group = self
            .function_group(key)
            .ok_or_else(|| self.error("S140", "unknown signal helper", span))?;
        let subs = self.call_type_bindings(span, &group.types);
        let types = group
            .clauses
            .iter()
            .filter_map(|f| self.function_signature(f))
            .filter_map(|s| {
                s.parameters
                    .iter()
                    .find(|p| p.name == name)
                    .map(|p| p.ty.substitute(&subs))
            });
        let ty = Type::union(types).map_err(self.err("S140", span))?;
        Ok(if group.clauses.len() > 1 {
            ty.widen_literals()
        } else {
            ty
        })
    }
    fn reserve_signal(&mut self, node: Stored, span: Span) -> Result<u64, Diagnostic> {
        self.check_reactive_capacity("live signals exceed the configured data-value limit", span)?;
        let id = self.cp.reactive.next;
        self.cp.reactive.next = id
            .checked_add(1)
            .ok_or_else(|| self.error("S303", "reactive identity counter overflow", span))?;
        self.cp.reactive.nodes.insert(id, node);
        self.cp.reactive.touch();
        Ok(id)
    }
    pub(super) fn insert_cell(
        &mut self,
        name: &str,
        ty: &Type,
        value: Value,
        span: Span,
    ) -> Result<u64, Diagnostic> {
        self.retain_binding_value(&value, span)?;
        self.reserve_signal(
            Stored::Cell(Cell {
                value,
                ty: Arc::new(ty.clone()),
                name: name.into(),
                module: self.module.clone(),
                span,
                sampled_at: None,
            }),
            span,
        )
    }
    pub(super) fn insert_signal(
        &mut self,
        name: &str,
        expr: &Expr,
        scope: Env,
        ty: Type,
        frozen_at: Option<Fraction>,
        span: Span,
    ) -> Result<u64, Diagnostic> {
        self.charge_signal_metadata(name, expr, &scope, &ty, span)?;
        self.reserve_signal(
            Stored::Signal(Signal {
                frozen_at,
                expression: Arc::new(expr.clone()),
                scope,
                module: self.module.clone(),
                name: name.into(),
                span,
                ty: Arc::new(ty),
                types: self.type_bindings.clone(),
                identity: self.identity.clone(),
                source_calls: self.source_calls.clone(),
                cached: None,
                dependencies: Default::default(),
                dirty: true,
                temporal: false,
                sampled_at: None,
            }),
            span,
        )
    }
    pub(super) fn call_returns_signal(&self, expr: &Expr) -> bool {
        self.checked()
            .is_some_and(|c| crate::analysis::returns_signal(expr, c))
    }
    pub(super) fn capture_signal(
        &mut self,
        expr: &Expr,
        env: &Env,
        ty: &Type,
    ) -> Result<Value, Diagnostic> {
        self.work(expr.span)?;
        let convert = matches!(
            self.expression_context(expr.span),
            Some(crate::checker::ExpressionContext::Coerce(..))
        );
        if !convert
            && let ExprKind::Name(name) = &expr.kind
            && let Some(id) = env
                .get(name)
                .filter(|b| !matches!(b, Binding::Deferred(_)))
                .and_then(Binding::reactive_id)
        {
            let actual = self
                .cp
                .reactive
                .nodes
                .get(&id)
                .ok_or_else(|| {
                    self.error("S140", "signal input has no live runtime state", expr.span)
                })?
                .ty()
                .as_ref();
            if !ty.accepts(actual) {
                return Err(self.error(
                    "S140",
                    format!("expected signal of {ty}, found {actual}"),
                    expr.span,
                ));
            }
            return Ok(Value::Signal(ebi_core::SignalRef {
                id,
                ty: Arc::new(ty.clone()),
            }));
        }
        if !convert && self.call_returns_signal(expr) {
            let value = self.expression_raw(expr, env)?;
            return self.typed_value(&value, &Type::signal(ty.clone()), expr.span);
        }
        if self.expression_mutates(expr) {
            return Err(self.error("S140", "sig arguments and returns require pure expressions; evaluate effects into a let binding first", expr.span));
        }
        let scope = capture_scope(expr, env);
        let id = self.insert_signal("returned signal", expr, scope, ty.clone(), None, expr.span)?;
        Ok(Value::Signal(ebi_core::SignalRef {
            id,
            ty: Arc::new(ty.clone()),
        }))
    }
}

pub(super) fn capture_scope(expr: &Expr, env: &Env) -> Env {
    let mut names = BTreeSet::new();
    dependencies(expr, &mut names);
    env.iter()
        .filter(|(name, _)| names.contains(*name))
        .map(|(n, v)| (n.clone(), v.clone()))
        .collect()
}
