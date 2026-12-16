//! Inline source queries are resolved where their animation is placed, not during construction.
use super::*;

impl Runtime<'_, '_> {
    pub(super) fn staged_code_range(
        &mut self,
        expression: &Expr,
        env: &Env,
    ) -> Result<Option<Value>, Diagnostic> {
        let ExprKind::Call { callee, args, .. } = &expression.kind else {
            return Ok(None);
        };
        let ExprKind::Member(receiver, _) = &callee.kind else {
            return Ok(None);
        };
        let Some(action) = self
            .checked_native_method(callee.span)
            .and_then(|m| prelude::builtin(&m.name))
            .filter(|b| b.name.starts_with("CodeRange.") && b.result == Type::Animation)
        else {
            return Ok(None);
        };
        let ExprKind::Call {
            callee: q_callee,
            args: q_args,
            ..
        } = &receiver.kind
        else {
            return Ok(None);
        };
        if self
            .checked_native_method(q_callee.span)
            .is_none_or(|m| m.name != "Code.range")
        {
            return Ok(None);
        }
        let checked = self.checked().expect("checked module");
        let q_args = checked.call_arguments(receiver.span, q_args);
        let args = checked.call_arguments(expression.span, args);
        let query_call = crate::timing::builtin_call(q_callee, q_args, &checked.native_methods)
            .expect("checked source query");
        let mut q_vals = Vec::with_capacity(q_args.len() + 1);
        if let Some(recv) = query_call.receiver {
            q_vals.push((None, self.expression(recv, env)?));
        }
        for (name, value) in q_args {
            q_vals.push((name.clone(), self.expression(value, env)?));
        }
        let mut query = order_values(
            &q_vals,
            query_call.builtin.parameters.iter().map(|p| p.name),
        );
        let view = query.remove("view").expect("checked Code receiver");
        let vals = args
            .iter()
            .map(|(n, v)| Ok((n.clone(), self.expression(v, env)?)))
            .collect::<Result<Vec<_>, Diagnostic>>()?;
        let mut ordered = order_values(&vals, action.parameters.iter().skip(1).map(|p| p.name));
        ordered.insert("query".into(), Value::Record(query));
        ordered.insert("view".into(), view);
        self.native_ordered(action.name, ordered, expression.span)
            .map(|(value, _)| Some(value))
    }
}
