//! Constructor evidence is separate from geometry, so source edits do not evict draw caches.
use super::*;

const MAX_ATTR_TEXT_CHARS: usize = 40;
const SKIPPED_ATTRS: &[&str] = &[
    "children", "text", "asset", "code", "points", "commands", "data", "rows", "columns",
];

pub(super) struct ElementMetadata {
    pub name: Option<Arc<str>>,
    pub utilities: Option<Arc<str>>,
    pub attributes: Arc<[(Arc<str>, Arc<str>)]>,
}

fn entry_bytes(id: &str) -> usize {
    id.len() + std::mem::size_of::<String>() + std::mem::size_of::<Arc<crate::ElementSource>>()
}

fn format_scalar_value(value: &Value) -> Option<String> {
    match value {
        Value::Some(inner) => format_scalar_value(inner),
        Value::Bool(v) => Some(v.to_string()),
        Value::String(s) if !s.is_empty() && !s.contains(['\n', '\r']) => {
            let mut chars = s.chars();
            let mut out: String = chars.by_ref().take(MAX_ATTR_TEXT_CHARS).collect();
            if chars.next().is_some() {
                out.push('…');
            }
            Some(out)
        }
        Value::Number(number) => {
            if number.unit == Unit::Duration {
                ebi_core::math::format::value(value, "", None).ok()
            } else {
                number.display_parts().ok().map(|(v, s)| format!("{v}{s}"))
            }
        }
        Value::Fraction(v) => Some(v.to_string()),
        Value::Color(c) => match c.rgba8().ok()? {
            [0, 0, 0, 0] => Some("transparent".into()),
            _ => ebi_data::inspect::color_hex(c).ok(),
        },
        Value::Variant { tag, fields, .. } if fields.is_empty() => Some(tag.clone()),
        _ => None,
    }
}

fn format_attribute_value(value: &Value) -> Option<String> {
    if let Some(scalar) = format_scalar_value(value) {
        return Some(scalar);
    }
    match value {
        Value::Some(inner) => format_attribute_value(inner),
        Value::List(list) if !list.values.is_empty() && list.values.len() <= 4 => {
            let items = list
                .values
                .iter()
                .map(format_scalar_value)
                .collect::<Option<Vec<_>>>()?;
            Some(format!("[{}]", items.join(", ")))
        }
        Value::Record(fields) => {
            let Value::List(stops) = fields.get("stops")? else {
                return None;
            };
            if stops.values.is_empty() {
                return None;
            }
            let mut parts = Vec::new();
            if let Some(Value::Number(angle)) = fields.get("angle")
                && angle.value != Fraction::from(0)
                && let Ok((v, s)) = angle.display_parts()
            {
                parts.push(format!("{v}{s}"));
            }
            for stop in &stops.values {
                let Value::Record(stop) = stop else {
                    return None;
                };
                let Value::Color(color) = stop.get("color")? else {
                    return None;
                };
                parts.push(ebi_data::inspect::color_hex(color).ok()?);
            }
            (!parts.is_empty()).then(|| format!("linear-gradient({})", parts.join(", ")))
        }
        _ => None,
    }
}

impl Runtime<'_, '_> {
    fn check_element_source_limit(&self, message: &str, span: Span) -> Result<(), Diagnostic> {
        if self.element_sources.len() > self.limits.max_elements {
            Err(self.error("S303", message, span))
        } else {
            Ok(())
        }
    }

    fn commit_element_source(
        &mut self,
        element: &Element,
        old: &Arc<crate::ElementSource>,
        next: crate::ElementSource,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let added = next.retained_bytes().saturating_sub(old.retained_bytes());
        let updated = Arc::new(next);
        let mut pending: Vec<&Element> = vec![element];
        while let Some(node) = pending.pop() {
            if self
                .element_sources
                .get(&node.id)
                .is_some_and(|current| Arc::ptr_eq(current, old))
            {
                self.element_sources
                    .insert(node.id.clone(), updated.clone());
                if let Some(children) = node.geometry.children() {
                    pending.extend(children);
                }
            }
        }
        self.charge_retained_bytes(
            added,
            "element metadata exceeds the preparation byte budget",
            span,
        )
    }

    pub(super) fn restore_element_sources(
        &mut self,
        entry: &crate::cache::CachedValue,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if entry.sources.is_empty() {
            return Ok(());
        }
        let mut bytes = 0usize;
        for (id, source) in &entry.sources {
            if !self.element_sources.contains_key(id) {
                // Pure-expression caches may be reused from a different helper call location.
                let source = if source.call_sites == self.source_calls {
                    source.clone()
                } else {
                    Arc::new(crate::ElementSource {
                        creation: source.creation.clone(),
                        owner: source.owner.clone(),
                        name: source.name.clone(),
                        utilities: source.utilities.clone(),
                        attributes: source.attributes.clone(),
                        call_sites: self.source_calls.clone(),
                    })
                };
                bytes = bytes.saturating_add(entry_bytes(id) + source.retained_bytes());
                self.element_sources.insert(id.clone(), source);
            }
        }
        self.check_element_source_limit(
            "cached element source metadata exceeds the element budget",
            span,
        )?;
        self.charge_retained_bytes(
            bytes,
            "cached element source metadata exceeds the preparation byte budget",
            span,
        )
    }

    pub(super) fn source_location(&mut self, span: Span) -> crate::SourceLocation {
        crate::SourceLocation {
            source: self
                .cp
                .source_ids
                .entry(self.module.clone())
                .or_insert_with(|| Arc::from(self.module.as_str()))
                .clone(),
            span,
        }
    }

    pub(super) fn extract_element_metadata(
        builtin_name: &str,
        authored_args: &[(Option<String>, Expr)],
        evaluated: &[(Option<String>, Value)],
        has_receiver: bool,
        markup: Option<&[crate::ast::BareAttribute]>,
        binding_name: Option<&str>,
    ) -> ElementMetadata {
        let builtin = prelude::builtin(builtin_name);
        let offset = usize::from(has_receiver);
        let mut positional = offset;
        let mut explicit_id: Option<Arc<str>> = None;
        let mut attributes = Vec::new();
        for (index, (label, _)) in authored_args.iter().enumerate() {
            let param = match label {
                Some(name) => Some(name.as_str()),
                None => {
                    let name = builtin
                        .and_then(|b| b.parameters.get(positional))
                        .map(|p| p.name);
                    positional += 1;
                    name
                }
            };
            let Some(param) = param else {
                continue;
            };
            let Some((_, value)) = evaluated.get(index + offset) else {
                continue;
            };
            if param == "id" {
                if let Value::String(id) = value
                    && !id.is_empty()
                {
                    explicit_id = Some(id.clone());
                }
                continue;
            }
            if SKIPPED_ATTRS.contains(&param) {
                continue;
            }
            if let Some(formatted) = format_attribute_value(value) {
                attributes.push((Arc::from(param), Arc::from(formatted)));
            }
        }
        let utilities = markup.filter(|attrs| !attrs.is_empty()).map(|attrs| {
            Arc::from(
                attrs
                    .iter()
                    .map(|attribute| attribute.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        });
        ElementMetadata {
            name: explicit_id.or_else(|| binding_name.map(Arc::from)),
            utilities,
            attributes: attributes.into(),
        }
    }

    pub(super) fn record_element_metadata(
        &mut self,
        value: &Value,
        metadata: ElementMetadata,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Value::Element(element) = value else {
            return Ok(());
        };
        if metadata.name.is_none() && metadata.utilities.is_none() && metadata.attributes.is_empty()
        {
            return Ok(());
        }
        let Some(old) = self
            .element_sources
            .get(&element.id)
            .filter(|source| {
                source.creation.span == span
                    && source.creation.source.as_ref() == self.module
                    && source.owner.as_ref() == element.id
            })
            .cloned()
        else {
            return Ok(());
        };
        let mut next = (*old).clone();
        let mut changed = false;
        if next.name.is_none() && metadata.name.is_some() {
            next.name = metadata.name;
            changed = true;
        }
        if next.utilities.is_none() && metadata.utilities.is_some() {
            next.utilities = metadata.utilities;
            changed = true;
        }
        if next.attributes.is_empty() && !metadata.attributes.is_empty() {
            next.attributes = metadata.attributes;
            changed = true;
        }
        if !changed {
            return Ok(());
        }
        self.commit_element_source(element, &old, next, span)
    }

    pub(super) fn record_element_binding_name(
        &mut self,
        value: &Value,
        name: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Value::Element(element) = value else {
            return Ok(());
        };
        let Some(old) = self
            .element_sources
            .get(&element.id)
            .filter(|source| source.owner.as_ref() == element.id && source.name.is_none())
            .cloned()
        else {
            return Ok(());
        };
        let mut next = (*old).clone();
        next.name = Some(Arc::from(name));
        self.commit_element_source(element, &old, next, span)
    }

    pub(super) fn record_element_source(
        &mut self,
        value: &Value,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Value::Element(element) = value else {
            return Ok(());
        };
        if self.element_sources.contains_key(&element.id) {
            return Ok(());
        }
        let source = Arc::new(crate::ElementSource {
            creation: self.source_location(span),
            owner: Arc::from(element.id.as_str()),
            name: None,
            utilities: None,
            attributes: Arc::from([]),
            call_sites: self.source_calls.clone(),
        });
        let mut bytes = source.retained_bytes();
        let mut pending: Vec<&Element> = vec![element.as_ref()];
        while let Some(element) = pending.pop() {
            // Existing child objects keep their constructor location when grouped or plotted.
            if self.element_sources.contains_key(&element.id) {
                continue;
            }
            bytes = bytes.saturating_add(entry_bytes(&element.id));
            self.element_sources
                .insert(element.id.clone(), source.clone());
            self.check_element_source_limit(
                "element source metadata exceeds the element budget",
                span,
            )?;
            if let Some(children) = element.geometry.children() {
                pending.extend(children);
            }
        }
        self.charge_retained_bytes(
            bytes,
            "element source metadata exceeds the preparation byte budget",
            span,
        )
    }
}
