mod highlight;

use std::{cell::Cell, ops::Range, rc::Rc};

use ika::draw::{FillRule, Path, Point};
use panko::{Color, Vec2};
use panko_geometry::distance_to_segment;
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
pub(crate) enum State {
    #[default]
    Idle,
    Recognizing,
    Ready(Frame, Selection),
}

impl State {
    pub fn reset(&mut self) -> bool {
        !matches!(std::mem::take(self), Self::Idle)
    }

    pub fn begin(&mut self) -> bool {
        !matches!(
            std::mem::replace(self, Self::Recognizing),
            Self::Recognizing
        )
    }

    pub fn finish(&mut self, frame: Frame, outcome: Result<Vec<ocr::Line>, String>) {
        *self = match outcome {
            Ok(lines) => Self::Ready(frame, Selection::new(lines)),
            Err(_) => Self::Idle,
        };
    }

    pub fn selection(&self, clock: Clock) -> Option<&Selection> {
        match self {
            Self::Ready(frame, selection) if frame.current(clock) => Some(selection),
            _ => None,
        }
    }

    pub(crate) fn selection_mut(&mut self, clock: Clock) -> Option<&mut Selection> {
        match self {
            Self::Ready(frame, selection) if frame.current(clock) => Some(selection),
            _ => None,
        }
    }

    pub fn clear_selection(&mut self) -> bool {
        match self {
            Self::Ready(_, selection) => selection.clear(),
            _ => false,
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
                && usable_quad(line.quad)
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
                let quad = screen_quad(line.quad, viewport);
                let bounds = slice_quad(quad, line.tokens.first()?.start, line.tokens.last()?.end);
                let dist = quad_distance(bounds, point);
                let band = if max_distance.is_infinite() {
                    line_band_distance(bounds, point)
                } else {
                    0.0
                };
                (dist <= max_distance).then_some((index, line, quad, band, dist))
            })
            .min_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.4.total_cmp(&b.4)))
            .map(|(index, line, quad, _, _)| (index, line, quad))
    }

    fn word_at(&self, viewport: PreviewViewport, point: Vec2, max_distance: f32) -> Option<Span> {
        let (index, line, quad) = self.line_at(viewport, point, max_distance)?;
        let (token_index, _) = min_by_dist(line.tokens.iter().enumerate(), |(_, token)| {
            quad_distance(slice_quad(quad, token.start, token.end), point)
        })?;
        let total_len = line.tokens.iter().map(|t| t.text.len()).sum();
        let mut text = String::with_capacity(total_len);
        let mut target_offset = 0;
        for (i, token) in line.tokens.iter().enumerate() {
            if i == token_index {
                target_offset = text.len();
            }
            text.push_str(&token.text);
        }
        let (start, word) = text.split_word_bound_indices().find(|&(start, word)| {
            (start..start + word.len()).contains(&target_offset) && !word.trim().is_empty()
        })?;
        let word_end = start + word.len();
        let (mut pos, mut first, mut end) = (0, 0, 0);
        for (i, token) in line.tokens.iter().enumerate() {
            if pos <= start {
                first = i;
            }
            if pos < word_end {
                end = i + 1;
            }
            pos += token.text.len();
        }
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
                let start = self.lines[..index].partition_point(|c| c.row < line.row);
                let end = index + self.lines[index..].partition_point(|c| c.row == line.row) - 1;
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
                    .map(|t| t.start)
                    .chain(line.tokens.last().map(|t| t.end));
                let (offset, _) = min_by_dist(positions.enumerate(), |&(_, at)| {
                    distance_to_segment(point, quad[0].lerp(quad[1], at), quad[3].lerp(quad[2], at))
                })?;
                Some(Span {
                    start: (index, offset),
                    end: (index, offset),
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
            .any(|quad| quad_distance(quad, point) <= HIT_SLOP_PX)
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
            slice_quad(
                line.quad.map(|point| Vec2::from(point) * canvas_size),
                line.tokens[range.start].start,
                line.tokens[range.end - 1].end,
            )
        })
    }

    fn screen_quads(&self, viewport: PreviewViewport) -> impl Iterator<Item = [Vec2; 4]> {
        self.ranges().map(move |(line, range)| {
            slice_quad(
                screen_quad(line.quad, viewport),
                line.tokens[range.start].start,
                line.tokens[range.end - 1].end,
            )
        })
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

fn min_by_dist<T>(
    items: impl IntoIterator<Item = T>,
    mut dist: impl FnMut(&T) -> f32,
) -> Option<T> {
    items
        .into_iter()
        .map(|item| (dist(&item), item))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, item)| item)
}

fn usable_quad(quad: [[f32; 2]; 4]) -> bool {
    let [tl, tr, _, bl] = quad.map(Vec2::from);
    quad.iter().flatten().all(|v| (0.0..=1.0).contains(v)) && (tr - tl).perp_dot(bl - tl) > 0.0
}

fn screen_quad(quad: [[f32; 2]; 4], viewport: PreviewViewport) -> [Vec2; 4] {
    let min = viewport.content_rect.min;
    let size = viewport.content_rect.size();
    quad.map(|point| min + Vec2::from(point) * size)
}

fn slice_quad([tl, tr, br, bl]: [Vec2; 4], start: f32, end: f32) -> [Vec2; 4] {
    [
        tl.lerp(tr, start),
        tl.lerp(tr, end),
        bl.lerp(br, end),
        bl.lerp(br, start),
    ]
}

fn quad_distance(quad: [Vec2; 4], point: Vec2) -> f32 {
    let edges = (0..4).map(|i| (quad[i], quad[(i + 1) % 4]));
    if edges
        .clone()
        .all(|(a, b)| (b - a).perp_dot(point - a) >= 0.0)
    {
        return 0.0;
    }
    edges
        .map(|(a, b)| distance_to_segment(point, a, b))
        .fold(f32::INFINITY, f32::min)
}

fn line_band_distance([tl, tr, br, bl]: [Vec2; 4], point: Vec2) -> f32 {
    let normal = ((tr - tl) + (br - bl)).normalize_or_zero().perp();
    let position = point.dot(normal);
    let top = tl.dot(normal).min(tr.dot(normal));
    let bottom = bl.dot(normal).max(br.dot(normal));
    (top - position).max(position - bottom).max(0.0)
}

fn text_rectangle(points: [Vec2; 4]) -> Option<(Vec2, Vec2, f32)> {
    let right = (points[1] - points[0] + points[2] - points[3]).normalize_or_zero();
    if right == Vec2::ZERO {
        return None;
    }
    let down = right.perp();
    let local = points.map(|p| Vec2::new(p.dot(right), p.dot(down)));
    let min = local.into_iter().reduce(Vec2::min)?;
    let max = local.into_iter().reduce(Vec2::max)?;
    let size = max - min;
    (size.min_element() > 0.0).then_some((
        right * min.x + down * min.y,
        size,
        right.to_angle().to_degrees(),
    ))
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
