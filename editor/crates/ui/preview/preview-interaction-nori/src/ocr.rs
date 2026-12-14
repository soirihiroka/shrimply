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
        *self = outcome.map_or(Self::Idle, |lines| {
            Self::Ready(frame, Selection::new(lines))
        });
    }

    pub fn selection(&self, clock: Clock) -> Option<&Selection> {
        match self {
            Self::Ready(f, s) if f.current(clock) => Some(s),
            _ => None,
        }
    }

    pub(crate) fn selection_mut(&mut self, clock: Clock) -> Option<&mut Selection> {
        match self {
            Self::Ready(f, s) if f.current(clock) => Some(s),
            _ => None,
        }
    }

    pub fn clear_selection(&mut self) -> bool {
        match self {
            Self::Ready(_, s) => s.clear(),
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
        lines.retain(|l| {
            !l.tokens.is_empty()
                && usable_quad(l.quad)
                && l.tokens.iter().all(|t| {
                    !t.text.is_empty()
                        && (0.0..=1.0).contains(&t.start)
                        && (t.start..=1.0).contains(&t.end)
                })
        });
        for line in &mut lines {
            merge_graphemes(&mut line.tokens);
        }
        Self { lines, range: None }
    }

    fn line_at(
        &self,
        vp: PreviewViewport,
        point: Vec2,
        max_dist: f32,
    ) -> Option<(usize, &ocr::Line, [Vec2; 4])> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let quad = screen_quad(line.quad, vp);
                let bounds = slice_quad(quad, line.tokens.first()?.start, line.tokens.last()?.end);
                let dist = quad_distance(bounds, point);
                let band = if max_dist.is_infinite() {
                    line_band_distance(bounds, point)
                } else {
                    0.0
                };
                (dist <= max_dist).then_some((i, line, quad, band, dist))
            })
            .min_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.4.total_cmp(&b.4)))
            .map(|(i, line, quad, _, _)| (i, line, quad))
    }

    fn span_at(&self, vp: PreviewViewport, point: Vec2, unit: Unit, max_dist: f32) -> Option<Span> {
        let (index, line, quad) = self.line_at(vp, point, max_dist)?;
        match unit {
            Unit::Word => {
                let (tok_idx, _) = min_by_dist(line.tokens.iter().enumerate(), |(_, t)| {
                    quad_distance(slice_quad(quad, t.start, t.end), point)
                })?;
                let mut text =
                    String::with_capacity(line.tokens.iter().map(|t| t.text.len()).sum());
                let mut target_offset = 0;
                for (i, t) in line.tokens.iter().enumerate() {
                    if i == tok_idx {
                        target_offset = text.len();
                    }
                    text.push_str(&t.text);
                }
                let (start, word) = text.split_word_bound_indices().find(|&(s, w)| {
                    (s..s + w.len()).contains(&target_offset) && !w.trim().is_empty()
                })?;
                let (word_end, mut pos, mut first, mut end) = (start + word.len(), 0, 0, 0);
                for (i, t) in line.tokens.iter().enumerate() {
                    if pos <= start {
                        first = i;
                    }
                    if pos < word_end {
                        end = i + 1;
                    }
                    pos += t.text.len();
                }
                Some(Span {
                    start: (index, first),
                    end: (index, end),
                })
            }
            Unit::Line => {
                let start = self.lines[..index].partition_point(|c| c.row < line.row);
                let end = index + self.lines[index..].partition_point(|c| c.row == line.row) - 1;
                Some(Span {
                    start: (start, 0),
                    end: (end, self.lines[end].tokens.len()),
                })
            }
            Unit::Character => {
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

    pub fn hit(&self, vp: PreviewViewport, point: Vec2) -> bool {
        self.line_at(vp, point, HIT_SLOP_PX).is_some()
    }

    pub fn begin(&mut self, vp: PreviewViewport, point: Vec2, clicks: u32, extend: bool) -> bool {
        let unit = match (extend, clicks) {
            (true, _) | (false, 0 | 1) => Unit::Character,
            (false, 2) => Unit::Word,
            _ => Unit::Line,
        };
        let Some(focus) = self.span_at(vp, point, unit, HIT_SLOP_PX) else {
            return false;
        };
        let anchor = self.range.filter(|_| extend).map_or(focus, |r| r.anchor);
        self.range = Some(TextRange {
            anchor,
            focus,
            unit,
        });
        true
    }

    pub fn extend(&mut self, vp: PreviewViewport, point: Vec2) -> bool {
        if let Some(mut r) = self.range
            && let Some(focus) = self.span_at(vp, point, r.unit, f32::INFINITY)
            && focus != r.focus
        {
            r.focus = focus;
            self.range = Some(r);
            return true;
        }
        false
    }

    pub(crate) fn contains_selection(&self, vp: PreviewViewport, point: Vec2) -> bool {
        self.screen_quads(vp)
            .any(|q| quad_distance(q, point) <= HIT_SLOP_PX)
    }

    pub fn clear(&mut self) -> bool {
        self.range.take().is_some()
    }

    fn ranges(&self) -> impl Iterator<Item = (&ocr::Line, Range<usize>)> {
        self.range.iter().flat_map(move |range| {
            let first = range.anchor.start.min(range.focus.start);
            let last = range.anchor.end.max(range.focus.end);
            (first.0..=last.0).filter_map(move |i| {
                let line = &self.lines[i];
                let start = if i == first.0 { first.1 } else { 0 };
                let end = if i == last.0 {
                    last.1
                } else {
                    line.tokens.len()
                };
                (start < end).then_some((line, start..end))
            })
        })
    }

    pub fn text(&self) -> Option<String> {
        let (mut text, mut prev_row) = (String::new(), None);
        for (line, range) in self.ranges() {
            if let Some(row) = prev_row {
                text.push(if row == line.row { ' ' } else { '\n' });
            }
            for token in &line.tokens[range] {
                text.push_str(&token.text);
            }
            prev_row = Some(line.row);
        }
        (!text.is_empty()).then_some(text)
    }

    fn mapped_quads(
        &self,
        map: impl Fn([[f32; 2]; 4]) -> [Vec2; 4],
    ) -> impl Iterator<Item = [Vec2; 4]> {
        self.ranges().map(move |(line, r)| {
            slice_quad(
                map(line.quad),
                line.tokens[r.start].start,
                line.tokens[r.end - 1].end,
            )
        })
    }

    fn screen_quads(&self, vp: PreviewViewport) -> impl Iterator<Item = [Vec2; 4]> {
        self.mapped_quads(move |q| screen_quad(q, vp))
    }

    pub fn draw(&self, canvas: &PreviewCanvas, vp: PreviewViewport, color: Color<u8>) {
        let fill = Color::<f32>::from(color);
        let fill = fill.with_alpha(fill.a * HIGHLIGHT_ALPHA);
        if fill.is_transparent() {
            return;
        }
        let (mut path, mut any) = (Path::builder(), false);
        for q in self.screen_quads(vp) {
            path.begin(Point::new(q[0].x, q[0].y));
            q[1..].iter().for_each(|p| {
                path.line_to(Point::new(p.x, p.y));
            });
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

fn screen_quad(quad: [[f32; 2]; 4], vp: PreviewViewport) -> [Vec2; 4] {
    quad.map(|p| vp.content_rect.min + Vec2::from(p) * vp.content_rect.size())
}

fn slice_quad([tl, tr, br, bl]: [Vec2; 4], s: f32, e: f32) -> [Vec2; 4] {
    [
        tl.lerp(tr, s),
        tl.lerp(tr, e),
        bl.lerp(br, e),
        bl.lerp(br, s),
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
    let n = ((tr - tl) + (br - bl)).normalize_or_zero().perp();
    let p = point.dot(n);
    (tl.dot(n).min(tr.dot(n)) - p)
        .max(p - bl.dot(n).max(br.dot(n)))
        .max(0.0)
}

fn text_rectangle(points: [Vec2; 4]) -> Option<(Vec2, Vec2, f32)> {
    let right = (points[1] - points[0] + points[2] - points[3]).normalize_or_zero();
    if right == Vec2::ZERO {
        return None;
    }
    let down = right.perp();
    let local = points.map(|p| Vec2::new(p.dot(right), p.dot(down)));
    let (min, max) = (
        local.into_iter().reduce(Vec2::min)?,
        local.into_iter().reduce(Vec2::max)?,
    );
    let size = max - min;
    (size.min_element() > 0.0).then_some((
        right * min.x + down * min.y,
        size,
        right.to_angle().to_degrees(),
    ))
}

fn merge_graphemes(tokens: &mut Vec<ocr::Token>) {
    let text: String = tokens.iter().map(|t| t.text.as_str()).collect();
    let mut bounds = text.grapheme_indices(true).map(|(s, _)| s).peekable();
    let (mut offset, mut merged) = (0, Vec::<ocr::Token>::with_capacity(tokens.len()));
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
