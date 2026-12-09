use crate::EditorBuffer;
use ebi_lang::{
    Engine, MemorySources,
    core::{
        Type,
        code::{Highlight, normalize_highlights},
    },
    editing::{inferred_bindings, recovery_prefix, type_display},
};
use std::{cmp::Reverse, ops::Range, sync::OnceLock};

/// Virtual text drawn by editor hosts. Its inlays never enter the source buffer.
pub struct DisplayText {
    pub text: String,
    pub highlights: Vec<Highlight>,
    pub(super) gutter: OnceLock<Vec<crate::GutterLine>>,
    edits: Vec<Projection>,
}

struct Projection {
    source: Range<usize>,
    display: Range<usize>,
    ty: Option<Type>,
}

fn project(edits: &[Projection], offset: usize, after: bool) -> usize {
    let index = edits
        .partition_point(|edit| edit.source.start < offset || after && edit.source.start == offset);
    index.checked_sub(1).map_or(offset, |index| {
        let edit = &edits[index];
        if offset < edit.source.end {
            edit.display.start
        } else {
            edit.display.end + offset - edit.source.end
        }
    })
}

impl DisplayText {
    pub fn inlay_color(dark: bool) -> [u8; 3] {
        if dark {
            [183, 183, 190]
        } else {
            [100, 100, 105]
        }
    }

    fn preceding_edit(&self, offset: usize) -> Option<&Projection> {
        let index = self
            .edits
            .partition_point(|edit| edit.display.start <= offset);
        self.edits.get(index.checked_sub(1)?)
    }

    pub(super) fn inlay_type(&self, offset: usize) -> Option<&Type> {
        self.preceding_edit(offset)
            .filter(|edit| edit.display.contains(&offset))?
            .ty
            .as_ref()
    }

    pub(super) fn glyph_source_offset(&self, offset: usize) -> Option<usize> {
        self.preceding_edit(offset)
            .is_none_or(|edit| !edit.display.contains(&offset))
            .then(|| self.source_offset(offset))
    }

    pub fn source_offset(&self, offset: usize) -> usize {
        self.preceding_edit(offset).map_or(offset, |edit| {
            if offset < edit.display.end {
                edit.source.start
            } else {
                edit.source.end + offset - edit.display.end
            }
        })
    }

    pub fn offset(&self, offset: usize, after: bool) -> usize {
        project(&self.edits, offset, after)
    }

    pub fn range(&self, source: Range<usize>) -> Range<usize> {
        if source.is_empty() {
            let offset = self.offset(source.start, false);
            return offset..offset;
        }
        let start = self.offset(source.start, true);
        start..self.offset(source.end, false).max(start)
    }
}

impl EditorBuffer {
    pub fn display(&mut self) -> &DisplayText {
        if self.display.is_none() {
            let _ = self.presentation();
            let (recovery, _) = self.parsed.as_ref().expect("editor syntax");
            let source = &self.text.source;
            let highlights = &self
                .presentation
                .as_ref()
                .expect("editor presentation")
                .highlights;
            const ENTRY: &str = "editor.ebi";
            let mut engine = Engine::new(Default::default());
            let mut sources = MemorySources::default();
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
            let mut visual = String::with_capacity(source.len());
            let mut prev = 0;
            let mut source_utf16 = 0;
            let mut display_utf16 = 0;
            let mut projections = vec![];
            let mut bytes = vec![];
            let mut styled = vec![];
            let mut edits: Vec<_> = self
                .folds
                .iter()
                .cloned()
                .map(|range| (range, " …".into(), None))
                .collect();
            if let Some(module) = &checked {
                for (span, ty) in inferred_bindings(&module.ast, &module.checked) {
                    let label = format!(": {}", type_display::compact(&module.checked, ty));
                    edits.push((span.end..span.end, label, Some(ty.clone())));
                }
            }
            edits.sort_by_key(|(range, _, _)| (range.start, Reverse(range.end)));
            for (range, label, ty) in edits {
                if range.start < prev {
                    continue;
                }
                let chunk = &source[prev..range.start];
                visual.push_str(chunk);
                let chunk_utf16 = chunk.encode_utf16().count();
                source_utf16 += chunk_utf16;
                display_utf16 += chunk_utf16;
                let start = visual.len();
                visual.push_str(&label);
                let end = visual.len();
                styled.push(Highlight {
                    start,
                    end,
                    kind: "inlay".into(),
                });
                prev = range.end;
                let hidden = source[range.clone()].encode_utf16().count();
                let inserted = label.encode_utf16().count();
                bytes.push(Projection {
                    source: range,
                    display: start..end,
                    ty: None,
                });
                projections.push(Projection {
                    source: source_utf16..source_utf16 + hidden,
                    display: display_utf16..display_utf16 + inserted,
                    ty,
                });
                source_utf16 += hidden;
                display_utf16 += inserted;
            }
            visual.push_str(&source[prev..]);
            styled.extend(highlights.iter().map(|mark| Highlight {
                start: project(&bytes, mark.start, true),
                end: project(&bytes, mark.end, false),
                kind: mark.kind.clone(),
            }));
            let highlights = normalize_highlights(&styled, &visual);
            self.display = Some(DisplayText {
                text: visual,
                highlights,
                gutter: OnceLock::new(),
                edits: projections,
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
        let mut input = crate::KeyInput {
            key: "[".into(),
            modifiers: crate::Modifiers::default(),
        };
        assert!(!editor.shortcut(&input));
        input.modifiers.control = true;
        input.modifiers.alt = true;
        assert!(!editor.shortcut(&input));
        input.modifiers.alt = false;
        assert!(editor.shortcut(&input));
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
        input.key = "]".into();
        assert!(editor.shortcut(&input));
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
