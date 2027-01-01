use super::shortcuts::register;
use super::*;
use crate::app::shortcuts::{self, Chord, Command, Scope};
use crate::editor::Panel;
use nori::input::shortcut::Handler::Sync;
use nori::input::{
    Cursor, Event as InputEvent, Key, KeyState, KeyboardEvent, PointerButton, PointerEvent,
    PointerInput, ScrollUnit, SliderMove, TouchChange, TouchPhase as Phase, TransformGesture,
    scroll::ScrollEvent,
};
use nori::split::{Axis, Split};
use nori_ui::{ControlEvent, Dispatch, ScrollAxes};
use winit::{
    event::{MouseButton, MouseScrollDelta, TouchPhase},
    window::CursorIcon,
};

const SCROLL_LINE: f32 = 32.0;

// Keep a key's pitch stable across keyboard layouts and modifier changes.
pub(super) fn piano_pitch(physical: PhysicalKey) -> Option<u8> {
    use winit::keyboard::KeyCode::*;
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    [
        KeyZ, KeyS, KeyX, KeyD, KeyC, KeyV, KeyG, KeyB, KeyH, KeyN, KeyJ, KeyM, KeyQ, Digit2, KeyW,
        Digit3, KeyE, KeyR, Digit5, KeyT, Digit6, KeyY, Digit7, KeyU, KeyI, Digit9, KeyO, Digit0,
        KeyP,
    ]
    .iter()
    .position(|key| *key == code)
    .map(|index| 48 + index as u8)
}

impl Dialog {
    fn sidebar_action(&self, action: Action) -> bool {
        match action {
            Action::SettingsSearchResult(_) => true,
            Action::Choice(i) => self.panel.as_ref().is_some_and(|p| {
                i < p.pages.len() || p.history_refs().iter().any(|item| {
                    matches!(item, settings::model::HistoryRef::Link { choice, .. } if *choice == i)
                })
            }),
            _ => false,
        }
    }

    fn scroll_target(
        &mut self,
        sidebar: bool,
        action: Option<Action>,
    ) -> &mut nori_ui::VirtualList {
        if sidebar {
            &mut self.search_scroll
        } else if let Some(Action::Choice(i)) = action
            && let Some(graph) = self.panel.as_mut().and_then(settings::Panel::history_graph)
            && graph
                .rows
                .iter()
                .any(|row| row.choice == i || row.toggle == Some(i))
        {
            &mut graph.scroll
        } else {
            &mut self.scroll
        }
    }

    fn reveal_focus(&mut self, next: Option<Action>) {
        let Some(target) = self
            .focus_order
            .iter()
            .find(|target| Some(target.action) == next)
        else {
            return;
        };
        let Some(range) = target.range.clone() else {
            return;
        };
        self.scroll_target(self.sidebar_action(target.action), next)
            .reveal(range);
    }
}

impl App {
    fn stop_auto_scroll(&mut self, position: Option<Vec2>) {
        self.ui.gesture = Gesture::None;
        if let Some(position) = position {
            self.motion(position);
        }
    }

    pub(super) fn capture_relative_drag(&mut self, point: Vec2) {
        #[cfg(target_arch = "wasm32")]
        if self.ui.pointer_lock_granted == Some(false) {
            return;
        }
        if self.ui.touch_pointer.is_some()
            || self.ui.presenter.is_some()
            || self.ui.gesture.pointer_lock().is_some()
        {
            return;
        }
        if matches!(&self.ui.gesture, Gesture::Scrub { scrub, .. } if scrub.capture_pointer()) {
            let acquired = self.window_host().lock_pointer(point);
            if let Gesture::Scrub { lock, .. } = &mut self.ui.gesture {
                *lock = acquired;
            }
            return;
        }
        if !matches!(
            self.ui.gesture,
            Gesture::Timeline {
                button: PointerButton::Middle,
                ..
            }
        ) {
            return;
        }
        let Some(tracks) = self.layout().and_then(|layout| layout.tracks) else {
            return;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        if !editor.timeline.capture_requested() {
            return;
        }
        let Some(acquired) = self
            .ui
            .window
            .as_ref()
            .and_then(|window| window.lock_pointer(point))
        else {
            return;
        };
        static HAND: std::sync::LazyLock<ika::gpu::canvas::Bitmap> =
            std::sync::LazyLock::new(|| {
                let image = ika::image::decode_png(
                    include_bytes!("../../assets/gdk/grabbing_cursor.png"),
                    32 * 32,
                )
                .expect("GDK grabbing cursor");
                ika::gpu::canvas::Bitmap::new(image.size(), image.rgba8().expect("cursor pixels"))
                    .expect("cursor bitmap")
            });
        let size = self
            .window_preferences
            .as_ref()
            .map_or(24., |p| p.cursor_size);
        let hand = shrimply_nori_components::cursor::SoftwareCursor::new(
            HAND.clone(),
            (Vec2::new(15., 14.) * (size / 32.)).round(),
            Vec2::splat(size),
        );
        editor
            .timeline
            .begin_relative_pointer(point - tracks.min, hand);
        if let Gesture::Timeline { lock, .. } = &mut self.ui.gesture {
            *lock = Some(acquired);
        }
    }

    pub(super) fn relative_motion(&mut self, delta: Vec2) {
        if self.ui.gesture.is_scrub() {
            self.scrub_property(delta);
        } else if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.relative_motion(delta);
        }
    }

    pub(super) fn release_timeline_pointer(&mut self) {
        let lock = match &mut self.ui.gesture {
            Gesture::Timeline { lock, .. } => lock.take(),
            _ => return,
        };
        if let Some(mut lock) = lock
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(point) = editor.timeline.end_relative_pointer()
            && let Some(tracks) = self.layout().and_then(|l| l.tracks)
        {
            let position = tracks.min + point;
            lock.restore_at(position);
            self.ui.pointer.position = Some(position);
        }
    }

    pub(super) fn motion(&mut self, position: Vec2) {
        let previous = self.ui.pointer.position.replace(position);
        self.ui
            .controls
            .motion(position, self.ui.touch_pointer.is_some());
        let pressed = self.ui.pointer.pressed;
        if self.drag_inspector(position, false) {
            return;
        }
        if let Some(list) = self.scroll_target(None) {
            if pressed {
                list.drag(position);
                return;
            }
            // A modal may have received the release while this pane was covered.
            list.end_drag();
        }
        if let Some(scroll) = self.ui.gesture.auto_scroll_mut() {
            scroll.motion(position);
            self.set_cursor(CursorIcon::AllScroll);
            return;
        }
        if self.popup_active() {
            if self.ui.controls.captured() == Some(Action::PaintSize) {
                self.drag_paint_size(position);
                return;
            }
            if previous != Some(position)
                && let Some(popup) = &mut self.ui.dropdown
            {
                popup
                    .state
                    .pointer_moved(match self.ui.controls.hit(position) {
                        Some(Action::DropdownOption(index)) => Some(index),
                        _ => None,
                    });
            }
            let cursor = if self.text_motion(position) {
                CursorIcon::Text
            } else {
                CursorIcon::Default
            };
            self.set_cursor(cursor);
            return;
        }
        let layout = self.layout();
        if self.ui.gesture.preview_button().is_none()
            && self.ui.dialog.is_none()
            && let Some(layout) = &layout
            && previous.is_some_and(|p| layout.preview.contains(p))
            && !layout.preview.contains(position)
        {
            self.leave_preview();
        }
        if self.ui.gesture.is_none()
            && self.ui.controls.captured().is_none()
            && self.graph_motion(position)
        {
            return;
        }
        if self.drag_picker(position) {
            return;
        }
        if self.drag_eq_band(position) || self.drag_color_grading(position) {
            return;
        }
        if self.scrub_property(position) {
            return;
        }
        if let Screen::Editor(editor) = &mut self.screen
            && editor.fullscreen
        {
            editor.reveal_controls();
        }
        if matches!(self.ui.gesture, Gesture::Seek(_)) {
            self.seek_at(position);
            return;
        }
        if self.is_revision() {
            return;
        }
        if self.ui.gesture.is_none() && self.text_motion(position) {
            self.set_text_cursor(true);
            return;
        }
        let on_divider =
            self.ui.controls.captured().is_none() && self.on_divider(layout.as_ref(), position);
        let code = (!on_divider)
            .then(|| {
                self.ui
                    .controls
                    .captured()
                    .or_else(|| self.ui.controls.hit(position))
            })
            .flatten();
        if let Some(Action::Code(id)) = previous.and_then(|p| self.ui.controls.hit(p))
            && code != Some(Action::Code(id))
        {
            self.leave_code(id);
        }
        if self.ui.gesture.is_none()
            && let Some(Action::Code(id)) = code
        {
            self.code_pointer(id, position, Phase::Move);
            let text = self.code_text_cursor(id, position);
            self.set_text_cursor(text);
            return;
        }
        let mut cursor = if self.ui.controls.hit(position).is_none() {
            self.window_host()
                .resize_cursor(position)
                .unwrap_or(CursorIcon::Default)
        } else {
            CursorIcon::Default
        };
        if self.ui.dialog.is_some() {
            self.set_cursor(cursor);
            return;
        }
        if let (Some(layout), Gesture::Divider(drag)) = (layout.as_ref(), &mut self.ui.gesture) {
            if let Some(split) = layout
                .handle(drag.panel)
                .filter(|s| s.axis == drag.split.axis)
            {
                let leading = drag.split.position(split.bounds(), position);
                drag.extent = Some(layout.position(drag.panel, split, leading));
            }
            return;
        }
        let modifiers = self.ui.modifiers;
        let preview_capture = self.ui.gesture.preview_button();
        let timeline_capture = self.ui.gesture.timeline_button();
        let motion = |point, capture| {
            let input = PointerInput::new(point, modifiers);
            match capture {
                Some(button) => PointerInput { button, ..input }.event(Phase::Move),
                None => PointerEvent::Hover(input),
            }
        };
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            if editor.inspector_state.grading_wb_pick.is_some()
                && layout.preview_contains(position)
                && preview_capture.is_none()
                && timeline_capture.is_none()
            {
                self.set_cursor(CursorIcon::Crosshair);
                return;
            }
            if editor.scope.tree.picking
                && layout.preview_contains(position)
                && preview_capture.is_none()
                && timeline_capture.is_none()
            {
                if let Err(error) = editor.pick_element(layout.preview, position, false) {
                    self.ui.toasts.push(error);
                }
                self.set_cursor(CursorIcon::Crosshair);
                return;
            }
            if let Some(tracks) = layout.tracks {
                if tracks.contains(position) || timeline_capture.is_some() {
                    let point = position - tracks.min;
                    editor
                        .timeline
                        .pointer_event(motion(point, timeline_capture));
                    cursor = nori_winit::cursor_icon(editor.timeline.cursor_at(point), cursor);
                } else if editor.timeline.pointer_state().position.is_some() {
                    editor.timeline.pointer_event(PointerEvent::Leave);
                }
            }
            if layout.preview_contains(position) || preview_capture.is_some() {
                let event = motion(position - layout.preview.min, preview_capture);
                if let Err(error) = editor.preview_event(layout.preview.size(), event) {
                    self.ui.toasts.push(error);
                }
                cursor = self.preview_cursor(cursor);
            }
            if let Some((_, split)) = self.divider_at(layout, position) {
                cursor = match split.axis {
                    Axis::Horizontal => CursorIcon::EwResize,
                    Axis::Vertical => CursorIcon::NsResize,
                };
            }
        }
        self.set_cursor(cursor);
    }

    fn divider_at<'a>(&self, layout: &'a Layout, position: Vec2) -> Option<(Panel, &'a Split)> {
        layout.handle_at(
            position,
            self.appearance().style == Style::LiquidGlass,
            self.ui.touch_pointer.is_some(),
        )
    }

    fn on_divider(&self, layout: Option<&Layout>, position: Vec2) -> bool {
        self.ui.dialog.is_none() && layout.is_some_and(|l| self.divider_at(l, position).is_some())
    }

    pub(super) fn code_text_cursor(&mut self, id: CodeId, position: Vec2) -> bool {
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        editor
            .field_mut(id)
            .is_some_and(|d| d.widget.text_cursor(position))
    }

    pub(super) fn text_cursor_at(&mut self, position: Vec2) -> bool {
        if self.text_hit(position).is_some() {
            return true;
        }
        let captured = self.ui.controls.captured();
        let Some(Action::Code(id)) = captured.or_else(|| self.ui.controls.hit(position)) else {
            return false;
        };
        if captured.is_none() && self.on_divider(self.layout().as_ref(), position) {
            return false;
        }
        self.code_text_cursor(id, position)
    }

    pub(super) fn set_text_cursor(&mut self, text_cursor: bool) {
        self.set_cursor(if text_cursor {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        });
    }

    fn leave_code(&mut self, id: CodeId) {
        if let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
            && draft.widget.editor.pointer_event(PointerEvent::Leave)
        {
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn leave(&mut self) {
        self.leave_drag();
        self.leave_graph();
        if let Some(Action::Code(id)) = self
            .ui
            .pointer
            .position
            .and_then(|p| self.ui.controls.hit(p))
        {
            self.leave_code(id);
        }
        self.ui.pointer.position = None;
        if self.ui.presenter.is_some() {
            return;
        }
        if self.ui.gesture.timeline_button().is_none()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.timeline.pointer_event(PointerEvent::Leave);
        }
        if self.ui.gesture.preview_button().is_none() {
            self.leave_preview();
        }
    }

    fn sync_preview_cursor(&mut self) {
        let cursor = self.preview_cursor(CursorIcon::Default);
        self.set_cursor(cursor);
    }

    fn preview_cursor(&mut self, fallback: CursorIcon) -> CursorIcon {
        let Screen::Editor(editor) = &self.screen else {
            return fallback;
        };
        let preview_cursor = editor.surface.cursor();
        let hidden = preview_cursor == Cursor::Hidden;
        if self.ui.cursor_hidden != hidden {
            self.ui.cursor_hidden = hidden;
            self.window().set_cursor_visible(!hidden);
        }
        nori_winit::cursor_icon(preview_cursor, fallback)
    }

    fn leave_preview(&mut self) {
        self.set_cursor(CursorIcon::Default);
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Some(layout) = self.layout()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.scope.tree.hover = None;
            let _ = editor.preview_event(layout.preview.size(), PointerEvent::Leave);
        }
    }

    fn touch_sheet(&mut self) -> Option<(&mut nori_ui::modal::SheetSwipe, nori_ui::canvas::Rect)> {
        if let Some(popup) = &mut self.ui.dropdown {
            let state = &mut popup.state;
            return (state.bottom_sheet && popup.closed.is_none())
                .then_some((&mut state.swipe, state.bounds?));
        }
        let dialog = self.ui.dialog.as_mut()?;
        dialog.sheet_swipe.as_mut().zip(dialog.modal_bounds)
    }

    pub(super) fn cancel_touch_scroll(&mut self) {
        if self.ui.touch_scroll.owner().is_some() {
            self.end_pull(true, 0.0);
        }
        if self.ui.touch_scroll.animating() {
            self.end_scroll_momentum();
        }
        if let Some((swipe, _)) = self.touch_sheet() {
            swipe.end(true, 0.);
        }
        if self.ui.touch_scroll.take_pressed() {
            self.ui.pointer.pressed = false;
            self.ui.cancel_controls();
            if self.ui.touch_pointer.is_none() {
                self.ui.pointer.position = None;
            }
        }
        self.ui.touch_scroll = Default::default();
    }

    pub(super) fn cancel_input(&mut self) {
        self.release_timeline_pointer();
        self.cancel_graph();
        if let Some(Action::Code(id)) = self.ui.controls.captured() {
            self.code_pointer(id, Vec2::ZERO, Phase::Cancel);
        }
        self.finish_scrub(false);
        self.finish_eq_band(false);
        self.finish_color_grading(false);
        self.clear_wb_pick();
        self.ime(winit::event::Ime::Disabled);
        self.cancel_drag();
        self.ui.cancel_controls();
        self.interrupt_scroll(true);
        self.ui.last_press = Default::default();
        self.ui.entry_press = Default::default();
        self.ui.touch_pointer = None;
        self.ui.touch_code = None;
        self.cancel_text_touch();
        self.text_release();
        self.ui.pointer.pressed = false;
        self.ui.pointer.position = None;
        if let Some(list) = self.scroll_target(None) {
            list.end_drag();
        }
        if let Gesture::Seek(mut seek) = std::mem::take(&mut self.ui.gesture) {
            seek.flush();
        }
        if self.ui.presenter.is_some() {
            return;
        }
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.pointer_event(PointerEvent::Cancel);
            editor.cancel_preview();
        }
    }

    pub(super) fn mouse(
        &mut self,
        event_loop: &ActiveEventLoop,
        button: MouseButton,
        press: bool,
        native: bool,
    ) {
        if !self.ui.drag.is_idle() && (press || button != MouseButton::Left) {
            return;
        }
        if press && self.ui.exiting_dialog.is_some() {
            return;
        }
        if press {
            if matches!(self.ui.gesture, Gesture::StepRepeat(_, _, Some(_))) {
                self.end_transport();
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.ui.pointer_lock_granted = None;
            }
            self.interrupt_scroll(true);
        }
        if !press && button == MouseButton::Middle {
            self.release_timeline_pointer();
        }
        let primary = button == MouseButton::Left;
        if primary {
            self.ui.pointer.pressed = press;
            if press && self.ui.presenter.is_none() {
                self.pane_focus = None;
            }
        }
        if primary && !press {
            match &self.ui.gesture {
                Gesture::Seek(_) | Gesture::StepRepeat(..) => {
                    self.end_transport();
                    self.ui.cancel_controls();
                    return;
                }
                Gesture::Divider(_) => {
                    let Gesture::Divider(divider) = std::mem::take(&mut self.ui.gesture) else {
                        unreachable!()
                    };
                    if let Screen::Editor(editor) = &mut self.screen {
                        let res = divider.commit(editor);
                        self.report_err(res);
                    }
                    return;
                }
                _ => {}
            }
            if self.text_release() {
                return;
            }
        }
        let Some(position) = self.ui.pointer.position else {
            if !press {
                self.cancel_input();
            }
            return;
        };
        if primary
            && !press
            && (self.finish_eq_band(true)
                || self.finish_color_grading(true)
                || self.finish_scrub(true)
                || self.drag_inspector(position, true))
        {
            return;
        }
        if button == MouseButton::Middle
            && !press
            && let Some(scroll) = self.ui.gesture.auto_scroll()
        {
            if scroll.stop_on_release() {
                self.stop_auto_scroll(Some(position));
            }
            return;
        }
        if press && self.ui.gesture.auto_scroll().is_some() {
            self.stop_auto_scroll(Some(position));
            return;
        }
        let control_event = if press {
            ControlEvent::Press(position)
        } else {
            ControlEvent::Release(position)
        };
        if press
            && self.on_text_toolbar(position)
            && !matches!(self.ui.controls.hit(position), Some(Action::TextToolbar(_)))
        {
            return;
        }
        // The floating close button takes precedence over timeline and pane gestures.
        if primary
            && self.ui.toasts.current().is_some()
            && (if press {
                self.ui.controls.hit(position)
            } else {
                self.ui.controls.captured()
            }) == Some(Action::DismissToast)
        {
            if let Dispatch::Activate(action) = self.ui.controls.dispatch(control_event) {
                self.activate(action, event_loop);
            }
            return;
        }
        // AOSP View.handleScrollBarDragging: only real mouse primary presses drag visible scrollbars.
        if primary
            && (!press || native)
            && self
                .scroll_target(press.then_some(position))
                .is_some_and(|list| {
                    if press {
                        list.hit(position) && list.begin_drag(position)
                    } else {
                        list.end_drag()
                    }
                })
        {
            return;
        }
        if press
            && self.ui.no_overlay()
            && let Screen::Editor(editor) = &mut self.screen
            && editor.focus_inspector_at(position)
        {
            self.pane_focus = Some(Pane::Inspector);
        }
        if button == MouseButton::Right
            && press
            && self.ui.controls.hit(position) == Some(Action::Paint(PaintAction::Size))
        {
            self.step_paint_size(-1);
            return;
        }
        let source = if native {
            Some(nori_winit::DragSource::Mouse)
        } else {
            self.ui.touch_pointer.map(nori_winit::DragSource::Touch)
        };
        // Treat the modal backdrop like a window drag region underneath interactive children.
        if press
            && self.ui.dropdown.is_none()
            && self.ui.controls.hit(position).is_none()
            && (self.ui.controls.window_handle_at(position)
                || self.ui.dialog.as_ref().is_some_and(|dialog| {
                    self.appearance().style.sheet_style().drag_backdrop
                        && dialog
                            .modal_bounds
                            .is_some_and(|surface| !surface.contains(position))
                }))
        {
            let config = self.click_settings();
            let host = self.window_host();
            match button {
                MouseButton::Left => {
                    if !source.is_some_and(|s| host.resize_from_edge(position, s)) {
                        host.title_press(position, source, config);
                    }
                }
                MouseButton::Right => host.title_action(position, config.right),
                MouseButton::Middle => host.title_action(position, config.middle),
                _ => {}
            }
            return;
        }
        if nori_winit::pointer_button(button)
            .is_some_and(|button| self.graph_mouse(position, button, press))
        {
            return;
        }
        if button == MouseButton::Middle && press {
            let result = self
                .ui
                .controls
                .dispatch(ControlEvent::MiddlePress(position))
                .or_else(|| self.canvas_press(position, button, true, 1));
            if let Some(scroll) = result.auto_scroll(position, || self.scroll_axes(position)) {
                self.ui.gesture = Gesture::AutoScroll(scroll);
                self.set_cursor(CursorIcon::AllScroll);
            }
            return;
        }
        let on_toolbar = self.on_text_toolbar(position);
        if press && !on_toolbar {
            self.dismiss_text_overlays();
        }
        if let Some(popup) = self.ui.active_dropdown() {
            if press
                && !on_toolbar
                && !popup
                    .state
                    .bounds
                    .is_some_and(|bounds| bounds.contains(position))
            {
                self.close_dropdown();
            } else if primary && popup.anchor.owner() == Some(Action::Paint(PaintAction::Size)) {
                self.ui.controls.dispatch(control_event);
                if press {
                    self.drag_paint_size(position);
                }
            } else if press
                && (button == MouseButton::Right
                    || (cfg!(target_os = "macos") && primary && native && self.ui.modifiers.ctrl))
                && let Some(Action::DropdownOption(index)) = self.ui.controls.hit(position)
                && let Some(choice) = popup.choices.get(index)
                && let super::Command::PropertyValue(_, Some(val)) = &choice.action
                && let Some(id_str) = val.strip_prefix("__preset__:")
                && let Ok(id) = uuid::Uuid::parse_str(id_str)
            {
                let name = choice
                    .label
                    .strip_prefix("Preset: ")
                    .unwrap_or(&choice.label)
                    .to_owned();
                let owner = popup
                    .anchor
                    .owner()
                    .unwrap_or(Action::DropdownOption(index));
                let choices = self.preset_action_choices(id, name);
                self.close_dropdown();
                self.context_menu(owner, position, choices, false);
                return;
            } else if !on_toolbar && primary && press && self.text_press(position) {
                return;
            } else if primary
                && let Dispatch::Activate(
                    action @ (Action::DropdownOption(_)
                    | Action::ClearSearch
                    | Action::TextToolbar(_)),
                ) = self.ui.controls.dispatch(control_event)
            {
                self.activate(action, event_loop);
            }
            return;
        }
        let layout = (press && self.ui.dialog.is_none())
            .then(|| self.layout())
            .flatten();
        let on_divider = self.on_divider(layout.as_ref(), position);
        if press
            && !on_divider
            && (button == MouseButton::Right
                || (cfg!(target_os = "macos") && primary && native && self.ui.modifiers.ctrl))
        {
            match self.ui.controls.hit(position) {
                Some(Action::Code(id)) => {
                    self.finish_edit(true);
                    self.code_context_menu(id, Some(position), false);
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                Some(Action::Choice(i)) if self.history_context_menu(i, position) => return,
                _ => {}
            }
        }
        if primary
            && !on_divider
            && let Some(Action::Code(id)) = (if press {
                self.ui.controls.hit(position)
            } else {
                self.ui.controls.captured()
            })
        {
            if press {
                self.finish_edit(true);
            }
            self.ui.controls.dispatch(control_event);
            self.ui.controls.focus(Some(Action::Code(id)));
            self.pane_focus = Some(Pane::Inspector);
            self.code_pointer(id, position, if press { Phase::Begin } else { Phase::End });
            return;
        }
        if primary
            && press
            && let Some(source) = source
            && self.ui.controls.hit(position).is_none()
            && self.window_host().resize_from_edge(position, source)
        {
            return;
        }
        if press
            && button == MouseButton::Right
            && let Some(action) = self.text_hit(position)
        {
            self.focus_text_action(action);
            if let Some(caps) = self.text_field().map(TextField::toolbar_capabilities) {
                let choices = Self::text_context_choices(TextTarget::Field(action), caps);
                if !choices.is_empty() {
                    self.context_menu(action, position, choices, false);
                    return;
                }
            }
        }
        if press
            && (button == MouseButton::Right
                || (cfg!(target_os = "macos") && primary && native && self.ui.modifiers.ctrl))
            && self.ui.dialog.is_none()
            && let Some(hit) = self.ui.controls.hit(position)
        {
            match hit {
                Action::MediaFile(index) => {
                    match self.media_file_choices(index) {
                        Ok(choices) => self.context_menu(hit, position, choices, false),
                        Err(error) => self.report_err(Err(error)),
                    }
                    return;
                }
                Action::ExpandSection(section_index) => {
                    let choices = self.section_context_choices(section_index);
                    if !choices.is_empty() {
                        self.context_menu(hit, position, choices, false);
                        return;
                    }
                }
                Action::Property(index, _) => {
                    let choices = self.property_context_choices(index);
                    if !choices.is_empty() {
                        self.context_menu(hit, position, choices, false);
                        return;
                    }
                }
                _ => {}
            }
        }
        if let Some(layout) = layout {
            if !on_toolbar
                && self
                    .text_hit(position)
                    .is_none_or(|hit| Some(hit) != self.ui.controls.focused())
            {
                self.finish_edit(true);
            }
            if primary && let Some((panel, split)) = self.divider_at(&layout, position) {
                self.ui.gesture = Gesture::Divider(Divider {
                    panel,
                    split: split.begin_drag(position),
                    extent: None,
                });
                return;
            }
            if let Some(split) = &layout.inspector {
                if split.dismiss_at(position) {
                    self.activate(Action::Inspector, event_loop);
                    return;
                }
                if button == MouseButton::Right
                    && split.split.leading.contains(position)
                    && matches!(&self.screen,Screen::Editor(editor) if editor.document.media_bin().is_some())
                {
                    self.activate(Action::BinMenu, event_loop);
                    return;
                }
            }
            if button == MouseButton::Right
                && !layout.preview_covered()
                && (layout.preview.contains(position)
                    || layout.rail.is_some_and(|rail| rail.contains(position)))
                && let Screen::Editor(editor) = &self.screen
            {
                use shrimply_preview_render::playback::toolbar;
                #[cfg(not(target_arch = "wasm32"))]
                let can_capture = editor.frame.is_some() && self.can_capture();
                #[cfg(target_arch = "wasm32")]
                let can_capture = self.can_capture();
                let mut state = nori_ui::DropdownState::default();
                let mut choices = Vec::new();
                if (editor.preview_selection().is_some()
                    || editor.preview_text_at(layout.preview, position))
                    && let Some(caps) = editor.ocr_text_entry().map(TextField::toolbar_capabilities)
                {
                    choices.extend(Self::text_context_choices(TextTarget::PreviewOcr, caps));
                    if !choices.is_empty() {
                        state.section_before(choices.len());
                    }
                }
                let base = choices.len();
                choices.extend(
                    toolbar::context_menu(&editor.session.app_settings)
                        .into_iter()
                        .enumerate()
                        .map(|(index, item)| {
                            if item.checked.is_some() {
                                state.checkable(base + index);
                            }
                            Choice::new(item.label, super::Command::Preview(item.action))
                                .selected(item.checked.unwrap_or(false))
                                .enabled(item.checked.is_some() || can_capture)
                                .selector(item.action.id())
                        }),
                );
                self.command_menu(MenuAnchor::Context(position, None), choices, state);
                return;
            }
            if primary
                && layout.preview_contains(position)
                && let Screen::Editor(editor) = &mut self.screen
                && editor.scope.tree.picking
            {
                if let Err(error) = editor.pick_element(layout.preview, position, true) {
                    self.ui.toasts.push(error);
                }
                return;
            }
        }
        if primary {
            let mut skip_controls = false;
            if press {
                let hit = self.ui.controls.hit(position);
                if let Some(Action::MediaFile(index)) = hit
                    && let Screen::Editor(editor) = &self.screen
                    && let Some(id) = editor
                        .document
                        .media_bin()
                        .and_then(|(_, files)| files.get(index))
                        .and_then(|file| file.target_id)
                    && self
                        .click_settings()
                        .click_count(&mut self.ui.last_press, position, 2)
                        == 2
                {
                    let result = self.command(super::Command::OpenSequence(id), None, event_loop);
                    self.report_err(result);
                    return;
                }
                if matches!(hit, Some(Action::Tool(_))) {
                    self.pane_focus = Some(Pane::Timeline);
                }
                if !on_toolbar
                    && let Some(index) = self.ui.editing_number()
                    && hit != Some(Action::Choice(index))
                {
                    self.finish_number_edit(0);
                }
                if let Some(action @ Action::Choice(_)) = hit {
                    self.begin_number_edit(action, true);
                }
                if !on_toolbar && self.text_press(position) {
                    return;
                }
                skip_controls = !on_toolbar && hit == Some(Action::PreviewText);
            } else {
                self.drag_picker(position);
            }
            if !skip_controls {
                match self.ui.controls.dispatch(control_event) {
                    Dispatch::Activate(action) => {
                        self.activate(action, event_loop);
                        return;
                    }
                    Dispatch::Handled => {
                        if press && self.drag_picker(position) {
                            return;
                        }
                        if press {
                            if let Some(action) = self.ui.controls.captured()
                                && self.arm_drag(action, position)
                            {
                                return;
                            }
                            match self.ui.controls.captured() {
                                Some(Action::ColorGrading(index, inner)) => {
                                    self.begin_color_grading_drag(index, inner, position);
                                }
                                Some(Action::EqBand(index, band)) => {
                                    let clicks = self.click_settings().click_count(
                                        &mut self.ui.last_press,
                                        position,
                                        2,
                                    );
                                    if clicks >= 2 {
                                        self.reset_eq_band(index, band);
                                    } else {
                                        self.begin_eq_drag(index, band, position);
                                    }
                                }
                                Some(Action::EqPlot(index)) => {
                                    let nearest = (0..5)
                                        .filter_map(|band| {
                                            let b = self
                                                .ui
                                                .controls
                                                .targets()
                                                .iter()
                                                .find(|t| t.action == Action::EqBand(index, band))?
                                                .bounds;
                                            let dist = b.center().distance(position);
                                            (dist <= 28.0).then_some((dist, band))
                                        })
                                        .min_by(|a, b| a.0.total_cmp(&b.0))
                                        .map(|(_, band)| band);
                                    if let Some(band) = nearest {
                                        self.begin_eq_drag(index, band, position);
                                    }
                                }
                                Some(action @ (Action::Property(..) | Action::CurvePoint(_)))
                                    if let Screen::Editor(editor) = &mut self.screen =>
                                {
                                    if let Some(scrub) = property::Scrub::begin(
                                        editor,
                                        self.inspector_tab,
                                        action,
                                        position,
                                    ) {
                                        self.ui.gesture = Gesture::Scrub {
                                            scrub: Box::new(scrub),
                                            lock: None,
                                        };
                                    }
                                }
                                Some(action @ (Action::Previous(_) | Action::Next(_))) => {
                                    self.activate(action, event_loop);
                                }
                                Some(Action::Seek(player)) => {
                                    self.ui.controls.focus(Some(Action::Seek(player)));
                                    if app_settings::snapshot(&self.app_settings)
                                        .timeline_scrub_stops_playback
                                        && let Some(transport) = self.transport(player)
                                    {
                                        playback_state::set_playing(transport.state, false);
                                    }
                                    if let Some(seek) = self
                                        .transport(player)
                                        .map(|transport| transport.begin_seek(player))
                                    {
                                        self.ui.gesture = Gesture::Seek(seek);
                                    }
                                    self.seek_at(position);
                                }
                                _ => {}
                            }
                        }
                        return;
                    }
                    Dispatch::Ignored if press && on_toolbar => return,
                    Dispatch::Ignored => {}
                }
            }
        }
        if self.ui.dialog.is_some() || self.ui.presenter.is_some() {
            return;
        }
        let clicks = if primary && press {
            u32::from(
                self.click_settings()
                    .click_count(&mut self.ui.last_press, position, 3),
            )
        } else {
            1
        };
        self.canvas_press(position, button, press, clicks);
    }

    fn canvas_press(
        &mut self,
        position: Vec2,
        button: MouseButton,
        press: bool,
        clicks: u32,
    ) -> Dispatch<Action> {
        if self.ui.dialog.is_some() || self.popup_active() {
            return Dispatch::Ignored;
        }
        let Some(button) = nori_winit::pointer_button(button) else {
            return Dispatch::Ignored;
        };
        let Some(layout) = self.layout() else {
            return Dispatch::Ignored;
        };
        let modifiers = self.ui.modifiers;
        let input = |bounds: Rect| PointerInput {
            button,
            click_count: clicks,
            ..PointerInput::new(position - bounds.min, modifiers)
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return Dispatch::Ignored;
        };
        if let Some(captured) = self.ui.gesture.preview_button() {
            if !press && captured == button {
                self.ui.gesture = Gesture::None;
                if let Err(error) = editor.preview_event(
                    layout.preview.size(),
                    PointerEvent::End(input(layout.preview)),
                ) {
                    self.ui.toasts.push(error);
                }
                if layout.preview.contains(position) {
                    self.sync_preview_cursor();
                } else {
                    self.leave_preview();
                }
            }
            return Dispatch::Handled;
        }
        if let Some(captured) = self.ui.gesture.timeline_button() {
            if !press && button == captured {
                self.ui.gesture = Gesture::None;
                let Some(tracks) = layout.tracks else {
                    editor.timeline.pointer_event(PointerEvent::Cancel);
                    return Dispatch::Handled;
                };
                editor
                    .timeline
                    .pointer_event(PointerEvent::End(input(tracks)));
            }
            return Dispatch::Handled;
        }
        if let Some(tracks) = layout.track_panel_at(position) {
            let input = input(tracks);
            if press {
                if button == PointerButton::Middle
                    && !editor.timeline.can_pan_at(input.sample.position)
                {
                    return Dispatch::Handled;
                }
                editor.surface.clear_text_selection();
                self.pane_focus = Some(Pane::Timeline);
                if button != PointerButton::Secondary {
                    self.ui.gesture = Gesture::Timeline { button, lock: None };
                }
                editor.timeline.pointer_event(PointerEvent::Begin(input));
            }
        } else if button != PointerButton::Secondary && press && layout.preview_contains(position) {
            self.pane_focus = Some(Pane::Preview);
            if button == PointerButton::Primary
                && self.sample_preview_white_balance(layout.preview, position)
            {
                return Dispatch::Handled;
            }
            if button == PointerButton::Primary
                && clicks == 2
                && self.begin_preview_text_edit(layout.preview, position, false)
            {
                return Dispatch::Handled;
            }
            let Screen::Editor(editor) = &mut self.screen else {
                return Dispatch::Ignored;
            };
            match editor.preview_event(
                layout.preview.size(),
                PointerEvent::Begin(input(layout.preview)),
            ) {
                Ok(result) if result.response.handled => {
                    self.ui.gesture = Gesture::Preview(button);
                    self.sync_preview_cursor();
                }
                Ok(_) => return Dispatch::Ignored,
                Err(error) => self.ui.toasts.push(error),
            }
        } else {
            return Dispatch::Ignored;
        }
        Dispatch::Handled
    }

    pub(super) fn scroll_axes(&mut self, position: Vec2) -> Option<ScrollAxes> {
        if self
            .text_hit(position)
            .and_then(|a| self.text_field_for(Some(a)))
            .is_some_and(TextField::can_scroll)
        {
            return Some(ScrollAxes::Vertical);
        }
        if let Some(Action::Code(id)) = self.ui.controls.hit(position) {
            return self.code_field(id)?.axes;
        }
        self.scroll_target(Some(position))
            .map(|_| ScrollAxes::Vertical)
    }

    pub(super) fn advance_scroll(&mut self) -> bool {
        #[cfg(windows)]
        if let Some(pad) = &mut self.ui.precision_touchpad
            && pad.active()
        {
            if self.ui.file_picker.is_some() || self.ui.occluded {
                self.interrupt_scroll(true);
                return false;
            }
            let event = pad.poll();
            return self.touchpad_event(event);
        }
        let now = Instant::now();
        if let Some(origin) = self.ui.touch_scroll.poll_press(now) {
            self.ui.pointer.position = Some(origin);
            self.ui.pointer.pressed = true;
            self.ui.controls.motion(origin, true);
            self.ui.controls.dispatch(ControlEvent::Press(origin));
            return true;
        }
        if let Some((origin, delta)) = self.ui.touch_scroll.advance(now) {
            if self.scroll_axes(origin).is_none() {
                self.cancel_touch_scroll();
                return false;
            }
            self.pan(origin, delta, nori_ui::ScrollInput::Momentum);
            if !self.ui.touch_scroll.animating() {
                self.end_scroll_momentum();
            }
            return true;
        }
        let Some(origin) = self
            .ui
            .gesture
            .auto_scroll()
            .map(nori_ui::AutoScroll::origin)
        else {
            return false;
        };
        if self.scroll_axes(origin).is_none() {
            self.ui.gesture = Gesture::None;
            self.set_cursor(CursorIcon::Default);
            return true;
        }
        let delta = self
            .ui
            .gesture
            .auto_scroll_mut()
            .expect("active autoscroll")
            .advance(self.ui.pointer.position, Instant::now());
        if delta == Vec2::ZERO {
            return false;
        }
        self.scroll_at(
            origin,
            -delta,
            ScrollUnit::Pixel,
            nori_ui::ScrollInput::Wheel,
        );
        true
    }

    fn scroll_at(
        &mut self,
        position: Vec2,
        delta: Vec2,
        input: ScrollUnit,
        source: nori_ui::ScrollInput,
    ) {
        if self.ui.exiting_dialog.is_some() {
            return;
        }
        let wheel = matches!(input, ScrollUnit::Line);
        let graph_delta = if wheel { delta / SCROLL_LINE } else { delta };
        if let Some((action, amount)) =
            self.ui
                .controls
                .slider_scroll(position, graph_delta, wheel, self.ui.trackpad.as_mut())
        {
            match action {
                Action::PaintSize => {
                    if let Some(size) = self.paint_size() {
                        self.set_paint_size(amount.value(
                            size.value,
                            size.minimum..=size.maximum,
                            size.page,
                        ));
                    }
                }
                Action::Seek(player) => {
                    if let Some(transport) = self.transport(player) {
                        let (frame, end) = transport.frames();
                        let next = amount
                            .value(
                                frame as f32,
                                0.0..=end as f32,
                                transport.page_frames() as f32,
                            )
                            .round() as u64;
                        if next != frame {
                            transport.seek_frame(next.min(end));
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        let modifiers = self.ui.modifiers;
        let scroll = |point| PointerEvent::Scroll {
            input: PointerInput::new(point, modifiers),
            delta: -delta,
            unit: input,
        };
        if self.graph_scroll(position, graph_delta, input) {
            return;
        }
        if let Some(Action::Code(id)) = self.ui.controls.hit(position)
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
        {
            if draft.widget.scroll(&ScrollEvent::Delta(source), -delta) {
                invalidate_code(editor, self.ui.dialog.as_ref());
            }
            return;
        }
        if self.popup_active() || self.ui.dialog.is_some() {
            self.scroll_panel(position, -delta.y, source, false);
            return;
        }
        if let Some(Action::EqBand(i, band)) = self.ui.controls.hit(position)
            && delta.y.abs() > 0.0
            && self.adjust_eq_band_q(i, band, delta.y)
        {
            return;
        }
        if let Some(Action::InspectorText(i)) = self.ui.controls.hit(position)
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(text) = editor.inspector_state.fields.get_mut(&i)
            && text.field.scroll_by(-delta.y)
        {
            editor.layers.inspector.invalidate();
            return;
        }
        if self.scroll_panel(position, -delta.y, source, false)
            || matches!(self.screen, Screen::Launcher(_))
        {
            return;
        }
        let Some(layout) = self.layout() else {
            return;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !layout.preview_covered()
            && let Some(split) = &layout.scopes
            && split.trailing.contains(position)
        {
            return;
        }
        if let Some(tracks) = layout.track_panel_at(position) {
            let event = if self.ui.gesture.auto_scroll().is_some() {
                scroll(position - tracks.min)
            } else {
                editor.timeline.scroll_event(
                    tracks,
                    PointerInput::new(position, modifiers),
                    -delta,
                    input,
                    source,
                )
            };
            editor.timeline.pointer_event_from(event, source);
        } else if layout.preview_contains(position) {
            let event: InputEvent = if !wheel || delta.x != 0. {
                InputEvent::Transform(TransformGesture::new(
                    Phase::Move,
                    position - layout.preview.min,
                    delta,
                    1.,
                ))
            } else {
                scroll(position - layout.preview.min).into()
            };
            if let Err(error) = editor.preview_event(layout.preview.size(), event) {
                self.ui.toasts.push(error);
            }
        }
    }

    fn trackpad_target(&self, point: Vec2) -> Option<TrackpadTarget> {
        if let Some(i) = self.graph_at(point) {
            return Some(TrackpadTarget::Graph(i));
        }
        let layout = self.layout()?;
        if layout.track_panel_at(point).is_some()
            || layout
                .timeline
                .as_ref()
                .is_some_and(|t| t.trailing.contains(point))
        {
            Some(TrackpadTarget::Timeline)
        } else if layout.preview_contains(point) {
            Some(TrackpadTarget::Preview)
        } else {
            None
        }
    }

    fn apply_transform(&mut self, target: TrackpadTarget, gesture: TransformGesture) {
        match target {
            TrackpadTarget::Graph(i) => {
                self.graph_transform(i, gesture);
            }
            TrackpadTarget::Timeline => {
                let Some(tracks) = self.layout().and_then(|l| l.tracks) else {
                    return;
                };
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.timeline.trackpad_transform(gesture.local(tracks));
                }
            }
            TrackpadTarget::Preview => {
                let Some(layout) = self.layout() else {
                    return;
                };
                if let Screen::Editor(editor) = &mut self.screen
                    && let Err(error) = editor.preview_event(
                        layout.preview.size(),
                        InputEvent::Transform(gesture.local(layout.preview)),
                    )
                {
                    self.ui.toasts.push(error);
                }
            }
        }
    }

    fn finish_trackpad(&mut self, cancelled: bool) {
        if let Gesture::Trackpad { target, anchor } = self.ui.gesture {
            self.ui.gesture = Gesture::None;
            let phase = if cancelled { Phase::Cancel } else { Phase::End };
            self.apply_transform(target, TransformGesture::new(phase, anchor, Vec2::ZERO, 1.));
        }
    }

    fn trackpad_update(&mut self, phase: Phase, pan: Vec2, scale: f64) {
        if !self.ui.no_overlay() || phase == Phase::Cancel {
            self.finish_trackpad(true);
            return;
        }
        let (target, anchor) = match self.ui.gesture {
            Gesture::Trackpad { target, anchor } => {
                (target, self.ui.pointer.position.unwrap_or(anchor))
            }
            Gesture::None if !phase.finished() => {
                let Some(point) = self.ui.pointer.position else {
                    return;
                };
                let Some(target) = self.trackpad_target(point) else {
                    return;
                };
                self.cancel_scroll_session();
                self.cancel_touch_scroll();
                (target, point)
            }
            _ => return,
        };
        self.ui.gesture = if phase.finished() {
            Gesture::None
        } else {
            Gesture::Trackpad { target, anchor }
        };
        self.apply_transform(target, TransformGesture::new(phase, anchor, pan, scale));
    }

    pub(super) fn trackpad_pinch(&mut self, delta: f64, phase: TouchPhase) {
        self.trackpad_update(nori_winit::touch_phase(phase), Vec2::ZERO, delta.exp());
    }

    #[cfg(target_os = "linux")]
    pub(super) fn poll_wayland_trackpad(&mut self) {
        let mut events = Vec::new();
        if let Some(trackpad) = &mut self.ui.wayland_trackpad {
            trackpad.poll(|event| events.push(event));
        }
        if events.is_empty() || self.ui.file_picker.is_some() {
            return;
        }
        for event in events {
            self.trackpad_update(nori_winit::touch_phase(event.phase), event.pan, event.scale);
        }
        if !self.ui.occluded {
            self.window().request_redraw();
        }
    }

    #[cfg(windows)]
    fn touchpad_event(
        &mut self,
        event: ::windows::core::Result<Option<nori_winit::TrackpadEvent>>,
    ) -> bool {
        use nori_winit::TrackpadEvent;
        match event {
            Ok(None) => return false,
            Ok(Some(TrackpadEvent::Scroll {
                phase,
                source,
                delta,
            })) => {
                self.cancel_touch_scroll();
                for event in self
                    .ui
                    .scroll_session
                    .update(phase, Some(source), Duration::ZERO)
                {
                    self.scroll_event(event, delta);
                }
            }
            Ok(Some(TrackpadEvent::Pinch { phase, scale })) => {
                if phase == Phase::Begin {
                    self.cancel_scroll_session();
                }
                self.trackpad_update(phase, Vec2::ZERO, scale);
                if !self.ui.touchpad_active() {
                    self.finish_trackpad(false);
                }
            }
            Err(error) => {
                tracing::warn!(%error, "Reading Precision Touchpad input");
                self.ui.precision_touchpad = None;
                self.interrupt_scroll(true);
            }
        }
        true
    }

    /// Separate browser-only fallback: browsers lack a native trackpad pinch API
    /// and synthesize pinch gestures as Ctrl + wheel events.
    #[cfg(target_arch = "wasm32")]
    fn browser_wheel_zoom(&mut self, position: Vec2, delta_y: f32) -> bool {
        if !self.ui.modifiers.ctrl || !self.ui.no_overlay() || delta_y.abs() <= f32::EPSILON {
            return false;
        }
        let Some(target) = self.trackpad_target(position) else {
            return false;
        };
        let scale = (f64::from(delta_y) / 200.0).exp();
        self.apply_transform(
            target,
            TransformGesture::new(Phase::End, position, Vec2::ZERO, scale),
        );
        true
    }

    pub(super) fn projects_at(&self, point: Vec2) -> bool {
        self.ui.no_overlay()
            && matches!(self.screen, Screen::Launcher(_))
            && self
                .launcher_layout(self.logical_size())
                .project_viewport
                .contains(point)
    }

    fn pan(&mut self, origin: Vec2, delta: Vec2, input: nori_ui::ScrollInput) {
        if input == nori_ui::ScrollInput::Gesture && self.projects_at(origin) {
            let behavior = self.appearance().style.scroll_behavior();
            if let Screen::Launcher(launcher) = &mut self.screen {
                launcher.projects.set_scroll_behavior(behavior);
                if launcher
                    .projects
                    .pull_to_refresh(-delta.y, launcher.refreshing())
                {
                    self.start_pull_refresh();
                }
            }
        } else {
            self.scroll_at(origin, delta, ScrollUnit::Pixel, input);
        }
    }

    pub(super) fn scroll_gesture(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        match delta {
            MouseScrollDelta::PixelDelta(pixels) => {
                let logical = pixels.to_logical::<f32>(self.window().scale_factor());
                self.scroll_pixels(
                    Vec2::new(logical.x, logical.y),
                    nori_winit::touch_phase(phase),
                );
            }
            MouseScrollDelta::LineDelta(x, y) => {
                self.interrupt_scroll(false);
                if let Some(point) = self.ui.pointer.position {
                    self.scroll_at(
                        point,
                        Vec2::new(x, y) * SCROLL_LINE,
                        ScrollUnit::Line,
                        nori_ui::ScrollInput::Wheel,
                    );
                }
            }
        }
    }

    pub(super) fn scroll_pixels(&mut self, pan: Vec2, phase: Phase) {
        self.cancel_touch_scroll();
        #[cfg(target_arch = "wasm32")]
        if let Some(position) = self.ui.pointer.position
            && self.browser_wheel_zoom(position, pan.y)
        {
            return;
        }
        // Only the pinch stream ends a combined pan and pinch.
        if matches!(self.ui.gesture, Gesture::Trackpad { .. }) {
            if phase != Phase::Cancel {
                self.trackpad_update(Phase::Move, pan, 1.);
            }
            return;
        }
        for event in nori_winit::scroll_events(&mut self.ui.scroll_session, phase) {
            self.scroll_event(event, pan);
        }
    }

    // Capture lives in the recognizer. A cancelled or unmounted surface
    // cannot leave stale contact IDs in the host.
    pub(super) fn canvas_touch_owner(&self) -> Option<Pane> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        if editor.surface.touch_active() {
            Some(Pane::Preview)
        } else if editor.timeline.touch_active() {
            Some(Pane::Timeline)
        } else {
            None
        }
    }

    pub(super) fn touch(&mut self, change: TouchChange, event_loop: &ActiveEventLoop) -> bool {
        #[cfg(target_os = "android")]
        if self.ui.back_gesture.is_some_and(|g| g.cancel.is_none()) {
            return false;
        }
        let TouchChange { id, point, phase } = change;
        if self.ui.touch_pointer.is_none()
            && self.ui.touch_scroll.owner().is_none()
            && self.ui.touch_text.is_none()
            && self.canvas_touch_owner().is_none()
            && self.graph_touch(change)
        {
            return true;
        }
        let now = Instant::now();
        if let Some(handled) = self.handle_text_touch(change, now, event_loop) {
            return handled;
        }
        if let Some(scroll_id) = self.ui.touch_scroll.owner() {
            if id != scroll_id {
                return false;
            }
            match phase {
                Phase::Move => {
                    if let Some(origin) = self.ui.touch_scroll.horizontal_start(point)
                        && (self.ui.controls.switch_at(origin).is_some()
                            || match self.ui.controls.hit(origin) {
                                Some(Action::MediaFile(index)) => {
                                    self.draggable_file(index).is_some()
                                }
                                Some(Action::Property(index, _)) => {
                                    self.inspector_control(index).is_some_and(|control| {
                                        control.mask_source.is_some()
                                            || property::numeric(control.kind)
                                                && control.value_editable()
                                    })
                                }
                                _ => false,
                            })
                    {
                        let _ = self.ui.touch_scroll.take_pressed();
                        self.ui.touch_scroll = Default::default();
                        self.ui.touch_pointer = Some(id);
                        self.motion(origin);
                        self.mouse(event_loop, MouseButton::Left, true, false);
                        self.motion(point);
                    } else if let Some((origin, delta)) = self.ui.touch_scroll.motion(point, now) {
                        if self.ui.touch_scroll.take_pressed() {
                            self.ui.pointer.pressed = false;
                            self.ui.cancel_controls();
                            self.leave();
                        }
                        if let Some((swipe, bounds)) = self.touch_sheet()
                            && swipe.drag(point - origin, bounds.height())
                        {
                            return true;
                        }
                        self.pan(origin, delta, nori_ui::ScrollInput::Gesture);
                    } else {
                        return false;
                    }
                }
                Phase::End | Phase::Cancel => {
                    let cancelled = phase == Phase::Cancel;
                    let velocity = self
                        .ui
                        .touch_scroll
                        .release_velocity(now)
                        .unwrap_or_default();
                    let dismiss = self
                        .touch_sheet()
                        .and_then(|(swipe, _)| swipe.end(cancelled, velocity.y));
                    let had_press = self.ui.touch_scroll.take_pressed();
                    let tap = self
                        .ui
                        .touch_scroll
                        .end(point, cancelled || dismiss.is_some(), now);
                    self.end_pull(cancelled || dismiss.is_some(), velocity.y);
                    if dismiss == Some(true) && !self.close_dropdown() {
                        self.dismiss(event_loop);
                    }
                    if let Some(origin) = tap {
                        // Scroll arbitration deferred this contact until release.
                        // Preserve its source during the whole activation; Press keeps
                        // any already-running CheckForTap ripple without restarting it.
                        self.ui.touch_pointer = Some(id);
                        self.motion(origin);
                        self.mouse(event_loop, MouseButton::Left, true, false);
                        self.mouse(event_loop, MouseButton::Left, false, false);
                        self.ui.touch_pointer = None;
                        self.leave();
                    } else if had_press {
                        self.ui.pointer.pressed = false;
                        self.ui.cancel_controls();
                        self.leave();
                    }
                }
                Phase::Begin => return false,
            }
            return true;
        }
        let mut owner = self.canvas_touch_owner();
        if phase == Phase::Begin {
            if self.ui.touch_pointer.is_some() || self.ui.touch_text.is_some() {
                return false;
            }
            self.cancel_touch_scroll();
            let layout = self.layout().filter(|_| self.ui.no_overlay());
            // The divider overlaps both panes and gets the same priority as on mouse down.
            let divider = owner.is_none()
                && layout
                    .as_ref()
                    .is_some_and(|l| l.handle_at(point, false, true).is_some());
            let target =
                nori::input::Dispatcher::target_at(self.ui.controls.targets().iter(), point)
                    .filter(|t| !t.disabled)
                    .map(|t| (t.action, t.bounds));
            let hit = target.map(|(action, _)| action);
            let canvas = layout.filter(|_| !divider).and_then(|layout| {
                if owner.is_none() && hit.is_some_and(|a| a != Action::PreviewText) {
                    None
                } else if layout.tracks.is_some_and(|bounds| bounds.contains(point)) {
                    Some(Pane::Timeline)
                } else if layout.preview_contains(point) {
                    Some(Pane::Preview)
                } else {
                    None
                }
            });
            if owner.is_some() && owner != canvas {
                return false;
            }
            if let Some(pane) = canvas {
                if owner.is_none() {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                }
                owner = Some(pane);
                self.pane_focus = Some(pane);
            } else if !divider
                && (self.projects_at(point)
                || self.scroll_axes(point).is_some()
                // A short sheet has no scrollbar. Its surface still owns a downward drag.
                || self.touch_sheet().is_some_and(|(_, bounds)| bounds.contains(point))
                // Delay background taps until UP. Android can still cancel DOWN
                // for predictive Back, including a gesture owned by the IME.
                || (hit.is_none() && (self.ui.dialog.is_some() || self.popup_active())))
                && !matches!(
                    hit,
                    Some(
                        Action::Code(_)
                            | Action::Seek(_)
                            | Action::PaintSize
                            | Action::Picker(PickerAction::Adjust(_))
                    )
                )
            {
                let at_top = self
                    .scroll_target(Some(point))
                    .is_none_or(|list| list.offset <= 0.);
                if let Some((swipe, bounds)) = self.touch_sheet() {
                    swipe.begin(at_top && bounds.contains(point));
                }
                self.ui
                    .touch_scroll
                    .begin(id, point, now, target.map(|(_, bounds)| bounds));
                return false;
            } else {
                self.ui.touch_pointer = Some(id);
            }
        }
        if let Some(pane) = owner {
            if pane == Pane::Preview {
                self.dispatch_preview_touch(change, event_loop);
            } else {
                let tracks = self.layout().and_then(|layout| layout.tracks);
                if let Screen::Editor(editor) = &mut self.screen {
                    if let Some(bounds) = tracks {
                        editor.timeline.touch(&[TouchChange {
                            point: point - bounds.min,
                            ..change
                        }]);
                    } else {
                        editor.timeline.pointer_event(PointerEvent::Cancel);
                    }
                }
            }
            return true;
        }
        if self.ui.touch_pointer != Some(id) {
            return false;
        }
        self.motion(point);
        match phase {
            Phase::Begin => self.mouse(event_loop, MouseButton::Left, true, false),
            Phase::End => {
                self.mouse(event_loop, MouseButton::Left, false, false);
                self.ui.touch_pointer = None;
                self.leave();
            }
            Phase::Cancel => self.cancel_input(),
            Phase::Move => {}
        }
        true
    }

    fn end_scroll_momentum(&mut self) {
        for (_, list) in self.scroll_lists() {
            list.end_momentum();
        }
    }

    fn end_pull(&mut self, cancelled: bool, velocity: f32) {
        if let Screen::Launcher(launcher) = &mut self.screen {
            // A menu can cover the browser between the last delta and release.
            let covered = !self.ui.no_overlay();
            launcher.sources.release(cancelled || covered, velocity);
            if launcher.projects.release(cancelled || covered, velocity) {
                self.start_pull_refresh();
            }
            if !covered {
                return;
            }
        }
        for (_, list) in self.scroll_lists() {
            list.release(cancelled, velocity);
        }
    }

    fn interrupt_scroll(&mut self, cancelled: bool) {
        #[cfg(windows)]
        if let Some(pad) = &mut self.ui.precision_touchpad
            && let Err(error) = pad.cancel()
        {
            tracing::warn!(%error, "Stopping Precision Touchpad input");
            self.ui.precision_touchpad = None;
        }
        self.finish_trackpad(cancelled);
        self.cancel_touch_scroll();
        self.cancel_scroll_session();
    }

    fn cancel_scroll_session(&mut self) {
        if let Some(event) = self.ui.scroll_session.cancel() {
            self.scroll_event(event, Vec2::ZERO);
        }
    }

    fn scroll_event(&mut self, event: ScrollEvent, pan: Vec2) {
        if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.scroll_phase(&event);
            if !matches!(event, ScrollEvent::Delta(_))
                && let Some(origin) = self
                    .ui
                    .trackpad
                    .as_ref()
                    .map(|g| g.origin)
                    .or(self.ui.pointer.position)
                && let Some(Action::Code(id)) = self.ui.controls.hit(origin)
                && let Some(draft) = editor.field_mut(id)
                && draft.widget.scroll(&event, Vec2::ZERO)
            {
                invalidate_code(editor, self.ui.dialog.as_ref());
            }
        }
        match event {
            ScrollEvent::Begin => {
                for (_, list) in self.scroll_lists() {
                    list.catch_scroll();
                }
                self.ui.trackpad = self
                    .ui
                    .pointer
                    .position
                    .map(nori_ui::scale::ScrollGesture::new);
            }
            ScrollEvent::Delta(input) => {
                if pan != Vec2::ZERO
                    && let Some(origin) = self
                        .ui
                        .trackpad
                        .as_ref()
                        .map(|g| g.origin)
                        .or(self.ui.pointer.position)
                {
                    self.pan(origin, pan, input);
                }
            }
            ScrollEvent::End { cancelled } => {
                self.ui.trackpad = None;
                self.end_pull(cancelled, 0.0);
            }
            ScrollEvent::EndMomentum => self.end_scroll_momentum(),
        }
    }

    fn preview_focused(&self) -> bool {
        self.pane_focus == Some(Pane::Preview)
            && self.ui.no_overlay()
            && self
                .ui
                .controls
                .focused()
                .is_none_or(|a| matches!(a, Action::Paint(_)))
    }

    pub(super) fn preview_key(&mut self, event: KeyboardEvent) -> bool {
        if !self.preview_focused() || event.key == Key::Unknown {
            return false;
        }
        let Some(layout) = self.layout() else {
            return false;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        match editor.preview_event(layout.preview.size(), InputEvent::Keyboard(event)) {
            Ok(output) => {
                if event.state == KeyState::Pressed
                    && output.response.handled
                    && event.key == Key::Escape
                    && editor.surface.is_idle()
                {
                    self.ui.gesture = Gesture::None;
                    self.leave_preview();
                } else if output.response.handled
                    && self
                        .ui
                        .pointer
                        .position
                        .is_some_and(|p| layout.preview.contains(p))
                {
                    self.sync_preview_cursor();
                }
                output.response.handled
            }
            Err(error) => {
                self.ui.toasts.push(error);
                true
            }
        }
    }

    pub(super) fn key(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: KeyboardEvent,
        text: Option<&str>,
    ) {
        let KeyboardEvent {
            key,
            modifiers,
            repeat,
            ..
        } = event;
        if self.ui.exiting_dialog.is_some() {
            return;
        }
        if !self.ui.drag.is_idle() {
            if key == Key::Escape {
                self.cancel_drag();
                self.ui.cancel_controls();
            }
            return;
        }
        if self.is_revision() {
            self.revision_key(event_loop, event);
            return;
        }
        // Keep keyboard commands from changing the target or history mid-gesture.
        if self.ui.gesture.is_scrub() {
            if key == Key::Escape {
                self.finish_scrub(false);
            }
            return;
        }
        if matches!(self.ui.gesture, Gesture::EqBand(_)) {
            if key == Key::Escape {
                self.finish_eq_band(false);
            }
            return;
        }
        if matches!(self.ui.gesture, Gesture::ColorGrading(_)) {
            if key == Key::Escape {
                self.finish_color_grading(false);
            }
            return;
        }
        if key == Key::Escape
            && let Screen::Editor(editor) = &self.screen
            && editor.inspector_state.grading_wb_pick.is_some()
        {
            self.clear_wb_pick();
            return;
        }
        let primary = modifiers.primary();
        let pane_cycle =
            key == Key::Function(6) && !(modifiers.alt || modifiers.meta || modifiers.ctrl);
        let find = primary && matches!(key, Key::Character('f' | 'F'));
        let chord = Chord::from_event(event);
        if let Some(dialog) = &mut self.ui.dialog
            && matches!(dialog.settings_return, Some(settings::Page::Shortcuts(_)))
            && let Some(apply) = dialog.choices.first_mut()
            && let super::Command::SettingsApply(command) = &mut apply.action
            && let app_settings::remote::SettingsCommand::Shortcut(
                app_settings::remote::ShortcutCommand::Set { chord: target, .. },
            ) = command
            && let Some(chord) = chord
        {
            if !repeat {
                *target = Some(chord.to_string());
                let mut current = app_settings::shortcuts::Shortcuts::current(&self.app_settings);
                let result = shortcuts::apply_to_keymap(&mut current, command);
                apply.enabled = result.is_ok();
                dialog.message = result.map_or_else(
                    |error| error,
                    |()| chord.label(shortcuts::ShortcutStyle::CURRENT),
                );
                self.ui
                    .controls
                    .focus(apply.enabled.then_some(Action::Choice(0)));
            }
            return;
        }
        if key == Key::Escape && self.cancel_graph() {
            return;
        }
        let focus = self.shortcut_focus();
        if matches!(focus, Scope::Timeline | Scope::Editor)
            && self.ui.no_overlay()
            && let Screen::Editor(editor) = &mut self.screen
            && editor.timeline.roll_key(
                event,
                self.ui
                    .dispatching_key
                    .and_then(|(key, _)| piano_pitch(key)),
            )
        {
            return;
        }
        let command =
            chord.and_then(|chord| self.shortcuts.with(|map| map.resolve(focus.chain(), chord)));
        if focus.chain().contains(&Scope::Text) {
            if self.text_field().is_some_and(TextField::composing) && key != Key::Escape {
                return;
            }
            if command.is_none()
                && let Some(original) =
                    chord.and_then(|key| shortcuts::DEFAULTS.resolve(focus.chain(), key))
                && original.entry().scope != Scope::Editor
            {
                return;
            }
        }
        if let Some(command) = command
            && match focus {
                Scope::Graph | Scope::Paint => true,
                _ if focus.chain().contains(&Scope::Text) => {
                    command.entry().scope != Scope::Editor
                        || matches!(command, Command::UNDO | Command::REDO)
                        || focus.chain().contains(&Scope::Code)
                            && (self.ui.no_overlay() || command == Command::SAVE)
                }
                _ => false,
            }
        {
            self.dispatch_command(command, repeat, event_loop);
            return;
        }
        if self.code_key(event, text) || self.preview_key(event) {
            return;
        }
        if key == Key::Escape
            && matches!(
                self.ui.gesture,
                Gesture::Timeline { .. } | Gesture::Divider(_)
            )
        {
            self.cancel_input();
            return;
        }
        if key == Key::Escape
            && self.accepts_text()
            && !self.code_focused()
            && self
                .input_field()
                .is_some_and(TextField::dismiss_touch_overlay)
        {
            return;
        }
        if key == Key::Escape
            && self.accepts_text()
            && self.text_field().is_some_and(TextField::composing)
        {
            return;
        }
        if let Some(index) = self.ui.editing_number() {
            let action = Action::Choice(index);
            match key {
                Key::Escape => {
                    self.ui.dialog.as_mut().unwrap().number_edit = None;
                    return;
                }
                Key::Enter => {
                    self.finish_number_edit(0);
                    return;
                }
                Key::ArrowUp | Key::ArrowDown => {
                    self.finish_number_edit(if key == Key::ArrowUp { 1 } else { -1 });
                    self.begin_number_edit(action, false);
                    return;
                }
                Key::Tab => self.finish_number_edit(0),
                _ if find => self.finish_number_edit(0),
                _ => {
                    self.edit_text(event, text);
                    return;
                }
            }
        }
        if let Some(Action::Field(i)) = self.ui.controls.focused()
            && key == Key::Enter
        {
            if !repeat && self.submit_tag(i) {
                return;
            }
            if self.ui.dialog.as_ref().is_some_and(|d| d.form.is_some()) {
                if !repeat {
                    self.submit_form();
                }
                return;
            }
        }
        if self.font_key(key) {
            return;
        }
        if self.ui.gesture.auto_scroll().is_some() && key == Key::Escape {
            self.stop_auto_scroll(self.ui.pointer.position);
            return;
        }
        if self.popup_active() {
            if self.accepts_text()
                && !matches!(
                    key,
                    Key::Escape
                        | Key::Tab
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Enter
                )
            {
                self.edit_text(event, text);
            } else {
                self.dropdown_key(event, text, event_loop);
            }
            return;
        }
        if matches!(key, Key::Escape | Key::Enter)
            && self.appearance().style == Style::LiquidGlass
            && let Some(action) = self.ui.controls.focused()
            && self
                .ui
                .controls
                .targets()
                .iter()
                .any(|target| target.action == action && target.role == nori_ui::Role::SearchInput)
        {
            if key == Key::Escape {
                if self
                    .text_field()
                    .is_some_and(|field| !field.text().is_empty())
                {
                    self.clear_search();
                }
                self.ui.controls.focus(None);
                self.update_ime();
            } else if !repeat {
                self.select_search(action);
                if action == Action::Search
                    && let Screen::Launcher(launcher) = &mut self.screen
                {
                    launcher.apply_search();
                }
            }
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog
            && let Some(panel) = &dialog.panel
        {
            let find = !panel.pages.is_empty() && find;
            if dialog.navigation == nori_ui::NavigationPage::Detail {
                if find {
                    dialog.navigation = nori_ui::NavigationPage::Sidebar;
                } else if matches!(key, Key::Escape | Key::BrowserBack)
                    || modifiers.alt && key == Key::ArrowLeft
                {
                    self.activate(Action::SettingsBack, event_loop);
                    return;
                }
            }
            if let Some(reverse) = arrow_reverse(key)
                && let Some(Action::Choice(current)) = self.ui.controls.focused()
                && let Some(group) = panel
                    .groups
                    .iter()
                    .find(|g| g.radios().any(|i| i == current))
            {
                let next = self.ui.controls.focus_next_in(
                    group
                        .radios()
                        .filter(|&i| dialog.choices[i].enabled)
                        .map(Action::Choice),
                    reverse,
                );
                dialog.reveal_focus(next);
                if let Some(Action::Choice(i)) = next
                    && !dialog.choices[i].selected
                {
                    self.activate(Action::Choice(i), event_loop);
                }
                return;
            }
            let searching = dialog.input.is_some();
            if find && searching {
                self.select_search(Action::Entry);
                return;
            }
            if find || searching && key == Key::Escape && self.settings_search_active() {
                self.toggle_settings_search();
                if find {
                    self.ui.controls.focus(Some(Action::Entry));
                }
                return;
            }
            if searching && self.ui.controls.focused() == Some(Action::Entry) && key == Key::Enter {
                self.select_settings_search_result(0);
                return;
            }
        }
        if key == Key::Enter
            && !primary
            && self.accepts_text()
            && !self.code_focused()
            && self.text_field().is_some_and(TextField::is_multiline)
        {
            self.edit_text(event, text);
            return;
        }
        if self.ui.dialog.is_none()
            && self.accepts_text()
            && !self.code_focused()
            && matches!(self.screen, Screen::Editor(_))
        {
            match key {
                Key::Escape
                    if self.ui.controls.focused() == Some(Action::MediaSearch)
                        && self
                            .text_field()
                            .is_some_and(|field| !field.text().is_empty()) =>
                {
                    self.clear_search();
                    return;
                }
                Key::Escape => {
                    let commit = self.ui.controls.focused() == Some(Action::PreviewText);
                    self.finish_edit(commit);
                    self.ui.controls.focus(None);
                    self.update_ime();
                    return;
                }
                Key::Enter => {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                    self.update_ime();
                    return;
                }
                Key::Tab => self.finish_edit(true),
                _ => {
                    if matches!(key, Key::ArrowUp | Key::ArrowDown)
                        && let Screen::Editor(editor) = &mut self.screen
                        && let Some(edit) = &mut editor.property_edit
                    {
                        edit.step(key == Key::ArrowUp);
                        return;
                    }
                    self.edit_text(event, text);
                    return;
                }
            }
        }
        if key == Key::Escape {
            if self.ui.dialog.is_none()
                && let Screen::Editor(editor) = &mut self.screen
                && std::mem::take(&mut editor.scope.tree.picking)
            {
                editor.scope.tree.hover = None;
                return;
            }
            if self
                .ui
                .dialog
                .as_ref()
                .and_then(|d| d.about)
                .is_some_and(|page| page != About::Overview)
            {
                self.activate(Action::Choice(0), event_loop);
                return;
            }
            if self.ui.dialog.is_some() {
                // Escape activates the alert's Cancel response. Sheets without
                // a mounted dismissal button still handle Escape directly.
                if self
                    .ui
                    .controls
                    .targets()
                    .iter()
                    .any(|target| target.action == Action::Dismiss)
                {
                    self.activate_control(Action::Dismiss, event_loop);
                } else {
                    self.dismiss(event_loop);
                }
            } else if self.search_focused() {
                self.clear_search();
            } else if let Screen::Editor(editor) = &mut self.screen {
                if editor.fullscreen {
                    self.activate(Action::Fullscreen, event_loop);
                } else if let Some(layout) = self.layout()
                    && layout.overlay
                    && layout.inspector.is_some()
                {
                    self.activate(Action::Inspector, event_loop);
                } else {
                    self.ui.controls.focus(None);
                }
            }
            return;
        }
        if self.ui.dialog.is_none() && matches!(self.screen, Screen::Launcher(_)) {
            if let Some(
                command @ (Command::NEW_PROJECT
                | Command::OPEN_PROJECT
                | Command::SETTINGS
                | Command::SHORTCUTS
                | Command::CLOSE
                | Command::QUIT),
            ) = command
            {
                self.dispatch_command(command, repeat, event_loop);
                return;
            }
            if key == Key::Function(5) {
                self.refresh_catalog();
                return;
            }
            if find {
                self.select_search(Action::Search);
                return;
            }
            if self.search_focused() && !matches!(key, Key::Tab | Key::Enter) {
                self.edit_text(event, text);
                return;
            }
        }
        if self.ui.dialog.is_none()
            && pane_cycle
            && let Some(layout) = self.layout()
        {
            let mut panes = [Pane::Preview; 3];
            let mut len = 0;
            if layout.inspector.is_some() {
                panes[len] = Pane::Inspector;
                len += 1;
            }
            panes[len] = Pane::Preview;
            len += 1;
            if layout.tracks.is_some() {
                panes[len] = Pane::Timeline;
                len += 1;
            }
            self.pane_focus =
                nori::navigation::cycle(&panes[..len], self.pane_focus, modifiers.shift);
            self.ui.controls.focus(None);
            return;
        }
        if self.ui.dialog.is_none()
            && key == Key::Tab
            && primary
            && self
                .layout()
                .is_some_and(|layout| layout.inspector.is_some())
        {
            if let Screen::Editor(editor) = &self.screen {
                let count = editor.document.categories.len().max(1);
                let next =
                    (self.inspector_tab + if modifiers.shift { count - 1 } else { 1 }) % count;
                self.activate(Action::Category(next), event_loop);
            }
            self.pane_focus = Some(Pane::Inspector);
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog
            && matches!(key, Key::PageDown | Key::PageUp)
        {
            let sidebar = dialog.search_scroll.bounds().is_some()
                && (dialog.navigation == nori_ui::NavigationPage::Sidebar
                    || self
                        .ui
                        .controls
                        .focused()
                        .is_some_and(|a| a == Action::Entry || dialog.sidebar_action(a)));
            let scroll = dialog.scroll_target(sidebar, self.ui.controls.focused());
            if let Some(bounds) = scroll.bounds() {
                let direction = if key == Key::PageDown { 1. } else { -1. };
                scroll.scroll(
                    direction * bounds.height() * nori_ui::scrollbar::PAGE as f32,
                    false,
                );
                return;
            }
        }
        if key == Key::Tab {
            if let Some(dialog) = &mut self.ui.dialog
                && !dialog.focus_order.is_empty()
            {
                let next = self.ui.controls.focus_next_in(
                    dialog
                        .focus_order
                        .iter()
                        .filter(|t| t.tab_stop)
                        .map(|t| t.action),
                    modifiers.shift,
                );
                dialog.reveal_focus(next);
                if let Some(action) = next {
                    self.begin_number_edit(action, false);
                }
                return;
            }
            if let Some(action) = self.focus_next(modifiers.shift) {
                if action == Action::MediaSearch
                    && let Screen::Editor(editor) = &mut self.screen
                {
                    editor.search.select_all();
                } else {
                    self.focus_inline(action, event_loop);
                }
            }
            return;
        }
        if self.ui.dialog.is_none()
            && let Some(reverse) = arrow_reverse(key)
        {
            match self
                .ui
                .controls
                .dispatch(ControlEvent::GroupNext { reverse })
            {
                Dispatch::Activate(action) => {
                    self.activate(action, event_loop);
                    return;
                }
                Dispatch::Handled => return,
                Dispatch::Ignored => {}
            }
        }
        if let Some(Action::Picker(PickerAction::Adjust(axis))) = self.ui.controls.focused()
            && let Some(dialog) = &mut self.ui.dialog
            && arrow_reverse(key).is_some()
        {
            dialog.update_color(|p| p.arrow(axis, key));
            return;
        }
        if let Some(Action::Seek(player)) = self.ui.controls.focused()
            && self.seek_key(player, event, event_loop)
        {
            return;
        }
        if !repeat
            && modifiers == nori::input::Modifiers::default()
            && (key == Key::Enter || key == Key::Space && !self.accepts_text())
            && let Some(action) = self
                .ui
                .controls
                .focused()
                .filter(|a| *a != Action::Entry)
                .or_else(|| {
                    self.ui.dialog.as_ref().and_then(|dialog| {
                        if dialog.has_location()
                            || dialog.input.is_some() && !dialog.choices.is_empty()
                        {
                            Some(Action::Choice(0))
                        } else if self.is_loading() && key == Key::Enter {
                            Some(
                                dialog
                                    .choices
                                    .iter()
                                    .position(|choice| choice.primary && choice.enabled)
                                    .map_or(Action::Dismiss, Action::Choice),
                            )
                        } else {
                            None
                        }
                    })
                })
        {
            self.activate_control(action, event_loop);
            return;
        }
        if self.ui.dialog.is_some() {
            if self.accepts_text() {
                self.edit_text(event, text);
            }
            return;
        }
        if matches!(self.screen, Screen::Editor(_))
            && let Some(command) = command
        {
            self.dispatch_command(command, repeat, event_loop);
        }
    }

    pub(super) fn shortcut_focus(&self) -> Scope {
        if let Some(code) = self.focused_code() {
            return if code.editor.find_focused() {
                Scope::CodeFind
            } else {
                Scope::Code
            };
        }
        if self.accepts_text() {
            return Scope::Text;
        }
        if self.is_revision() {
            return Scope::Playback;
        }
        if !self.ui.no_overlay() || !matches!(self.screen, Screen::Editor(_)) {
            return Scope::Editor;
        }
        if matches!(self.ui.controls.focused(), Some(Action::Graph(_))) {
            return Scope::Graph;
        }
        match self.pane_focus {
            Some(Pane::Inspector) => Scope::Editor,
            Some(Pane::Preview)
                if self.preview_focused()
                    && matches!(&self.screen, Screen::Editor(editor) if editor.surface.paint_active(&editor.session.project.borrow())) =>
            {
                Scope::Paint
            }
            Some(Pane::Preview) => Scope::Preview,
            Some(Pane::Timeline) => Scope::Timeline,
            None if self
                .ui
                .pointer
                .position
                .zip(self.layout().and_then(|l| l.tracks))
                .is_some_and(|(point, rect)| rect.contains(point)) =>
            {
                Scope::Timeline
            }
            None => Scope::Preview,
        }
    }

    pub(super) fn reveal_control(&mut self, action: Action) {
        if let Some(dialog) = &mut self.ui.dialog {
            dialog.reveal_focus(Some(action));
            return;
        }
        let Some(target) = self
            .ui
            .controls
            .targets()
            .iter()
            .find(|t| t.action == action)
        else {
            return;
        };
        if target.reveal_y != 0. {
            self.scroll_panel(
                target.bounds.center(),
                target.reveal_y,
                nori_ui::ScrollInput::Wheel,
                true,
            );
        }
    }

    pub(super) fn scroll_lists(
        &mut self,
    ) -> impl Iterator<Item = (&'static str, &mut nori_ui::VirtualList)> {
        let lists = if self.ui.exiting_dialog.is_some() {
            [None, None, None, None]
        } else if let Some(popup) = self.ui.active_dropdown_mut() {
            [Some(("Options", &mut popup.state.list)), None, None, None]
        } else if let Some(dialog) = &mut self.ui.dialog {
            [
                Some(("Sidebar", &mut dialog.search_scroll)),
                Some(("Content", &mut dialog.scroll)),
                dialog
                    .panel
                    .as_mut()
                    .and_then(settings::Panel::history_graph)
                    .map(|graph| ("History", &mut graph.scroll)),
                None,
            ]
        } else {
            match &mut self.screen {
                Screen::Launcher(launcher) => [
                    Some(("Sources", &mut launcher.sources)),
                    Some(("Projects", &mut launcher.projects)),
                    None,
                    None,
                ],
                Screen::Editor(editor) => [
                    Some(("Inspector", &mut self.inspector_scroll)),
                    Some(("Preview controls", &mut editor.layers.playback.scroll)),
                    if editor.scope.is_console() {
                        Some(("Console", &mut editor.console_scroll))
                    } else {
                        Some(("Elements", &mut editor.scope.tree.list))
                    },
                    Some(("Properties", &mut editor.scope.tree.properties)),
                ],
                #[cfg(not(target_arch = "wasm32"))]
                Screen::Revision(revision) => [
                    Some(("Preview controls", &mut revision.controls.scroll)),
                    None,
                    None,
                    None,
                ],
                #[cfg(not(target_arch = "wasm32"))]
                Screen::Loading(_) => [None, None, None, None],
            }
        };
        lists.into_iter().flatten()
    }

    /// A captured thumb continues to receive motion outside its viewport.
    fn scroll_target(&mut self, point: Option<Vec2>) -> Option<&mut nori_ui::VirtualList> {
        self.scroll_lists()
            .map(|(_, list)| list)
            .find(|list| point.map_or_else(|| list.dragging(), |p| list.contains(p)))
    }

    fn scroll_panel(
        &mut self,
        position: Vec2,
        delta: f32,
        input: nori_ui::ScrollInput,
        reveal: bool,
    ) -> bool {
        let behavior = self.appearance().style.scroll_behavior();
        let programmatic = reveal || self.ui.gesture.auto_scroll().is_some();
        let touch_momentum =
            input == nori_ui::ScrollInput::Momentum && self.ui.touch_scroll.animating();
        let Some(list) = self.scroll_target(Some(position)) else {
            return false;
        };
        list.scroll_view(delta, behavior, input, programmatic);
        // Once the edge absorbs a fling, only its own spring needs frames.
        if touch_momentum && !list.can_fling() {
            list.end_momentum();
            self.ui.touch_scroll = Default::default();
        }
        true
    }

    fn drag_paint_size(&mut self, position: Vec2) {
        let Some(size) = self.paint_size() else {
            return;
        };
        let minimum = size.minimum;
        let span = size.maximum - minimum;
        let page = size.page / span;
        if span > 0.
            && let Some(t) = self
                .ui
                .controls
                .drag_slider(position, self.ui.modifiers.shift, page)
        {
            self.set_paint_size(minimum + span * t);
        }
    }

    pub(super) fn paint_size(
        &self,
    ) -> Option<shrimply_preview_interaction::surface::paint_toolbar::Size> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(editor.surface.paint_tools().read().toolbar_size())
    }

    pub(super) fn step_paint_size(&mut self, steps: i32) {
        if let Screen::Editor(editor) = &self.screen {
            let size = editor.surface.paint_tools().read().stepped_size(steps);
            self.set_paint_size(size);
        }
    }

    pub(super) fn set_paint_size(&mut self, value: f32) {
        if let Some(size) = self.paint_size() {
            let value = value.clamp(size.minimum, size.maximum);
            let res = self
                .active_editor()
                .and_then(|editor| editor.paint_action(PaintAction::Size, Some(value)));
            self.report_err(res);
        }
    }

    fn dropdown_key(
        &mut self,
        event: KeyboardEvent,
        text: Option<&str>,
        event_loop: &ActiveEventLoop,
    ) {
        let key = event.key;
        if self.ui.controls.focused() == Some(Action::ClearSearch)
            && matches!(key, Key::Enter | Key::Space)
        {
            self.clear_search();
            return;
        }
        if matches!(key, Key::ArrowLeft | Key::Escape)
            && self.ui.dropdown.as_mut().is_some_and(dropdown::Popup::back)
        {
            return;
        }
        if matches!(key, Key::Escape)
            || matches!(key, Key::Tab)
                && !self
                    .ui
                    .dropdown
                    .as_ref()
                    .is_some_and(|p| p.state.is_command_menu())
        {
            self.close_dropdown();
            return;
        }
        if self.ui.controls.focused() == Some(Action::PaintSize)
            && let Some(size) = self.paint_size()
        {
            if matches!(key, Key::Enter | Key::Space) {
                self.close_dropdown();
                return;
            }
            let value = match SliderMove::from_key(event, true) {
                Some(SliderMove::Start) => size.minimum,
                Some(SliderMove::End) => size.maximum,
                Some(SliderMove::Step(steps)) => return self.step_paint_size(steps),
                Some(SliderMove::Page(pages)) => size.value + pages as f32 * size.page,
                None => return,
            };
            self.set_paint_size(value);
            return;
        }
        use nori_ui::dropdown::DropdownKey as Move;
        let mut buffer = [0; 4];
        let movement = match key {
            Key::Tab if event.modifiers.shift => Move::Previous,
            Key::ArrowDown | Key::Tab => Move::Next,
            Key::ArrowUp => Move::Previous,
            Key::PageUp => Move::PageUp,
            Key::PageDown => Move::PageDown,
            Key::Home => Move::First,
            Key::End => Move::Last,
            Key::Enter | Key::Space => Move::Activate,
            Key::ArrowRight => Move::OpenSubmenu,
            Key::Character(prefix) => Move::Prefix(prefix.encode_utf8(&mut buffer)),
            Key::Unknown => match text {
                Some(prefix) => Move::Prefix(prefix),
                None => return,
            },
            _ => return,
        };
        let popup = self.ui.dropdown.as_mut().expect("open dropdown");
        if let Some(index) =
            popup
                .state
                .navigate(movement, popup.choices.len(), popup.selected, |i| {
                    let choice = &popup.choices[i];
                    choice.enabled.then_some(&choice.label)
                })
        {
            self.activate(Action::DropdownOption(index), event_loop);
        }
    }

    fn focus_next(&mut self, reverse: bool) -> Option<Action> {
        self.ui
            .controls
            .dispatch(ControlEvent::FocusNext { reverse });
        let action = self.ui.controls.focused()?;
        self.reveal_control(action);
        Some(action)
    }

    pub(super) fn transport(
        &self,
        player: Player,
    ) -> Option<crate::editor::inspect::Transport<'_>> {
        use crate::editor::inspect::Transport;
        #[cfg(not(target_arch = "wasm32"))]
        if let Screen::Revision(revision) = &self.screen {
            return Some(Transport {
                state: &revision.playback.as_ref()?.state,
                range: None,
            });
        }
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(match player {
            Player::Main => Transport {
                state: &editor.session.playback_state,
                range: None,
            },
            Player::Inspect | Player::Waveform => {
                let inspection = editor.inspection.as_ref()?;
                Transport {
                    state: &inspection.state,
                    range: Some(inspection.range?),
                }
            }
        })
    }

    pub(super) fn end_transport(&mut self) {
        if matches!(self.ui.gesture, Gesture::Seek(_) | Gesture::StepRepeat(..))
            && let Gesture::Seek(mut seek) = std::mem::take(&mut self.ui.gesture)
        {
            seek.flush();
        }
    }

    pub(super) fn repeat_step(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let Gesture::StepRepeat(action, next, key) = self.ui.gesture else {
            return false;
        };
        if key.is_none() && self.ui.controls.captured() != Some(action) {
            self.ui.gesture = Gesture::None;
            return false;
        }
        // A slow seek must finish before a held button can supersede it.
        if Instant::now() < next
            || matches!(action, Action::Previous(player) | Action::Next(player)
                if self.transport(player).is_some_and(|t| playback_state::preview_pending(t.state)))
        {
            return false;
        }
        self.activate(action, event_loop);
        true
    }

    fn seek_at(&mut self, position: Vec2) {
        let Gesture::Seek(seek) = &mut self.ui.gesture else {
            return;
        };
        let Some(fraction) =
            self.ui
                .controls
                .drag_slider(position, self.ui.modifiers.shift, seek.page)
        else {
            return;
        };
        seek.pending = Some((fraction * seek.end as f32).round() as u64);
    }

    fn seek_key(
        &mut self,
        player: Player,
        event: KeyboardEvent,
        event_loop: &ActiveEventLoop,
    ) -> bool {
        let Some(transport) = self.transport(player) else {
            return false;
        };
        let (frame, end) = transport.frames();
        let next = match SliderMove::from_key(event, false) {
            Some(SliderMove::Start) => 0,
            Some(SliderMove::End) => end,
            Some(SliderMove::Step(steps)) => {
                let action = if steps < 0 {
                    Action::Previous(player)
                } else {
                    Action::Next(player)
                };
                self.activate(action, event_loop);
                return true;
            }
            Some(SliderMove::Page(pages)) => {
                frame.saturating_add_signed(i64::from(pages) * transport.page_frames() as i64)
            }
            None => return false,
        }
        .min(end);
        transport.seek_frame(next);
        true
    }

    pub(super) fn activate_control(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        if let Dispatch::Activate(action) =
            self.ui.controls.dispatch(ControlEvent::Activate(action))
        {
            self.activate(action, event_loop);
        }
    }

    fn revision_key(&mut self, event_loop: &ActiveEventLoop, event: KeyboardEvent) {
        let command = Chord::from_event(event).and_then(|chord| {
            self.shortcuts
                .with(|map| map.resolve(Scope::Playback.chain(), chord))
        });
        if let Some(command) = command
            && (command.entry().scope == Scope::Playback
                || matches!(command, Command::CLOSE | Command::QUIT))
        {
            self.dispatch_command(command, event.repeat, event_loop);
            return;
        }
        if self.ui.controls.focused() == Some(Action::Seek(Player::Main))
            && self.seek_key(Player::Main, event, event_loop)
        {
            return;
        }
        let action = match event.key {
            Key::Tab => {
                self.focus_next(event.modifiers.shift);
                return;
            }
            _ if event.repeat => return,
            Key::Enter => self
                .ui
                .controls
                .focused()
                .filter(|a| !matches!(a, Action::Seek(_)))
                .unwrap_or(Action::Play(Player::Main)),
            _ => return,
        };
        self.activate_control(action, event_loop);
    }
}

fn arrow_reverse(key: Key) -> Option<bool> {
    match key {
        Key::ArrowLeft | Key::ArrowUp => Some(true),
        Key::ArrowRight | Key::ArrowDown => Some(false),
        _ => None,
    }
}

register! { Preview {
    COPY_PREVIEW_TEXT ("preview-copy-text", "Copy preview text"): ["Primary+C"] => Sync(|app, _| app.copy_preview_text());
}}

impl App {
    fn copy_preview_text(&mut self) {
        if let Screen::Editor(editor) = &self.screen
            && let Some(text) = editor.preview_selection()
        {
            self.submit_clipboard(clipboard::Request::Write(clipboard::CopyText::Selection(
                text,
            )));
        }
    }
}

use shrimply_preview_interaction::surface::PaintPreviewMode;

register! { Paint {
    PAINT_PEN ("paint-pen", "Pen"): ["B"] => Sync(|app, el| app.activate(Action::Paint(PaintAction::Pen), el));
    PAINT_ERASER ("paint-eraser", "Toggle eraser"): ["E"] => Sync(|app, el| app.activate(Action::Paint(PaintAction::Eraser), el));
    PAINT_FILL ("paint-fill", "Toggle fill"): ["F"] => Sync(|app, _| app.toggle_paint_mode(PaintPreviewMode::Fill));
    PAINT_TRANSFORM ("paint-transform", "Toggle stroke transform"): ["T"] => Sync(|app, _| app.toggle_paint_mode(PaintPreviewMode::StrokeTransform));
    PAINT_LARGER ("paint-larger", "Increase tool size"): ["+", "]", "Primary+=", "Primary++", "Primary+]"] => Sync(|app, _| app.step_paint_size(1));
    PAINT_SMALLER ("paint-smaller", "Decrease tool size"): ["-", "[", "Primary+-", "Primary+["] => Sync(|app, _| app.step_paint_size(-1));
    PAINT_DELETE ("paint-delete", "Delete selected points"): ["Delete"] => Sync(|app, _| {
        if let Screen::Editor(editor) = &mut app.screen
            && let Err(error) = editor.delete_preview_selection() {
            app.report(error);
        }
    });
}}

impl App {
    fn toggle_paint_mode(&self, mode: PaintPreviewMode) {
        if let Screen::Editor(editor) = &self.screen {
            editor
                .surface
                .paint_tools()
                .edit(|state| state.toggle_mode(mode));
        }
    }
}
