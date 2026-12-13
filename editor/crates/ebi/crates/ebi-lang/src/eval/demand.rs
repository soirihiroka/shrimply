//! Conservative call-by-need for expensive, zero-time immutable data values.
//! Timeline operations, reflected declarations, and element identity stay ordered.
use super::*;

impl Runtime<'_, '_> {
    pub(super) fn should_defer(&self, expr: &Expr, env: &Env, span: Span) -> bool {
        // Measuring a temporal plan does not require materializing its visual
        // targets. Keep the real expression available if geometry is observed.
        if self.measure_only
            && !self.expression_mutates(expr)
            && self.binding_type(span).is_ok_and(|ty| {
                ty == Type::Font
                    || ty.contains_element() && !ty.contains_animation() && !ty.contains_function()
            })
        {
            return true;
        }
        if self.preparation != crate::Preparation::Demand
            || self.expression_mutates(expr)
            || self.binding_type(span).is_ok_and(|ty| {
                ty.contains_element() || ty.contains_function() || ty.contains_animation()
            })
        {
            return false;
        }
        let Some(checked) = self.checked() else {
            return false;
        };
        let (mut pure, mut expensive) = (true, false);
        expr.visit(&mut |node| match &node.kind {
            ExprKind::Reflect { .. } => pure = false,
            ExprKind::Name(name) => match env.get(name) {
                Some(Binding::Module(_)) => pure = false,
                Some(Binding::Deferred(_)) => expensive = true,
                // Geometry getters observe scene tracks, including zero-time writes
                // inserted later at the same timestamp. Keep those in source order.
                Some(binding) => {
                    pure &= self
                        .binding_type_of(binding)
                        .is_none_or(|t| !t.contains_element());
                }
                None => {}
            },
            ExprKind::Call { callee, args, .. } => {
                let args = checked.call_arguments(node.span, args);
                let Some(call) = crate::timing::builtin_call(callee, args, &checked.native_methods)
                else {
                    pure = false;
                    return;
                };
                let builtin = call.builtin;
                let callback_pure = crate::list_functions::callback_argument(&call).is_none()
                    || crate::list_functions::callback_type(&call, checked).is_some_and(|ty| {
                        let sigs = ty.signatures();
                        !sigs.is_empty() && sigs.iter().all(|s| s.capabilities.is_pure())
                    });
                pure &= callback_pure
                    && !builtin.result.contains_element()
                    && !builtin.result.contains_animation()
                    && !matches!(builtin.execute, prelude::Execution::Assertion { .. });
                expensive |= self
                    .checked_native_method(callee.span)
                    .is_some_and(|m| m.materializes)
                    || matches!(
                        builtin.execute,
                        prelude::Execution::Read
                            | prelude::Execution::Font
                            | prelude::Execution::Decode
                            | prelude::Execution::Query
                    );
            }
            _ => {}
        });
        pure && expensive
    }

    pub(super) fn defer_binding(
        &mut self,
        name: &str,
        expr: &Expr,
        env: &Env,
        span: Span,
    ) -> Result<Binding, Diagnostic> {
        self.check_reactive_capacity(
            "deferred values exceed the configured live-value limit",
            span,
        )?;
        let mut names = BTreeSet::new();
        dependencies(expr, &mut names);
        let mut scope = Env::new();
        for name in names {
            if let Some(binding) = env.get(&name) {
                let binding = if matches!(binding, Binding::Reactive(_)) {
                    // Freeze the value at declaration so later writes never alter an immutable let.
                    Binding::Value(self.binding_value(binding, span)?)
                } else {
                    binding.clone()
                };
                scope.insert(name, binding);
            }
        }
        let ty = self.binding_type(span)?;
        let id = self.insert_signal(name, expr, scope, ty, Some(self.cursor), span)?;
        self.statistics.deferred_values += 1;
        Ok(Binding::Deferred(id))
    }

    /// Inspection of an editor revision never forces unused data or signals.
    pub(super) fn available_bindings(&self, env: &Env) -> Values {
        env.iter()
            .filter_map(|(name, binding)| {
                self.cp
                    .reactive
                    .cached_binding(binding, self.cursor, &self.animation.reactive)
                    .map(|v| (name.clone(), v.clone()))
            })
            .collect()
    }

    pub(super) fn deferred_bindings(&self, env: &Env) -> Vec<crate::DeferredBinding> {
        env.iter()
            .filter_map(|(name, binding)| {
                let id = binding.reactive_id()?;
                if self
                    .cp
                    .reactive
                    .cached(id, self.cursor, &self.animation.reactive)
                    .is_some()
                {
                    return None;
                }
                let (ty, module, span) = self.cp.reactive.nodes.get(&id)?.meta();
                Some(crate::DeferredBinding {
                    name: name.clone(),
                    ty: ty.as_ref().clone(),
                    source: module.clone(),
                    span,
                })
            })
            .collect()
    }
}
