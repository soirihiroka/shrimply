//! List type arguments and homogeneous literal inference.
use super::*;
impl Checker<'_> {
    pub(super) fn list_type_arguments<'a>(
        &self,
        args: &'a [TypeExpr],
        span: Span,
    ) -> Result<(&'a TypeExpr, ebi_core::ListLength), Diagnostic> {
        let args = crate::ast::type_argument_slots(args, &["T", "length"])
            .map_err(self.err("S105", span))?;
        match args.as_slice() {
            [Some(inner), None] => Ok((inner, ebi_core::ListLength::Unknown)),
            [Some(inner), Some(TypeExpr::NumericArgument(length))] => Ok((
                inner,
                ebi_core::ListLength::Exact(
                    length
                        .usize()
                        .map_err(|m| self.error("S105", format!("List length {m}"), span))?,
                ),
            )),
            [Some(inner), Some(TypeExpr::Named(name, args))] if name == "_" && args.is_empty() => {
                Ok((inner, ebi_core::ListLength::Unknown))
            }
            _ => return Err(self.error("S105", "List requires an element type and optional fixed length, for example List<Number,3>", span)),
        }
    }
    pub(super) fn list_literal(
        &mut self,
        items: &[Expr],
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let wanted = match expected {
            Some(Type::List(inner, _)) => Some(inner.as_ref()),
            _ => None,
        };
        let concrete = wanted.filter(|ty| ty.is_concrete());
        let mut inner = Type::Unknown;
        for item in items {
            let actual = self.expression(item, wanted)?;
            // Context narrows literal fields, but unresolved T is checked only
            // after the enclosing call infers its substitutions (or the binding
            // checks its complete declared schema).
            if let Some(wanted) = concrete {
                self.expect(wanted, &actual, item.span)?;
            }
            if inner == Type::Unknown {
                inner = actual;
            } else if !inner.accepts(&actual) {
                self.charge_type(&inner, item.span)?;
                if let Some(joined) = inner.join_list_lengths(&actual) {
                    inner = joined;
                } else if let Some(wanted) = concrete {
                    inner = self.copy_type(wanted, item.span)?;
                } else {
                    self.expect(&inner, &actual, item.span)?;
                }
            }
        }
        if inner == Type::Unknown
            && let Some(wanted) = wanted
        {
            inner = self.copy_type(wanted, items.first().map_or(Span::default(), |i| i.span))?;
        }
        Ok(Type::vec(inner, items.len()))
    }
}
