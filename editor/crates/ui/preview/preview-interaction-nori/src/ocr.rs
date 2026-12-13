mod highlight;
mod math;

use std::{cell::Cell, ops::Range, rc::Rc};

use ika::draw::{FillRule, Path, Point};
use panko::{Color, Vec2};
use shrimply_compute_client::ocr;
use shrimply_preview_provider_nori::{PreviewCanvas, PreviewViewport};
use shrimply_project_document::project::Time;
use unicode_segmentation::UnicodeSegmentation;

use crate::surface::Clock;

const HIT_SLOP_PX: f32 = 2.0;
const HIGHLIGHT_ALPHA: f32 = 0.42;

pub struct Frame {
    pub position: Time,
    pub revision: u64,
    pub latest_revision: Rc<Cell<u64>>,
}

impl Frame {
    fn current(&self, clock: Clock) -> bool {
        !clock.moving
            && self.position == clock.position
            && self.revision == self.latest_revision.get()
    }
}

#[derive(Default)]
pub(crate) struct State {
    frame: Option<Frame>,
    recognition: Recognition,
}

#[derive(Default)]
enum Recognition {
    #[default]
    Waiting,
    Recognizing,
    Done(Result<Selection, String>),
}

impl State {
    pub fn reset(&mut self) -> bool {
        self.frame = None;
        !matches!(std::mem::take(&mut self.recognition), Recognition::Waiting)
    }

    pub fn begin(&mut self) -> bool {
        self.frame = None;
        !matches!(
            std::mem::replace(&mut self.recognition, Recognition::Recognizing),
            Recognition::Recognizing
        )
    }

    pub fn finish(&mut self, frame: Frame, outcome: Result<Vec<ocr::Line>, String>) {
        self.frame = Some(frame);
        self.recognition = Recognition::Done(outcome.map(Selection::new));
    }

    pub fn selection(&self, clock: Clock) -> Option<&Selection> {
        if self.frame.as_ref()?.current(clock)
            && let Recognition::Done(Ok(selection)) = &self.recognition
        {
            Some(selection)
        } else {
            None
        }
    }

    pub(crate) fn selection_mut(&mut self, clock: Clock) -> Option<&mut Selection> {
        if self.frame.as_ref()?.current(clock)
            && let Recognition::Done(Ok(selection)) = &mut self.recognition
        {
            Some(selection)
        } else {
            None
        }
    }

    pub fn clear_selection(&mut self) -> bool {
        if let Recognition::Done(Ok(selection)) = &mut self.recognition {
            selection.clear()
        } else {
            false
        }
    }
}

type Caret = (usize, usize);

#[derive(Clone, Copy, Eq, PartialEq)]
struct Span {
    start: Caret,
    end: Caret,
}

#[derive(Clone, Copy)]
enum Unit {
    Character,
    Word,
    Line,
}

#[derive(Clone, Copy)]
struct TextRange {
    anchor: Span,
    focus: Span,
    unit: Unit,
}

pub struct Selection {
    lines: Vec<ocr::Line>,
    range: Option<TextRange>,
}

impl Selection {
    fn new(mut lines: Vec<ocr::Line>) -> Self {
        lines.retain(|line| {
            !line.tokens.is_empty()
                && math::usable_quad(line.quad)
                && line.tokens.iter().all(|token| {
                    !token.text.is_empty()
                        && (0.0..=1.0).contains(&token.start)
                        && (token.start..=1.0).contains(&token.end)
                })
        });
        for line in &mut lines {
            merge_graphemes(&mut line.tokens);
        }
        Self { lines, range: None }
    }

    fn line_at(
        &self,
        viewport: PreviewViewport,
        point: Vec2,
        max_distance: f32,
    ) -> Option<(usize, &ocr::Line, [Vec2; 4])> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let quad = math::screen_quad(line.quad, viewport);
                let bounds = math::slice(quad, line.tokens.first()?.start, line.tokens.last()?.end);
                let distance = math::distance(bounds, point);
                let band_distance = if max_distance.is_infinite() {
                    math::line_band_distance(bounds, point)
                } else {
                    0.0
                };
                (distance <= max_distance).then_some((index, line, quad, band_distance, distance))
            })
            .min_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.4.total_cmp(&b.4)))
            .map(|(index, line, quad, _, _)| (index, line, quad))
    }

    fn word_at(&self, viewport: PreviewViewport, point: Vec2, max_distance: f32) -> Option<Span> {
        let (index, line, quad) = self.line_at(viewport, point, max_distance)?;
        let token_index = line
            .tokens
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                math::distance(math::slice(quad, a.start, a.end), point)
                    .total_cmp(&math::distance(math::slice(quad, b.start, b.end), point))
            })?
            .0;

        let mut text = String::new();
        let offsets: Vec<_> = line
            .tokens
            .iter()
            .map(|token| {
                let start = text.len();
                text.push_str(&token.text);
                start
            })
            .collect();
        let offset = offsets[token_index];
        let (start, word) = text.split_word_bound_indices().find(|&(start, word)| {
            (start..start + word.len()).contains(&offset) && !word.trim().is_empty()
        })?;
        let first = offsets.partition_point(|&offset| offset <= start) - 1;
        let end = offsets.partition_point(|&offset| offset < start + word.len());
        Some(Span {
            start: (index, first),
            end: (index, end),
        })
    }

    fn span_at(
        &self,
        viewport: PreviewViewport,
        point: Vec2,
        unit: Unit,
        max_distance: f32,
    ) -> Option<Span> {
        match unit {
            Unit::Word => self.word_at(viewport, point, max_distance),
            Unit::Line => {
                let (index, line, _) = self.line_at(viewport, point, max_distance)?;
                let start =
                    self.lines[..index].partition_point(|candidate| candidate.row < line.row);
                let end = index
                    + self.lines[index..].partition_point(|candidate| candidate.row == line.row)
                    - 1;
                Some(Span {
                    start: (start, 0),
                    end: (end, self.lines[end].tokens.len()),
                })
            }
            Unit::Character => {
                let (index, line, quad) = self.line_at(viewport, point, max_distance)?;
                let positions = line
                    .tokens
                    .iter()
                    .map(|token| token.start)
                    .chain(line.tokens.last().map(|token| token.end));
                let (offset, _) = positions.enumerate().min_by(|a, b| {
                    math::caret_distance(quad, point, a.1)
                        .total_cmp(&math::caret_distance(quad, point, b.1))
                })?;
                let caret = (index, offset);
                Some(Span {
                    start: caret,
                    end: caret,
                })
            }
        }
    }

    pub fn hit(&self, viewport: PreviewViewport, point: Vec2) -> bool {
        self.line_at(viewport, point, HIT_SLOP_PX).is_some()
    }

    pub fn begin(
        &mut self,
        viewport: PreviewViewport,
        point: Vec2,
        clicks: u32,
        extend: bool,
    ) -> bool {
        let unit = match (extend, clicks) {
            (true, _) | (false, 0 | 1) => Unit::Character,
            (false, 2) => Unit::Word,
            _ => Unit::Line,
        };
        let Some(focus) = self.span_at(viewport, point, unit, HIT_SLOP_PX) else {
            return false;
        };
        let anchor = self
            .range
            .filter(|_| extend)
            .map_or(focus, |range| range.anchor);
        self.range = Some(TextRange {
            anchor,
            focus,
            unit,
        });
        true
    }

    pub fn extend(&mut self, viewport: PreviewViewport, point: Vec2) -> bool {
        if let Some(mut range) = self.range
            && let Some(focus) = self.span_at(viewport, point, range.unit, f32::INFINITY)
            && focus != range.focus
        {
            range.focus = focus;
            self.range = Some(range);
            return true;
        }
        false
    }

    pub(crate) fn contains_selection(&self, viewport: PreviewViewport, point: Vec2) -> bool {
        self.screen_quads(viewport)
            .any(|quad| math::distance(quad, point) <= HIT_SLOP_PX)
    }

    pub fn clear(&mut self) -> bool {
        self.range.take().is_some()
    }

    fn ranges(&self) -> impl Iterator<Item = (&ocr::Line, Range<usize>)> {
        self.range.iter().flat_map(move |range| {
            let first = range.anchor.start.min(range.focus.start);
            let last = range.anchor.end.max(range.focus.end);
            (first.0..=last.0).filter_map(move |index| {
                let line = &self.lines[index];
                let start = if index == first.0 { first.1 } else { 0 };
                let end = if index == last.0 {
                    last.1
                } else {
                    line.tokens.len()
                };
                (start < end).then_some((line, start..end))
            })
        })
    }

    pub fn has_selection(&self) -> bool {
        self.ranges().next().is_some()
    }

    pub fn text(&self) -> Option<String> {
        let mut text = String::new();
        let mut previous_row = None;
        for (line, range) in self.ranges() {
            if let Some(row) = previous_row {
                text.push(if row == line.row { ' ' } else { '\n' });
            }
            for token in &line.tokens[range] {
                text.push_str(&token.text);
            }
            previous_row = Some(line.row);
        }
        (!text.is_empty()).then_some(text)
    }

    fn quads(&self, canvas_size: Vec2) -> impl Iterator<Item = [Vec2; 4]> {
        self.ranges().map(move |(line, range)| {
            math::slice(
                line.quad.map(|point| Vec2::from(point) * canvas_size),
                line.tokens[range.start].start,
                line.tokens[range.end - 1].end,
            )
        })
    }

    fn screen_quads(&self, viewport: PreviewViewport) -> impl Iterator<Item = [Vec2; 4]> {
        self.quads(viewport.canvas_size)
            .map(move |quad| quad.map(|point| viewport.canvas_point_to_screen(point)))
    }

    pub fn draw(&self, canvas: &PreviewCanvas, viewport: PreviewViewport, color: Color<u8>) {
        let color = Color::<f32>::from(color);
        let fill = color.with_alpha(color.a * HIGHLIGHT_ALPHA);
        if fill.is_transparent() {
            return;
        }
        let mut path = Path::builder();
        let mut any = false;
        for quad in self.screen_quads(viewport) {
            path.begin(Point::new(quad[0].x, quad[0].y));
            for point in &quad[1..] {
                path.line_to(Point::new(point.x, point.y));
            }
            path.end(true);
            any = true;
        }
        if any {
            canvas.fill(&path.build(), fill, FillRule::NonZero);
        }
    }
}

fn merge_graphemes(tokens: &mut Vec<ocr::Token>) {
    let text: String = tokens.iter().map(|token| token.text.as_str()).collect();
    let mut boundaries = text
        .grapheme_indices(true)
        .map(|(start, _)| start)
        .peekable();
    let mut offset = 0;
    let mut merged: Vec<ocr::Token> = Vec::with_capacity(tokens.len());
    for token in tokens.drain(..) {
        while boundaries.peek().is_some_and(|&start| start < offset) {
            boundaries.next();
        }
        let start = offset;
        offset += token.text.len();
        if boundaries.peek() != Some(&start)
            && let Some(previous) = merged.last_mut()
        {
            previous.text.push_str(&token.text);
            previous.end = token.end;
        } else {
            merged.push(token);
        }
    }
    *tokens = merged;
}
