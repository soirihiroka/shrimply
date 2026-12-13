//! Caret-relative decorations in source coordinates for the editor renderers.
use crate::{EditorBuffer, line_at};
use ebi_core::text::Utf16Index;
use ebi_lang::{
    core::code::Highlight,
    editing::{SymbolOccurrences, closing_delimiter, symbol_occurrences},
    parser::Recovery,
};
use serde::Serialize;
use std::{collections::HashSet, ops::Range};

#[derive(Clone, Copy, Serialize)]
pub struct GutterLine {
    #[serde(skip)]
    pub display_byte: usize,
    pub number: usize,
    pub folded: Option<bool>,
}

#[derive(Serialize)]
pub struct ScopeGuide {
    pub indent: Range<usize>,
    pub body: Range<usize>,
    #[serde(skip)]
    scope: Range<usize>,
}

#[derive(Serialize)]
pub struct CaretHighlights {
    pub guides: Vec<ScopeGuide>,
    pub active_guide: Option<usize>,
    pub brackets: Option<[Range<usize>; 2]>,
    pub occurrences: Vec<Range<usize>>,
}

#[cfg(feature = "surface")]
pub(crate) struct ByteHighlights<'a> {
    pub guides: &'a [ScopeGuide],
    pub active_guide: Option<usize>,
    pub brackets: Option<&'a [Range<usize>; 2]>,
    pub occurrences: &'a [Range<usize>],
}

pub(super) struct Context {
    guides: Vec<ScopeGuide>,
    brackets: Vec<[Range<usize>; 2]>,
    bracket_index: Vec<(Range<usize>, usize)>,
    code_brackets: usize,
    occurrences: Vec<SymbolOccurrences>,
    occurrence_index: Vec<(Range<usize>, usize)>,
    fold_regions: Vec<Range<usize>>,
}

impl EditorBuffer {
    fn context(&mut self) -> &Context {
        self.parse_if_needed();
        let (source, names) = (&self.core.source, &self.names);
        let (recovery, highlights) = self.parsed.as_ref().expect("editor syntax");
        self.context
            .get_or_insert_with(|| Context::new(source, recovery, highlights, names))
    }

    pub fn definition_link(&mut self, displayed: usize) -> Option<Range<usize>> {
        let byte = self.display().display_utf16_to_byte(displayed);
        let range = self.definition_source_range(byte)?;
        let display = self.display();
        Some(display.display_range_utf16(display.range_bytes(range)))
    }

    pub(super) fn definition_source_range(&mut self, display_byte: usize) -> Option<Range<usize>> {
        let source_byte = self.display().glyph_source_byte(display_byte)?;
        self.definition_byte(source_byte).map(|(range, _)| range)
    }

    pub(super) fn definition_at_glyph_utf16(&mut self, displayed_utf16: usize) -> Option<usize> {
        let display_byte = self.display().display_utf16_to_byte(displayed_utf16);
        let source_byte = self.display().glyph_source_byte(display_byte)?;
        self.definition_byte(source_byte).map(|(_, target)| target)
    }

    fn definition_byte(&mut self, byte: usize) -> Option<(Range<usize>, usize)> {
        let context = self.context();
        let (range, index) = group_at(&context.occurrence_index, byte)?;
        range.contains(&byte).then(|| {
            context.occurrences[*index]
                .definition
                .as_ref()
                .map(|t| (range.clone(), t.start))
        })?
    }

    pub(super) fn fold(&mut self, collapse: bool) -> bool {
        self.context();
        let caret = self.core.caret;
        let line = line_at(self.source(), caret);
        let at_caret = |r: &&Range<usize>| {
            line.contains(&r.start) || r.start == line.end || r.contains(&caret)
        };
        let region = if collapse {
            self.context
                .as_ref()
                .expect("editor context")
                .fold_regions
                .iter()
                .filter(at_caret)
                .filter(|r| {
                    !self
                        .folds
                        .iter()
                        .any(|f| f.start <= r.start && r.end <= f.end)
                })
                .min_by_key(|r| r.len())
                .cloned()
        } else {
            self.folds
                .iter()
                .filter(|r| at_caret(r) || r.end == caret)
                .max_by_key(|r| r.len())
                .cloned()
        };
        let Some(region) = region else { return false };
        self.apply_fold(region, collapse);
        true
    }

    fn apply_fold(&mut self, region: Range<usize>, collapse: bool) {
        if collapse {
            if region.contains(&self.core.caret) {
                self.set_caret(region.start, false);
            }
            self.folds.push(region);
            self.display = None;
            self.core.revision += 1;
        } else {
            self.unfold_where(|f| *f != region);
        }
        self.completion = None;
    }

    pub fn toggle_fold_at_line(&mut self, number: usize) -> bool {
        let Some((end, _)) = number
            .checked_sub(1)
            .and_then(|i| self.source().match_indices('\n').nth(i))
        else {
            return false;
        };
        self.context();
        let collapsed = self
            .folds
            .iter()
            .filter(|r| r.start == end)
            .max_by_key(|r| r.end);
        let region = collapsed.or_else(|| {
            self.context
                .as_ref()?
                .fold_regions
                .iter()
                .filter(|r| r.start == end && !self.folds.iter().any(|f| f.contains(&end)))
                .max_by_key(|r| r.end)
        });
        let Some(region) = region.cloned() else {
            return false;
        };
        self.apply_fold(region, collapsed.is_none());
        true
    }

    pub fn gutter_lines(&mut self) -> &[GutterLine] {
        self.display();
        self.context();
        let display = self.display.as_ref().expect("editor display");
        display.gutter.get_or_init(|| {
            let foldable: HashSet<_> = self
                .context
                .as_ref()
                .expect("editor context")
                .fold_regions
                .iter()
                .map(|r| r.start)
                .collect();
            let folded: HashSet<_> = self.folds.iter().map(|r| r.start).collect();
            let mut source_lines = self.core.source.split('\n').enumerate().peekable();
            let (mut source_byte, mut display_byte) = (0, 0);
            display
                .text
                .split('\n')
                .map(|line| {
                    let offset = display.source_byte(display_byte);
                    while let Some((_, text)) = source_lines.peek() {
                        let next = source_byte + text.len() + 1;
                        if next > offset {
                            break;
                        }
                        source_byte = next;
                        source_lines.next();
                    }
                    let &(index, text) =
                        source_lines.peek().expect("display line has a source line");
                    let end = source_byte + text.len();
                    let entry = GutterLine {
                        display_byte,
                        number: index + 1,
                        folded: foldable.contains(&end).then(|| folded.contains(&end)),
                    };
                    display_byte += line.len() + 1;
                    entry
                })
                .collect()
        })
    }

    pub(super) fn restore_folds(&mut self, mut folds: Vec<Range<usize>>) {
        if !folds.is_empty() {
            let regions = &self.context().fold_regions;
            folds.retain(|f| regions.contains(f));
            self.folds = folds;
        }
    }

    fn resolve_highlights(&self) -> (Option<usize>, Option<&[Range<usize>; 2]>, &[Range<usize>]) {
        if !self.focused {
            return (None, None, &[]);
        }
        let (caret, selection) = (self.core.caret, self.core.selection());
        let ctx = self.context.as_ref().expect("editor context");
        let active_guide = ctx
            .guides
            .iter()
            .enumerate()
            .filter(|(_, g)| g.scope.contains(&caret))
            .min_by_key(|(_, g)| g.scope.len())
            .map(|(i, _)| i);
        let brackets = group_at(&ctx.bracket_index, caret)
            .map(|(_, i)| &ctx.brackets[*i])
            .or_else(|| {
                ctx.brackets[..ctx.code_brackets]
                    .iter()
                    .filter(|[o, c]| o.end <= caret && caret <= c.start)
                    .min_by_key(|[o, c]| c.end - o.start)
            });
        let occurrences = group_at(&ctx.occurrence_index, selection.start)
            .filter(|(r, _)| selection.is_empty() || *r == selection)
            .map_or(&[][..], |(_, i)| ctx.occurrences[*i].ranges.as_slice());
        (active_guide, brackets, occurrences)
    }

    pub fn caret_highlights(&mut self) -> CaretHighlights {
        self.context();
        let utf16 = Utf16Index::new(self.source());
        let map = |r: &Range<usize>| utf16.utf16_at_byte(r.start)..utf16.utf16_at_byte(r.end);
        let (active_guide, brackets, occurrences) = self.resolve_highlights();
        let ctx = self.context.as_ref().expect("editor context");
        CaretHighlights {
            guides: ctx
                .guides
                .iter()
                .map(|g| ScopeGuide {
                    indent: map(&g.indent),
                    body: map(&g.body),
                    scope: 0..0,
                })
                .collect(),
            active_guide,
            brackets: brackets.map(|[a, b]| [map(a), map(b)]),
            occurrences: occurrences.iter().map(map).collect(),
        }
    }

    #[cfg(feature = "surface")]
    pub(crate) fn display_context(&mut self) -> (&crate::DisplayText, ByteHighlights<'_>) {
        self.display();
        self.context();
        let (active_guide, brackets, occurrences) = self.resolve_highlights();
        let ctx = self.context.as_ref().expect("editor context");
        (
            self.display.as_ref().expect("editor display"),
            ByteHighlights {
                guides: &ctx.guides,
                active_guide,
                brackets,
                occurrences,
            },
        )
    }
}

impl Context {
    fn new(source: &str, recovery: &Recovery, highlights: &[Highlight], names: &[String]) -> Self {
        let mut brackets: Vec<_> = delimiter_pairs(source, highlights)
            .into_iter()
            .map(|[o, c]| [o..o + 1, c..c + 1])
            .collect();
        let code_brackets = brackets.len();
        brackets.extend(recovery.markup.iter().filter_map(|tag| {
            let close = tag.closing?;
            (source.get(close.start..close.end) == Some(tag.name.as_str())).then_some([
                tag.name_span.start..tag.name_span.end,
                close.start..close.end,
            ])
        }));
        let fold_regions = brackets
            .iter()
            .filter_map(|[open, close]| {
                let (start, closing_line) = (
                    line_at(source, open.start).end,
                    line_at(source, close.start).start,
                );
                (start + 1 < closing_line).then(|| start..closing_line - 1)
            })
            .collect();
        let guides = brackets
            .iter()
            .filter_map(|[open, close]| {
                let (first, last) = (line_at(source, open.start), line_at(source, close.start));
                if first.start == last.start {
                    return None;
                }
                let line = &source[first.clone()];
                let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                let end = if matches!(source[last.start..close.start].trim(), "" | "</") {
                    last.start
                } else {
                    last.end
                };
                let start = first.end + 1;
                (start < end).then(|| ScopeGuide {
                    indent: first.start..first.start + indent,
                    body: start..end,
                    scope: open.start..close.end,
                })
            })
            .collect();
        let occurrences: Vec<_> = symbol_occurrences(source, recovery, names)
            .into_iter()
            .filter(|g| !g.ranges.is_empty())
            .collect();
        let bracket_index = range_index(brackets.iter().map(|p| p.as_slice()));
        let occurrence_index = range_index(occurrences.iter().map(|g| g.ranges.as_slice()));
        Self {
            guides,
            brackets,
            bracket_index,
            code_brackets,
            occurrences,
            occurrence_index,
            fold_regions,
        }
    }
}

fn range_index<'a>(groups: impl Iterator<Item = &'a [Range<usize>]>) -> Vec<(Range<usize>, usize)> {
    let mut ranges: Vec<_> = groups
        .enumerate()
        .flat_map(|(i, g)| g.iter().cloned().map(move |r| (r, i)))
        .collect();
    ranges.sort_unstable_by_key(|(r, _)| r.start);
    ranges
}

fn group_at(index: &[(Range<usize>, usize)], caret: usize) -> Option<&(Range<usize>, usize)> {
    let pos = index
        .partition_point(|(r, _)| r.start <= caret)
        .checked_sub(1)?;
    index.get(pos).filter(|(r, _)| caret <= r.end)
}

pub(super) fn delimiter_pairs(source: &str, highlights: &[Highlight]) -> Vec<[usize; 2]> {
    let (mut pairs, mut openings, mut spans) =
        (Vec::new(), Vec::new(), highlights.iter().peekable());
    for (index, ch) in source.char_indices() {
        if !matches!(ch, '(' | '[' | '{' | ')' | ']' | '}') {
            continue;
        }
        while spans.peek().is_some_and(|s| s.end <= index) {
            spans.next();
        }
        if spans
            .peek()
            .is_some_and(|s| s.start <= index && matches!(s.kind.as_ref(), "string" | "comment"))
        {
            continue;
        }
        if let Some(close) = closing_delimiter(ch) {
            openings.push((index, close));
        } else if let Some((start, expected)) = openings.pop() {
            if ch == expected {
                pairs.push([start, index]);
            } else {
                openings.clear();
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{byte_at_utf16, utf16_at_byte};

    fn definition_at_utf16(buffer: &mut EditorBuffer, offset: usize) -> Option<usize> {
        let byte = byte_at_utf16(buffer.source(), offset);
        let (_, target) = buffer.definition_byte(byte)?;
        Some(utf16_at_byte(buffer.source(), target))
    }

    #[test]
    fn occurrences_follow_bindings_through_shadowing_and_unicode() {
        let source = concat!(
            "let text = \"value 🙂\"\n",
            "mut value = 1\n",
            "if true {\n",
            "  mut value = value + 1\n",
            "  value = value + 1\n",
            "}\n",
            "value\n",
        );
        let mut buffer = EditorBuffer::script(source.into());
        buffer.focus(true);
        let occurrences = |buffer: &mut EditorBuffer, needle: &str, skip: usize| {
            let caret = utf16_at_byte(source, source.find(needle).unwrap() + skip);
            buffer.move_utf16(caret, false);
            buffer
                .caret_highlights()
                .occurrences
                .iter()
                .map(|range| range.start)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            occurrences(&mut buffer, "mut value = 1", 5),
            ["mut value = 1", "= value + 1", "}\nvalue"]
                .into_iter()
                .zip([4, 2, 2])
                .map(|(needle, skip)| utf16_at_byte(source, source.find(needle).unwrap() + skip))
                .collect::<Vec<_>>(),
        );
        let inner = occurrences(&mut buffer, "  value = value", 3);
        let declaration = source.find("mut value = value").unwrap() + 4;
        let assignment = source.find("  value = value").unwrap();
        assert_eq!(
            inner,
            [declaration, assignment + 2, assignment + 10]
                .map(|offset| utf16_at_byte(source, offset))
        );
    }

    #[test]
    fn highlights_nested_scope_and_matching_brackets() {
        let source = concat!(
            "if true {\n",
            "  if true {\n",
            "    let items = [\"x]\", 2]\n",
            "  }\n",
            "}\n"
        );
        let mut buffer = EditorBuffer::script(source.into());
        buffer.focus(true);
        let open = source.find('[').unwrap();
        let close = source.rfind(']').unwrap();
        buffer.move_utf16(close, false);
        let highlights = buffer.caret_highlights();
        let guide = &highlights.guides[highlights.active_guide.unwrap()];
        assert_eq!(&source[guide.indent.clone()], "  ");
        assert!(guide.body.contains(&open));
        assert_eq!(
            highlights.brackets,
            Some([open..open + 1, close..close + 1])
        );
        buffer.move_utf16(source.find("x]").unwrap() + 1, false);
        assert_eq!(
            buffer.caret_highlights().brackets,
            Some([open..open + 1, close..close + 1])
        );
    }

    #[test]
    fn highlights_enum_qualifiers_variants_and_enclosing_attribute_braces() {
        let source = "<Box x_align={Align.Center} y_align={Align.Center} align={Align.Start}/>";
        let mut buffer = EditorBuffer::script(source.into());
        buffer.focus(true);
        let open = source.find('{').unwrap();
        let close = source.find('}').unwrap();
        buffer.move_utf16(source.find("Align").unwrap() + 2, false);
        let highlights = buffer.caret_highlights();
        assert_eq!(
            highlights
                .occurrences
                .iter()
                .map(|r| &source[r.clone()])
                .collect::<Vec<_>>(),
            ["Align"; 3]
        );
        assert_eq!(
            highlights.brackets,
            Some([open..open + 1, close..close + 1])
        );
        let member = source.find("Center").unwrap();
        buffer.move_utf16(member + 2, false);
        let highlights = buffer.caret_highlights();
        assert_eq!(
            highlights
                .occurrences
                .iter()
                .map(|r| &source[r.clone()])
                .collect::<Vec<_>>(),
            ["Center"; 2]
        );
        assert_eq!(definition_at_utf16(&mut buffer, member), None);
    }

    #[test]
    fn definitions_resolve_functions_parameters_and_local_enum_members() {
        let source = "enum Choice { First, Second }\nfn identity(value: Choice): Choice { return value }\nlet chosen = identity(Choice. # select a variant\n  First)\n";
        let mut buffer = EditorBuffer::script(source.into());
        assert_eq!(
            definition_at_utf16(&mut buffer, source.rfind("identity").unwrap()),
            source.find("identity")
        );
        assert_eq!(
            definition_at_utf16(&mut buffer, source.rfind("First").unwrap()),
            source.find("First")
        );
        assert_eq!(
            definition_at_utf16(&mut buffer, source.rfind("Choice").unwrap()),
            source.find("Choice")
        );
        assert_eq!(
            definition_at_utf16(&mut buffer, source.rfind("value").unwrap()),
            source.find("value")
        );
    }
}
