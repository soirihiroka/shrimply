mod highlight;

use std::{cell::Cell, rc::Rc};

use nori_ui::text_entry::{
    EntryGeometry, MOUSE_HIT_SLOP, PositionedLine, PositionedToken, TextEntry,
};
use panko::{Affine2, Color, Vec2};
use shrimply_compute_client::ocr;
use shrimply_preview_provider_nori::{PreviewCanvas, PreviewViewport, Rect};
use shrimply_project_document::project::Time;

use crate::surface::Clock;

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
    Ready(Frame, Box<Selection>),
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
            Self::Ready(frame, Box::new(Selection::new(lines)))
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

pub struct Selection {
    entry: TextEntry,
    window_origin: Vec2,
}

impl Selection {
    fn new(lines: Vec<ocr::Line>) -> Self {
        let positioned = lines
            .into_iter()
            .map(|line| PositionedLine {
                row: line.row,
                quad: line.quad,
                tokens: line
                    .tokens
                    .into_iter()
                    .map(|t| PositionedToken {
                        text: t.text,
                        start: t.start,
                        end: t.end,
                    })
                    .collect(),
            })
            .collect();
        Self {
            entry: TextEntry::positioned(positioned),
            window_origin: Vec2::ZERO,
        }
    }

    pub fn entry(&self) -> &TextEntry {
        &self.entry
    }

    pub fn entry_mut(&mut self) -> &mut TextEntry {
        &mut self.entry
    }

    pub fn set_window_origin(&mut self, origin: Vec2) {
        self.window_origin = origin;
        if let Some(mut g) = self.entry.geometry() {
            g.transform = Affine2::from_translation(origin);
            self.entry.set_geometry(g);
        }
    }

    pub(crate) fn sync_geometry(&mut self, clip: Rect, vp: PreviewViewport) {
        self.entry.set_geometry(EntryGeometry {
            bounds: clip,
            content: vp.content_rect,
            transform: Affine2::from_translation(self.window_origin),
        });
    }

    pub fn hit(&self, vp: PreviewViewport, point: Vec2) -> bool {
        self.entry.hit_text(vp.content_rect, point, MOUSE_HIT_SLOP)
    }

    pub fn begin(&mut self, vp: PreviewViewport, point: Vec2, clicks: u32, extend: bool) -> bool {
        self.entry.press_hit(
            vp.content_rect,
            point,
            clicks.clamp(1, 3) as u8,
            extend,
            false,
        )
    }

    pub fn extend(&mut self, vp: PreviewViewport, point: Vec2) -> bool {
        self.entry.drag(vp.content_rect, point)
    }

    pub fn end_drag(&mut self) {
        self.entry.release();
    }

    pub fn clear(&mut self) -> bool {
        let had = !self.entry.selection().is_empty() || self.entry.dismiss_touch_overlay();
        self.entry.select_none();
        had
    }

    pub fn select_all(&mut self) -> bool {
        if !self.entry.has_positioned_lines() {
            return false;
        }
        self.entry.select_all();
        true
    }

    pub fn text(&self) -> Option<String> {
        let text = self.entry.selected_text();
        (!text.is_empty()).then(|| text.to_owned())
    }

    pub fn draw(&self, canvas: &PreviewCanvas, vp: PreviewViewport, color: Color<u8>) {
        let fill = Color::<f32>::from(color);
        let fill = fill.with_alpha(fill.a * HIGHLIGHT_ALPHA);
        self.entry
            .draw_positioned_selection(canvas, vp.content_rect, fill);
    }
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
