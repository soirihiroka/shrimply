use super::*;
use crate::checker::ExpressionContext;
use ebi_core::{Template, TemplatePart};
use std::borrow::Cow;
impl Runtime<'_, '_> {
    pub(super) fn expression_context(&self, span: Span) -> Option<&ExpressionContext> {
        self.loaded
            .iter()
            .find(|module| module.id == self.module)
            .and_then(|module| {
                module
                    .checked
                    .expression_contexts
                    .get(&(span.start, span.end))
            })
    }
    pub(super) fn template_expected(&self, span: Span) -> bool {
        matches!(
            self.expression_context(span),
            Some(ExpressionContext::Template)
        )
    }
    pub(super) fn coercion_target<'a>(&self, expected: &'a Type) -> Cow<'a, Type> {
        if self.type_bindings.is_empty() || expected.is_concrete() {
            Cow::Borrowed(expected)
        } else {
            Cow::Owned(expected.substitute(&self.type_bindings))
        }
    }
    pub(super) fn contextual_value(&self, value: Value, span: Span) -> Result<Value, Diagnostic> {
        match (self.expression_context(span), value) {
            (Some(ExpressionContext::RenderTemplate), Value::Template(template)) => template
                .render(self.limits.data.max_bytes)
                .map(|text| Value::String(text.into()))
                .map_err(|message| self.error("S305", message, span)),
            (Some(ExpressionContext::Coerce(expected, context)), value) => {
                math::cast::coerce_value(&self.coercion_target(expected), value, *context)
                    .map_err(|message| self.error("S305", message, span))
            }
            (_, value) => Ok(value),
        }
    }
    pub(super) fn template(
        &mut self,
        expr: &Expr,
        parts: &[TemplatePart<Expr>],
        env: &Env,
    ) -> Result<Value, Diagnostic> {
        let mut values = Vec::with_capacity(parts.len());
        for part in parts {
            values.push(match part {
                TemplatePart::Text(text) => TemplatePart::Text(text.clone()),
                TemplatePart::Hole {
                    value,
                    format,
                    conversion,
                } => TemplatePart::Hole {
                    value: self.expression(value, env)?,
                    format: format
                        .as_ref()
                        .map(|format| self.expression(format, env))
                        .transpose()?,
                    conversion: *conversion,
                },
            });
        }
        let template = Template {
            parts: values.into(),
        };
        if self.template_expected(expr.span) {
            Ok(Value::Template(Arc::new(template)))
        } else {
            template
                .render(self.limits.data.max_bytes)
                .map(|text| Value::String(text.into()))
                .map_err(|message| self.error("S305", message, expr.span))
        }
    }
    pub(super) fn sql(
        &self,
        value: &Value,
        span: Span,
    ) -> Result<Arc<ebi_core::sql::Sql>, Diagnostic> {
        match value {
            Value::Sql(sql)=>Ok(sql.clone()),
            Value::Template(template)=>ebi_core::sql::Sql::compile(template,self.limits.data.max_bytes,self.limits.data.max_values).map(Arc::new).map_err(|message|self.error("S309",message,span)),
            value=>Err(self.error("S309",format!("query requires Template or Sql, found {}; write query(\"SELECT ... {{value}}\", tables=...) or let statement:Template=\"...\"",value.ty()),span)),
        }
    }
}
