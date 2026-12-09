//! Caret-relative decorations in source coordinates for the editor renderers.
use crate::{DisplayText, EditorBuffer, line_at};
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
pub struct CaretHighlights<'a> {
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
        let source = &self.text.source;
        let names = &self.names;
        let (recovery, highlights) = self.parsed.as_ref().expect("editor syntax");
        self.context
            .get_or_insert_with(|| Context::new(source, recovery, highlights, names))
    }

    pub fn definition_at_utf16(&mut self, offset: usize) -> Option<usize> {
        self.definition(offset).map(|(_, target)| target)
    }

    pub fn definition_link(&mut self, displayed: usize) -> Option<Range<usize>> {
        let offset = self.display().glyph_source_offset(displayed)?;
        let (range, _) = self.definition(offset)?;
        Some(self.display().range(range))
    }

    pub(super) fn definition_at_glyph(&mut self, displayed: usize) -> Option<usize> {
        let offset = self.display().glyph_source_offset(displayed)?;
        self.definition_at_utf16(offset)
    }

    fn definition(&mut self, offset: usize) -> Option<(Range<usize>, usize)> {
        let context = self.context();
        let (range, index) = group_at(&context.occurrence_index, offset)?;
        if !range.contains(&offset) {
            return None;
        }
        context.occurrences[*index]
            .definition
            .as_ref()
            .map(|target| (range.clone(), target.start))
    }

    pub(super) fn fold(&mut self, collapse: bool) -> bool {
        self.context();
        let caret = self.text.caret;
        let line = line_at(self.source(), caret);
        let at_caret = |region: &&Range<usize>| {
            line.contains(&region.start) || region.start == line.end || region.contains(&caret)
        };
        if collapse {
            let context = self.context.as_ref().expect("editor context");
            let Some(region) = context
                .fold_regions
                .iter()
                .filter(at_caret)
                .filter(|region| {
                    !self
                        .folds
                        .iter()
                        .any(|fold| fold.start <= region.start && region.end <= fold.end)
                })
                .min_by_key(|region| region.len())
                .cloned()
            else {
                return false;
            };
            self.apply_fold(region, true);
        } else {
            let Some(region) = self
                .folds
                .iter()
                .filter(|region| at_caret(region) || region.end == caret)
                .max_by_key(|region| region.len())
                .cloned()
            else {
                return false;
            };
            self.apply_fold(region, false);
        }
        true
    }

    fn apply_fold(&mut self, region: Range<usize>, collapse: bool) {
        if collapse {
            if region.contains(&self.text.caret) {
                self.set_caret(region.start, false);
            }
            self.folds.push(region);
        } else {
            self.folds.retain(|fold| *fold != region);
        }
        self.completion = None;
        self.display = None;
        self.revision += 1;
    }

    pub fn toggle_fold_at_line(&mut self, number: usize) -> bool {
        let Some(index) = number.checked_sub(1) else {
            return false;
        };
        let Some((end, _)) = self.source().match_indices('\n').nth(index) else {
            return false;
        };
        self.context();
        let collapsed = self
            .folds
            .iter()
            .filter(|region| region.start == end)
            .max_by_key(|region| region.end);
        let region = collapsed.or_else(|| {
            self.context
                .as_ref()?
                .fold_regions
                .iter()
                .filter(|region| {
                    region.start == end && !self.folds.iter().any(|fold| fold.contains(&end))
                })
                .max_by_key(|region| region.end)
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
                .map(|region| region.start)
                .collect();
            let folded: HashSet<_> = self.folds.iter().map(|region| region.start).collect();
            let mut source_lines = self.text.source.split('\n').enumerate().peekable();
            let mut source_start = 0;
            let mut source_byte = 0;
            let mut display_unit = 0;
            let mut display_byte = 0;
            display
                .text
                .split('\n')
                .map(|line| {
                    let offset = display.source_offset(display_unit);
                    while let Some((_, text)) = source_lines.peek() {
                        let next = source_start + text.encode_utf16().count() + 1;
                        if next > offset {
                            break;
                        }
                        source_start = next;
                        source_byte += text.len() + 1;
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
                    display_unit += line.encode_utf16().count() + 1;
                    display_byte += line.len() + 1;
                    entry
                })
                .collect()
        })
    }

    pub(super) fn restore_folds(&mut self, mut folds: Vec<Range<usize>>) {
        if !folds.is_empty() {
            let regions = &self.context().fold_regions;
            folds.retain(|fold| regions.contains(fold));
            self.folds = folds;
        }
    }

    pub fn caret_highlights(&mut self) -> CaretHighlights<'_> {
        self.context();
        self.highlights_at_caret()
    }

    pub fn display_context(&mut self) -> (&DisplayText, CaretHighlights<'_>) {
        self.display();
        self.context();
        (
            self.display.as_ref().expect("editor display"),
            self.highlights_at_caret(),
        )
    }

    fn highlights_at_caret(&self) -> CaretHighlights<'_> {
        let caret = self.caret_utf16();
        let focused = self.focused;
        let selection = self.selection_utf16();
        let context = self.context.as_ref().expect("editor context");
        let active_guide = focused
            .then(|| {
                context
                    .guides
                    .iter()
                    .enumerate()
                    .filter(|(_, guide)| guide.scope.contains(&caret))
                    .min_by_key(|(_, guide)| guide.scope.len())
                    .map(|(index, _)| index)
            })
            .flatten();
        let brackets = if focused {
            group_at(&context.bracket_index, caret)
                .map(|(_, index)| &context.brackets[*index])
                .or_else(|| {
                    context.brackets[..context.code_brackets]
                        .iter()
                        .filter(|[open, close]| open.end <= caret && caret <= close.start)
                        .min_by_key(|[open, close]| close.end - open.start)
                })
        } else {
            None
        };
        let occurrences = if focused {
            group_at(&context.occurrence_index, selection.start)
                .filter(|(range, _)| selection.is_empty() || *range == selection)
                .map_or(&[][..], |(_, index)| {
                    context.occurrences[*index].ranges.as_slice()
                })
        } else {
            &[]
        };
        CaretHighlights {
            guides: &context.guides,
            active_guide,
            brackets,
            occurrences,
        }
    }
}

impl Context {
    fn new(source: &str, recovery: &Recovery, highlights: &[Highlight], names: &[String]) -> Self {
        // Only non-ASCII characters change the UTF-8 to UTF-16 offset delta.
        let mut delta = 0;
        let widths: Vec<_> = source
            .char_indices()
            .filter_map(|(offset, ch)| {
                if ch.is_ascii() {
                    return None;
                }
                delta += ch.len_utf8() - ch.len_utf16();
                Some((offset + ch.len_utf8(), delta))
            })
            .collect();
        let offset = |byte| {
            let index = widths.partition_point(|&(end, _)| end <= byte);
            byte - index.checked_sub(1).map_or(0, |index| widths[index].1)
        };
        let range = |bytes: Range<usize>| offset(bytes.start)..offset(bytes.end);

        let mut pairs: Vec<_> = delimiter_pairs(source, highlights)
            .into_iter()
            .map(|[open, close]| [open..open + 1, close..close + 1])
            .collect();
        let code_brackets = pairs.len();
        pairs.extend(recovery.markup.iter().filter_map(|tag| {
            let close = tag.closing?;
            (source.get(close.start..close.end) == Some(tag.name.as_str())).then_some([
                tag.name_span.start..tag.name_span.end,
                close.start..close.end,
            ])
        }));
        let fold_regions = pairs
            .iter()
            .filter_map(|[open, close]| {
                let start = line_at(source, open.start).end;
                let closing_line = line_at(source, close.start).start;
                (start + 1 < closing_line).then(|| start..closing_line - 1)
            })
            .collect();
        let guides = pairs
            .iter()
            .filter_map(|[open, close]| {
                let first = line_at(source, open.start);
                let last = line_at(source, close.start);
                if first.start == last.start {
                    return None;
                }
                let line = &source[first.clone()];
                let indentation = line.len() - line.trim_start_matches([' ', '\t']).len();
                // A row containing only a closing delimiter is outside the guide.
                let closing_prefix = source[last.start..close.start].trim();
                let end = if matches!(closing_prefix, "" | "</") {
                    last.start
                } else {
                    last.end
                };
                let start = first.end + 1;
                (start < end).then(|| ScopeGuide {
                    indent: range(first.start..first.start + indentation),
                    body: range(start..end),
                    scope: range(open.start..close.end),
                })
            })
            .collect();
        let brackets: Vec<_> = pairs.into_iter().map(|pair| pair.map(range)).collect();
        let occurrences: Vec<_> = symbol_occurrences(source, recovery, names)
            .into_iter()
            .filter(|group| !group.ranges.is_empty())
            .map(|group| SymbolOccurrences {
                definition: group.definition.map(range),
                ranges: group.ranges.into_iter().map(range).collect(),
            })
            .collect();
        let bracket_index = range_index(brackets.iter().map(|pair| pair.as_slice()));
        let occurrence_index = range_index(occurrences.iter().map(|group| group.ranges.as_slice()));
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
        .flat_map(|(index, group)| group.iter().cloned().map(move |range| (range, index)))
        .collect();
    ranges.sort_unstable_by_key(|(range, _)| range.start);
    ranges
}

fn group_at(index: &[(Range<usize>, usize)], caret: usize) -> Option<&(Range<usize>, usize)> {
    let position = index
        .partition_point(|(range, _)| range.start <= caret)
        .checked_sub(1)?;
    index.get(position).filter(|(range, _)| caret <= range.end)
}

pub(super) fn delimiter_pairs(source: &str, highlights: &[Highlight]) -> Vec<[usize; 2]> {
    let mut pairs = Vec::new();
    let mut openings = Vec::new();
    let mut spans = highlights.iter().peekable();
    for (index, ch) in source.char_indices() {
        if !matches!(ch, '(' | '[' | '{' | ')' | ']' | '}') {
            continue;
        }
        while spans.peek().is_some_and(|span| span.end <= index) {
            spans.next();
        }
        if spans.peek().is_some_and(|span| {
            span.start <= index && matches!(span.kind.as_ref(), "string" | "comment")
        }) {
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
    use crate::utf16_at_byte;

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
            "}\n",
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
            Some(&[open..open + 1, close..close + 1])
        );
        buffer.move_utf16(source.find("x]").unwrap() + 1, false);
        assert_eq!(
            buffer.caret_highlights().brackets,
            Some(&[open..open + 1, close..close + 1])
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
                .map(|range| &source[range.clone()])
                .collect::<Vec<_>>(),
            ["Align"; 3]
        );
        assert_eq!(
            highlights.brackets,
            Some(&[open..open + 1, close..close + 1])
        );
        let member = source.find("Center").unwrap();
        buffer.move_utf16(member + 2, false);
        let highlights = buffer.caret_highlights();
        assert_eq!(
            highlights
                .occurrences
                .iter()
                .map(|range| &source[range.clone()])
                .collect::<Vec<_>>(),
            ["Center"; 2]
        );
        assert_eq!(buffer.definition_at_utf16(member), None);
    }

    #[test]
    fn definitions_resolve_functions_parameters_and_local_enum_members() {
        let source = "enum Choice { First, Second }\nfn identity(value: Choice): Choice { return value }\nlet chosen = identity(Choice. # select a variant\n  First)\n";
        let mut buffer = EditorBuffer::script(source.into());
        assert_eq!(
            buffer.definition_at_utf16(source.rfind("identity").unwrap()),
            source.find("identity")
        );
        assert_eq!(
            buffer.definition_at_utf16(source.rfind("First").unwrap()),
            source.find("First")
        );
        assert_eq!(
            buffer.definition_at_utf16(source.rfind("Choice").unwrap()),
            source.find("Choice")
        );
        assert_eq!(
            buffer.definition_at_utf16(source.rfind("value").unwrap()),
            source.find("value")
        );
    }
}
