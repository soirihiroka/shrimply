use crate::{
    CheckedModule,
    core::{ListLength, Type, Unit},
    prelude,
};

fn name<'a>(checked: &'a CheckedModule, ty: &Type) -> Option<&'a str> {
    checked
        .schemas
        .iter()
        .find(|(name, schema)| !name.contains('.') && *schema == ty)
        .map(|(name, _)| name.as_str())
        .or_else(|| native_name(ty))
}

pub fn native_name(ty: &Type) -> Option<&'static str> {
    prelude::types()
        .iter()
        .filter_map(|(name, definition)| match &definition.definition {
            prelude::TypeDefinition::Plain(schema)
                if matches!(schema, Type::Record(_)) && schema == ty =>
            {
                Some(*name)
            }
            _ => None,
        })
        // Prefer the structural constructor over convenience factories
        // returning the same record (CodeRange rather than CodeLines).
        .max_by_key(|name| {
            let Type::Record(fields) = ty else {
                return 0;
            };
            prelude::builtin(name).map_or(0, |builtin| {
                builtin
                    .parameters
                    .iter()
                    .filter(|parameter| fields.contains_key(parameter.name))
                    .count()
            })
        })
}

pub fn compact(checked: &CheckedModule, ty: &Type) -> String {
    if let Some(name) = name(checked, ty) {
        return name.to_owned();
    }
    match ty {
        Type::StringLiteral(value) => {
            const MAX_LITERAL_LABEL: usize = 80;
            let mut characters = value.chars();
            let prefix: String = characters.by_ref().take(MAX_LITERAL_LABEL).collect();
            let truncated = characters.next().is_some();
            let quoted = format!("{prefix:?}");
            if truncated || quoted.chars().count() > MAX_LITERAL_LABEL {
                format!(
                    "{}…\"",
                    quoted
                        .chars()
                        .take(MAX_LITERAL_LABEL - 2)
                        .collect::<String>()
                )
            } else {
                quoted
            }
        }
        Type::RefinedNumeric(domain) if domain.is_singleton() => {
            if domain.integer && domain.unit == Unit::Number {
                "Int".into()
            } else {
                Type::Numeric(domain.unit).to_string()
            }
        }
        Type::Record(_) => "{…}".into(),
        Type::Overloaded(signatures) => format!("fn ({} clauses)", signatures.len()),
        Type::List(inner, length) => match length {
            ListLength::Unknown => format!("List<{}>", compact(checked, inner)),
            ListLength::Exact(length) => {
                format!("List<{},{}>", compact(checked, inner), length)
            }
        },
        Type::Option(inner) => format!("Option<{}>", compact(checked, inner)),
        Type::Array(inner) => format!("Array<{}>", compact(checked, inner)),
        Type::Series(inner) => format!("Series<{}>", compact(checked, inner)),
        Type::Signal(inner) => format!("sig {}", compact(checked, inner)),
        Type::DataFrame { row, .. } => format!("DataFrame<{}>", compact(checked, row)),
        Type::Union(types) => types
            .iter()
            .map(|ty| compact(checked, ty))
            .collect::<Vec<_>>()
            .join(" | "),
        _ => ty.to_string(),
    }
}
