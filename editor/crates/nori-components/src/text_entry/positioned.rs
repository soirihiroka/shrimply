//! Positioned quad-based text geometry shared with OCR overlays.
use std::ops::Range;

use ika::draw::{FillRule, Path, Point};
use panko::{Color, Vec2};
use panko_geometry::{Rect, distance_to_segment};
use unicode_segmentation::UnicodeSegmentation;

use crate::math::{line_band_distance, quad_bounds, quad_distance, slice_quad, usable_quad};

use super::touch::CaretAnchor;

#[derive(Clone, Debug)]
pub struct PositionedToken {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug)]
pub struct PositionedLine {
    pub row: usize,
    pub quad: [[f32; 2]; 4],
    pub tokens: Vec<PositionedToken>,
}

#[derive(Clone)]
struct TokenSpan {
    bytes: Range<usize>,
    start: f32,
    end: f32,
}

#[derive(Clone)]
struct LineSpan {
    row: usize,
    quad: [[f32; 2]; 4],
    bytes: Range<usize>,
    tokens: Vec<TokenSpan>,
}

#[derive(Clone)]
pub(crate) struct PositionedText {
    lines: Vec<LineSpan>,
}

impl PositionedText {
    pub(crate) fn new(mut raw: Vec<PositionedLine>) -> (String, Self) {
        raw.retain(|l| {
            !l.tokens.is_empty()
                && usable_quad(l.quad)
                && l.tokens.iter().all(|t| {
                    !t.text.is_empty()
                        && (0.0..=1.0).contains(&t.start)
                        && (t.start..=1.0).contains(&t.end)
                })
        });
        let mut text = String::new();
        let mut lines = Vec::with_capacity(raw.len());
        let mut prev_row = None;
        for mut line in raw {
            merge_graphemes(&mut line.tokens);
            if let Some(row) = prev_row {
                text.push(if row == line.row { ' ' } else { '\n' });
            }
            let line_start = text.len();
            let mut tokens = Vec::with_capacity(line.tokens.len());
            for tok in line.tokens {
                let start = text.len();
                text.push_str(&tok.text);
                tokens.push(TokenSpan {
                    bytes: start..text.len(),
                    start: tok.start,
                    end: tok.end,
                });
            }
            lines.push(LineSpan {
                row: line.row,
                quad: line.quad,
                bytes: line_start..text.len(),
                tokens,
            });
            prev_row = Some(line.row);
        }
        (text, Self { lines })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn screen_quad(quad: [[f32; 2]; 4], bounds: Rect) -> [Vec2; 4] {
        quad.map(|p| bounds.min + Vec2::from(p) * bounds.size())
    }

    fn line_at(
        &self,
        bounds: Rect,
        point: Vec2,
        max_dist: f32,
    ) -> Option<(usize, &LineSpan, [Vec2; 4])> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let quad = Self::screen_quad(line.quad, bounds);
                let span = slice_quad(quad, line.tokens.first()?.start, line.tokens.last()?.end);
                let dist = quad_distance(span, point);
                let band = if max_dist.is_infinite() {
                    line_band_distance(span, point)
                } else {
                    0.0
                };
                (dist <= max_dist).then_some((i, line, quad, band, dist))
            })
            .min_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.4.total_cmp(&b.4)))
            .map(|(i, line, quad, _, _)| (i, line, quad))
    }

    pub(crate) fn hit(&self, bounds: Rect, point: Vec2, slop: f32) -> bool {
        self.line_at(bounds, point, slop).is_some()
    }

    pub(crate) fn cursor_at(&self, bounds: Rect, point: Vec2, max_dist: f32) -> Option<usize> {
        let (_, line, quad) = self.line_at(bounds, point, max_dist)?;
        let positions = line
            .tokens
            .iter()
            .map(|t| (t.start, t.bytes.start))
            .chain(line.tokens.last().map(|t| (t.end, t.bytes.end)));
        min_by_dist(positions, |&(at, _)| {
            distance_to_segment(point, quad[0].lerp(quad[1], at), quad[3].lerp(quad[2], at))
        })
        .map(|(_, byte)| byte)
    }

    pub(crate) fn span_at(
        &self,
        text: &str,
        bounds: Rect,
        point: Vec2,
        paragraph: bool,
        max_dist: f32,
    ) -> Option<Range<usize>> {
        let (index, line, quad) = self.line_at(bounds, point, max_dist)?;
        if paragraph {
            let start = self.lines[..index].partition_point(|c| c.row < line.row);
            let end = index + self.lines[index..].partition_point(|c| c.row == line.row) - 1;
            return Some(self.lines[start].bytes.start..self.lines[end].bytes.end);
        }
        let (tok_idx, _) = min_by_dist(line.tokens.iter().enumerate(), |(_, t)| {
            quad_distance(slice_quad(quad, t.start, t.end), point)
        })?;
        let line_text = &text[line.bytes.clone()];
        let target_offset = line.tokens[tok_idx].bytes.start - line.bytes.start;
        let (start, word) = line_text
            .split_word_bound_indices()
            .find(|&(s, w)| (s..s + w.len()).contains(&target_offset) && !w.trim().is_empty())?;
        let word_start = line.bytes.start + start;
        let word_end = word_start + word.len();
        let first = line
            .tokens
            .iter()
            .find(|t| t.bytes.end > word_start)
            .map_or(line.bytes.start, |t| t.bytes.start);
        let last = line
            .tokens
            .iter()
            .rfind(|t| t.bytes.start < word_end)
            .map_or(line.bytes.end, |t| t.bytes.end);
        (first < last).then_some(first..last)
    }

    fn selected_ranges(
        &self,
        range: Range<usize>,
    ) -> impl Iterator<Item = (&LineSpan, Range<usize>)> {
        let empty = range.is_empty();
        self.lines.iter().filter_map(move |line| {
            if empty || line.bytes.end <= range.start || line.bytes.start >= range.end {
                return None;
            }
            let start = line.tokens.partition_point(|t| t.bytes.end <= range.start);
            let end = line.tokens.partition_point(|t| t.bytes.start < range.end);
            (start < end).then_some((line, start..end))
        })
    }

    pub(crate) fn selected_byte_range(&self, range: Range<usize>) -> Range<usize> {
        let mut iter = self.selected_ranges(range);
        let Some((first_line, first_r)) = iter.next() else {
            return 0..0;
        };
        let start = first_line.tokens[first_r.start].bytes.start;
        let mut end = first_line.tokens[first_r.end - 1].bytes.end;
        for (line, r) in iter {
            end = line.tokens[r.end - 1].bytes.end;
        }
        start..end
    }

    pub(crate) fn mapped_quads(
        &self,
        range: Range<usize>,
        map: impl Fn([[f32; 2]; 4]) -> [Vec2; 4],
    ) -> impl Iterator<Item = [Vec2; 4]> {
        self.selected_ranges(range).map(move |(line, r)| {
            slice_quad(
                map(line.quad),
                line.tokens[r.start].start,
                line.tokens[r.end - 1].end,
            )
        })
    }

    pub(crate) fn screen_quads(
        &self,
        bounds: Rect,
        range: Range<usize>,
    ) -> impl Iterator<Item = [Vec2; 4]> {
        self.mapped_quads(range, move |q| Self::screen_quad(q, bounds))
    }

    pub(crate) fn contains_selection(
        &self,
        bounds: Rect,
        range: Range<usize>,
        point: Vec2,
        slop: f32,
    ) -> bool {
        self.screen_quads(bounds, range)
            .any(|q| quad_distance(q, point) <= slop)
    }

    pub(crate) fn selection_bounds(&self, bounds: Rect, range: Range<usize>) -> Option<Rect> {
        self.screen_quads(bounds, range)
            .map(quad_bounds)
            .reduce(|a, b| Rect::from_min_max(a.min.min(b.min), a.max.max(b.max)))
    }

    pub(crate) fn handle_anchors(
        &self,
        bounds: Rect,
        range: Range<usize>,
    ) -> Option<(CaretAnchor, CaretAnchor)> {
        let mut quads = self.screen_quads(bounds, range);
        let first = quads.next()?;
        let last = quads.last().unwrap_or(first);
        Some((
            CaretAnchor {
                top: first[0],
                bottom: first[3],
                is_rtl: false,
            },
            CaretAnchor {
                top: last[1],
                bottom: last[2],
                is_rtl: false,
            },
        ))
    }

    pub(crate) fn caret_anchor(
        &self,
        bounds: Rect,
        byte: usize,
        at_end: bool,
    ) -> Option<CaretAnchor> {
        let line = self
            .lines
            .iter()
            .find(|l| byte >= l.bytes.start && byte <= l.bytes.end)
            .or_else(|| {
                if at_end {
                    self.lines.iter().rfind(|l| l.bytes.start <= byte)
                } else {
                    self.lines.iter().find(|l| l.bytes.end >= byte)
                }
            })?;
        let quad = Self::screen_quad(line.quad, bounds);
        let frac = if byte <= line.bytes.start {
            line.tokens.first()?.start
        } else if byte >= line.bytes.end {
            line.tokens.last()?.end
        } else if let Some(tok) = line.tokens.iter().find(|t| t.bytes.start == byte) {
            tok.start
        } else if let Some(tok) = line.tokens.iter().find(|t| t.bytes.end == byte) {
            tok.end
        } else {
            line.tokens
                .iter()
                .find(|t| t.bytes.contains(&byte))
                .map_or(line.tokens.last()?.end, |t| t.start)
        };
        Some(CaretAnchor {
            top: quad[0].lerp(quad[1], frac),
            bottom: quad[3].lerp(quad[2], frac),
            is_rtl: false,
        })
    }

    pub(crate) fn draw_selection(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        bounds: Rect,
        range: Range<usize>,
        fill: Color,
    ) {
        if fill.is_transparent() {
            return;
        }
        let (mut path, mut any) = (Path::builder(), false);
        for q in self.screen_quads(bounds, range) {
            path.begin(Point::new(q[0].x, q[0].y));
            for p in &q[1..] {
                path.line_to(Point::new(p.x, p.y));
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

fn merge_graphemes(tokens: &mut Vec<PositionedToken>) {
    let text: String = tokens.iter().map(|t| t.text.as_str()).collect();
    let mut bounds = text.grapheme_indices(true).map(|(s, _)| s).peekable();
    let (mut offset, mut merged) = (0, Vec::<PositionedToken>::with_capacity(tokens.len()));
    for token in tokens.drain(..) {
        while bounds.peek().is_some_and(|&s| s < offset) {
            bounds.next();
        }
        let start = offset;
        offset += token.text.len();
        if bounds.peek() != Some(&start)
            && let Some(prev) = merged.last_mut()
        {
            prev.text.push_str(&token.text);
            prev.end = token.end;
        } else {
            merged.push(token);
        }
    }
    *tokens = merged;
}
