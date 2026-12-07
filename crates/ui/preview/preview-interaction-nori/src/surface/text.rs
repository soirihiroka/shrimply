use super::*;
use crate::ocr::{Frame, Selection, Status};

impl Surface {
    pub fn set_ocr_enabled(&mut self, enabled: bool) {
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
        self.sync_text_selection();
        if self.text.poll(clock, server) {
            self.core.frame_pending = true;
            self.suppress_text_press();
        }
    }

    pub fn text_status(&self) -> Status<'_> {
        self.text.status()
    }

    pub fn text_selection_blocked(&self) -> bool {
        self.selection_state
            .upgrade()
            .is_some_and(|state| selection_state::has_selected_items(&state))
    }

    pub(super) fn sync_text_selection(&mut self) {
        if self.text_selection_blocked() {
            self.clear_text_selection();
        }
    }

    pub fn recognized_text(&self, clock: Clock) -> Option<&Selection> {
        if self.text_selection_blocked() {
            return None;
        }
        self.text.selection(clock)
    }

    pub(super) fn text_at(&self, clock: Clock, layout: Layout, point: Vec2) -> bool {
        inside_text_preview(layout, point)
            && self
                .recognized_text(clock)
                .is_some_and(|selection| selection.hit(layout.viewport, point))
    }

    pub fn select_text_context(&mut self, clock: Clock, layout: Layout, point: Vec2) -> bool {
        if self.text_selection_blocked()
            || !inside_text_preview(layout, point)
            || (self.active() && !self.selecting_text())
        {
            return false;
        }
        let selected = self
            .text
            .selection_mut(clock)
            .is_some_and(|selection| selection.context_at(layout.viewport, point));
        if selected {
            self.finish_text_press();
            self.core.frame_pending = true;
        }
        selected
    }

    pub fn selecting_text(&self) -> bool {
        self.core.sequence == PointerSequence::Text
    }

    pub fn finish_text_press(&mut self) -> bool {
        if !self.selecting_text() {
            return false;
        }
        self.core.sequence = PointerSequence::Idle;
        true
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
        let selection = self.text.selection_mut(clock);
        if self.core.sequence == PointerSequence::Text {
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
                    && (input.modifiers == Modifiers::NONE
                        || input.modifiers == Modifiers::SHIFT) =>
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

#[cfg(test)]
mod tests {
    use super::*;
    use shrimply_compute_client::ocr::{Line, Token};
    use std::{cell::Cell, rc::Rc, sync::mpsc, time::Duration};

    #[test]
    fn item_selection_gates_ocr_interaction_without_restarting_recognition() {
        let items = selection_state::new();
        let clip = selection_state::SelectedItem {
            kind: selection_state::SelectedItemKind::Video,
            track_index: 0,
            item_index: 0,
        };
        selection_state::set_selected_items(&items, vec![clip], Some(clip));
        let mut surface = Surface::new(&items);
        let clock = Clock {
            revision: 1,
            position: Time::ZERO,
            moving: false,
        };
        let server = "http://127.0.0.1:1";
        let (capture, captured) = mpsc::channel();
        surface.set_ocr_enabled(true);
        surface.set_text_frame(Some(Frame {
            position: clock.position,
            revision: clock.revision,
            latest_revision: Rc::new(Cell::new(clock.revision)),
            capture: Arc::new(move || {
                capture.send(()).unwrap();
                Err("mock capture".into())
            }),
        }));
        surface.poll_text(clock, server);
        assert!(matches!(surface.text_status(), Status::Recognizing));
        captured.recv_timeout(Duration::from_secs(2)).unwrap();
        surface.text.supply_recognition_for_test(vec![Line {
            row: 0,
            quad: [[0.2, 0.4], [0.8, 0.4], [0.8, 0.6], [0.2, 0.6]],
            tokens: vec![Token {
                text: "preview".into(),
                start: 0.0,
                end: 1.0,
            }],
        }]);
        let bounds = Rect::from_min_size(Vec2::ZERO, Vec2::splat(100.0));
        let viewport = PreviewViewport::new(Vec2::splat(100.0), bounds);
        let layout = Layout {
            fit: viewport,
            bounds,
            viewport,
            clip_rect: bounds,
            surface_rect: bounds,
        };
        let point = Vec2::splat(50.0);
        let input = PointerInput {
            sample: PointerSample {
                position: point,
                ..Default::default()
            },
            click_count: 2,
            ..Default::default()
        };
        assert!(matches!(surface.text_status(), Status::Ready));
        assert!(surface.recognized_text(clock).is_none());
        assert!(
            surface
                .text_pointer(clock, layout, PointerEvent::Hover(input))
                .is_none()
        );
        assert!(
            surface
                .text_pointer(clock, layout, PointerEvent::Begin(input))
                .is_none()
        );
        assert!(!surface.select_text_context(clock, layout, point));
        selection_state::set_selected_items(&items, Vec::new(), None);
        assert!(surface.text_at(clock, layout, point));
        assert!(surface.select_text_context(clock, layout, point));
        assert_eq!(
            surface.recognized_text(clock).unwrap().text().as_deref(),
            Some("preview")
        );
        assert!(
            surface
                .text_pointer(clock, layout, PointerEvent::Begin(input))
                .is_some()
        );
        assert!(surface.selecting_text());
        selection_state::set_selected_items(&items, vec![clip], None);
        assert!(surface.recognized_text(clock).is_none());
        surface.poll_text(clock, server);
        assert!(!surface.selecting_text());
        selection_state::set_selected_items(&items, Vec::new(), None);
        assert!(matches!(surface.text_status(), Status::Ready));
        assert!(surface.text_at(clock, layout, point));
        assert!(!surface.recognized_text(clock).unwrap().has_selection());
        assert!(captured.try_recv().is_err());
    }
}
