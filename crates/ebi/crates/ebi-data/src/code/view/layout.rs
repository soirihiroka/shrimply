use ebi_core::{
    code::view::Options,
    text::{Recipe, tab_columns},
};
use std::sync::Arc;

pub(super) struct Span {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub italic: bool,
}

pub(super) struct Flow {
    pub characters: Vec<(usize, f64, f64)>,
    pub rows: Vec<usize>,
    pub advance: f64,
    pub layout: parley::Layout<()>,
}

pub(super) struct Source {
    text: Arc<str>,
    spans: Vec<Span>,
    boundaries: Vec<usize>,
}

impl Source {
    pub(super) fn new(text: Arc<str>, spans: Vec<Span>, boundaries: Vec<usize>) -> Self {
        Self {
            text,
            spans,
            boundaries,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.text.len()
            + self.spans.capacity() * std::mem::size_of::<Span>()
            + self.boundaries.capacity() * std::mem::size_of::<usize>()
    }

    pub(super) fn layout(
        &self,
        options: &Options,
        recipe: Recipe,
        left: f64,
        space: f64,
    ) -> Result<Flow, String> {
        use parley::{
            FontStyle, FontWeight, InlineBox, InlineBoxKind, StyleProperty, VerticalAlign,
        };
        let width = recipe
            .width
            .map(ebi_core::math::to_f64)
            .transpose()?
            .map(|width| (width - left).max(0.));
        let mut tabs = Vec::new();
        let mut column = 0;
        for (index, ch) in self.text.char_indices() {
            match ch {
                '\n' => column = 0,
                '\t' => {
                    let columns = tab_columns(options.tab_size, column);
                    tabs.push((index, space * (columns - 1) as f64));
                    column += columns;
                }
                _ => column += 1,
            }
        }
        // Keep source byte offsets when replacing a tab with a wider space.
        let expanded;
        let text = if tabs.is_empty() {
            self.text()
        } else {
            expanded = self.text.replace('\t', " ");
            &expanded
        };
        let layout = crate::font::portable::layout(
            &options.font,
            text,
            options.font_size,
            width,
            Some(recipe),
            |builder| {
                // Each token is painted by its own Text element. Break shaping at
                // their paint boundaries without adding width or authored characters.
                for &index in &self.boundaries {
                    builder.push_inline_box(InlineBox {
                        id: index as u64,
                        kind: InlineBoxKind::OutOfFlow,
                        index,
                        width: 0.,
                        height: 0.,
                        baseline: None,
                        vertical_align: VerticalAlign::BASELINE,
                    });
                }
                for span in &self.spans {
                    if span.bold {
                        builder.push(
                            StyleProperty::FontWeight(FontWeight::BOLD),
                            span.start..span.end,
                        );
                    }
                    if span.italic {
                        builder.push(
                            StyleProperty::FontStyle(FontStyle::Italic),
                            span.start..span.end,
                        );
                    }
                }
                for (index, extra) in tabs {
                    builder.push(StyleProperty::WordSpacing(extra as f32), index..index + 1);
                }
            },
        )?;
        let mut rows = Vec::new();
        let mut characters = Vec::new();
        for line in layout.lines() {
            rows.push(line.text_range().start);
            let mut x = f64::from(line.metrics().offset);
            for run in line.runs() {
                for cluster in run.visual_clusters() {
                    let range = cluster.text_range();
                    let end = x + f64::from(cluster.advance());
                    characters.extend(
                        text[range.clone()]
                            .char_indices()
                            .map(|(byte, _)| (range.start + byte, x, end)),
                    );
                    x = end;
                }
            }
        }
        characters.sort_unstable_by_key(|&(index, _, _)| index);
        Ok(Flow {
            characters,
            rows,
            advance: f64::from(layout.full_width()),
            layout,
        })
    }
}
