//! List type arguments and homogeneous literal inference.
use super::*;
impl Checker<'_> {
    pub(super) fn list_type_arguments<'a>(
        &self,
        args: &'a [TypeExpr],
        span: Span,
    ) -> Result<(&'a TypeExpr, ebi_core::ListLength), Diagnostic> {
        let args = crate::ast::type_argument_slots(args, &["T", "length"])
            .map_err(|message| self.error("S105", message, span))?;
        match args.as_slice() {
            [Some(inner), None] => Ok((inner, ebi_core::ListLength::Unknown)),
            [Some(inner), Some(TypeExpr::NumericArgument(length))] => {
                let length = length.usize().map_err(|message| self.error("S105", format!("List length {message}"), span))?;
                Ok((inner, ebi_core::ListLength::Exact(length)))
            }
            [Some(inner), Some(TypeExpr::Named(name, args))] if name == "_" && args.is_empty() => {
                Ok((inner, ebi_core::ListLength::Unknown))
            }
            _ => Err(self.error("S105", "List requires an element type and optional fixed length, for example List<Number,3>", span)),
        }
    }
    pub(super) fn list_literal(
        &mut self,
        items: &[Expr],
        env: &Environment,
        expected: Option<&Type>,
        variables: &BTreeMap<String, Type>,
    ) -> Result<Type, Diagnostic> {
        let wanted = match expected {
            Some(Type::List(inner, _)) => Some(inner.as_ref()),
            _ => None,
        };
        let concrete_wanted = wanted.filter(|wanted| wanted.is_concrete());
        let mut inner = Type::Unknown;
        for item in items {
            let actual = self.expression(item, env, wanted, variables)?;
            // Context narrows literal fields, but unresolved T is checked only
            // after the enclosing call infers its substitutions (or the binding
            // checks its complete declared schema).
            if let Some(wanted) = concrete_wanted {
                self.expect(wanted, &actual, item.span)?;
            }
            if inner == Type::Unknown {
                inner = actual;
            } else if !inner.accepts(&actual) {
                let mut remaining = self.type_budget.get();
                ebi_core::type_budget::charge(&inner, &mut remaining)
                    .map_err(|reason| self.error("S105", reason, item.span))?;
                self.type_budget.set(remaining);
                if let Some(joined) = inner.join_list_lengths(&actual) {
                    inner = joined;
                } else if let Some(wanted) = concrete_wanted {
                    inner = self.copy_type(wanted, item.span)?;
                } else {
                    self.expect(&inner, &actual, item.span)?;
                }
            }
        }
        if inner == Type::Unknown
            && let Some(wanted) = wanted
        {
            inner = self.copy_type(
                wanted,
                items.first().map_or(Span::default(), |item| item.span),
            )?;
        }
        Ok(Type::List(
            Box::new(inner),
            ebi_core::ListLength::Exact(items.len()),
        ))
    }
}
