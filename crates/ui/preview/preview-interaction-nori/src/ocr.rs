mod highlight;
mod math;

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use panko::Vec2;
use shrimply_compute_client::{CancellationToken, ocr};
use shrimply_preview_provider_nori::{
    Paint, PreviewCanvas, PreviewViewport, drawing, selection_color,
};

const HIT_SLOP_PX: f32 = 2.0;
const HIGHLIGHT_ALPHA: f32 = 0.42;

#[derive(Default)]
pub struct State {
    frame: Option<u64>,
    pending: Option<Request>,
    outcome: Option<Result<Selection, String>>,
}

struct Request {
    serial: u64,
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
    /// Keep one in-flight frame per preview. A moving or superseded frame
    /// can finish warming the server but can never publish its selection.
    pub fn poll<C>(&mut self, frame: Option<u64>, server: &str, capture: impl FnOnce() -> C) -> bool
    where
        C: FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    {
        let changed = frame != self.frame;
        if changed {
            self.frame = frame;
            self.outcome = None;
        }
        if let Some(request) = &self.pending {
            let outcome = match request.reply.try_recv() {
                Ok(lines) => lines.map(Selection::new),
                Err(TryRecvError::Empty) => return changed,
                Err(TryRecvError::Disconnected) => Err("Preview OCR worker stopped".into()),
            };
            let matches = Some(request.serial) == frame;
            self.pending = None;
            if matches {
                self.outcome = Some(outcome);
                return true;
            }
        }
        if let Some(serial) = frame
            && self.outcome.is_none()
        {
            match start(serial, server, capture()) {
                Ok(request) => self.pending = Some(request),
                Err(error) => self.outcome = Some(Err(error)),
            }
            return true;
        }
        changed
    }

    pub fn status(&self) -> Status<'_> {
        if self.frame.is_none() {
            return Status::Waiting;
        }
        match &self.outcome {
            Some(Ok(selection)) if selection.lines.is_empty() => Status::Empty,
            Some(Ok(_)) => Status::Ready,
            Some(Err(error)) => Status::Error(error),
            None => Status::Recognizing,
        }
    }

    pub fn selection(&self, frame: Option<u64>) -> Option<&Selection> {
        (self.frame == frame).then_some(self.outcome.as_ref()?.as_ref().ok()?)
    }

    pub fn selection_mut(&mut self, frame: Option<u64>) -> Option<&mut Selection> {
        (self.frame == frame).then_some(self.outcome.as_mut()?.as_mut().ok()?)
    }
}

fn start(
    serial: u64,
    server: &str,
    capture: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
) -> Result<Request, String> {
    let server = server.to_owned();
    let cancellation = CancellationToken::new(&server)?;
    let worker_cancellation = cancellation.clone();
    let (send, reply) = mpsc::channel();
    std::thread::Builder::new()
        .name("preview-ocr".into())
        .spawn(move || {
            let recognized =
                capture().and_then(|png| ocr::recognize(&server, &worker_cancellation, png));
            let _ = send.send(recognized);
        })
        .map_err(|error| format!("Could not start preview OCR: {error}"))?;
    Ok(Request {
        serial,
        cancellation,
        reply,
    })
}

type Caret = (usize, usize);

pub struct Selection {
    lines: Vec<ocr::Line>,
    carets: Option<(Caret, Caret)>,
    dragging: bool,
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
        Self {
            lines,
            carets: None,
            dragging: false,
        }
    }

    fn caret(&self, viewport: PreviewViewport, point: Vec2, max_distance: f32) -> Option<Caret> {
        let (index, line, quad, _) = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let quad = math::screen_quad(line.quad, viewport);
                let bounds = math::slice(quad, line.tokens.first()?.start, line.tokens.last()?.end);
                let distance = math::distance(bounds, point);
                (distance <= max_distance).then_some((index, line, quad, distance))
            })
            .min_by(|a, b| a.3.total_cmp(&b.3))?;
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

    pub fn hit(&self, viewport: PreviewViewport, point: Vec2) -> bool {
        self.caret(viewport, point, HIT_SLOP_PX).is_some()
    }

    pub fn begin(&mut self, viewport: PreviewViewport, point: Vec2) -> bool {
        self.carets = self
            .caret(viewport, point, HIT_SLOP_PX)
            .map(|caret| (caret, caret));
        self.dragging = self.carets.is_some();
        self.dragging
    }

    pub fn extend(&mut self, viewport: PreviewViewport, point: Vec2) -> bool {
        if self.dragging
            && let Some((anchor, previous)) = self.carets
            && let Some(caret) = self.caret(viewport, point, f32::INFINITY)
            && caret != previous
        {
            self.carets = Some((anchor, caret));
            return true;
        }
        false
    }

    pub fn end(&mut self) {
        self.dragging = false;
    }

    pub fn clear(&mut self) -> bool {
        self.end();
        self.carets.take().is_some()
    }

    fn ranges(&self) -> impl Iterator<Item = (&ocr::Line, Range<usize>)> {
        self.carets.into_iter().flat_map(move |(anchor, focus)| {
            let (first, last) = (anchor.min(focus), anchor.max(focus));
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

    pub fn has_selection(&self) -> bool {
        self.ranges().next().is_some()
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

    pub fn draw(&self, canvas: &PreviewCanvas, viewport: PreviewViewport) {
        let paint = Paint::fill(selection_color().with_alpha(HIGHLIGHT_ALPHA));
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
