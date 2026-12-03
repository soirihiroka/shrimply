use crate::EditorBuffer;
use ebi_lang::{
    Engine, MemorySources,
    core::{
        Type,
        code::{Highlight, normalize_highlights},
    },
    editing::{inferred_bindings, recovery_prefix, type_display},
};
use std::ops::Range;

/// Virtual text drawn by editor hosts. Its inlays never enter the source buffer.
pub struct DisplayText {
    pub text: String,
    pub highlights: Vec<Highlight>,
    inlays: Vec<Inlay>,
}

struct Inlay {
    source: usize,
    display: Range<usize>,
    ty: Type,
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
}

impl DisplayText {
    pub fn inlay_color(dark: bool) -> [u8; 3] {
        if dark {
            [183, 183, 190]
        } else {
            [100, 100, 105]
        }
    }

    fn preceding_inlay(&self, offset: usize) -> Option<&Inlay> {
        let index = self
            .inlays
            .partition_point(|inlay| inlay.display.start <= offset);
        self.inlays.get(index.checked_sub(1)?)
    }

    pub(super) fn inlay_type(&self, offset: usize) -> Option<&Type> {
        self.preceding_inlay(offset)
            .filter(|inlay| inlay.display.contains(&offset))
            .map(|inlay| &inlay.ty)
    }

    pub fn source_offset(&self, offset: usize) -> usize {
        self.preceding_inlay(offset).map_or(offset, |inlay| {
            inlay.source + offset.saturating_sub(inlay.display.end)
        })
    }

    pub fn offset(&self, offset: usize, after: bool) -> usize {
        let index = self
            .inlays
            .partition_point(|inlay| inlay.source < offset || after && inlay.source == offset);
        index.checked_sub(1).map_or(offset, |index| {
            let inlay = &self.inlays[index];
            inlay.display.end + offset - inlay.source
        })
    }

    pub fn range(&self, source: Range<usize>) -> Range<usize> {
        if source.is_empty() {
            let offset = self.offset(source.start, false);
            return offset..offset;
        }
        self.offset(source.start, true)..self.offset(source.end, false)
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
            let mut inserted_utf16 = 0;
            let mut inlays = vec![];
            let mut bytes = vec![];
            let mut styled = vec![];
            if let Some(module) = &checked {
                for (span, ty) in inferred_bindings(&module.ast, &module.checked) {
                    let label = format!(": {}", type_display::compact(&module.checked, ty));
                    let chunk = &source[prev..span.end];
                    visual.push_str(chunk);
                    source_utf16 += chunk.encode_utf16().count();
                    let start = visual.len();
                    visual.push_str(&label);
                    styled.push(Highlight {
                        start,
                        end: visual.len(),
                        kind: "inlay".into(),
                    });
                    bytes.push((span.end, visual.len() - span.end));
                    let start = source_utf16 + inserted_utf16;
                    inserted_utf16 += label.encode_utf16().count();
                    inlays.push(Inlay {
                        source: source_utf16,
                        display: start..source_utf16 + inserted_utf16,
                        ty: ty.clone(),
                    });
                    prev = span.end;
                }
            }
            visual.push_str(&source[prev..]);
            let offset = |byte, after| {
                let index = bytes.partition_point(|&(at, _)| at < byte || after && at == byte);
                byte + index.checked_sub(1).map_or(0, |index| bytes[index].1)
            };
            styled.extend(highlights.iter().map(|mark| Highlight {
                start: offset(mark.start, true),
                end: offset(mark.end, false),
                kind: mark.kind.clone(),
            }));
            let highlights = normalize_highlights(&styled, &visual);
            self.display = Some(DisplayText {
                text: visual,
                highlights,
                inlays,
            });
        }
        self.display.as_ref().expect("editor display")
    }
}
