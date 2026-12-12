#[cfg(all(test, feature = "native-text"))]
#[path = "../../../../../../../core/crates/ika-fonts/tests/support/fixture.rs"]
mod font_fixture;
mod gutter;
mod layout;
mod resolver;
mod transition;
use ebi_core::code::view::Token;
use ebi_core::{
    code::{
        Document,
        view::{Options, Range, Style},
    },
    *,
};
pub use resolver::{range_bounds, resolve_pending};
use std::collections::BTreeSet;
use std::{collections::BTreeMap, sync::Arc};
pub(crate) use transition::text_edit_fragments;
pub use transition::transition_tokens;
use unicode_segmentation::UnicodeSegmentation;
const MAX_CODE_TOKENS: usize = 65_536;
const MAX_CODE_SPANS: usize = 1024;
struct Run {
    geometry: Arc<Geometry>,
    advance: f64,
}
fn run(font: &Font, size: Fraction, text: &str, style: &Style) -> Result<Run, String> {
    let (geometry, advance) = crate::font::geometry(
        font,
        text.into(),
        size,
        crate::font::weight_for_bold(style.bold.unwrap_or(false)),
        style.italic.unwrap_or(false),
    )?;
    Ok(Run {
        geometry: Arc::new(geometry),
        advance,
    })
}

pub struct Prepared {
    pub tokens: imbl::Vector<Token>,
    cursors: imbl::Vector<Element>,
    pub size: [f64; 2],
    rows: Vec<SourceRow>,
}
struct SourceRow {
    start: (usize, usize),
    end: (usize, usize),
    top: f64,
    bottom: f64,
}
pub(crate) fn element(
    id: String,
    geometry: Arc<Geometry>,
    position: [f64; 2],
    fill: Color,
    opacity: Fraction,
) -> Element {
    Element {
        id,
        geometry,
        position: Vec2 {
            values: position,
            unit: Unit::Length,
        },
        rotation: 0.into(),
        scale: 1.into(),
        opacity,
        fill: fill.into(),
        stroke: None,
        reveal: Reveal::default(),
        horizontal: HorizontalTransform::default(),
        layout: Layout {
            text: ebi_core::text::Layout {
                white_space: Some(ebi_core::text::WhiteSpace::Pre),
                resolved: Some(ebi_core::text::Recipe {
                    white_space: ebi_core::text::WhiteSpace::Pre,
                    overflow_wrap: ebi_core::text::OverflowWrap::Normal,
                    width: None,
                }),
                ..Default::default()
            },
            x_align: Align::Start,
            y_align: Align::Start,
            ..Default::default()
        },
    }
}
fn local_position(geometry: &Geometry, position: [f64; 2]) -> Result<[f64; 2], String> {
    let dummy = element(
        String::new(),
        Arc::new(geometry.clone()),
        [0.; 2],
        Color::from([Fraction::from(0); 4]),
        1.into(),
    );
    let bounds = verify::bounds(&dummy)?;
    Ok([
        position[0] + bounds.min.values[0],
        position[1] + bounds.min.values[1],
    ])
}

#[derive(Clone, Copy)]
struct Placement {
    origin: [f64; 2],
    advance: Option<f64>,
}

struct Command {
    word: String,
    line: usize,
    column: usize,
    style: Style,
    tag: &'static str,
    selected: bool,
}

pub fn prepare(
    id: &str,
    document: &Document,
    options: &Options,
    folded: &imbl::OrdSet<Arc<str>>,
    selection: &[Range],
) -> Result<Prepared, String> {
    prepare_layout(
        id,
        document,
        options,
        folded,
        selection,
        ebi_core::text::Recipe {
            white_space: ebi_core::text::WhiteSpace::Pre,
            overflow_wrap: ebi_core::text::OverflowWrap::Normal,
            width: None,
        },
    )
}
pub fn prepare_layout(
    id: &str,
    document: &Document,
    options: &Options,
    folded: &imbl::OrdSet<Arc<str>>,
    selection: &[Range],
    recipe: ebi_core::text::Recipe,
) -> Result<Prepared, String> {
    prepare_with_cursors(id, document, options, folded, selection, recipe, &[])
}

fn prepare_with_cursors(
    id: &str,
    document: &Document,
    options: &Options,
    folded: &imbl::OrdSet<Arc<str>>,
    selection: &[Range],
    recipe: ebi_core::text::Recipe,
    cursors: &[ebi_core::text::Cursor],
) -> Result<Prepared, String> {
    if options.spans.len() > MAX_CODE_SPANS || selection.len() > MAX_CODE_SPANS {
        return Err(format!(
            "Code supports at most {MAX_CODE_SPANS} style/selection ranges"
        ));
    }
    let text = document.source()?;
    let flow_key = source_flow_key(id, document, options, folded, selection, recipe.white_space)?;
    let cached_flow = resolver::flow(&flow_key, None)?;
    let revision = cached_flow
        .as_ref()
        .map_or_else(|| digest_bytes(text.as_bytes()), |flow| flow.revision);
    let line_offsets: Vec<_> = if cached_flow.is_some() {
        vec![]
    } else {
        std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect()
    };
    let logical_lines = cached_flow
        .as_ref()
        .map_or(line_offsets.len(), |flow| flow.lines);
    let mut events = Vec::<(usize, bool, usize, usize)>::new();
    if cached_flow.is_none() {
        let ranges: Vec<_> = options
            .spans
            .iter()
            .map(|span| span.range.clone())
            .chain(selection.iter().cloned())
            .collect();
        let resolved = ebi_core::code::view::resolve_ranges(id, document, &ranges)?;
        for (index, highlight) in document.highlights.iter().enumerate() {
            if highlight.start < highlight.end && highlight.end <= text.len() {
                events.push((highlight.start, true, 0, index));
                events.push((highlight.end, false, 0, index));
            }
        }
        for (index, bounds) in resolved.iter().take(options.spans.len()).enumerate() {
            if !bounds.is_empty() {
                events.push((bounds.start, true, 1, index));
                events.push((bounds.end, false, 1, index));
            }
        }
        for (index, bounds) in resolved.iter().skip(options.spans.len()).enumerate() {
            if !bounds.is_empty() {
                events.push((bounds.start, true, 2, index));
                events.push((bounds.end, false, 2, index));
            }
        }
    }
    let has_selection = events.iter().any(|event| event.2 == 2);
    events.sort_unstable();
    let mut active_highlights = BTreeSet::new();
    let mut active_spans = BTreeSet::new();
    let mut active_selection = BTreeSet::new();
    let mut event_at = 0;
    let space = run(&options.font, options.font_size, " ", &Style::default())?.advance;
    let font_size = math::to_f64(options.font_size)?;
    let gutter = gutter::Gutter::new(options, logical_lines, space)?;
    let default_fill = Color::parse("#c0bfbc")?;
    let mut glyph = |word: &str,
                     line: usize,
                     column: usize,
                     placement: Placement,
                     style: &Style,
                     tag: &str|
     -> Result<(Token, f64), String> {
        let shaped = run(&options.font, options.font_size, word, style)?;
        let position = placement.origin;
        let advance = placement.advance.unwrap_or(shaped.advance);
        let key: Arc<str> = format!(
            "{tag}:{}",
            digest(&serde_json::to_vec(&(word, style)).map_err(|error| error.to_string())?)
        )
        .into();
        let glyph = {
            let identity = format!("{id}/@live/{line}:{column}:{key}");
            let simple = style.background.is_none()
                && !style.underline.unwrap_or(false)
                && !style.strike.unwrap_or(false);
            if simple {
                Arc::new(element(
                    identity,
                    shaped.geometry.clone(),
                    local_position(&shaped.geometry, position)?,
                    style.fill.clone().unwrap_or_else(|| default_fill.clone()),
                    style.opacity.unwrap_or(1.into()),
                ))
            } else {
                let mut children = imbl::Vector::new();
                if let Some(background) = &style.background {
                    let width = math::from_f64(advance.max(space / 4.))?;
                    let height = options.line_height;
                    let geometry = Arc::new(Geometry::Box {
                        radius: Fraction::from(0).into(),
                        children: imbl::Vector::new(),
                    });
                    let mut background = element(
                        format!("{identity}/background"),
                        geometry,
                        [0., -font_size / 2. - math::to_f64(height)? / 2.],
                        background.clone(),
                        1.into(),
                    );
                    background.layout.width = Some(ebi_core::Number {
                        value: width,
                        unit: Unit::Length,
                    });
                    background.layout.height = Some(ebi_core::Number {
                        value: height,
                        unit: Unit::Length,
                    });
                    children.push_back(background);
                }
                children.push_back(element(
                    format!("{identity}/glyph"),
                    shaped.geometry.clone(),
                    local_position(&shaped.geometry, [0., 0.])?,
                    style.fill.clone().unwrap_or_else(|| default_fill.clone()),
                    1.into(),
                ));
                for (enabled, suffix, y) in [
                    (
                        style.underline.unwrap_or(false),
                        "underline",
                        font_size * 0.12,
                    ),
                    (style.strike.unwrap_or(false), "strike", -font_size * 0.3),
                ] {
                    if enabled {
                        let geometry = Arc::new(Geometry::Line {
                            end: Vec2 {
                                values: [advance, 0.],
                                unit: Unit::Length,
                            },
                            width: math::from_f64((font_size / 14.).max(0.5))?,
                        });
                        children.push_back(element(
                            format!("{identity}/{suffix}"),
                            geometry.clone(),
                            local_position(&geometry, [0., y])?,
                            style.fill.clone().unwrap_or_else(|| default_fill.clone()),
                            1.into(),
                        ));
                    }
                }
                let geometry = Arc::new(Geometry::Box {
                    children,
                    radius: Default::default(),
                });
                let mut token = element(
                    identity,
                    geometry,
                    position,
                    Color::parse("transparent")?,
                    style.opacity.unwrap_or(1.into()),
                );
                token.layout.width = Some(ebi_core::Number {
                    value: math::from_f64(advance)?,
                    unit: Unit::Length,
                });
                token.layout.height = Some(ebi_core::Number {
                    value: options.line_height,
                    unit: Unit::Length,
                });
                Arc::new(token)
            }
        };
        let position = if matches!(glyph.geometry.as_ref(), Geometry::Box { .. }) {
            position
        } else {
            glyph.position.values
        };
        let token = Token {
            revision,
            key,
            style: Arc::new(style.clone()),
            element: glyph,
            position: Vec2 {
                values: position,
                unit: Unit::Length,
            },
            line,
            column,
        };
        Ok((token, advance))
    };
    if let Some(flow) = cached_flow {
        return draw_flow(id, &flow, options, recipe, &gutter, cursors, &mut glyph);
    }
    let mut hidden_until = 0usize;
    let mut collapses = BTreeMap::new();
    for scope in document
        .scopes
        .iter()
        .filter(|scope| folded.contains(&scope.id))
    {
        let end = scope.hidden_end_line(text)?;
        collapses
            .entry(scope.start_line)
            .and_modify(|last: &mut usize| *last = (*last).max(end))
            .or_insert(end);
    }
    let mut commands = Vec::new();
    let mut add = |word: &str, line, column, style: &Style, tag, selected| -> Result<(), String> {
        if commands.len() >= MAX_CODE_TOKENS {
            return Err(format!(
                "Code exceeds {MAX_CODE_TOKENS} source layout runs; fold scopes or show a shorter file"
            ));
        }
        commands.push(Command {
            word: word.into(),
            line,
            column,
            style: style.clone(),
            tag,
            selected,
        });
        Ok(())
    };
    for (index, &start) in line_offsets.iter().enumerate() {
        let line = index + 1;
        let end = line_offsets.get(index + 1).copied().unwrap_or(text.len());
        if start == text.len() && text.ends_with('\n') {
            break;
        }
        if line <= hidden_until {
            continue;
        }
        let content = text[start..end].trim_end_matches(['\r', '\n']);
        let mut at = start;
        let mut column = 1;
        let content_end = start + content.len();
        loop {
            while let Some(&(_, enter, kind, index)) =
                events.get(event_at).filter(|event| event.0 <= at)
            {
                match kind {
                    0 => {
                        let highlight = &document.highlights[index];
                        let item = (
                            highlight.end - highlight.start,
                            std::cmp::Reverse(index),
                            index,
                        );
                        if enter {
                            active_highlights.insert(item);
                        } else {
                            active_highlights.remove(&item);
                        }
                    }
                    1 => {
                        if enter {
                            active_spans.insert(index);
                        } else {
                            active_spans.remove(&index);
                        }
                    }
                    _ => {
                        if enter {
                            active_selection.insert(index);
                        } else {
                            active_selection.remove(&index);
                        }
                    }
                }
                event_at += 1;
            }
            if at >= content_end {
                break;
            }
            let next_event = events
                .get(event_at)
                .map_or(content_end, |event| event.0.min(content_end));
            let stop = next_event.max(
                at + text[at..]
                    .chars()
                    .next()
                    .expect("source character")
                    .len_utf8(),
            );
            let kind = active_highlights
                .first()
                .map(|(_, _, index)| document.highlights[*index].kind.as_ref())
                .unwrap_or("text");
            let mut style = options.theme.style(kind);
            for index in &active_spans {
                style.overlay(&options.spans[*index].style);
            }
            let selected = !active_selection.is_empty();
            if selected {
                style.background = None;
            } else if has_selection {
                style.opacity = Some(math::visual_product(
                    style.opacity.unwrap_or(1.into()),
                    options.theme.inactive_opacity,
                )?);
            }
            let fragment = &text[at..stop];
            let first = fragment.chars().next().expect("fragment");
            let group = |ch: char| {
                if ch == '\t' {
                    0
                } else if ch.is_whitespace() {
                    1
                } else if !ch.is_ascii_punctuation() || ch == '_' {
                    2
                } else {
                    3
                }
            };
            let category = group(first);
            let count = if category == 0 {
                1
            } else {
                fragment
                    .chars()
                    .take_while(|ch| group(*ch) == category)
                    .map(char::len_utf8)
                    .sum()
            };
            let word = &fragment[..count];
            add(
                word,
                line,
                column,
                &style,
                if category <= 1 && style.background.is_none() {
                    "space"
                } else {
                    "token"
                },
                selected,
            )?;
            column += word.chars().count();
            at += count;
        }
        if let Some(&last) = collapses.get(&line) {
            hidden_until = last;
            let style = options.theme.style("comment");
            add("  …", line, column, &style, "fold", false)?;
        }
        add(
            "\n",
            line,
            column,
            &Style::default(),
            "newline",
            content_end < end && !active_selection.is_empty(),
        )?;
    }
    let mut flow = prepare_flow(
        &commands,
        document,
        recipe.white_space,
        &gutter,
        revision,
        options,
        &mut glyph,
    )?;
    if options.scope_indicators {
        let visible: BTreeSet<_> = commands
            .iter()
            .filter(|command| command.tag == "newline")
            .map(|command| command.line)
            .collect();
        flow.indicators = gutter.indicators(id, document, options, folded, revision)?;
        flow.indicators.retain(|line, _| visible.contains(line));
    }
    let flow = resolver::flow(&flow_key, Some(flow))?.expect("stored source flow");
    draw_flow(id, &flow, options, recipe, &gutter, cursors, &mut glyph)
}

/// Measure code with the shared paragraph layout while retaining logical source coordinates.
fn source_flow_key(
    id: &str,
    document: &Document,
    options: &Options,
    folded: &imbl::OrdSet<Arc<str>>,
    selection: &[Range],
    white_space: ebi_core::text::WhiteSpace,
) -> Result<String, String> {
    serde_json::to_vec(&(
        "flow",
        id,
        resolver::document_identity(document),
        options.visual_recipe(resolver::font_identity(&options.font)),
        matches!(&options.font, Font::Family(_))
            .then(crate::font::system_font_epoch)
            .flatten(),
        folded,
        selection,
        white_space,
    ))
    .map(|bytes| digest(&bytes))
    .map_err(|error| error.to_string())
}
struct Piece {
    start: usize,
    end: usize,
    line: usize,
    column: usize,
    style: Arc<Style>,
    tag: &'static str,
    selected: bool,
    template: Option<Token>,
}
pub(super) struct Flow {
    document: Arc<Document>,
    source: layout::Source,
    columns: Vec<(usize, usize)>,
    pieces: Vec<Piece>,
    numbers: BTreeMap<usize, Token>,
    indicators: BTreeMap<usize, Token>,
    font: Font,
    lines: usize,
    last_line: usize,
    source_end: (usize, usize),
    revision: [u8; 32],
}
impl Flow {
    fn retained_bytes(&self) -> Result<usize, String> {
        let mut bytes = resolver::MAX_LAYOUT_BYTES;
        let mut items = resolver::MAX_LAYOUT_ITEMS;
        let mut shared = value_budget::Budget::default();
        value_budget::charge_with_budget(
            &Value::Code(self.document.clone()),
            &mut bytes,
            &mut items,
            resolver::MAX_LAYOUT_DEPTH,
            &mut shared,
        )?;
        let templates = self
            .pieces
            .iter()
            .filter_map(|piece| piece.template.as_ref())
            .chain(self.numbers.values())
            .chain(self.indicators.values())
            .map(|token| Value::Element(token.element.clone()))
            .collect();
        value_budget::charge_with_budget(
            &Value::List(List::typed(Type::Element, templates)),
            &mut bytes,
            &mut items,
            resolver::MAX_LAYOUT_DEPTH,
            &mut shared,
        )?;
        value_budget::charge_with_budget(
            &Value::Font(self.font.clone()),
            &mut bytes,
            &mut items,
            resolver::MAX_LAYOUT_DEPTH,
            &mut shared,
        )?;
        let token_bytes = self
            .pieces
            .iter()
            .filter_map(|piece| piece.template.as_ref())
            .chain(self.numbers.values())
            .chain(self.indicators.values())
            .map(|token| std::mem::size_of::<Token>() + token.key.len())
            .sum::<usize>();
        Ok(resolver::MAX_LAYOUT_BYTES - bytes
            + token_bytes
            + self.numbers.len() * std::mem::size_of::<(usize, Token)>()
            + self.indicators.len() * std::mem::size_of::<(usize, Token)>()
            + std::mem::size_of::<Self>()
            + self.source.retained_bytes()
            + self.columns.capacity() * std::mem::size_of::<(usize, usize)>()
            + self.pieces.capacity() * std::mem::size_of::<Piece>()
            + self.pieces.len() * std::mem::size_of::<Style>())
    }
}
fn prepare_flow(
    commands: &[Command],
    document: &Document,
    mode: ebi_core::text::WhiteSpace,
    gutter: &gutter::Gutter,
    revision: [u8; 32],
    options: &Options,
    glyph: &mut impl FnMut(&str, usize, usize, Placement, &Style, &str) -> Result<(Token, f64), String>,
) -> Result<Flow, String> {
    let mut raw = String::new();
    let mut sources = Vec::with_capacity(commands.len());
    for command in commands {
        sources.push((raw.len(), command));
        raw.push_str(&command.word);
    }
    if raw.ends_with('\n') {
        raw.pop();
    }
    let (text, mapping) = ebi_core::text::normalize(&raw, mode);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut columns = Vec::with_capacity(mapping.len());
    let mut source_index = 0;
    let mut source_offset = 0;
    let mut source_column = 1;
    let mut paint_source = None;
    let mut graphemes = text.graphemes(true);
    let mut grapheme_end = 0;
    for ((offset, ch), source) in text.char_indices().zip(mapping) {
        let previous_source = source_index;
        while sources
            .get(source_index + 1)
            .is_some_and(|(start, _)| *start <= source)
        {
            source_index += 1;
        }
        let &(start, command) = &sources[source_index];
        if previous_source != source_index {
            source_column = command.column;
            source_offset = 0;
        }
        let relative = source - start;
        source_column += command.word[source_offset..relative].chars().count();
        source_offset = relative;
        columns.push((offset, source_column));

        if offset == grapheme_end {
            grapheme_end += graphemes.next().expect("source grapheme").len();
            if paint_source != Some(source_index) {
                pieces.push(Piece {
                    start: offset,
                    end: offset,
                    line: command.line,
                    column: source_column,
                    style: Arc::new(command.style.clone()),
                    tag: command.tag,
                    selected: command.selected,
                    template: None,
                });
                paint_source = Some(source_index);
            }
        }
        pieces.last_mut().expect("source grapheme piece").end = offset + ch.len_utf8();
    }
    let boundaries = pieces
        .windows(2)
        .filter_map(|pair| {
            let [before, after] = [&pair[0], &pair[1]];
            (!text[before.start..before.end].ends_with(char::is_whitespace)
                && !text[after.start..after.end].starts_with(char::is_whitespace))
            .then_some(after.start)
        })
        .collect();
    let mut spans: Vec<layout::Span> = Vec::new();
    for piece in &pieces {
        let bold = piece.style.bold.unwrap_or(false);
        let italic = piece.style.italic.unwrap_or(false);
        if !bold && !italic {
            continue;
        }
        if let Some(last) = spans
            .last_mut()
            .filter(|last| last.end == piece.start && last.bold == bold && last.italic == italic)
        {
            last.end = piece.end;
        } else {
            spans.push(layout::Span {
                start: piece.start,
                end: piece.end,
                bold,
                italic,
            });
        }
    }
    for piece in &mut pieces {
        let word = &text[piece.start..piece.end];
        if !word.trim().is_empty() || piece.style.background.is_some() && !word.contains('\t') {
            piece.template = Some(
                glyph(
                    word,
                    piece.line,
                    piece.column,
                    Placement {
                        origin: [0.; 2],
                        advance: None,
                    },
                    &piece.style,
                    piece.tag,
                )?
                .0,
            );
        }
    }
    let mut numbers = BTreeMap::new();
    if options.line_numbers {
        let style = Style {
            fill: Some(options.theme.line_number.clone()),
            ..Default::default()
        };
        let visible: BTreeSet<_> = commands
            .iter()
            .filter(|command| command.tag == "newline")
            .map(|command| command.line)
            .collect();
        for line in visible {
            let (mut token, advance) = glyph(
                &line.to_string(),
                line,
                1,
                Placement {
                    origin: [0.; 2],
                    advance: None,
                },
                &style,
                "line-number",
            )?;
            token.position.values[0] += gutter.number_width - advance;
            numbers.insert(line, token);
        }
    }
    Ok(Flow {
        document: Arc::new(document.clone()),
        source: layout::Source::new(text.into(), spans, boundaries),
        columns,
        pieces,
        numbers,
        indicators: BTreeMap::new(),
        font: options.font.clone(),
        lines: gutter.lines,
        last_line: commands
            .iter()
            .rev()
            .find(|command| command.tag == "newline")
            .map_or(1, |command| command.line),
        source_end: ebi_core::code::view::SourceIndex::new(&document.text)
            .position(document.text.len())?,
        revision,
    })
}
fn draw_flow(
    id: &str,
    flow: &Flow,
    options: &Options,
    recipe: ebi_core::text::Recipe,
    gutter: &gutter::Gutter,
    cursors: &[ebi_core::text::Cursor],
    glyph: &mut impl FnMut(&str, usize, usize, Placement, &Style, &str) -> Result<(Token, f64), String>,
) -> Result<Prepared, String> {
    let mut tokens = imbl::Vector::new();
    let mut highlights = imbl::Vector::new();
    let (left, space) = (gutter.left, gutter.space);
    let text = flow.source.text();
    let pieces = &flow.pieces;
    let layout::Flow {
        characters,
        rows,
        advance,
        layout,
    } = flow.source.layout(options, recipe, left, space)?;
    let source_column = |piece: &Piece, at: usize| {
        let index = flow.columns.partition_point(|(offset, _)| *offset < at);
        if at < piece.end {
            flow.columns
                .get(index)
                .map_or(piece.column, |(_, column)| *column)
        } else {
            flow.columns[index - 1].1 + 1
        }
    };
    if rows.len() > MAX_CODE_TOKENS {
        return Err(format!(
            "Code exceeds {MAX_CODE_TOKENS} visual rows; fold scopes or show a shorter file"
        ));
    }
    let line_height = math::to_f64(options.line_height)?;
    let size = math::to_f64(options.font_size)?;
    let mut numbered = BTreeSet::new();
    let mut piece_index = 0;
    let mut source_rows = Vec::with_capacity(rows.len());
    for (row, start) in rows.iter().copied().enumerate() {
        let end = rows.get(row + 1).copied().unwrap_or(text.len());
        while pieces
            .get(piece_index)
            .is_some_and(|piece| piece.end <= start)
        {
            piece_index += 1;
        }
        let line = pieces.get(piece_index).map_or(
            if recipe.white_space.preserves_newlines() {
                flow.last_line
            } else {
                1
            },
            |piece| piece.line,
        );
        let row_pieces = &pieces[piece_index..pieces.partition_point(|piece| piece.start < end)];
        let mut ranges = Vec::new();
        for piece in row_pieces.iter().filter(|piece| piece.selected) {
            let at = characters.partition_point(|(index, _, _)| *index < piece.start.max(start));
            let until = characters.partition_point(|(index, _, _)| *index < piece.end.min(end));
            ranges.extend(
                characters[at..until]
                    .iter()
                    .filter_map(|&(_, x, end)| (end > x).then_some((x, end))),
            );
        }
        if row_pieces
            .last()
            .is_some_and(|piece| piece.selected && piece.tag == "newline")
        {
            let at = characters.partition_point(|(index, _, _)| *index < start);
            let until = characters.partition_point(|(index, _, _)| *index < end);
            let x = characters[at..until]
                .iter()
                .map(|&(_, _, end)| end)
                .fold(0., f64::max);
            ranges.push((x, x + space));
        }
        ranges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (start, end) in ranges {
            if let Some((_, right)) = merged.last_mut().filter(|(_, right)| start <= *right) {
                *right = right.max(end);
            } else {
                merged.push((start, end));
            }
        }
        for (start, end) in merged {
            let position = [left + start, row as f64 * line_height];
            let width = math::from_f64(end - start)?;
            let key: Arc<str> =
                format!("selection:{row}:{start}:{end}:{}", options.line_height).into();
            let color = &options.theme.selection;
            let mut background = element(
                format!("{id}/@live/{key}"),
                Arc::new(Geometry::Box {
                    radius: options.theme.selection_radius.into(),
                    children: imbl::Vector::new(),
                }),
                position,
                color.clone(),
                1.into(),
            );
            background.layout.width = Some(Number {
                value: width,
                unit: Unit::Length,
            });
            background.layout.height = Some(Number {
                value: options.line_height,
                unit: Unit::Length,
            });
            highlights.push_back(Token {
                revision: flow.revision,
                key,
                style: Arc::new(Style {
                    fill: Some(color.clone()),
                    ..Default::default()
                }),
                position: background.position,
                element: Arc::new(background),
                line,
                column: 1,
            });
        }
        let start_position = row_pieces.first().map_or((line, 1), |piece| {
            (piece.line, source_column(piece, start.max(piece.start)))
        });
        let end_position = row_pieces.last().map_or(start_position, |piece| {
            let until = end.min(piece.end);
            if text[piece.start..until].ends_with('\n') {
                (piece.line + 1, 1)
            } else {
                (piece.line, source_column(piece, until))
            }
        });
        source_rows.push(SourceRow {
            start: start_position,
            end: end_position,
            top: row as f64 * line_height,
            bottom: (row + 1) as f64 * line_height,
        });
        if numbered.insert(line) {
            if let Some(template) = flow.numbers.get(&line) {
                tokens.push_back(positioned(template, [0., row as f64 * line_height + size]));
            }
            if let Some(template) = flow.indicators.get(&line) {
                tokens.push_back(positioned(template, [0., row as f64 * line_height + size]));
            }
        }
        for piece in row_pieces {
            let at = piece.start.max(start);
            let until = piece.end.min(end);
            let word = text[at..until].trim_end_matches(['\n', '\r']);
            if word.is_empty()
                || (word.chars().all(char::is_whitespace) && piece.style.background.is_none())
            {
                continue;
            }
            let column = source_column(piece, at);
            let first_char = characters.partition_point(|(index, _, _)| *index < at);
            let last_char = characters.partition_point(|(index, _, _)| *index < at + word.len());
            let span = &characters[first_char..last_char];
            let x = span
                .iter()
                .map(|(_, x, _)| *x)
                .min_by(f64::total_cmp)
                .ok_or("Code layout omitted a source character")?;
            let position = [left + x, row as f64 * line_height + size];
            let token = if at == piece.start
                && at + word.len() == piece.end
                && let Some(template) = &piece.template
            {
                positioned(template, position)
            } else {
                let advance = word
                    .contains('\t')
                    .then(|| span.iter().map(|(_, _, end)| *end).fold(x, f64::max) - x);
                glyph(
                    word,
                    piece.line,
                    column,
                    Placement {
                        origin: position,
                        advance,
                    },
                    &piece.style,
                    piece.tag,
                )?
                .0
            };
            tokens.push_back(token);
        }
        if tokens.len() + highlights.len() > MAX_CODE_TOKENS {
            return Err(format!(
                "Code exceeds {MAX_CODE_TOKENS} displayed tokens; fold scopes or show a shorter file"
            ));
        }
    }
    // Collapsed whitespace between visual rows belongs to the preceding row;
    // retain that source mapping even when it contributes no painted glyph.
    if let Some(first) = source_rows.first_mut() {
        first.start = (1, 1);
    }
    for index in 1..source_rows.len() {
        let next = source_rows[index].start;
        if source_rows[index - 1].end < next {
            source_rows[index - 1].end = next;
        }
    }
    if let Some(last) = source_rows.last_mut() {
        last.end = last.end.max(flow.source_end);
    }
    let mut cursor_elements = imbl::Vector::new();
    if !cursors.is_empty() {
        let mut source = ebi_core::code::view::SourceIndex::new(flow.document.source()?);
        for (index, cursor) in cursors.iter().enumerate() {
            if source.at(cursor.line, cursor.column).is_err() {
                continue;
            }
            let start = pieces.partition_point(|piece| piece.line < cursor.line);
            let end = pieces.partition_point(|piece| piece.line <= cursor.line);
            let byte = if let (Some(first), Some(last)) = (
                pieces.get(start).filter(|_| start < end),
                pieces.get(end.saturating_sub(1)),
            ) {
                let start = flow
                    .columns
                    .partition_point(|(offset, _)| *offset < first.start);
                let end = flow
                    .columns
                    .partition_point(|(offset, _)| *offset < last.end);
                let index =
                    flow.columns[start..end].partition_point(|(_, column)| *column < cursor.column);
                flow.columns[start..end]
                    .get(index)
                    .map_or(last.end, |&(byte, _)| byte)
            } else if (cursor.line, cursor.column) == flow.source_end
                && cursor.line >= flow.last_line
            {
                text.len()
            } else {
                continue;
            };
            let row = rows
                .partition_point(|&start| start <= byte)
                .saturating_sub(1);
            cursor_elements.push_back(crate::font::portable::caret_element(
                &layout,
                cursor,
                (id, index),
                byte,
                Some((left, row as f64 * line_height, line_height)),
            )?);
        }
    }
    highlights.append(tokens);
    Ok(Prepared {
        tokens: highlights,
        cursors: cursor_elements,
        rows: source_rows,
        size: [
            (left + advance).max(space),
            (rows.len().max(1) as f64 * line_height).max(size),
        ],
    })
}
fn positioned(template: &Token, position: [f64; 2]) -> Token {
    let mut token = template.clone();
    for (value, offset) in token.position.values.iter_mut().zip(position) {
        *value += offset;
    }
    token
}

#[cfg(test)]
mod wrapping_tests {
    use super::*;
    use ebi_core::text::{OverflowWrap, WhiteSpace};
    // Reflow checks require a stable family font epoch. Font registration
    // changes that process-wide epoch and invalidates the cache by design.
    static FONT_EPOCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn options() -> Options {
        Options {
            font: Font::family("monospace", "monospace").unwrap(),
            font_size: 12.into(),
            line_height: 18.into(),
            auto_line_height: false,
            tab_size: 4,
            line_numbers: true,
            scope_indicators: false,
            theme: Default::default(),
            spans: vec![],
        }
    }
    #[test]
    fn resizing_reuses_the_source_map_styles_and_normalized_text() {
        let _epoch = FONT_EPOCH.lock().unwrap();
        let document = crate::code::parse(
            Document::source_shared(
                "",
                "def hello():\n    return 'a long example with many wrapped words'".into(),
                ebi_core::code::Language::Python,
            )
            .unwrap(),
        )
        .unwrap();
        let options = options();
        let key = source_flow_key(
            "code",
            &document,
            &options,
            &Default::default(),
            &[],
            WhiteSpace::PreWrap,
        )
        .unwrap();
        let recipe = |width| ebi_core::text::Recipe {
            white_space: WhiteSpace::PreWrap,
            overflow_wrap: OverflowWrap::Anywhere,
            width: Some(Fraction::from(width)),
        };
        let initial = prepare_layout(
            "code",
            &document,
            &options,
            &Default::default(),
            &[],
            recipe(120),
        )
        .unwrap();
        let retained = initial.tokens.iter().find(|token| matches!(token.element.geometry.as_ref(), Geometry::Text { text, .. } if text.as_ref() == "def")).unwrap().element.clone();
        let original = resolver::flow(&key, None).unwrap().unwrap();
        for width in [200, 180, 160, 140, 220] {
            let changed = prepare_layout(
                "code",
                &document,
                &options,
                &Default::default(),
                &[],
                recipe(width),
            )
            .unwrap();
            let unchanged = changed.tokens.iter().find(|token| matches!(token.element.geometry.as_ref(), Geometry::Text { text, .. } if text.as_ref() == "def")).unwrap();
            assert!(
                Arc::ptr_eq(&retained, &unchanged.element),
                "width changes must reuse whole glyph elements"
            );
            let current = resolver::flow(&key, None).unwrap().unwrap();
            assert!(Arc::ptr_eq(&original, &current));
            assert!(
                original
                    .document
                    .syntax
                    .shares_tree(&current.document.syntax)
            );
        }
    }
    #[test]
    fn long_wrapped_reflow_rejects_quadratic_prefix_shaping_before_native_work() {
        let document =
            Document::source_shared("", "A".repeat(8192).into(), ebi_core::code::Language::Plain)
                .unwrap();
        let options = options();
        let from = prepare(
            "bounded-fragments",
            &document,
            &options,
            &Default::default(),
            &[],
        )
        .unwrap();
        let to = prepare_layout(
            "bounded-fragments",
            &document,
            &options,
            &Default::default(),
            &[],
            ebi_core::text::Recipe {
                white_space: WhiteSpace::PreWrap,
                overflow_wrap: OverflowWrap::Anywhere,
                width: Some(90.into()),
            },
        )
        .unwrap();
        let half = Fraction::new(1u64, 2u64);
        let error = transition_tokens(
            &from.tokens,
            &to.tokens,
            half,
            half,
            half,
            ebi_core::code::view::PatchAnimation::Morph,
        )
        .unwrap_err();
        assert!(error.contains("shaping work budget"), "{error}");
    }
    #[test]
    fn long_wrapped_unicode_tokens_keep_exact_columns_for_every_visual_row() {
        let text = "αβ".repeat(512);
        let document =
            Document::source_shared("", text.clone().into(), ebi_core::code::Language::Plain)
                .unwrap();
        let prepared = prepare_layout(
            "unicode-columns",
            &document,
            &options(),
            &Default::default(),
            &[],
            ebi_core::text::Recipe {
                white_space: WhiteSpace::PreWrap,
                overflow_wrap: OverflowWrap::Anywhere,
                width: Some(90.into()),
            },
        )
        .unwrap();
        let source: Vec<_> = text.chars().collect();
        assert!(prepared.rows.len() > 100);
        for token in prepared.tokens.iter().filter(|token| !token.is_gutter()) {
            let Geometry::Text { text, .. } = token.element.geometry.as_ref() else {
                panic!("plain token text");
            };
            let expected: String = source[token.column - 1..]
                .iter()
                .take(text.chars().count())
                .collect();
            assert_eq!(text.as_ref(), expected);
        }
    }
    #[test]
    #[ignore = "relative CPU benchmark; run make wrapped-token-bench"]
    fn long_wrapped_token_scaling_benchmark() {
        let mut timings = Vec::new();
        for length in [8192, 32768] {
            let document = Document::source_shared(
                "",
                "A".repeat(length).into(),
                ebi_core::code::Language::Plain,
            )
            .unwrap();
            let mut samples = Vec::new();
            for sample in 0..9 {
                let started = std::time::Instant::now();
                let prepared = prepare_layout(
                    "token-scaling",
                    &document,
                    &options(),
                    &Default::default(),
                    &[],
                    ebi_core::text::Recipe {
                        white_space: WhiteSpace::PreWrap,
                        overflow_wrap: OverflowWrap::Anywhere,
                        width: Some(90.into()),
                    },
                )
                .unwrap();
                assert!(prepared.rows.len() > length / 20);
                std::hint::black_box(prepared);
                if sample > 0 {
                    samples.push(started.elapsed());
                }
            }
            samples.sort();
            timings.push(samples[4]);
        }
        let ratio = timings[1].as_secs_f64() / timings[0].as_secs_f64();
        eprintln!(
            "native wrapped token scaling: 8192={:?}, 32768={:?}, ratio={ratio:.2}",
            timings[0], timings[1]
        );
        assert!(
            ratio < 8.,
            "4x source length must stay below quadratic 16x scaling"
        );
    }
    #[test]
    #[ignore = "relative CPU benchmark; run make text-wrapping-bench"]
    fn width_reflow_benchmark() {
        let text = (0..100).map(|index| format!("def function_{index}():\n    return 'A long line of source text with several word boundaries'\n")).collect::<String>();
        let document = crate::code::parse(
            Document::source_shared("", text.clone().into(), ebi_core::code::Language::Python)
                .unwrap(),
        )
        .unwrap();
        let options = options();
        let mut warm = Vec::new();
        let mut cold = Vec::new();
        for sample in 0..15 {
            for cold_source in if sample % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let mut source = document.clone();
                if cold_source {
                    source.text = Arc::from(text.as_str());
                }
                let started = std::time::Instant::now();
                for width in [180, 220, 260, 300] {
                    prepare_layout(
                        "code",
                        &source,
                        &options,
                        &Default::default(),
                        &[],
                        ebi_core::text::Recipe {
                            white_space: WhiteSpace::PreWrap,
                            overflow_wrap: OverflowWrap::Anywhere,
                            width: Some(width.into()),
                        },
                    )
                    .unwrap();
                }
                if cold_source {
                    cold.push(started.elapsed());
                } else {
                    warm.push(started.elapsed());
                }
            }
        }
        warm.sort();
        cold.sort();
        eprintln!(
            "100-function width reflow, four widths: shared flow median {:?}; rebuilt flow median {:?}; speedup {:.2}x",
            warm[7],
            cold[7],
            cold[7].as_secs_f64() / warm[7].as_secs_f64()
        );
        assert!(
            warm[7] < cold[7],
            "retaining the source flow must beat rebuilding it"
        );
    }
    #[test]
    fn excessive_layout_runs_fail_before_building_source_maps_or_native_paragraphs() {
        let document = Document::source_shared(
            "",
            "a,".repeat(MAX_CODE_TOKENS).into(),
            ebi_core::code::Language::Plain,
        )
        .unwrap();
        let error = prepare_layout(
            "large",
            &document,
            &options(),
            &Default::default(),
            &[],
            ebi_core::text::Recipe {
                white_space: WhiteSpace::PreWrap,
                overflow_wrap: OverflowWrap::Anywhere,
                width: Some(120.into()),
            },
        )
        .err()
        .expect("bounded source run error");
        assert!(error.contains("source layout runs"), "{error}");
    }
    #[test]
    #[cfg(feature = "native-text")]
    fn family_font_epoch_invalidates_glyph_templates() {
        let _epoch = FONT_EPOCH.lock().unwrap();
        let document =
            Document::source_shared("", "a sample".into(), ebi_core::code::Language::Plain)
                .unwrap();
        let options = options();
        let before = source_flow_key(
            "code",
            &document,
            &options,
            &Default::default(),
            &[],
            WhiteSpace::PreWrap,
        )
        .unwrap();
        crate::font::register_font_faces(&[std::sync::Arc::new(font_fixture::bytes())]).unwrap();
        let after = source_flow_key(
            "code",
            &document,
            &options,
            &Default::default(),
            &[],
            WhiteSpace::PreWrap,
        )
        .unwrap();
        assert_ne!(
            before, after,
            "changed family font metrics must rebuild cached glyph templates"
        );
    }
}
