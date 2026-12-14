use crate::{
    CheckedModule,
    core::{ListLength, Type},
    prelude,
};
use std::borrow::Cow;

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

fn wrapper(ty: &Type) -> Option<(&'static str, &Type, Cow<'static, str>)> {
    let (prefix, inner) = match ty {
        Type::List(inner, ListLength::Exact(length)) => {
            return Some(("List<", inner, format!(",{length}>").into()));
        }
        Type::List(inner, ListLength::Unknown) => ("List<", inner),
        Type::Option(inner) => ("Option<", inner),
        Type::Array(inner) => ("Array<", inner),
        Type::Curve(inner) => ("Curve<", inner),
        Type::Series(inner) => ("Series<", inner),
        Type::Signal(inner) => return Some(("sig ", inner, "".into())),
        Type::DataFrame { row, .. } => ("DataFrame<", row),
        _ => return None,
    };
    Some((prefix, inner, ">".into()))
}

pub fn compact(checked: &CheckedModule, ty: &Type) -> String {
    const MAX_TYPE_LABEL: usize = 43 - ": ".len();
    let abbreviate = |label: String| {
        if label.chars().count() <= MAX_TYPE_LABEL {
            label
        } else {
            format!("{label:.width$}…", width = MAX_TYPE_LABEL - 1)
        }
    };
    if let Some(name) = name(checked, ty) {
        return abbreviate(name.to_owned());
    }
    if let Some((prefix, inner, suffix)) = wrapper(ty) {
        let label = compact(checked, inner);
        let inner = if prefix.len() + label.chars().count() + suffix.len() <= MAX_TYPE_LABEL {
            label.as_str()
        } else {
            "…"
        };
        return format!("{prefix}{inner}{suffix}");
    }
    match ty {
        Type::StringLiteral(value) => {
            const MAX_LITERAL_LABEL: usize = 20;
            let mut characters = value.chars();
            let mut prefix: String = characters.by_ref().take(MAX_LITERAL_LABEL).collect();
            let mut quoted = format!("{prefix:?}");
            if characters.next().is_some() || quoted.chars().count() > MAX_LITERAL_LABEL {
                while quoted.chars().count() >= MAX_LITERAL_LABEL {
                    prefix.pop();
                    quoted = format!("{prefix:?}");
                }
                quoted.insert(quoted.len() - 1, '…');
            }
            quoted
        }
        Type::Record(_) => "{…}".into(),
        Type::Overloaded(signatures) => format!("fn ({} clauses)", signatures.len()),
        Type::Union(types) => {
            let mut label = String::new();
            for (index, ty) in types.iter().enumerate() {
                let part = compact(checked, ty);
                let prefix = if index == 0 { "" } else { " | " };
                let reserve = if index + 1 < types.len() {
                    " | …"
                } else {
                    ""
                };
                label.push_str(prefix);
                if label.chars().count() + part.chars().count() + reserve.chars().count()
                    > MAX_TYPE_LABEL
                {
                    label.push('…');
                    break;
                }
                label.push_str(&part);
            }
            label
        }
        _ => abbreviate(ty.to_string()),
    }
}

/// Complete type for hover, including structure omitted by the inline label.
pub fn expanded(ty: &Type) -> String {
    expand(ty, 0)
}

/// Source annotations have stricter syntax than display labels (no ellipses or unit hints).
pub fn annotation(checked: &CheckedModule, ty: &Type) -> Option<String> {
    if let Some((name, _)) = checked.schemas.iter().find(|(_, schema)| *schema == ty) {
        return Some(name.clone());
    }
    if let Some(name) = native_name(ty) {
        return Some(name.into());
    }
    let inner = |ty: &Type| annotation(checked, ty);
    if let Some((prefix, target, suffix)) = wrapper(ty) {
        if matches!(ty, Type::DataFrame { groups, .. } if !groups.is_empty())
            || matches!(ty, Type::Curve(_))
        {
            return None;
        }
        return Some(if matches!(ty, Type::Signal(_)) {
            format!("sig ({})", inner(target)?)
        } else {
            format!("{prefix}{}{suffix}", inner(target)?)
        });
    }
    match ty {
        Type::Unknown | Type::Overloaded(_) | Type::Code(_) => None,
        Type::Function(sig) if sig.generics.is_empty() && sig.default_count == 0 => {
            let params = sig
                .parameters
                .iter()
                .map(|p| {
                    Some(format!(
                        "{}{}: {}",
                        super::binding_prefix(p.kind),
                        p.name,
                        inner(&p.ty)?
                    ))
                })
                .collect::<Option<Vec<_>>>()?;
            Some(format!(
                "fn({}): {}",
                params.join(", "),
                inner(&sig.result)?
            ))
        }
        Type::Function(_) => None,
        Type::Numeric(_) | Type::RefinedNumeric(_) => {
            prelude::types().iter().find_map(|(name, def)| {
                matches!(&def.definition, prelude::TypeDefinition::Plain(s) if s == ty)
                    .then(|| (*name).into())
            })
        }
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
                    let valid = chars
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        && chars.all(super::is_ident_char);
                    valid
                        .then(|| inner(ty).map(|t| format!("{name}: {t}")))
                        .flatten()
                })
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        )),
        Type::Predicate => Some("Predicate".into()),
        _ => Some(ty.to_string()),
    }
}

pub fn tooltip(checked: &CheckedModule, ty: &Type) -> String {
    let (label, full) = (compact(checked, ty), expanded(ty));
    if label == full {
        format!("```ebi\n{full}\n```")
    } else {
        format!("**{label}**\n\n```ebi\n{full}\n```")
    }
}

fn expand(ty: &Type, depth: usize) -> String {
    if let Some((prefix, inner, suffix)) = wrapper(ty) {
        let mut label = format!("{prefix}{}{suffix}", expand(inner, depth));
        if let Type::DataFrame { groups, .. } = ty
            && !groups.is_empty()
        {
            label.push_str(" grouped by ");
            label.push_str(&groups.join(", "));
        }
        return label;
    }
    match ty {
        Type::Overloaded(signatures) => signatures
            .iter()
            .map(|signature| Type::Function(signature.clone()).to_string())
            .collect::<Vec<_>>()
            .join("\n"),
        Type::Record(fields) => {
            let indent = "    ".repeat(depth);
            let child_indent = "    ".repeat(depth + 1);
            let fields = fields
                .iter()
                .map(|(name, ty)| format!("{child_indent}{name}: {},", expand(ty, depth + 1)))
                .collect::<Vec<_>>()
                .join("\n");
            format!("{{\n{fields}\n{indent}}}")
        }
        Type::Union(types) => types
            .iter()
            .map(|ty| expand(ty, depth))
            .collect::<Vec<_>>()
            .join(" | "),
        _ => ty.to_string(),
    }
}
