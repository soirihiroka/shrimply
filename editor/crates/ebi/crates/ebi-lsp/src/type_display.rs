//! Compact labels and complete hover types share the compiler's structural types.
use ebi_lang::{AnalyzedModule, core::Type, editing::type_display};

pub(crate) fn annotation(module: &AnalyzedModule, ty: &Type) -> Option<String> {
    type_display::annotation(&module.checked, ty)
}

pub(crate) fn tooltip(module: &AnalyzedModule, ty: &Type) -> String {
    type_display::tooltip(&module.checked, ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ebi_lang::editing::type_display::compact;
    #[test]
    fn long_literal_inlay_is_bounded_but_hover_keeps_the_complete_literal() {
        let module = AnalyzedModule {
            ast: std::sync::Arc::new(ebi_lang::ast::Module {
                statements: vec![],
                comments: vec![],
            }),
            checked: Default::default(),
        };
        let literal = r"def label(count):\n    return count";
        let ty = Type::StringLiteral(literal.into());
        assert_eq!(compact(&module.checked, &ty), "\"def label(count):…\"");
        let nested = Type::List(
            Box::new(Type::Option(Box::new(Type::Series(Box::new(ty))))),
            ebi_lang::core::ListLength::Exact(1),
        );
        assert_eq!(compact(&module.checked, &nested), "List<…,1>");
        assert!(tooltip(&module, &nested).contains(&nested.to_string()));
        assert_eq!(
            compact(&module.checked, &Type::StringLiteral("left".into())),
            "\"left\""
        );
    }
}
