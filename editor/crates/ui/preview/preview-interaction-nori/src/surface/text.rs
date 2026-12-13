use super::*;
use crate::ocr::{Frame, Selection};

impl Surface {
    fn transition_text(&mut self, changed: bool) -> bool {
        self.frame_pending |= changed;
        if self.selecting_text() {
            self.sequence = PointerSequence::Suppressed;
        }
        changed
    }

    pub fn reset_text(&mut self) {
        let changed = self.text.reset();
        self.transition_text(changed);
    }

    pub fn begin_text_recognition(&mut self) {
        if self.text.begin() {
            self.transition_text(true);
        }
    }

    pub fn finish_text_recognition(
        &mut self,
        frame: Frame,
        outcome: Result<Vec<shrimply_compute_client::ocr::Line>, String>,
    ) {
        self.text.finish(frame, outcome);
        self.transition_text(true);
    }

    pub fn clear_text_selection(&mut self) -> bool {
        let cleared = self.text.clear_selection();
        self.transition_text(cleared)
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
        self.sequence == PointerSequence::Text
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
        if self.selecting_text() {
            let redraw = match event {
                PointerEvent::Samples { input, .. } | PointerEvent::End(input)
                    if text_input(input) =>
                {
                    if matches!(event, PointerEvent::End(_)) {
                        self.sequence = PointerSequence::Idle;
                    }
                    self.text
                        .selection_mut(clock)
                        .is_some_and(|s| s.extend(layout.viewport, input.sample.position))
                }
                PointerEvent::Cancel => {
                    self.sequence = PointerSequence::Idle;
                    self.text.clear_selection();
                    true
                }
                _ => return None,
            };
            return Some(PreviewResponse {
                handled: true,
                redraw,
                ..PreviewResponse::IGNORED
            });
        }
        if self.sequence != PointerSequence::Idle {
            return None;
        }
        let selection = self.text.selection_mut(clock)?;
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
                let pos = input.sample.position;
                if input.tool == PointerTool::Touch
                    && selection.contains_selection(layout.viewport, pos)
                {
                    self.sequence = PointerSequence::Text;
                    return Some(PreviewResponse::handled());
                }
                self.frame_pending |= !extend && selection.clear();
                if inside_text_preview(layout, pos)
                    && selection.begin(layout.viewport, pos, input.click_count, extend)
                {
                    self.sequence = PointerSequence::Text;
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
