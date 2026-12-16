use crate::{DiagnosticMark, EditorBuffer, diagnostic_range};
use ebi_core::text::Utf16Index;
use ebi_lang::{
    Engine, MemorySources,
    core::{
        Type,
        code::{Highlight, normalize_highlights},
    },
    editing::{inferred_bindings, recovery_prefix, source_diagnostics, type_display},
};
use std::{cmp::Reverse, ops::Range, sync::OnceLock};

/// Virtual text drawn by editor hosts. Its inlays never enter the source buffer.
pub struct DisplayText {
    pub text: String,
    pub highlights: Vec<Highlight>,
    pub(super) diagnostics: Vec<DiagnosticMark>,
    pub(super) gutter: OnceLock<Vec<crate::GutterLine>>,
    edits: Vec<Projection>,
    pub(crate) source_utf16: Utf16Index,
    pub(crate) display_utf16: Utf16Index,
}

struct Projection {
    source: Range<usize>,
    display: Range<usize>,
    ty: Option<Type>,
}

fn map_offset(
    edits: &[Projection],
    offset: usize,
    after: bool,
    ranges: impl Fn(&Projection) -> (&Range<usize>, &Range<usize>),
) -> usize {
    let index = edits.partition_point(|e| {
        let start = ranges(e).0.start;
        start < offset || after && start == offset
    });
    index.checked_sub(1).map_or(offset, |i| {
        let (from, to) = ranges(&edits[i]);
        if offset < from.end {
            to.start
        } else {
            to.end + offset - from.end
        }
    })
}

fn project(edits: &[Projection], offset: usize, after: bool) -> usize {
    map_offset(edits, offset, after, |e| (&e.source, &e.display))
}

impl DisplayText {
    fn edit_at_display(&self, byte: usize) -> Option<&Projection> {
        let index = self
            .edits
            .partition_point(|e| e.display.start <= byte)
            .checked_sub(1)?;
        self.edits.get(index).filter(|e| e.display.contains(&byte))
    }

    pub(super) fn inlay_type_byte(&self, byte: usize) -> Option<&Type> {
        self.edit_at_display(byte)?.ty.as_ref()
    }

    pub(super) fn glyph_source_byte(&self, byte: usize) -> Option<usize> {
        self.edit_at_display(byte)
            .is_none()
            .then(|| self.source_byte(byte))
    }

    pub(super) fn source_byte(&self, byte: usize) -> usize {
        map_offset(&self.edits, byte, true, |e| (&e.display, &e.source))
    }

    pub(super) fn offset_bytes(&self, byte: usize, after: bool) -> usize {
        project(&self.edits, byte, after)
    }

    pub(super) fn range_bytes(&self, source: Range<usize>) -> Range<usize> {
        if source.is_empty() {
            let offset = self.offset_bytes(source.start, false);
            return offset..offset;
        }
        let start = self.offset_bytes(source.start, true);
        start..self.offset_bytes(source.end, false).max(start)
    }

    pub(super) fn display_utf16_to_byte(&self, utf16: usize) -> usize {
        self.display_utf16.byte_at_utf16(&self.text, utf16)
    }

    pub fn source_offset(&self, offset: usize) -> usize {
        self.source_utf16
            .utf16_at_byte(self.source_byte(self.display_utf16_to_byte(offset)))
    }

    pub fn offset(&self, offset: usize, after: bool) -> usize {
        let byte = self
            .source_utf16
            .raw_byte_at_utf16(offset.min(self.source_utf16.utf16_len()));
        self.display_utf16
            .utf16_at_byte(self.offset_bytes(byte, after))
    }
}

#[derive(Default)]
pub(crate) struct SourceAnalysis {
    inlays: Vec<(usize, String, Type)>,
    issues: Vec<ebi_lang::LintDiagnostic>,
}

impl EditorBuffer {
    pub fn display(&mut self) -> &DisplayText {
        if self.display.is_none() {
            self.parse_if_needed();
            let syntax = self.parsed.as_ref().expect("editor syntax");
            let highlights = &syntax.highlights;
            let source = &self.core.source;
            let source_utf16 = Utf16Index::new(source);
            let analysis = self.analysis.get_or_insert_with(|| {
                let Some(recovery) = &syntax.ebi else {
                    return SourceAnalysis::default();
                };
                const ENTRY: &str = "editor.ebi";
                let (mut engine, mut sources) =
                    (Engine::new(Default::default()), MemorySources::default());
                sources.insert(ENTRY, source);
                let checked = engine
                    .lint(ENTRY, &sources)
                    .or_else(|diagnostic| {
                        let end = recovery_prefix(recovery, &diagnostic, ENTRY);
                        if end == 0 {
                            return Err(diagnostic);
                        }
                        sources.insert(ENTRY, &source[..end]);
                        engine.lint(ENTRY, &sources)
                    })
                    .ok()
                    .and_then(|mut report| report.modules.remove(ENTRY));
                let inlays = checked
                    .as_ref()
                    .map(|module| {
                        inferred_bindings(&module.ast, &module.checked)
                            .into_iter()
                            .map(|(span, ty)| {
                                (
                                    span.end,
                                    format!(": {}", type_display::compact(&module.checked, ty)),
                                    ty.clone(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                SourceAnalysis {
                    inlays,
                    issues: source_diagnostics(source, recovery),
                }
            });
            let mut edits: Vec<_> = self
                .folds
                .iter()
                .cloned()
                .map(|r| (r, " …".into(), None))
                .chain(
                    analysis
                        .inlays
                        .iter()
                        .map(|(end, label, ty)| (*end..*end, label.clone(), Some(ty.clone()))),
                )
                .collect();
            edits.sort_by_key(|(r, _, _)| (r.start, Reverse(r.end)));
            let (mut visual, mut prev) = (String::with_capacity(source.len()), 0);
            let (mut projections, mut inlays) = (Vec::new(), Vec::new());
            for (range, label, ty) in edits {
                if range.start < prev {
                    continue;
                }
                visual.push_str(&source[prev..range.start]);
                let start = visual.len();
                visual.push_str(&label);
                let end = visual.len();
                inlays.push(Highlight {
                    start,
                    end,
                    kind: "inlay".into(),
                });
                prev = range.end;
                projections.push(Projection {
                    source: range,
                    display: start..end,
                    ty,
                });
            }
            visual.push_str(&source[prev..]);
            let mut styled: Vec<_> = highlights
                .iter()
                .map(|m| Highlight {
                    start: project(&projections, m.start, true),
                    end: project(&projections, m.end, false),
                    kind: m.kind.clone(),
                })
                .collect();
            let mut diagnostics = Vec::new();
            for issue in &analysis.issues {
                let bytes = diagnostic_range(source, issue.span.start..issue.span.end);
                if issue.is_unnecessary() {
                    let dim = |s, e| Highlight {
                        start: project(&projections, s, true),
                        end: project(&projections, e, false),
                        kind: "unused".into(),
                    };
                    styled.push(dim(bytes.start, bytes.end));
                    let first = highlights.partition_point(|s| s.end <= bytes.start);
                    styled.extend(
                        highlights[first..]
                            .iter()
                            .take_while(|s| s.start < bytes.end)
                            .map(|s| dim(s.start.max(bytes.start), s.end.min(bytes.end))),
                    );
                }
                diagnostics.push(DiagnosticMark {
                    range: source_utf16.utf16_at_byte(bytes.start)
                        ..source_utf16.utf16_at_byte(bytes.end),
                    bytes,
                    severity: issue.severity,
                    message: issue.message.clone(),
                });
            }
            styled.extend(inlays);
            // The parser already normalized source spans. Only projection or
            // diagnostic overrides can introduce overlaps in the display.
            let display_utf16 = if projections.is_empty() {
                source_utf16.clone()
            } else {
                Utf16Index::new(&visual)
            };
            self.display = Some(DisplayText {
                highlights: if projections.is_empty() && styled.len() == highlights.len() {
                    styled
                } else {
                    normalize_highlights(&styled, &visual)
                },
                text: visual,
                diagnostics,
                gutter: OnceLock::new(),
                edits: projections,
                source_utf16,
                display_utf16,
            });
        }
        self.display.as_ref().expect("editor display")
    }
}

#[cfg(test)]
mod tests {
    use crate::EditorBuffer;

    #[test]
    fn shared_types_are_inlay_text_and_preserve_source_offsets() {
        let source = "# 🌊\nlet count = int(42)\nlet explicit: Int = 42\nlet next = (";
        let mut editor = EditorBuffer::script(source.into());
        let end = "# 🌊\nlet count".encode_utf16().count();
        let display = editor.display();
        assert!(
            display.text.contains("let count: Int = int(42)"),
            "{}",
            display.text
        );
        assert!(display.text.contains("let explicit: Int = 42"));
        assert_eq!(display.offset(end, false), end);
        assert_eq!(display.offset(end, true), end + ": Int".len());
        assert_eq!(display.source_offset(end + 2), end);
        assert_eq!(
            display.source_offset(display.offset(end + 1, true)),
            end + 1
        );
        assert_eq!(editor.source(), source);
    }

    #[test]
    fn hovering_a_shortened_inlay_reveals_its_complete_type() {
        let source = concat!(
            "# 🌊\n",
            r#"let code = r"def label(count):\n    return count""#
        );
        let mut editor = EditorBuffer::script(source.into());
        let displayed = &editor.display().text;
        let start = displayed.find(": \"def label(count):…\"").unwrap();
        let hint = displayed[..start].encode_utf16().count();
        let hover = editor.hover_display_utf16(hint + 2).unwrap();
        assert!(hover.signature.unwrap().contains("return count"));
        assert_eq!(editor.source(), source);
    }

    #[test]
    fn folding_keeps_source_offsets_and_inlay_hover_across_nested_levels() {
        let source = "fn demo(): Number {\n    let rows = [\n        { x=0, y=2 },\n        { x=1, y=4 },\n    ]\n    return 1\n}\n";
        let mut editor = EditorBuffer::script(source.into());
        let at = source.find("x=0").unwrap();
        editor.move_utf16(at, false);
        let mut input = nori_input::KeyboardEvent {
            key: nori_input::Key::Character('['),
            ..Default::default()
        };
        assert!(!editor.shortcut(input));
        input.modifiers.ctrl = true;
        input.modifiers.meta = cfg!(target_os = "macos");
        input.modifiers.alt = true;
        assert!(!editor.shortcut(input));
        input.modifiers.alt = false;
        assert!(editor.shortcut(input));
        let display = editor.display();
        let hint = display.text.find("List<{…},2>").unwrap();
        let offset = display.text[..hint].encode_utf16().count();
        assert!(!display.text.contains("x=0"));
        let kind = editor
            .hover_display_utf16(offset)
            .unwrap()
            .signature
            .unwrap();
        assert!(kind.contains("x: Number"));
        assert!(kind.contains("y: Number"));
        assert!(editor.command(crate::Command::Fold, false, false, None));
        assert!(!editor.display().text.contains("rows"));
        assert!(editor.command(crate::Command::Unfold, false, false, None));
        assert!(editor.display().text.contains("rows"));
        assert!(!editor.display().text.contains("x=0"));
        editor.move_utf16(source.find("let rows").unwrap(), false);
        input.key = nori_input::Key::Character(']');
        assert!(editor.shortcut(input));
        assert!(editor.display().text.contains("x=0"));
        assert_eq!(editor.source(), source);
        assert!(!editor.changed());

        editor.move_utf16(at, false);
        assert!(editor.command(crate::Command::Fold, false, false, None));
        assert!(editor.command(crate::Command::Delete, false, false, None));
        assert!(editor.display().text.contains("x=0"));
        assert_eq!(editor.source(), source);

        assert!(editor.command(crate::Command::Fold, false, false, None));
        let opener = source.find('[').unwrap();
        editor.replace_utf16(Some(opener..opener + 1), "");
        assert!(editor.display().text.contains("x=0"));
    }
}
