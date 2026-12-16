//! Duration-only preparation projects native animation calls onto their temporal
//! arguments. Visual expressions remain deferred; no substitute geometry exists.
use super::*;

impl Runtime<'_, '_> {
    pub(super) fn measure_animation_call(
        &mut self,
        callee: &Expr,
        args: &[(Option<String>, Expr)],
        env: &Env,
        span: Span,
    ) -> Result<Option<Value>, Diagnostic> {
        if !self.measure_only {
            return Ok(None);
        }
        let Some(checked) = self.checked() else {
            return Ok(None);
        };
        let Some(call) = crate::timing::builtin_call(callee, args, &checked.native_methods) else {
            return Ok(None);
        };
        let builtin = call.builtin;
        if builtin.result != Type::Animation
            || matches!(builtin.execute, prelude::Execution::CellAnimation)
        {
            return Ok(None);
        }
        let arguments: Vec<_> = builtin
            .parameters
            .iter()
            .enumerate()
            .filter_map(|(i, p)| call.argument(i).map(|e| (p.name, p.ty.clone(), e)))
            .collect();
        let mut ordered = Values::new();
        for (name, ty, expr) in arguments {
            if ty.contains_element() && !ty.contains_animation() && !self.expression_mutates(expr) {
                continue;
            }
            let value = if name == "children" && ty.contains_animation() {
                self.measure_children(expr, env)?
            } else {
                self.expression(expr, env)?
            };
            ordered.insert(name.to_owned(), value);
        }
        self.native_ordered(builtin.name, ordered, span)
            .map(|(value, _)| Some(value))
    }
    fn measure_children(&mut self, expr: &Expr, env: &Env) -> Result<Value, Diagnostic> {
        let zero = zero_hold();
        let ExprKind::List(children) = &expr.kind else {
            if let Some(Type::List(element, ListLength::Exact(count))) =
                self.measure_type(expr, env)
                && element.contains_element()
                && !element.contains_animation()
                && !self.expression_mutates(expr)
            {
                self.measure_slot_budget(count, expr.span)?;
                return Ok(Value::List(ebi_core::List::typed(
                    Type::Animation,
                    vec![zero; count],
                )));
            }
            return self.expression(expr, env);
        };
        self.measure_slot_budget(children.len(), expr.span)?;
        let mut animations = Vec::with_capacity(children.len());
        for child in children {
            if self.measure_visual_slot(child, env) {
                // Preserve the real zero-time temporal slot: sequence gaps and
                // space-between sizing still depend on the number of children.
                animations.push(zero.clone());
            } else {
                animations.push(self.expression(child, env)?);
            }
        }
        Ok(Value::List(ebi_core::List::typed(
            Type::Animation,
            animations,
        )))
    }
    pub(super) fn measure_visual_slot(&self, expr: &Expr, env: &Env) -> bool {
        self.measure_only
            && self
                .measure_type(expr, env)
                .is_some_and(|ty| ty.contains_element() && !ty.contains_animation())
            && !self.expression_mutates(expr)
    }
    fn measure_slot_budget(&mut self, count: usize, span: Span) -> Result<(), Diagnostic> {
        // Vec construction and persistent-list publication can overlap.
        let bytes = count
            .checked_mul(std::mem::size_of::<Value>() * 2)
            .ok_or_else(|| self.error("S303", "temporal child list byte count overflow", span))?;
        if count > self.limits.data.max_values || bytes > self.limits.data.max_bytes {
            return self.fail(
                "S303",
                "temporal child list exceeds the host value/byte budget",
                span,
            );
        }
        self.charge_work(count as u64, span)
    }
    fn measure_type(&self, expr: &Expr, env: &Env) -> Option<Type> {
        if let ExprKind::Name(name) = &expr.kind
            && let Some(ty) = env.get(name).and_then(|b| self.binding_type_of(b))
        {
            return Some(ty);
        }
        self.checked()
            .and_then(|c| crate::analysis::lookup(expr, c))
            .map(|ty| ty.substitute(&self.type_bindings))
    }
}
