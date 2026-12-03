//! Compact labels and complete hover types share the compiler's structural types.
use ebi_lang::{AnalyzedModule, core::Type, prelude};

use ebi_lang::editing::type_display::{compact, expanded, native_name};

/// Source annotations have stricter syntax than display labels (no ellipses or unit hints).
/// Offer annotations only when the surface grammar can preserve their static capabilities.
pub(crate) fn annotation(module: &AnalyzedModule, ty: &Type) -> Option<String> {
    if let Some((name, _)) = module
        .checked
        .schemas
        .iter()
        .find(|(_, schema)| *schema == ty)
    {
        return Some(name.clone());
    }
    if let Some(name) = native_name(ty) {
        return Some(name.into());
    }
    let inner = |ty: &Type| annotation(module, ty);
    let container = |name: &str, ty: &Type| Some(format!("{name}<{}>", inner(ty)?));
    match ty {
        Type::Unknown | Type::Overloaded(_) | Type::Code(_) => None,
        Type::Function(signature)
            if signature.generics.is_empty() && signature.default_count == 0 =>
        {
            let parameters = signature
                .parameters
                .iter()
                .map(|parameter| {
                    Some(format!(
                        "{}{}: {}",
                        match parameter.kind {
                            ebi_lang::ast::BindingKind::Let => "",
                            ebi_lang::ast::BindingKind::Mut => "mut ",
                            ebi_lang::ast::BindingKind::Sig => "sig ",
                        },
                        parameter.name,
                        inner(&parameter.ty)?
                    ))
                })
                .collect::<Option<Vec<_>>>()?;
            Some(format!(
                "fn({}): {}",
                parameters.join(", "),
                inner(&signature.result)?
            ))
        }
        Type::Function(_) => None,
        Type::Numeric(_) | Type::RefinedNumeric(_) => {
            prelude::types().iter().find_map(|(name, definition)| {
                matches!(&definition.definition, prelude::TypeDefinition::Plain(schema) if schema == ty)
                    .then(|| (*name).into())
            })
        }
        Type::List(ty, length) => Some(match length {
            ebi_lang::core::ListLength::Unknown => format!("List<{}>", inner(ty)?),
            ebi_lang::core::ListLength::Exact(length) => format!("List<{},{length}>", inner(ty)?),
        }),
        Type::Option(ty) => container("Option", ty),
        Type::Array(ty) => container("Array", ty),
        Type::Series(ty) => container("Series", ty),
        Type::DataFrame { row, groups } if groups.is_empty() => container("DataFrame", row),
        // Group keys carry capabilities that an ordinary DataFrame<T> annotation loses.
        Type::DataFrame { .. } => None,
        Type::Signal(ty) => Some(format!("sig ({})", inner(ty)?)),
        Type::Union(types) => Some(
            types
                .iter()
                .map(inner)
                .collect::<Option<Vec<_>>>()?
                .join(" | "),
        ),
        Type::Record(fields) => Some(format!(
            "{{ {} }}",
            fields
                .iter()
                .map(|(name, ty)| {
                    let mut chars = name.chars();
                    if !chars
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        return None;
                    }
                    Some(format!("{name}: {}", inner(ty)?))
                })
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        )),
        Type::Predicate => Some("Predicate".into()),
        _ => Some(ty.to_string()),
    }
}

pub(crate) fn tooltip(module: &AnalyzedModule, ty: &Type) -> String {
    let label = compact(&module.checked, ty);
    let full = expanded(ty);
    if label == full {
        format!("```ebi\n{full}\n```")
    } else {
        format!("**{label}**\n\n```ebi\n{full}\n```")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
