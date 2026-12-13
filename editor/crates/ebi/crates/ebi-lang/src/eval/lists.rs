//! Retained collection state shares the same checkpoint and timeline as scalar cells.
use super::*;
use reactive::{Id, Node as Stored};

impl Runtime<'_, '_> {
    pub(super) fn proven_list_edit_result(
        &self,
        expression: &Expr,
        value: &Value,
    ) -> Option<&crate::lists::EditDelta> {
        let receipt = self.list_edit.as_ref()?;
        if receipt.module != self.module || receipt.span != expression.span {
            return None;
        }
        let Value::List(value) = value else {
            return None;
        };
        let output = receipt.delta.edit.output();
        (output.element_type == value.element_type && output.shares_values(value))
            .then_some(&receipt.delta)
    }

    /// Trust only a receipt emitted by this exact native call on the existing,
    /// already validated mutable list. Helpers and compound expressions retain
    /// the ordinary full-value validation path.
    pub(super) fn take_list_edit(
        &mut self,
        name: &str,
        expression: &Expr,
        before: &Value,
        after: &Value,
        expected: &Type,
    ) -> Option<crate::lists::EditDelta> {
        let receipt = self.list_edit.take()?;
        let ExprKind::Call { callee, args, .. } = &expression.kind else {
            return None;
        };
        let ExprKind::Name(function) = &callee.kind else {
            return None;
        };
        if prelude::builtin(function).is_none()
            || receipt.module != self.module
            || receipt.span != expression.span
        {
            return None;
        }
        let source = args
            .iter()
            .find(|(label, _)| label.as_deref() == Some("items"))
            .or_else(|| args.iter().find(|(label, _)| label.is_none()))?;
        if !matches!(&source.1.kind, ExprKind::Name(src) if src == name) {
            return None;
        }
        let (Value::List(before), Value::List(after), Type::List(inner, _)) =
            (before, after, expected)
        else {
            return None;
        };
        let delta = receipt.delta;
        if [before, after, delta.edit.source(), delta.edit.output()]
            .iter()
            .any(|list| list.element_type.as_ref() != inner.as_ref())
            || !before.shares_values(delta.edit.source())
            || !after.shares_values(delta.edit.output())
        {
            return None;
        }
        Some(delta)
    }

    pub(super) fn retain_list_edit(
        &mut self,
        delta: &crate::lists::EditDelta,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if let Some(value) = delta.edit.added() {
            self.retain_binding_value(value, span)?;
        }
        self.charge_retained_bytes(
            delta.cow_bytes,
            "list edit copy-on-write byte budget exceeded; reduce retained updates or list size",
            span,
        )
    }

    pub(super) fn ensure_list_cell(&mut self, id: Id, span: Span) -> Result<(), Diagnostic> {
        if !self.animation.list_views.has_cell(id) {
            let Some(Stored::Cell(cell)) = self.cp.reactive.nodes.get(&id) else {
                return Err(self.error("S140", "a timed list must be a mutable binding", span));
            };
            let Value::List(items) = &cell.value else {
                return Err(self.error("S140", "a timed list requires List<T>", span));
            };
            self.animation
                .set_list(id, items.clone())
                .map_err(self.err("S140", span))?;
        }
        self.cp.reactive.retain(id);
        Ok(())
    }

    pub(super) fn bind_list_children(
        &mut self,
        element: &Element,
        expression: &Expr,
        env: &Env,
    ) -> Result<bool, Diagnostic> {
        let ExprKind::Name(name) = &expression.kind else {
            return Ok(false);
        };
        let Some(&Binding::Reactive(id)) = env.get(name) else {
            return Ok(false);
        };
        self.refresh_cell(id, expression.span)?;
        let Some(Stored::Cell(cell)) = self.cp.reactive.nodes.get(&id) else {
            return Err(self.error("S140", "children must refer directly to a mut List<Element>; derived child topology is not supported", expression.span));
        };
        let Value::List(items) = &cell.value else {
            return Ok(false);
        };
        let items = items.clone();
        self.animation
            .bind_list(id, element, items)
            .map_err(self.err("S140", expression.span))?;
        self.cp.reactive.retain(id);
        Ok(true)
    }

    pub(super) fn write_list_assignment(
        &mut self,
        id: Id,
        value: &Value,
        edit: Option<&ebi_core::ListEditResult>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Value::List(items) = value else {
            return Err(self.error("S140", "a timed list assignment requires List<T>", span));
        };
        self.ensure_list_cell(id, span)?;
        let (t, easing) = (self.cursor, Easing::default());
        if let Some(edit) = edit {
            self.animation.write_list_edit(id, t, t, edit, easing)
        } else {
            self.animation.write_list(id, t, t, items.clone(), easing)
        }
        .map_err(self.err("S140", span))
    }
}
