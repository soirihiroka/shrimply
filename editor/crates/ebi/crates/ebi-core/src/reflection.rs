//! Reflection identity and presentation metadata, shared by compiler and hosts.
use crate::{Diagnostic, Span, Type};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Options {
    pub key: Option<String>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Declaration {
    #[serde(default)]
    pub signal: bool,
    pub key: String,
    pub name: String,
    pub label: String,
    /// Normalized path relative to the source root, never an absolute machine path.
    pub source: String,
    pub span: Span,
    pub ty: Arc<Type>,
}

impl Options {
    pub fn resolve(
        &self,
        source: &str,
        name: &str,
        ty: Type,
        span: Span,
    ) -> Result<Arc<Declaration>, String> {
        let key = self
            .key
            .clone()
            .unwrap_or_else(|| format!("{source}::{name}"));
        if key.trim().is_empty() || key.trim() != key || key.chars().any(char::is_control) {
            return Err("reflection key must be nonempty, without surrounding whitespace or control characters; use key=\"palette.accent\" or omit it for a file-qualified key".into());
        }
        let label = self.label.clone().unwrap_or_else(|| display_name(name));
        if label.trim().is_empty() {
            return Err("reflection label must contain visible text; omit it to format the variable name automatically".into());
        }
        Ok(Arc::new(Declaration {
            signal: false,
            key,
            name: name.into(),
            label,
            source: source.into(),
            span,
            ty: Arc::new(ty),
        }))
    }
}

/// Split snake_case, camelCase, acronym boundaries and numeric suffixes without a dependency.
pub fn display_name(name: &str) -> String {
    let chars: Vec<_> = name.chars().collect();
    let (mut words, mut word) = (Vec::new(), String::new());
    for (i, &ch) in chars.iter().enumerate() {
        if !ch.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
        let boundary = prev.is_some_and(|p| {
            (p.is_lowercase() && ch.is_uppercase())
                || (p.is_uppercase() && ch.is_uppercase() && next_lower)
                || (p.is_alphabetic() && ch.is_numeric())
                || (p.is_numeric() && ch.is_uppercase() && next_lower)
        });
        if boundary && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if word.is_empty() {
            word.extend(ch.to_uppercase());
        } else {
            word.push(ch);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if words.is_empty() {
        name.to_owned()
    } else {
        words.join(" ")
    }
}

/// Canonical reflection identity shared by compilers, editors and headless hosts.
#[derive(Clone, Debug)]
pub struct Schema {
    entry: String,
    declarations: BTreeMap<String, Arc<Declaration>>,
}

impl Schema {
    pub fn new(
        entry: &str,
        declarations: impl IntoIterator<Item = Arc<Declaration>>,
    ) -> Result<Self, Diagnostic> {
        let mut schema = Self {
            entry: entry.into(),
            declarations: BTreeMap::new(),
        };
        for decl in declarations {
            if let Some(prev) = schema.declarations.insert(decl.key.clone(), decl.clone()) {
                return Err(Diagnostic::new(
                    "S113",
                    format!(
                        "duplicate reflection key '{}': '{}::{}' at {}:{} and '{}::{}' use the same config key. Choose distinct key= strings, or omit key to use each file's variable name.",
                        decl.key,
                        prev.source,
                        prev.name,
                        prev.span.line,
                        prev.span.column,
                        decl.source,
                        decl.name
                    ),
                    &decl.source,
                    decl.span,
                ));
            }
        }
        Ok(schema)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Declaration>> {
        self.declarations.values()
    }

    pub fn declaration(&self, provided: &str) -> Result<&Arc<Declaration>, Diagnostic> {
        self.declarations.get(provided).ok_or_else(|| {
            Diagnostic::new(
                "S302",
                format!(
                    "unknown reflected input '{provided}'; available config keys: {}. Use a key reported by the reflection metadata.",
                    self.declarations.keys().map(String::as_str).collect::<Vec<_>>().join(", ")
                ),
                &self.entry,
                Span::default(),
            )
        })
    }

    pub fn normalize<T>(
        &self,
        supplied: &BTreeMap<String, T>,
        convert: impl Fn(&Type, &T) -> Result<crate::Value, String>,
    ) -> Result<BTreeMap<String, crate::Value>, Diagnostic> {
        supplied
            .iter()
            .map(|(provided, value)| {
                let decl = self.declaration(provided)?;
                let value = convert(&decl.ty, value).map_err(|msg| {
                    Diagnostic::new(
                        "S302",
                        format!(
                            "reflected input '{}' ({}): expected {}; {msg}",
                            decl.key, decl.label, decl.ty
                        ),
                        &decl.source,
                        decl.span,
                    )
                })?;
                Ok((decl.key.clone(), value))
            })
            .collect()
    }
}
