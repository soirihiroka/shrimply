use super::*;
use ebi_core::TemplatePart;

impl Checker<'_> {
    pub(super) fn template(
        &mut self,
        expr: &Expr,
        parts: &[TemplatePart<Expr>],
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let structured = crate::templates::expected(expected);
        if structured {
            self.checked
                .expression_contexts
                .insert(span_key(expr.span), ExpressionContext::Template);
        }
        for part in parts {
            let TemplatePart::Hole {
                value,
                format,
                conversion,
            } = part
            else {
                continue;
            };
            let ty = self.expression(value, None)?;
            if ty.contains_function() {
                return Err(self.error("S111", "function values cannot be stored in template holes; call the function to produce a value", value.span));
            }
            if let Some(format) = format {
                self.check_and_expect(format, &Type::String, None)?;
                if !structured && let ExprKind::String(spec) = &format.kind {
                    let conv = conversion.map(|c| c.to_string());
                    ebi_core::math::format::validate(spec, &ty, conv.as_deref()).map_err(|m| {
                        self.error("S106", format!("string interpolation: {m}"), format.span)
                    })?;
                }
            }
        }
        Ok(if structured {
            Type::Template
        } else {
            Type::String
        })
    }
    pub(super) fn sql_template(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        let ExprKind::Template(parts) = &expr.kind else {
            return Ok(());
        };
        for part in parts {
            let TemplatePart::Hole {
                value,
                format,
                conversion,
            } = part
            else {
                continue;
            };
            if format.is_some() || conversion.is_some() {
                return Err(self.error("S125", "SQL holes bind values directly: use {value} without formatting or !conversions; format a String first if needed", value.span));
            }
            let ty = self.expression(value, None)?;
            if !(ty == Type::SqlIdent || ebi_core::sql::parameter_type(&ty)) {
                return Err(self.error("S125", format!("SQL holes require scalar values or SqlIdent(name), found {ty}; project structured data to a scalar first"), value.span));
            }
        }
        Ok(())
    }
}
