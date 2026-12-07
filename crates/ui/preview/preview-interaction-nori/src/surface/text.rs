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
            .is_some_and(|selection| selection.context_at(layout.viewport, point, false));
        if selected {
            self.finish_text_press();
            self.core.frame_pending = true;
        }
        selected
    }

    pub fn poll_touch_text(
        &mut self,
        project: &Project,
        clock: Clock,
        configuration: Configuration,
    ) -> Option<(Vec2, bool)> {
        self.synchronize_history();
        let layout = self.layout(project, configuration);
        let can_select = !self.text_selection_blocked() && self.is_idle();
        let mut selected = false;
        let point = self.touch.poll_long_press_with(|point| {
            selected = can_select
                && self.text.selection_mut(clock).is_some_and(|selection| {
                    selection.grab_handle(layout, point)
                        || inside_text_preview(layout, point)
                            && selection.context_at(layout.viewport, point, true)
                });
            selected
        })?;
        if selected {
            self.core.sequence = PointerSequence::Text;
            self.core.frame_pending = true;
        }
        Some((point, selected))
    }

    pub fn touch_text_bounds(&self, clock: Clock, layout: Layout) -> Option<Rect> {
        self.recognized_text(clock)?.touch_bounds(layout)
    }

    pub fn touch_active(&self) -> bool {
        self.touch.active()
    }

    pub fn touch_waiting_long_press(&self) -> bool {
        self.touch.waiting_long_press()
    }

    pub(super) fn begin_text_handle(
        &mut self,
        clock: Clock,
        layout: Layout,
        input: PointerInput,
    ) -> bool {
        if input.tool != PointerTool::Touch || !self.is_idle() || self.text_selection_blocked() {
            return false;
        }
        let grabbed = self
            .text
            .selection_mut(clock)
            .is_some_and(|selection| selection.grab_handle(layout, input.sample.position));
        if grabbed {
            self.core.sequence = PointerSequence::Text;
        }
        grabbed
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
                    let end = matches!(event, PointerEvent::End(_));
                    if end {
                        self.core.sequence = PointerSequence::Idle;
                    }
                    selection.is_some_and(|selection| {
                        let redraw = selection.extend(layout.viewport, input.sample.position);
                        if end {
                            selection.finish_handle_drag();
                        }
                        redraw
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
                if input.tool == PointerTool::Touch {
                    if selection.has_touch_handles() {
                        self.core.frame_pending |= selection.clear();
                        return None;
                    }
                    if selection.contains_selection(layout.viewport, input.sample.position) {
                        self.core.sequence = PointerSequence::Text;
                        return Some(PreviewResponse::handled());
                    }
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
    use shrimply_components_nori::input::TouchPhase;
    use shrimply_compute_client::ocr::{Line, Token};
    use std::{cell::Cell, rc::Rc, time::Duration};

    #[test]
    fn touch_long_press_and_both_ocr_handles() {
        let mut project = Project::default();
        let items = selection_state::new();
        let mut surface = Surface::new(&items);
        let clock = Clock {
            revision: 1,
            position: Time::ZERO,
            moving: false,
        };
        let configuration = Configuration {
            size: Vec2::new(400.0, 240.0),
            padding: 0,
            guides_visible: false,
            fullscreen: false,
            snap_enabled: false,
            snap_radius: 0.0,
            navigation_enabled: true,
            text_selection_color: Color::<u8>::from(0xffff_ffff_u32),
        };
        surface.set_ocr_enabled(true);
        surface.set_text_frame(Some(Frame {
            position: clock.position,
            revision: clock.revision,
            latest_revision: Rc::new(Cell::new(clock.revision)),
            capture: Arc::new(|| Err("fixture already recognized".into())),
        }));
        surface.text.set_test_lines(vec![Line {
            row: 0,
            quad: [[0.2, 0.4], [0.8, 0.4], [0.8, 0.6], [0.2, 0.6]],
            tokens: "hello world"
                .chars()
                .enumerate()
                .map(|(index, ch)| Token {
                    text: ch.to_string(),
                    start: (index as f32 + 0.1) / 11.0,
                    end: (index as f32 + 0.8) / 11.0,
                })
                .collect(),
        }]);
        surface
            .prepare_overlay(&mut project, None, clock, configuration, 1.0)
            .unwrap();
        let initial = surface.overlay().unwrap().clone();
        let layout = surface.layout(&project, configuration);
        let screen = |x, y| {
            layout
                .viewport
                .canvas_point_to_screen(Vec2::new(x, y) * layout.viewport.canvas_size)
        };
        let word = screen(0.30, 0.50);
        let touch = |surface: &mut Surface, project: &mut Project, id, point, phase| {
            surface
                .touch(
                    project,
                    None,
                    clock,
                    configuration,
                    &[TouchChange { id, point, phase }],
                )
                .unwrap();
        };
        touch(&mut surface, &mut project, 1, word, TouchPhase::Begin);
        assert!(!surface.recognized_text(clock).unwrap().has_selection());
        std::thread::sleep(Duration::from_millis(520));
        assert_eq!(
            surface.poll_touch_text(&Project::default(), clock, configuration),
            Some((word, true))
        );
        assert_eq!(
            surface.recognized_text(clock).unwrap().text().as_deref(),
            Some("hello")
        );
        assert!(surface.frame_pending());
        surface
            .prepare_overlay(&mut project, None, clock, configuration, 1.0)
            .unwrap();
        assert!(*surface.overlay().unwrap() != initial);
        assert!(!surface.frame_pending());
        touch(&mut surface, &mut project, 1, word, TouchPhase::End);
        let bounds = surface.touch_text_bounds(clock, layout).unwrap();
        let right = bounds.max + Vec2::new(4.2, 9.0);
        touch(&mut surface, &mut project, 2, right, TouchPhase::Begin);
        touch(&mut surface, &mut project, 2, right, TouchPhase::End);
        assert_eq!(
            surface.recognized_text(clock).unwrap().text().as_deref(),
            Some("hello")
        );
        let farther = Vec2::new(screen(0.82, 0.6).x + 4.2, right.y);
        touch(&mut surface, &mut project, 3, right, TouchPhase::Begin);
        touch(&mut surface, &mut project, 3, farther, TouchPhase::Move);
        touch(&mut surface, &mut project, 3, farther, TouchPhase::End);
        assert_eq!(
            surface.recognized_text(clock).unwrap().text().as_deref(),
            Some("hello world")
        );
        let left = Vec2::new(bounds.min.x - 4.2, right.y);
        let closer = left + Vec2::new((screen(0.8, 0.6).x - screen(0.2, 0.6).x) * 2.0 / 11.0, 0.0);
        touch(&mut surface, &mut project, 4, left, TouchPhase::Begin);
        touch(&mut surface, &mut project, 4, closer, TouchPhase::Move);
        touch(&mut surface, &mut project, 4, closer, TouchPhase::End);
        assert_eq!(
            surface.recognized_text(clock).unwrap().text().as_deref(),
            Some("llo world")
        );
        let away = screen(0.5, 0.15);
        touch(&mut surface, &mut project, 5, away, TouchPhase::Begin);
        touch(&mut surface, &mut project, 5, away, TouchPhase::End);
        assert!(surface.touch_text_bounds(clock, layout).is_none());
    }
}
