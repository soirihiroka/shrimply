use super::*;
use crate::ocr::{Frame, Selection, Status};

impl Surface {
    pub fn text_selection_enabled(&self) -> bool {
        self.text.enabled
    }

    pub fn set_text_selection(&mut self, enabled: bool) {
        if self.text.enabled != enabled {
            self.text.enabled = enabled;
            self.reset_text();
        }
    }

    pub fn set_text_frame(&mut self, frame: Option<Frame>) {
        self.text.frame = frame;
        self.reset_text();
    }

    pub fn reset_text(&mut self) {
        self.core.frame_pending |= self.text.reset();
        self.suppress_text_press();
    }

    pub fn poll_text(&mut self, clock: Clock, server: &str) {
        if self.text.poll(clock, server) {
            self.core.frame_pending = true;
            self.suppress_text_press();
        }
    }

    pub fn text_status(&self) -> Status<'_> {
        self.text.status()
    }

    pub fn recognized_text(&self, clock: Clock) -> Option<&Selection> {
        self.text.selection(clock)
    }

    pub fn take_text_menu(&mut self) -> Option<Vec2> {
        self.text.menu.take()
    }

    pub fn selecting_text(&self) -> bool {
        matches!(self.core.sequence, PointerSequence::Text { .. })
    }

    pub(super) fn clear_text_selection(&mut self, clock: Clock) -> bool {
        self.text.menu = None;
        self.suppress_text_press();
        let cleared = self.text.selection_mut(clock).is_some_and(Selection::clear);
        self.core.frame_pending |= cleared;
        cleared
    }

    fn suppress_text_press(&mut self) {
        if self.selecting_text() {
            self.core.sequence = PointerSequence::Suppressed;
        }
    }

    pub(super) fn text_pointer(
        &mut self,
        clock: Clock,
        layout: Layout,
        event: PointerEvent<'_>,
    ) -> Option<PreviewResponse> {
        let inside = |point| {
            layout.clip_rect.contains(point) && layout.viewport.content_rect.contains(point)
        };
        let primary_mouse = |input: PointerInput| {
            input.button == PointerButton::Primary && input.tool == PointerTool::Mouse
        };
        let selection = self.text.selection_mut(clock);
        if let PointerSequence::Text { moved } = self.core.sequence {
            let redraw = match event {
                PointerEvent::Samples { input, .. } if primary_mouse(input) => {
                    self.core.sequence = PointerSequence::Text { moved: true };
                    selection.is_some_and(|selection| {
                        selection.extend(layout.viewport, input.sample.position)
                    })
                }
                PointerEvent::End(input) if primary_mouse(input) => {
                    self.core.sequence = PointerSequence::Idle;
                    let point = input.sample.position;
                    if selection.is_some_and(|selection| {
                        selection.finish(layout.viewport, point, !moved && inside(point))
                    }) {
                        self.text.menu = Some(point);
                    }
                    true
                }
                PointerEvent::Cancel => {
                    self.core.sequence = PointerSequence::Idle;
                    self.text.clear_selection();
                    true
                }
                _ => return None,
            };
            self.core.frame_pending |= redraw;
            return Some(PreviewResponse {
                handled: true,
                redraw,
                ..PreviewResponse::IGNORED
            });
        }
        let selection = selection?;
        if self.core.sequence != PointerSequence::Idle {
            return None;
        }
        match event {
            PointerEvent::Hover(input)
                if inside(input.sample.position)
                    && selection.hit(layout.viewport, input.sample.position) =>
            {
                Some(PreviewResponse {
                    cursor: CursorUpdate::Set(Cursor::Text),
                    ..PreviewResponse::handled()
                })
            }
            PointerEvent::Begin(input)
                if primary_mouse(input) && input.modifiers == Modifiers::NONE =>
            {
                let had_selection = selection.clear();
                self.core.frame_pending |= had_selection;
                if inside(input.sample.position)
                    && selection.begin(layout.viewport, input.sample.position)
                {
                    self.core.sequence = PointerSequence::Text { moved: false };
                    self.core.frame_pending = true;
                    Some(PreviewResponse::handled().redraw())
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}
