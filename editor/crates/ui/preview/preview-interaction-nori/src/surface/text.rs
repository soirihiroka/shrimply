use super::*;
use crate::ocr::{Frame, Selection};

impl Surface {
    pub fn reset_text(&mut self) {
        self.core.frame_pending |= self.text.reset();
        self.suppress_text_press();
    }

    pub fn begin_text_recognition(&mut self) {
        if self.text.begin() {
            self.core.frame_pending = true;
            self.suppress_text_press();
        }
    }

    pub fn finish_text_recognition(
        &mut self,
        frame: Frame,
        outcome: Result<Vec<shrimply_compute_client::ocr::Line>, String>,
    ) {
        self.text.finish(frame, outcome);
        self.core.frame_pending = true;
        self.suppress_text_press();
    }

    fn text_selection_blocked(&self) -> bool {
        self.selection_state
            .upgrade()
            .is_some_and(|state| selection_state::has_selected_items(&state))
    }

    pub fn sync_text_selection(&mut self) {
        if self.text_selection_blocked() {
            self.clear_text_selection();
        }
    }

    pub fn recognized_text(&self, clock: Clock) -> Option<&Selection> {
        (!self.text_selection_blocked())
            .then(|| self.text.selection(clock))
            .flatten()
    }

    pub(super) fn text_at(&self, clock: Clock, layout: Layout, point: Vec2) -> bool {
        inside_text_preview(layout, point)
            && self
                .recognized_text(clock)
                .is_some_and(|selection| selection.hit(layout.viewport, point))
    }

    pub(super) fn selecting_text(&self) -> bool {
        self.core.sequence == PointerSequence::Text
    }

    pub fn clear_text_selection(&mut self) -> bool {
        self.suppress_text_press();
        let cleared = self.text.clear_selection();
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
        if self.text_selection_blocked() {
            return None;
        }
        let text_input = |input: PointerInput| {
            input.button == PointerButton::Primary
                && matches!(input.tool, PointerTool::Mouse | PointerTool::Touch)
        };
        let selecting = self.selecting_text();
        let selection = self.text.selection_mut(clock);
        if selecting {
            let redraw = match event {
                PointerEvent::Samples { input, .. } | PointerEvent::End(input)
                    if text_input(input) =>
                {
                    if matches!(event, PointerEvent::End(_)) {
                        self.core.sequence = PointerSequence::Idle;
                    }
                    selection.is_some_and(|selection| {
                        selection.extend(layout.viewport, input.sample.position)
                    })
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
                if inside_text_preview(layout, input.sample.position)
                    && selection.hit(layout.viewport, input.sample.position) =>
            {
                Some(PreviewResponse {
                    cursor: CursorUpdate::Set(Cursor::Text),
                    ..PreviewResponse::handled()
                })
            }
            PointerEvent::Begin(input)
                if text_input(input)
                    && matches!(input.modifiers, Modifiers::NONE | Modifiers::SHIFT) =>
            {
                let extend = input.modifiers == Modifiers::SHIFT;
                if input.tool == PointerTool::Touch
                    && selection.contains_selection(layout.viewport, input.sample.position)
                {
                    self.core.sequence = PointerSequence::Text;
                    return Some(PreviewResponse::handled());
                }
                let had_selection = !extend && selection.clear();
                self.core.frame_pending |= had_selection;
                if inside_text_preview(layout, input.sample.position)
                    && selection.begin(
                        layout.viewport,
                        input.sample.position,
                        input.click_count,
                        extend,
                    )
                {
                    self.core.sequence = PointerSequence::Text;
                    self.core.frame_pending = true;
                    Some(PreviewResponse {
                        cursor: CursorUpdate::Set(Cursor::Text),
                        ..PreviewResponse::handled().redraw()
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn inside_text_preview(layout: Layout, point: Vec2) -> bool {
    layout.clip_rect.contains(point) && layout.viewport.content_rect.contains(point)
}
