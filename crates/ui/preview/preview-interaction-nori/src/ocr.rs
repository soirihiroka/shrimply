mod highlight;
mod math;

use std::sync::{
    Arc,
    mpsc::{self, Receiver, TryRecvError},
};
use std::{cell::Cell, ops::Range, rc::Rc};

use panko::{Color, Vec2};
use shrimply_compute_client::{CancellationToken, ocr};
use shrimply_preview_provider_nori::{Paint, PreviewCanvas, PreviewViewport, drawing};
use shrimply_project_document::project::Time;
use unicode_segmentation::UnicodeSegmentation;

use crate::surface::Clock;

const HIT_SLOP_PX: f32 = 2.0;
const HIGHLIGHT_ALPHA: f32 = 0.42;

pub type Capture = Arc<dyn Fn() -> Result<Vec<u8>, String> + Send + Sync>;

pub struct Frame {
    pub position: Time,
    pub revision: u64,
    pub latest_revision: Rc<Cell<u64>>,
    pub capture: Capture,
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
    pub enabled: bool,
    pub frame: Option<Frame>,
    recognition: Recognition,
    server: String,
}

#[derive(Default)]
enum Recognition {
    #[default]
    Waiting,
    Pending(Request),
    Done(Result<Selection, String>),
}

struct Request {
    cancellation: CancellationToken,
    reply: Receiver<Result<Vec<ocr::Line>, String>>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

pub enum Status<'a> {
    Waiting,
    Recognizing,
    Empty,
    Ready,
    Error(&'a str),
}

impl State {
    pub fn reset(&mut self) -> bool {
        !matches!(std::mem::take(&mut self.recognition), Recognition::Waiting)
    }

    pub fn poll(&mut self, clock: Clock, server: &str) -> bool {
        let Some(frame) = self.frame.as_ref().filter(|frame| frame.current(clock)) else {
            return self.reset();
        };
        if !self.enabled {
            return self.reset();
        }
        if self.server != server {
            self.server.clear();
            self.server.push_str(server);
            self.recognition = Recognition::Waiting;
        }
        self.recognition = match &self.recognition {
            Recognition::Waiting => match start(server, frame.capture.clone()) {
                Ok(request) => Recognition::Pending(request),
                Err(error) => Recognition::Done(Err(error)),
            },
            Recognition::Pending(request) => {
                let outcome = match request.reply.try_recv() {
                    Ok(lines) => lines.map(Selection::new),
                    Err(TryRecvError::Empty) => return false,
                    Err(TryRecvError::Disconnected) => Err("Preview OCR worker stopped".into()),
                };
                Recognition::Done(outcome)
            }
            Recognition::Done(_) => return false,
        };
        true
    }

    pub fn status(&self) -> Status<'_> {
        match &self.recognition {
            Recognition::Waiting => Status::Waiting,
            Recognition::Pending(_) => Status::Recognizing,
            Recognition::Done(Ok(selection)) if selection.lines.is_empty() => Status::Empty,
            Recognition::Done(Ok(_)) => Status::Ready,
            Recognition::Done(Err(error)) => Status::Error(error),
        }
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

    pub fn selection_mut(&mut self, clock: Clock) -> Option<&mut Selection> {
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

fn start(server: &str, capture: Capture) -> Result<Request, String> {
    let server = server.to_owned();
    let cancellation = CancellationToken::new(&server)?;
    let worker_cancellation = cancellation.clone();
    let (send, reply) = mpsc::channel();
    std::thread::Builder::new()
        .name("preview-ocr".into())
        .spawn(move || {
            if worker_cancellation.is_cancelled() {
                return;
            }
            let recognized =
                capture().and_then(|png| ocr::recognize(&server, &worker_cancellation, png));
            let _ = send.send(recognized);
        })
        .map_err(|error| format!("Could not start preview OCR: {error}"))?;
    Ok(Request {
        cancellation,
        reply,
    })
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

    fn caret(&self, viewport: PreviewViewport, point: Vec2, max_distance: f32) -> Option<Caret> {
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
        Some((index, offset))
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
                let caret = self.caret(viewport, point, max_distance)?;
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

    pub fn contains_selection(&self, viewport: PreviewViewport, point: Vec2) -> bool {
        self.quads(viewport.canvas_size).any(|quad| {
            math::distance(
                quad.map(|corner| viewport.canvas_point_to_screen(corner)),
                point,
            ) <= HIT_SLOP_PX
        })
    }

    pub fn context_at(&mut self, viewport: PreviewViewport, point: Vec2) -> bool {
        if self.contains_selection(viewport, point) {
            return true;
        }
        let Some(anchor) = self.word_at(viewport, point, HIT_SLOP_PX) else {
            return false;
        };
        self.range = Some(TextRange {
            anchor,
            focus: anchor,
            unit: Unit::Word,
        });
        true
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

    pub fn draw(&self, canvas: &PreviewCanvas, viewport: PreviewViewport, color: Color<u8>) {
        let color = Color::<f32>::from(color);
        let paint = Paint::fill(color.with_alpha(color.a * HIGHLIGHT_ALPHA));
        for quad in self.quads(viewport.canvas_size) {
            drawing::polyline(
                canvas,
                &quad.map(|point| viewport.canvas_point_to_screen(point)),
                true,
                paint,
            );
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

#[cfg(test)]
impl State {
    pub(crate) fn supply_recognition_for_test(&mut self, lines: Vec<ocr::Line>) {
        self.recognition = Recognition::Done(Ok(Selection::new(lines)));
    }
}
