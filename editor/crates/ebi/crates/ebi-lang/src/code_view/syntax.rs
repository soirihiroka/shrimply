//! Ebi keeps its own direct parser; foreign Code languages use the Tree-sitter grammar registry.
use crate::ast::{Statement, StatementKind};
use ebi_core::code::{Content, Document, Language, Scope, SyntaxIssue};
use std::{collections::BTreeMap, sync::Arc};

// Displayed source is data, not an executable Engine module. A fixed policy lets
// all views reuse one syntax artifact independent of the host program's limits.
const MAX_DISPLAY_PARSE_STEPS: usize = 200_000;

pub(super) fn install() {
    static INSTALLED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INSTALLED.get_or_init(|| {
        ebi_data::code::register_parser(Language::Ebi, parse_ebi)
            .expect("canonical Ebi source parser")
    });
}
pub(super) fn parse(document: Document) -> Result<Document, String> {
    install();
    ebi_data::code::parse(document)
}
fn parse_ebi(mut document: Document) -> Result<Document, String> {
    if document.syntax_parsed && document.syntax.is_present()
        || !matches!(document.content, Content::Source)
    {
        return Ok(document);
    }
    if document.language != Language::Ebi {
        return ebi_data::code::parse(document);
    }
    let (recovery, highlights) =
        crate::parser::parse_highlighted(&document.path, &document.text, MAX_DISPLAY_PARSE_STEPS);
    document.highlights = highlights.into();
    if let Some(error) = recovery.diagnostic {
        document.diagnostics = vec![SyntaxIssue {
            line: error.span.line,
            column: error.span.column,
            message: error.message.into(),
        }]
        .into();
    }
    let mut scopes = Vec::new();
    let line_ends: Vec<_> = document
        .text
        .char_indices()
        .filter(|(index, ch)| {
            *ch == '\n' || *ch == '\r' && !document.text[*index..].starts_with("\r\n")
        })
        .map(|(at, ch)| at + ch.len_utf8())
        .collect();
    fn walk(
        statements: &[Statement],
        line_ends: &[usize],
        parent: &str,
        depth: usize,
        scopes: &mut Vec<Scope>,
    ) {
        let mut names = BTreeMap::<String, usize>::new();
        for (index, statement) in statements.iter().enumerate() {
            statement.visit_own_expressions(&mut |expr| {
                if let crate::ast::ExprKind::Function(declaration) = &expr.kind {
                    walk(
                        std::slice::from_ref(declaration),
                        line_ends,
                        &format!("{parent}/statement:{index}"),
                        depth,
                        scopes,
                    );
                }
            });
            let label = match &statement.kind {
                StatementKind::Function { name, .. } => format!(
                    "function:{}",
                    if name.starts_with('$') {
                        "anonymous"
                    } else {
                        name
                    }
                ),
                StatementKind::If { .. } => "if".into(),
                StatementKind::For { .. } => "for".into(),
                StatementKind::Repeat { .. } => "repeat".into(),
                StatementKind::Match { .. } => "match".into(),
                _ => continue,
            };
            let count = names.entry(label.clone()).or_default();
            *count += 1;
            let id = if parent.is_empty() {
                format!("{label}#{count}")
            } else {
                format!("{parent}/{label}#{count}")
            };
            let end_line = line_ends.partition_point(|end| *end < statement.span.end) + 1;
            scopes.push(Scope {
                id: Arc::from(id.as_str()),
                label: label.into(),
                start_line: statement.span.line,
                end_line,
                start_byte: statement.span.start,
                end_byte: statement.span.end,
                depth,
            });
            let mut branch = 0;
            statement.visit_child_blocks(|body| {
                walk(
                    body,
                    line_ends,
                    &format!("{id}/branch:{branch}"),
                    depth + 1,
                    scopes,
                );
                branch += 1;
            });
        }
    }
    let module = Arc::new(recovery.module);
    walk(&module.statements, &line_ends, "", 1, &mut scopes);
    let bytes = serde_json::to_vec(module.as_ref())
        .map_err(|error| error.to_string())?
        .len();
    document.syntax = ebi_core::code::SyntaxArtifact::shared(module, bytes);
    document.scopes = scopes.into();
    document.syntax_parsed = true;
    Ok(document)
}
