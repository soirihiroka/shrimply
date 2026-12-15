use super::*;
use nori_ui::{ControlEvent, Dispatch, ScrollAxes};
use nori_winit::slider::SliderMove;
use shrimply_editor_state::preferences::shortcuts::{self, Chord, Command, Focus};
use shrimply_preview_interaction_nori::surface::Event as PreviewInput;
use shrimply_preview_interaction_nori::surface::{
    Cursor as PreviewCursor, Key as PreviewKey, KeyState, KeyboardEvent,
    Modifiers as PreviewModifiers, PointerButton as PreviewButton, PointerEvent, PointerInput,
    PointerSample,
};
use shrimply_preview_render_core::playback::toolbar::STEP_REPEAT_TICK;
use shrimply_timeline_nori::{
    scene::{Event as TimelineEvent, KeyAction, PointerButton, TimelineModifiers},
    view::{TimelineCursor, TimelineScrollEvent, TimelineScrollInput},
};
use winit::{
    event::{MouseButton, MouseScrollDelta, Touch, TouchPhase},
    keyboard::{Key, NamedKey},
    window::CursorIcon,
};

const SCROLL_LINE: f32 = 32.0;

impl Dialog {
    fn sidebar_action(&self, action: Action) -> bool {
        matches!(action, Action::SettingsSearchResult(_))
            || matches!(action, Action::Choice(i) if self.panel.as_ref().is_some_and(|p| i < p.pages.len()))
    }

    fn scroll_target(&mut self, sidebar: bool) -> &mut nori_ui::VirtualList {
        if sidebar {
            &mut self.search_scroll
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
        self.scroll_target(self.sidebar_action(target.action))
            .reveal(range);
    }
}

impl App {
    fn timeline_modifiers(&self) -> TimelineModifiers {
        TimelineModifiers {
            ctrl: self.primary(),
            shift: self.ui.modifiers.shift_key(),
            ..Default::default()
        }
    }

    pub(super) fn primary(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.ui.modifiers.super_key()
        } else {
            self.ui.modifiers.control_key()
        }
    }

    fn preview_modifiers(&self) -> PreviewModifiers {
        let m = self.ui.modifiers;
        let mut out = PreviewModifiers::NONE;
        if m.shift_key() {
            out |= PreviewModifiers::SHIFT;
        }
        if m.control_key() {
            out |= PreviewModifiers::CONTROL;
        }
        if m.alt_key() {
            out |= PreviewModifiers::ALT;
        }
        if m.super_key() {
            out |= PreviewModifiers::META;
        }
        out
    }

    fn stop_auto_scroll(&mut self, position: Option<Vec2>) {
        self.ui.gesture = Gesture::None;
        if let Some(position) = position {
            self.motion(position);
        }
    }

    fn preview_input(&self, position: Vec2, button: PreviewButton, clicks: u32) -> PointerInput {
        PointerInput {
            sample: PointerSample {
                position,
                ..Default::default()
            },
            button,
            modifiers: self.preview_modifiers(),
            click_count: clicks,
            ..Default::default()
        }
    }

    pub(super) fn capture_relative_drag(&mut self, point: Vec2) {
        if self.ui.touch_pointer.is_some()
            || self.ui.presenter.is_some()
            || self.ui.gesture.pointer_lock().is_some()
        {
            return;
        }
        if matches!(&self.ui.gesture, Gesture::Scrub { scrub, .. } if scrub.moved()) {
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
        if !editor.timeline.pointer_state().capture_requested {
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
        let hand = shrimply_components_nori::cursor::SoftwareCursor::new(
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
            self.scrub_property(delta.x);
        } else if let Screen::Editor(editor) = &mut self.screen {
            editor
                .timeline
                .event(TimelineEvent::RelativeMotion { delta });
        }
    }

    fn release_timeline_pointer(&mut self) {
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
        if self.scrub_property(position.x) || self.drag_media(position, false) {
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
            self.ui.text_cursor = true;
            self.set_cursor(CursorIcon::Text);
            return;
        }
        let code = self
            .ui
            .controls
            .captured()
            .or_else(|| self.ui.controls.hit(position));
        if let Some(Action::Code(id)) = previous.and_then(|p| self.ui.controls.hit(p))
            && code != Some(Action::Code(id))
        {
            self.leave_code(id);
        }
        if self.ui.gesture.is_none()
            && let Some(Action::Code(id)) = code
        {
            self.code_pointer(id, position, TouchPhase::Moved);
            self.set_cursor(CursorIcon::Text);
            return;
        }
        self.ui.text_cursor = false;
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
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref())
            && let Gesture::Divider(drag) = &self.ui.gesture
        {
            if let Some(split) = layout.handle(drag.panel).filter(|s| s.axis == drag.axis) {
                let leading = drag.drag.position(split.bounds(), position);
                *drag.value(editor) = layout.position(drag.panel, split, leading);
            }
            return;
        }
        let modifiers = self.timeline_modifiers();
        let preview_capture = self.ui.gesture.preview_button();
        let timeline_capture = self.ui.gesture.timeline_button();
        let input = self.preview_input(
            position
                - layout
                    .as_ref()
                    .map_or(Vec2::ZERO, |layout| layout.preview.min),
            preview_capture.unwrap_or(PreviewButton::Other(0)),
            0,
        );
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            if let Some(split) = &layout.scopes {
                let rect = split.trailing;
                editor.scope.hover(
                    rect.contains(position).then_some(position.y - rect.top()),
                    rect.height(),
                );
            }
            if let Some(tracks) = layout.tracks {
                if tracks.contains(position) || timeline_capture.is_some() {
                    let point = position - tracks.min;
                    editor
                        .timeline
                        .event(TimelineEvent::Motion { point, modifiers });
                    cursor = match editor.timeline.cursor_at(point) {
                        TimelineCursor::ResizeHorizontal
                        | TimelineCursor::ResizeStart
                        | TimelineCursor::ResizeEnd => CursorIcon::EwResize,
                        TimelineCursor::Crosshair => CursorIcon::Crosshair,
                        _ => cursor,
                    };
                } else if editor.timeline.pointer_state().position.is_some() {
                    editor.timeline.event(TimelineEvent::Leave);
                }
            }
            if layout.preview_contains(position) || preview_capture.is_some() {
                let event = if preview_capture.is_some() {
                    PointerEvent::Samples {
                        input,
                        samples: &[input.sample],
                    }
                } else {
                    PointerEvent::Hover(input)
                };
                if let Err(error) = editor.preview_event(layout.preview.size(), event) {
                    self.status = error;
                }
                cursor = self.preview_cursor(cursor);
            }
            if let Some((_, split)) = layout.handle_at(position) {
                cursor = match split.axis {
                    Axis::Horizontal => CursorIcon::EwResize,
                    Axis::Vertical => CursorIcon::NsResize,
                };
            }
        }
        self.set_cursor(cursor);
    }

    fn leave_code(&mut self, id: CodeId) {
        if let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
            && draft.editor.pointer_leave()
        {
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn leave(&mut self) {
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
            editor.timeline.event(TimelineEvent::Leave);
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
        let hidden = preview_cursor == PreviewCursor::Hidden;
        if self.ui.cursor_hidden != hidden {
            self.ui.cursor_hidden = hidden;
            self.window().set_cursor_visible(!hidden);
        }
        match preview_cursor {
            PreviewCursor::Pointer => CursorIcon::Pointer,
            PreviewCursor::Crosshair => CursorIcon::Crosshair,
            PreviewCursor::Move => CursorIcon::Move,
            PreviewCursor::Grab => CursorIcon::Grab,
            PreviewCursor::Grabbing => CursorIcon::Grabbing,
            PreviewCursor::Text => CursorIcon::Text,
            PreviewCursor::ResizeHorizontal => CursorIcon::EwResize,
            PreviewCursor::ResizeVertical => CursorIcon::NsResize,
            PreviewCursor::ResizeDiagonalDown => CursorIcon::NwseResize,
            PreviewCursor::ResizeDiagonalUp => CursorIcon::NeswResize,
            PreviewCursor::Default | PreviewCursor::Hidden => fallback,
        }
    }

    fn leave_preview(&mut self) {
        self.set_cursor(CursorIcon::Default);
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Some(layout) = self.layout()
            && let Screen::Editor(editor) = &mut self.screen
        {
            let _ = editor.preview_event(layout.preview.size(), PointerEvent::Leave);
        }
    }

    pub(super) fn cancel_touch_scroll(&mut self) {
        if let Some(popup) = &mut self.ui.dropdown {
            popup.state.swipe.end(true, 0.);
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
            self.code_pointer(id, Vec2::ZERO, TouchPhase::Cancelled);
        }
        self.finish_scrub(false);
        self.ime(winit::event::Ime::Disabled);
        if !matches!(self.ui.drag, nori_ui::drag::DragDrop::Idle) {
            self.cancel_drag();
            self.ui.last_cursor = CursorIcon::Default;
            self.window().set_cursor(CursorIcon::Default);
        }
        self.ui.cancel_controls();
        self.end_pull(true);
        self.clear_momentum();
        self.cancel_touch_scroll();
        self.ui.trackpad = None;
        self.ui.canvas_contacts.clear();
        self.ui.touch_pointer = None;
        self.cancel_text_touch();
        self.text_release();
        self.ui.pointer.pressed = false;
        self.ui.pointer.position = None;
        if let Some(list) = self.scroll_target(None) {
            list.end_drag();
        }
        self.finish_trackpad(true);
        match std::mem::take(&mut self.ui.gesture) {
            Gesture::Seek(mut seek) => seek.flush(),
            Gesture::Divider(divider) => {
                if let Screen::Editor(editor) = &mut self.screen {
                    *divider.value(editor) = divider.original;
                }
            }
            _ => {}
        }
        if self.ui.presenter.is_some() {
            return;
        }
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Screen::Editor(editor) = &mut self.screen {
            editor.timeline.event(TimelineEvent::Cancel);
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
        if press {
            self.finish_trackpad(true);
            self.cancel_touch_scroll();
            self.ui.trackpad = None;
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
                    if divider.panel != crate::editor::Panel::Scopes
                        && let Screen::Editor(editor) = &mut self.screen
                    {
                        let res = editor.save_view();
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
        if primary && !press && (self.finish_scrub(true) || self.drag_media(position, true)) {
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
        if self.graph_mouse(position, button, press) {
            return;
        }
        if button == MouseButton::Middle && press {
            let result = self
                .ui
                .controls
                .dispatch(ControlEvent::MiddlePress(position))
                .or_else(|| self.canvas_press(position, button, true, false));
            if let Some(scroll) = result.auto_scroll(position, || self.scroll_axes(position)) {
                self.ui.gesture = Gesture::AutoScroll(scroll);
                self.set_cursor(CursorIcon::AllScroll);
            }
            return;
        }
        let control_event = if press {
            ControlEvent::Press(position)
        } else {
            ControlEvent::Release(position)
        };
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
        if primary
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
            self.code_pointer(
                id,
                position,
                if press {
                    TouchPhase::Started
                } else {
                    TouchPhase::Ended
                },
            );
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
            && button == MouseButton::Right
            && self.ui.dialog.is_none()
            && let Some(Action::MediaFile(index)) = self.ui.controls.hit(position)
        {
            self.activate(Action::FileProperties(index), event_loop);
            return;
        }
        if press
            && self.ui.dialog.is_none()
            && let Some(layout) = self.layout()
        {
            if !on_toolbar
                && self
                    .text_hit(position)
                    .is_none_or(|hit| Some(hit) != self.ui.controls.focused())
            {
                self.finish_edit(true);
            }
            if primary
                && let Some((panel, split)) = layout.handle_at(position)
                && let Screen::Editor(editor) = &mut self.screen
            {
                let mut divider = Divider {
                    panel,
                    axis: split.axis,
                    drag: split.begin_drag(position),
                    original: 0.,
                };
                divider.original = *divider.value(editor);
                self.ui.gesture = Gesture::Divider(divider);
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
                use shrimply_preview_render_core::playback::toolbar;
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
                    toolbar::context_menu(&editor.session.preferences, true)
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
            if !layout.overlay
                && let Some(split) = &layout.scopes
                && split.trailing.contains(position)
                && let Screen::Editor(editor) = &mut self.screen
            {
                if primary {
                    editor
                        .scope
                        .toggle(position.y - split.trailing.top(), split.trailing.height());
                }
                if button == MouseButton::Right {
                    let (context, active) = editor.scope.menu();
                    let choices = shrimply_preview_render_core::scopes::Mode::ALL
                        .into_iter()
                        .filter_map(|mode| {
                            Some(
                                Choice::new(mode.menu_label(context)?, super::Command::Scope(mode))
                                    .selected(mode == active),
                            )
                        })
                        .collect();
                    self.context_menu(Action::Scopes, position, choices, false);
                }
                return;
            }
        }
        if primary {
            if press {
                let hit = self.ui.controls.hit(position);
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
            } else {
                self.drag_picker(position);
            }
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
                        match self.ui.controls.captured() {
                            Some(Action::Property(index, axis))
                                if let Screen::Editor(editor) = &mut self.screen =>
                            {
                                if let Some(scrub) = property::Scrub::begin(
                                    editor,
                                    self.inspector_tab,
                                    index,
                                    axis,
                                    position.x,
                                ) {
                                    self.ui.gesture = Gesture::Scrub {
                                        scrub: Box::new(scrub),
                                        lock: None,
                                    };
                                }
                            }
                            Some(Action::MediaFile(index))
                                if let Screen::Editor(editor) = &mut self.screen =>
                            {
                                self.ui.drag.cancel();
                                if let Some((_, files)) = editor.document.media_bin()
                                    && let Some(file) = files.get(index)
                                {
                                    self.ui.drag.arm(file.path.clone(), position);
                                }
                            }
                            Some(action @ (Action::Previous(_) | Action::Next(_))) => {
                                self.ui.gesture =
                                    Gesture::StepRepeat(action, Instant::now() + STEP_REPEAT_TICK);
                                self.activate(action, event_loop);
                            }
                            Some(Action::Seek(player)) => {
                                self.ui.controls.focus(Some(Action::Seek(player)));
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
        if self.ui.dialog.is_some() || self.ui.presenter.is_some() {
            return;
        }
        let double = if primary && press {
            let now = Instant::now();
            let double = self.ui.last_press.is_some_and(|(last, point)| {
                self.click_settings()
                    .continues_click(now.duration_since(last), point - position)
            });
            self.ui.last_press = if double { None } else { Some((now, position)) };
            double
        } else {
            false
        };
        self.canvas_press(position, button, press, double);
    }

    fn canvas_press(
        &mut self,
        position: Vec2,
        button: MouseButton,
        press: bool,
        double: bool,
    ) -> Dispatch<Action> {
        if self.ui.dialog.is_some() || self.popup_active() {
            return Dispatch::Ignored;
        }
        let primary = button == MouseButton::Left;
        let Some(layout) = self.layout() else {
            return Dispatch::Ignored;
        };
        let preview_button = match button {
            MouseButton::Middle => PreviewButton::Middle,
            MouseButton::Left => PreviewButton::Primary,
            _ => PreviewButton::Other(0),
        };
        let modifiers = self.timeline_modifiers();
        let preview_input = self.preview_input(
            position - layout.preview.min,
            preview_button,
            if double { 2 } else { 1 },
        );
        let Screen::Editor(editor) = &mut self.screen else {
            return Dispatch::Ignored;
        };
        if let Some(captured) = self.ui.gesture.preview_button() {
            if !press && captured == preview_button {
                self.ui.gesture = Gesture::None;
                if let Err(error) =
                    editor.preview_event(layout.preview.size(), PointerEvent::End(preview_input))
                {
                    self.status = error;
                }
                if layout.preview.contains(position) {
                    self.sync_preview_cursor();
                } else {
                    self.leave_preview();
                }
            }
            return Dispatch::Handled;
        }
        let timeline_button = match button {
            MouseButton::Left => Some(PointerButton::Primary),
            MouseButton::Middle => Some(PointerButton::Middle),
            _ => None,
        };
        if let Some(captured) = self.ui.gesture.timeline_button() {
            if !press && timeline_button == Some(captured) {
                self.ui.gesture = Gesture::None;
                let Some(tracks) = layout.tracks else {
                    editor.timeline.event(TimelineEvent::Cancel);
                    return Dispatch::Handled;
                };
                editor.timeline.event(TimelineEvent::Release {
                    point: position - tracks.min,
                    button: captured,
                    modifiers,
                });
            }
            return Dispatch::Handled;
        }
        if let Some(tracks) = layout.tracks.filter(|tracks| tracks.contains(position)) {
            let point = position - tracks.min;
            if press && button == MouseButton::Middle && !editor.timeline.can_pan_at(point) {
                // Fixed track controls consume middle clicks without a grab or autoscroll.
                return Dispatch::Handled;
            }
            if press {
                editor.surface.clear_text_selection();
                self.pane_focus = Some(Pane::Timeline);
            }
            if press && button == MouseButton::Right {
                editor.timeline.event(TimelineEvent::ContextMenu {
                    point,
                    touch: false,
                });
            } else if press && let Some(button) = timeline_button {
                self.ui.gesture = Gesture::Timeline { button, lock: None };
                editor.timeline.event(TimelineEvent::Press {
                    point,
                    button,
                    double,
                    modifiers,
                });
            }
        } else if (primary || button == MouseButton::Middle)
            && press
            && layout.preview_contains(position)
        {
            self.pane_focus = Some(Pane::Preview);
            if primary && double && self.begin_preview_text_edit(layout.preview, position, false) {
                return Dispatch::Handled;
            }
            let Screen::Editor(editor) = &mut self.screen else {
                return Dispatch::Ignored;
            };
            match editor.preview_event(layout.preview.size(), PointerEvent::Begin(preview_input)) {
                Ok(result) if result.response.handled => {
                    self.ui.gesture = Gesture::Preview(preview_button);
                    self.sync_preview_cursor();
                }
                Ok(_) => return Dispatch::Ignored,
                Err(error) => self.status = error,
            }
        } else {
            return Dispatch::Ignored;
        }
        Dispatch::Handled
    }

    pub(super) fn scroll(&mut self, delta: MouseScrollDelta) {
        let Some(position) = self.ui.pointer.position else {
            return;
        };
        let position = self.ui.trackpad.as_ref().map_or(position, |g| g.origin);
        let (delta, input) = match delta {
            MouseScrollDelta::LineDelta(x, y) => {
                (Vec2::new(x, y) * SCROLL_LINE, TimelineScrollInput::Wheel)
            }
            MouseScrollDelta::PixelDelta(p) => {
                let p = p.to_logical::<f32>(self.window().scale_factor());
                (Vec2::new(p.x, p.y), TimelineScrollInput::Surface)
            }
        };
        self.scroll_at(position, delta, input);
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
        let now = Instant::now();
        if self.ui.touch_text.is_none()
            && let Some(origin) = self.ui.touch_scroll.poll_press(now)
        {
            self.ui.pointer.position = Some(origin);
            self.ui.pointer.pressed = true;
            self.ui.controls.dispatch(ControlEvent::Press(origin));
            return true;
        }
        if let Some((origin, delta)) = self.ui.touch_scroll.advance(now) {
            if self.scroll_axes(origin).is_none() {
                self.cancel_touch_scroll();
                return false;
            }
            self.scroll_at(origin, delta, TimelineScrollInput::Surface);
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
        self.scroll_at(origin, -delta, TimelineScrollInput::Surface);
        true
    }

    fn scroll_at(&mut self, position: Vec2, delta: Vec2, input: TimelineScrollInput) {
        let wheel = matches!(input, TimelineScrollInput::Wheel);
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
        if self.graph_scroll(position, graph_delta, input) {
            return;
        }
        if let Some(Action::Code(id)) = self.ui.controls.hit(position)
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
        {
            if draft.editor.scroll(-delta.x, -delta.y) {
                invalidate_code(editor, self.ui.dialog.as_ref());
            }
            return;
        }
        if self.popup_active() || self.ui.dialog.is_some() {
            self.scroll_panel(position, -delta.y, false);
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
        if self.scroll_panel(position, -delta.y, false)
            || matches!(self.screen, Screen::Launcher(_))
        {
            return;
        }
        let Some(layout) = self.layout() else {
            return;
        };
        let ctrl = self.primary();
        let sample = self.preview_input(position - layout.preview.min, PreviewButton::Other(0), 0);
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
        if let Some(tracks) = layout.tracks.filter(|tracks| tracks.contains(position)) {
            editor
                .timeline
                .event(TimelineEvent::Scroll(TimelineScrollEvent {
                    delta: -delta,
                    ctrl: ctrl && wheel,
                    pointer: Some(position - tracks.min),
                    input,
                }));
        } else if layout.preview_contains(position) {
            let event: PreviewInput = if matches!(input, TimelineScrollInput::Surface) {
                PreviewInput::Trackpad(nori::input::TrackpadGesture {
                    phase: nori::input::TouchPhase::Move,
                    pointer: position - layout.preview.min,
                    pan: delta,
                    scale: 1.0,
                })
            } else {
                PointerEvent::Scroll {
                    input: sample,
                    delta: -delta,
                }
                .into()
            };
            if let Err(error) = editor.preview_event(layout.preview.size(), event) {
                self.status = error;
            }
        }
    }

    fn trackpad_target(&self, point: Vec2) -> Option<TrackpadTarget> {
        if let Some(i) = self.graph_at(point) {
            return Some(TrackpadTarget::Graph(i));
        }
        let layout = self.layout()?;
        if layout.tracks.is_some_and(|tracks| tracks.contains(point))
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

    fn apply_trackpad(
        &mut self,
        target: TrackpadTarget,
        mut gesture: nori::input::TrackpadGesture,
    ) {
        if !gesture.scale.is_finite() || gesture.scale <= 0.0 {
            gesture.scale = 1.0;
        }
        if !gesture.pan.is_finite() {
            gesture.pan = Vec2::ZERO;
        }
        match target {
            TrackpadTarget::Graph(i) => {
                self.graph_trackpad_at(i, gesture);
            }
            TrackpadTarget::Timeline => {
                let Some(tracks) = self.layout().and_then(|l| l.tracks) else {
                    return;
                };
                gesture.pointer = gesture.pointer.clamp(tracks.min, tracks.max) - tracks.min;
                if let Screen::Editor(editor) = &mut self.screen {
                    editor.timeline.event(TimelineEvent::Trackpad(gesture));
                }
            }
            TrackpadTarget::Preview => {
                let Some(layout) = self.layout() else {
                    return;
                };
                gesture.pointer = gesture
                    .pointer
                    .clamp(layout.preview.min, layout.preview.max)
                    - layout.preview.min;
                if let Screen::Editor(editor) = &mut self.screen
                    && let Err(error) =
                        editor.preview_event(layout.preview.size(), PreviewInput::Trackpad(gesture))
                {
                    self.status = error;
                }
            }
        }
    }

    fn finish_trackpad(&mut self, cancelled: bool) {
        if !matches!(self.ui.gesture, Gesture::Trackpad { .. }) {
            return;
        }
        let Gesture::Trackpad { target, anchor, .. } = std::mem::take(&mut self.ui.gesture) else {
            return;
        };
        let point = self.ui.pointer.position.unwrap_or(anchor);
        self.apply_trackpad(
            target,
            nori::input::TrackpadGesture {
                phase: if cancelled {
                    nori::input::TouchPhase::Cancel
                } else {
                    nori::input::TouchPhase::End
                },
                pointer: point,
                pan: Vec2::ZERO,
                scale: 1.0,
            },
        );
    }

    /// Unified native trackpad entry point supporting simultaneous pinch-zoom and two-finger pan.
    fn trackpad_update(&mut self, phase: TouchPhase, pan: Vec2, scale: f64, is_pinch: bool) {
        use nori::input::{TouchPhase as Phase, TrackpadGesture};
        if !self.ui.no_overlay() {
            self.finish_trackpad(true);
            return;
        }
        if matches!(phase, TouchPhase::Cancelled) {
            if is_pinch {
                self.finish_trackpad(true);
            }
            return;
        }
        let (target, anchor) = match self.ui.gesture {
            Gesture::Trackpad { target, anchor } => {
                (target, self.ui.pointer.position.unwrap_or(anchor))
            }
            Gesture::None if is_pinch && !matches!(phase, TouchPhase::Ended) => {
                self.ui.trackpad = None;
                self.clear_momentum();
                self.end_pull(true);
                self.cancel_touch_scroll();
                let Some(point) = self.ui.pointer.position else {
                    return;
                };
                let Some(target) = self.trackpad_target(point) else {
                    return;
                };
                (target, point)
            }
            _ => return,
        };
        let finishing = is_pinch && matches!(phase, TouchPhase::Ended);
        self.ui.gesture = if finishing {
            Gesture::None
        } else {
            Gesture::Trackpad { target, anchor }
        };
        let gesture_phase = match phase {
            TouchPhase::Started if is_pinch => Phase::Begin,
            TouchPhase::Ended if finishing => Phase::End,
            _ => Phase::Move,
        };
        self.apply_trackpad(
            target,
            TrackpadGesture {
                phase: gesture_phase,
                pointer: anchor,
                pan,
                scale,
            },
        );
    }

    pub(super) fn trackpad_pinch(&mut self, delta: f64, phase: TouchPhase) {
        let scale = if delta.is_finite() { delta.exp() } else { 1.0 };
        self.trackpad_update(phase, Vec2::ZERO, scale, true);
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
            self.trackpad_update(event.phase, event.pan, event.scale, true);
        }
        if !self.ui.occluded {
            self.window().request_redraw();
        }
    }

    /// Separate browser-only fallback: browsers lack a native trackpad pinch API
    /// and synthesize pinch gestures as Ctrl + wheel events.
    #[cfg(target_arch = "wasm32")]
    fn browser_wheel_zoom(&mut self, position: Vec2, delta_y: f32) -> bool {
        if !self.ui.modifiers.control_key()
            || !self.ui.no_overlay()
            || delta_y.abs() <= f32::EPSILON
        {
            return false;
        }
        let Some(target) = self.trackpad_target(position) else {
            return false;
        };
        let scale = (f64::from(delta_y) / 200.0).exp();
        self.apply_trackpad(
            target,
            nori::input::TrackpadGesture {
                phase: nori::input::TouchPhase::End,
                pointer: position,
                pan: Vec2::ZERO,
                scale,
            },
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
        let behavior = self.appearance().style.scroll_behavior();
        if self.projects_at(origin)
            && let Screen::Launcher(launcher) = &mut self.screen
        {
            launcher.projects.set_scroll_behavior(behavior);
            if input == nori_ui::ScrollInput::Gesture {
                launcher.projects.scroll(-delta.y, !launcher.refreshing());
            } else {
                launcher
                    .projects
                    .scroll_view(-delta.y, behavior, input, false);
            }
        } else {
            self.scroll_at(origin, delta, TimelineScrollInput::Surface);
        }
    }

    pub(super) fn scroll_gesture(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        self.cancel_touch_scroll();
        if let MouseScrollDelta::PixelDelta(pixels) = delta {
            let logical = pixels.to_logical::<f32>(self.window().scale_factor());
            let pan = Vec2::new(logical.x, logical.y);
            // Browser fallback path: kept separate from native trackpad pan+pinch.
            #[cfg(target_arch = "wasm32")]
            if let Some(position) = self.ui.pointer.position
                && self.browser_wheel_zoom(position, pan.y)
            {
                return;
            }
            // Simultaneous trackpad pan while a pinch gesture is active.
            if matches!(self.ui.gesture, Gesture::Trackpad { .. }) {
                self.trackpad_update(phase, pan, 1.0, false);
                return;
            }
            let begin_momentum = |app: &mut Self| {
                app.ui.trackpad_momentum = true;
                if app.ui.trackpad.take().is_some() {
                    app.end_pull(app.ui.dialog.is_some());
                }
            };
            let begin_touch = |app: &mut Self| {
                app.catch_trackpad();
                app.ui.trackpad = app
                    .ui
                    .pointer
                    .position
                    .map(nori_ui::scale::ScrollGesture::new);
            };
            #[cfg(target_os = "macos")]
            match nori_winit::macos_scroll_phase() {
                Some(nori_winit::MacScrollPhase::Momentum) => begin_momentum(self),
                Some(nori_winit::MacScrollPhase::Touch) => {
                    self.catch_trackpad();
                    if !matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled)
                        && (phase == TouchPhase::Started || self.ui.trackpad.is_none())
                    {
                        begin_touch(self);
                    }
                }
                Some(nori_winit::MacScrollPhase::Wheel) => {
                    self.clear_momentum();
                    if self.ui.trackpad.take().is_some() {
                        self.end_pull(true);
                    }
                }
                None if phase == TouchPhase::Started => {
                    let is_momentum = self
                        .ui
                        .last_trackpad_end
                        .is_some_and(|ended| ended.elapsed() <= Duration::from_millis(80));
                    if is_momentum {
                        begin_momentum(self);
                    } else {
                        begin_touch(self);
                    }
                }
                None => {}
            }
            #[cfg(not(target_os = "macos"))]
            if phase == TouchPhase::Started {
                let is_momentum = self
                    .ui
                    .last_trackpad_end
                    .is_some_and(|ended| ended.elapsed() <= Duration::from_millis(40));
                if is_momentum {
                    begin_momentum(self);
                } else {
                    begin_touch(self);
                }
            }
            if phase != TouchPhase::Cancelled
                && let Some(origin) = self
                    .ui
                    .trackpad
                    .as_ref()
                    .map(|g| g.origin)
                    .or(self.ui.pointer.position)
                && (pan.x != 0. || pan.y != 0.)
            {
                let input = self.scroll_input();
                self.pan(origin, pan, input);
            }
            if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                let was_momentum = self.ui.trackpad_momentum;
                self.ui.last_trackpad_end =
                    (!was_momentum && phase == TouchPhase::Ended).then(Instant::now);
                self.ui.trackpad = None;
                if was_momentum {
                    self.clear_momentum();
                } else {
                    self.end_pull(phase == TouchPhase::Cancelled || self.ui.dialog.is_some());
                }
            }
        } else {
            self.finish_trackpad(false);
            if self.ui.trackpad.take().is_some() {
                self.end_pull(true);
            }
            self.clear_momentum();
            self.scroll(delta);
        }
    }

    pub(super) fn touch(&mut self, touch: Touch, event_loop: &ActiveEventLoop) -> bool {
        use nori::input::{TouchChange, TouchPhase as Phase};
        let point = self.window_host().content_position(touch.location);
        let phase = match touch.phase {
            TouchPhase::Started => Phase::Begin,
            TouchPhase::Moved => Phase::Move,
            TouchPhase::Ended => Phase::End,
            TouchPhase::Cancelled => Phase::Cancel,
        };
        if self.ui.touch_pointer.is_none()
            && self.ui.touch_scroll.owner().is_none()
            && self.ui.canvas_contacts.is_empty()
            && self.graph_touch(TouchChange {
                id: touch.id,
                point,
                phase,
            })
        {
            return true;
        }
        let now = Instant::now();
        let change = TouchChange {
            id: touch.id,
            point,
            phase,
        };
        if let Some(handled) = self.handle_text_touch(change, now, event_loop) {
            return handled;
        }
        if let Some(id) = self.ui.touch_scroll.owner() {
            if touch.id != id {
                return false;
            }
            match touch.phase {
                TouchPhase::Moved => {
                    if let Some(origin) = self.ui.touch_scroll.horizontal_start(point)
                        && (self.ui.controls.switch_at(origin).is_some()
                            || matches!(self.ui.controls.hit(origin),
                            Some(Action::Property(index,_)) if self.inspector_control(index).is_some_and(|control|{
                                property::numeric(control.kind) && control.value_editable()
                            })))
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
                        if let Some(popup) = &mut self.ui.dropdown
                            && let Some(bounds) = popup.state.bounds
                            && popup.state.swipe.drag(point - origin, bounds.height())
                        {
                            return true;
                        }
                        self.pan(origin, delta, nori_ui::ScrollInput::Gesture);
                    } else {
                        return false;
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    let cancelled = touch.phase == TouchPhase::Cancelled;
                    let velocity = self
                        .ui
                        .touch_scroll
                        .release_velocity(now)
                        .unwrap_or_default();
                    let dismiss = self
                        .ui
                        .dropdown
                        .as_mut()
                        .and_then(|popup| popup.state.swipe.end(cancelled, velocity.y));
                    let had_press = self.ui.touch_scroll.take_pressed();
                    let tap = self
                        .ui
                        .touch_scroll
                        .end(cancelled || dismiss.is_some(), now);
                    if dismiss == Some(true) {
                        self.close_dropdown();
                    }
                    self.end_pull(cancelled);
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
                TouchPhase::Started => return false,
            }
            return true;
        }
        if touch.phase == TouchPhase::Started {
            if self.ui.touch_pointer.is_some() || self.ui.touch_text.is_some() {
                return false;
            }
            self.cancel_touch_scroll();
            let canvas = self.layout().and_then(|layout| {
                if !self.ui.no_overlay() {
                    return None;
                }
                if let Some(&(_, owner)) = self.ui.canvas_contacts.first() {
                    let inside = match owner {
                        Pane::Timeline => {
                            layout.tracks.is_some_and(|bounds| bounds.contains(point))
                        }
                        Pane::Preview => layout.preview_contains(point),
                        Pane::Inspector => false,
                    };
                    return inside.then_some(owner);
                }
                if self.ui.controls.hit(point).is_some() {
                    None
                } else if layout.tracks.is_some_and(|bounds| bounds.contains(point)) {
                    Some(Pane::Timeline)
                } else if layout.preview_contains(point) {
                    Some(Pane::Preview)
                } else {
                    None
                }
            });
            if let Some(pane) = canvas {
                if self.ui.canvas_contacts.is_empty() {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                }
                self.ui.canvas_contacts.push((touch.id, pane));
                self.pane_focus = Some(pane);
            } else if !self.ui.canvas_contacts.is_empty() {
                return false;
            } else if (self.projects_at(point)
                || self.scroll_axes(point).is_some()
                // A short sheet has no scrollbar. Its surface still owns a downward drag.
                || self.ui.dropdown.as_ref().is_some_and(|popup| {
                    popup.state.bottom_sheet
                        && popup.state.bounds.is_some_and(|bounds| bounds.contains(point))
                }))
                && !matches!(
                    self.ui.controls.hit(point),
                    Some(
                        Action::Code(_)
                            | Action::Seek(_)
                            | Action::PaintSize
                            | Action::Picker(PickerAction::Adjust(_))
                    )
                )
            {
                if let Some(popup) = &mut self.ui.dropdown {
                    popup
                        .state
                        .swipe
                        .begin(popup.state.bottom_sheet && popup.state.list.offset == 0.);
                }
                self.ui.touch_scroll.begin(touch.id, point, now);
                return false;
            } else {
                self.ui.touch_pointer = Some(touch.id);
            }
        }
        if let Some(index) = self
            .ui
            .canvas_contacts
            .iter()
            .position(|&(id, _)| id == touch.id)
        {
            let pane = self.ui.canvas_contacts[index].1;
            if matches!(phase, Phase::End | Phase::Cancel) {
                self.ui.canvas_contacts.swap_remove(index);
            }
            if pane == Pane::Preview {
                match phase {
                    Phase::Begin if self.ui.canvas_contacts.len() == 1 => {
                        self.ui.last_preview_tap = Some((now, point));
                    }
                    Phase::Begin | Phase::Cancel => {
                        self.ui.last_preview_tap = None;
                    }
                    Phase::Move => {
                        if self.ui.last_preview_tap.is_some_and(|(_, origin)| {
                            origin.distance(point) > nori_ui::text_entry::DOUBLE_TAP_SLOP
                        }) {
                            self.ui.last_preview_tap = None;
                        }
                    }
                    Phase::End => {
                        if let Some((_, origin)) = self.ui.last_preview_tap {
                            self.ui.last_preview_tap = (origin.distance(point)
                                <= nori_ui::text_entry::DOUBLE_TAP_SLOP)
                                .then_some((now, origin));
                        }
                    }
                }
                self.dispatch_preview_touch(change, event_loop);
            } else if let Some(layout) = self.layout()
                && let Screen::Editor(editor) = &mut self.screen
                && let Some(bounds) = layout.tracks
            {
                editor
                    .timeline
                    .event(TimelineEvent::Touch(vec![TouchChange {
                        id: touch.id,
                        point: point - bounds.min,
                        phase,
                    }]));
            }
            return true;
        }
        if self.ui.touch_pointer != Some(touch.id) {
            return false;
        }
        self.motion(point);
        match touch.phase {
            TouchPhase::Started => self.mouse(event_loop, MouseButton::Left, true, false),
            TouchPhase::Ended => {
                self.mouse(event_loop, MouseButton::Left, false, false);
                self.ui.touch_pointer = None;
                self.leave();
            }
            TouchPhase::Cancelled => self.cancel_input(),
            TouchPhase::Moved => {}
        }
        true
    }

    fn end_pull(&mut self, cancelled: bool) {
        if self.ui.no_overlay()
            && let Screen::Launcher(launcher) = &mut self.screen
        {
            launcher.sources.end_gesture(true);
            if launcher.projects.end_gesture(cancelled) {
                launcher.start_pull_refresh();
                self.refresh_catalog();
            }
            return;
        }
        for (_, list) in self.scroll_lists() {
            list.end_gesture(true);
        }
    }

    fn clear_momentum(&mut self) {
        if std::mem::take(&mut self.ui.trackpad_momentum) {
            for (_, list) in self.scroll_lists() {
                list.end_momentum();
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn catch_trackpad(&mut self) {
        let was_momentum = std::mem::take(&mut self.ui.trackpad_momentum);
        if was_momentum || self.ui.trackpad.is_none() {
            for (_, list) in self.scroll_lists() {
                list.catch_scroll();
            }
        }
    }

    fn scroll_input(&self) -> nori_ui::ScrollInput {
        if self.ui.touch_scroll.owner().is_some()
            || (self.ui.trackpad.is_some() && !self.ui.trackpad_momentum)
        {
            nori_ui::ScrollInput::Gesture
        } else if self.ui.trackpad_momentum || self.ui.touch_scroll.animating() {
            nori_ui::ScrollInput::Momentum
        } else {
            nori_ui::ScrollInput::Wheel
        }
    }

    pub(super) fn preview_key(&mut self, key: &Key, pressed: bool, repeat: bool) -> bool {
        if self.pane_focus != Some(Pane::Preview)
            || !self.ui.no_overlay()
            || self
                .ui
                .controls
                .focused()
                .is_some_and(|a| !matches!(a, Action::Paint(_)))
        {
            return false;
        }
        let key = match key {
            Key::Named(NamedKey::Backspace) => PreviewKey::Backspace,
            Key::Named(NamedKey::Delete) => PreviewKey::Delete,
            Key::Named(NamedKey::Escape) => PreviewKey::Escape,
            Key::Named(NamedKey::Enter) => PreviewKey::Enter,
            Key::Named(NamedKey::Space) => PreviewKey::Space,
            Key::Named(NamedKey::Tab) => PreviewKey::Tab,
            Key::Named(NamedKey::Control) => PreviewKey::Control,
            Key::Named(NamedKey::Shift) => PreviewKey::Shift,
            Key::Named(NamedKey::Alt) => PreviewKey::Alt,
            Key::Character(text) if text.chars().count() == 1 => {
                PreviewKey::Character(text.chars().next().unwrap())
            }
            _ => return false,
        };
        let event = KeyboardEvent {
            key,
            modifiers: self.preview_modifiers(),
            repeat,
            state: if pressed {
                KeyState::Pressed
            } else {
                KeyState::Released
            },
        };
        let Some(layout) = self.layout() else {
            return false;
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        match editor.preview_event(layout.preview.size(), PreviewInput::Keyboard(event)) {
            Ok(output) => {
                if pressed
                    && output.response.handled
                    && key == PreviewKey::Escape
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
                self.status = error;
                true
            }
        }
    }

    fn application_shortcut(&mut self, command: Command, event_loop: &ActiveEventLoop) -> bool {
        match command {
            Command::NewProject => self.activate(Action::NewProject, event_loop),
            Command::OpenProject => self.activate(Action::OpenProject, event_loop),
            Command::Preferences => self.activate(Action::Settings, event_loop),
            Command::Shortcuts => self.project_action(project_menu::Action::Shortcuts, event_loop),
            _ => return false,
        }
        true
    }

    pub(super) fn key(
        &mut self,
        event_loop: &ActiveEventLoop,
        key: Key,
        text: Option<&str>,
        repeat: bool,
    ) {
        if self.is_revision() {
            self.revision_key(event_loop, key, repeat);
            return;
        }
        // Keep keyboard commands from changing the target or history mid-gesture.
        if self.ui.gesture.is_scrub() {
            if key == Key::Named(NamedKey::Escape) {
                self.finish_scrub(false);
            }
            return;
        }
        let primary = self.primary();
        let pane_cycle = key == Key::Named(NamedKey::F6)
            && !self
                .ui
                .modifiers
                .intersects(ModifiersState::ALT | ModifiersState::SUPER | ModifiersState::CONTROL);
        if let Some(dialog) = &mut self.ui.dialog
            && matches!(dialog.settings_return, Some(settings::Page::Shortcuts(_)))
            && let Some(apply) = dialog.choices.first_mut()
            && let super::Command::SettingsApply(preferences::remote::SettingsCommand::Shortcut(
                preferences::remote::ShortcutCommand::Set { chord: target, .. },
            )) = &mut apply.action
            && !matches!(
                key,
                Key::Named(NamedKey::Tab | NamedKey::Escape | NamedKey::Enter)
            )
        {
            if pane_cycle {
                dialog.message = "F6 moves focus between panes.".into();
                apply.enabled = false;
            } else if !repeat && let Some(chord) = shortcut(&key, self.ui.modifiers, primary) {
                dialog.message = chord.label(settings::PLATFORM);
                *target = Some(chord.to_string());
                apply.enabled = true;
                self.ui.controls.focus(Some(Action::Choice(0)));
            }
            return;
        }
        if primary
            && !self.ui.modifiers.alt_key()
            && let Key::Character(name) = &key
            && self.clipboard_key(name)
        {
            return;
        }
        if self.graph_key(&key) || self.code_key(&key, text) || self.preview_key(&key, true, repeat)
        {
            return;
        }
        if key == Key::Named(NamedKey::Escape)
            && matches!(
                self.ui.gesture,
                Gesture::Timeline { .. } | Gesture::Divider(_)
            )
        {
            self.cancel_input();
            return;
        }
        if key == Key::Named(NamedKey::Escape)
            && self.accepts_text()
            && !self.code_focused()
            && self
                .input_field()
                .is_some_and(TextField::dismiss_touch_overlay)
        {
            return;
        }
        if self.accepts_text() && self.text_field().is_some_and(|field| field.composing()) {
            return;
        }
        if let Some(index) = self.ui.editing_number() {
            let action = Action::Choice(index);
            match key {
                Key::Named(NamedKey::Escape) => {
                    self.ui.dialog.as_mut().unwrap().number_edit = None;
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    self.finish_number_edit(0);
                    return;
                }
                Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) => {
                    self.finish_number_edit(if key == Key::Named(NamedKey::ArrowUp) {
                        1
                    } else {
                        -1
                    });
                    self.begin_number_edit(action, false);
                    return;
                }
                Key::Named(NamedKey::Tab) => self.finish_number_edit(0),
                Key::Character(ref k) if primary && k.eq_ignore_ascii_case("f") => {
                    self.finish_number_edit(0)
                }
                _ => {
                    self.edit_text(&key, text);
                    return;
                }
            }
        }
        if let Some(Action::Field(i)) = self.ui.controls.focused()
            && key == Key::Named(NamedKey::Enter)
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
        if self.font_key(&key) {
            return;
        }
        if !matches!(self.ui.drag, nori_ui::drag::DragDrop::Idle)
            && key == Key::Named(NamedKey::Escape)
        {
            self.cancel_drag();
            self.ui.cancel_controls();
            self.ui.last_cursor = CursorIcon::Default;
            self.window().set_cursor(CursorIcon::Default);
            return;
        }
        if self.ui.gesture.auto_scroll().is_some() && key == Key::Named(NamedKey::Escape) {
            self.stop_auto_scroll(self.ui.pointer.position);
            return;
        }
        if self.popup_active() {
            if self.accepts_text()
                && !matches!(
                    key,
                    Key::Named(
                        NamedKey::Escape
                            | NamedKey::Tab
                            | NamedKey::ArrowUp
                            | NamedKey::ArrowDown
                            | NamedKey::PageUp
                            | NamedKey::PageDown
                            | NamedKey::Enter
                    )
                )
            {
                self.edit_text(&key, text);
            } else {
                self.dropdown_key(&key, event_loop);
            }
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog
            && let Some(panel) = &dialog.panel
        {
            let find = !panel.pages.is_empty()
                && primary
                && matches!(&key, Key::Character(key) if key.eq_ignore_ascii_case("f"));
            if dialog.navigation == nori_ui::NavigationPage::Detail {
                if find {
                    dialog.navigation = nori_ui::NavigationPage::Sidebar;
                } else if matches!(key, Key::Named(NamedKey::Escape | NamedKey::BrowserBack))
                    || self.ui.modifiers.alt_key() && key == Key::Named(NamedKey::ArrowLeft)
                {
                    self.activate(Action::SettingsBack, event_loop);
                    return;
                }
            }
            if let Some(reverse) = arrow_reverse(&key)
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
                self.ui.controls.focus(Some(Action::Entry));
                if let Some(field) = self.input_field() {
                    field.select_all();
                }
                return;
            }
            if find
                || searching && key == Key::Named(NamedKey::Escape) && self.settings_search_active()
            {
                self.toggle_settings_search();
                if find {
                    self.ui.controls.focus(Some(Action::Entry));
                }
                return;
            }
            if searching
                && self.ui.controls.focused() == Some(Action::Entry)
                && key == Key::Named(NamedKey::Enter)
            {
                self.select_settings_search_result(0);
                return;
            }
        }
        if key == Key::Named(NamedKey::Enter)
            && !primary
            && self.accepts_text()
            && !self.code_focused()
            && self.text_field().is_some_and(TextField::is_multiline)
        {
            self.edit_text(&key, text);
            return;
        }
        if self.ui.dialog.is_none()
            && self.accepts_text()
            && !self.code_focused()
            && matches!(self.screen, Screen::Editor(_))
        {
            match key {
                Key::Named(NamedKey::Escape)
                    if self.ui.controls.focused() == Some(Action::MediaSearch)
                        && self
                            .text_field()
                            .is_some_and(|field| !field.text().is_empty()) =>
                {
                    self.clear_search();
                    return;
                }
                Key::Named(NamedKey::Escape) => {
                    let commit = self.ui.controls.focused() == Some(Action::PreviewText);
                    self.finish_edit(commit);
                    self.ui.controls.focus(None);
                    self.update_ime();
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                    self.update_ime();
                    return;
                }
                Key::Named(NamedKey::Tab) => self.finish_edit(true),
                _ => {
                    if matches!(key, Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown))
                        && let Screen::Editor(editor) = &mut self.screen
                        && let Some(edit) = &mut editor.property_edit
                    {
                        edit.step(key == Key::Named(NamedKey::ArrowUp));
                        return;
                    }
                    self.edit_text(&key, text);
                    return;
                }
            }
        }
        if key == Key::Named(NamedKey::Escape) {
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
                self.dismiss(event_loop);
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
            if let Some(chord) = shortcut(&key, self.ui.modifiers, primary)
                && let Some(command) = shortcuts::resolve_in_focus(
                    &self.preferences,
                    Focus::Editor,
                    settings::PLATFORM,
                    chord,
                )
                && self.application_shortcut(command, event_loop)
            {
                return;
            }
            if key == Key::Named(NamedKey::F5) {
                self.refresh_catalog();
                return;
            }
            if primary && matches!(&key, Key::Character(value) if value.eq_ignore_ascii_case("f")) {
                self.ui.controls.focus(Some(Action::Search));
                return;
            }
            if self.search_focused() && !matches!(key, Key::Named(NamedKey::Tab | NamedKey::Enter))
            {
                self.edit_text(&key, text);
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
            self.pane_focus = nori::navigation::cycle(
                &panes[..len],
                self.pane_focus,
                self.ui.modifiers.shift_key(),
            );
            self.ui.controls.focus(None);
            return;
        }
        if self.ui.dialog.is_none()
            && key == Key::Named(NamedKey::Tab)
            && primary
            && self
                .layout()
                .is_some_and(|layout| layout.inspector.is_some())
        {
            if let Screen::Editor(editor) = &self.screen {
                let count = editor.document.categories.len().max(1);
                let next = (self.inspector_tab
                    + if self.ui.modifiers.shift_key() {
                        count - 1
                    } else {
                        1
                    })
                    % count;
                self.activate(Action::Category(next), event_loop);
            }
            self.pane_focus = Some(Pane::Inspector);
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog
            && matches!(key, Key::Named(NamedKey::PageDown | NamedKey::PageUp))
        {
            let sidebar = dialog.search_scroll.bounds().is_some()
                && (dialog.navigation == nori_ui::NavigationPage::Sidebar
                    || self
                        .ui
                        .controls
                        .focused()
                        .is_some_and(|a| a == Action::Entry || dialog.sidebar_action(a)));
            let scroll = dialog.scroll_target(sidebar);
            if let Some(bounds) = scroll.bounds() {
                let direction = if key == Key::Named(NamedKey::PageDown) {
                    1.
                } else {
                    -1.
                };
                scroll.scroll(
                    direction * bounds.height() * nori_ui::scrollbar::PAGE as f32,
                    false,
                );
                return;
            }
        }
        if key == Key::Named(NamedKey::Tab) {
            if let Some(dialog) = &mut self.ui.dialog
                && !dialog.focus_order.is_empty()
            {
                let next = self.ui.controls.focus_next_in(
                    dialog
                        .focus_order
                        .iter()
                        .filter(|t| t.tab_stop)
                        .map(|t| t.action),
                    self.ui.modifiers.shift_key(),
                );
                dialog.reveal_focus(next);
                if let Some(action) = next {
                    self.begin_number_edit(action, false);
                }
                return;
            }
            if let Some(action) = self.focus_next() {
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
            && let Some(reverse) = arrow_reverse(&key)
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
        {
            let direction = match key {
                Key::Named(NamedKey::ArrowLeft) => Some("left"),
                Key::Named(NamedKey::ArrowRight) => Some("right"),
                Key::Named(NamedKey::ArrowUp) => Some("up"),
                Key::Named(NamedKey::ArrowDown) => Some("down"),
                _ => None,
            };
            if let Some(direction) = direction {
                dialog.update_color(|p| p.arrow(axis, direction));
                return;
            }
        }
        if let Some(Action::Seek(player)) = self.ui.controls.focused()
            && self.seek_key(player, &key)
        {
            return;
        }
        if !repeat
            && (key == Key::Named(NamedKey::Enter)
                || key == Key::Named(NamedKey::Space) && !self.accepts_text())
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
                        } else if self.is_loading() && key == Key::Named(NamedKey::Enter) {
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
                self.edit_text(&key, text);
            }
            return;
        }
        let pos = self.ui.pointer.position;
        let layout = self.layout();
        let focus = match self.pane_focus {
            Some(Pane::Inspector) => Focus::Editor,
            Some(Pane::Preview) => Focus::Preview,
            Some(Pane::Timeline) => Focus::Timeline,
            None if pos
                .zip(layout.as_ref().and_then(|layout| layout.tracks))
                .is_some_and(|(point, rect)| rect.contains(point)) =>
            {
                Focus::Timeline
            }
            None => Focus::Preview,
        };
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        let Some(chord) = shortcut(&key, self.ui.modifiers, primary) else {
            return;
        };
        let Some(command) = shortcuts::resolve_in_focus(
            &editor.session.preferences,
            focus,
            settings::PLATFORM,
            chord,
        ) else {
            return;
        };
        let action = match command {
            Command::NewProject
            | Command::OpenProject
            | Command::Preferences
            | Command::Shortcuts => {
                self.application_shortcut(command, event_loop);
                return;
            }
            Command::Save | Command::SaveAs | Command::Undo | Command::Redo => {
                self.project_action(
                    match command {
                        Command::Save => project_menu::Action::Save,
                        Command::SaveAs => project_menu::Action::SaveAs,
                        Command::Undo => project_menu::Action::Undo,
                        _ => project_menu::Action::Redo,
                    },
                    event_loop,
                );
                return;
            }
            Command::Export => Action::Export,
            Command::Inspector => Action::Inspector,
            Command::Timeline => Action::Timeline,
            Command::Fullscreen => Action::Fullscreen,
            Command::Close | Command::Quit => Action::Window(window::Command::Close),
            Command::PlayPause if repeat => return,
            Command::PlayPause
            | Command::PreviousFrame
            | Command::NextFrame
            | Command::StepPlayback => {
                shrimply_editor_state::shortcuts::playback(&editor.session.player_state, command);
                return;
            }
            Command::Copy
            | Command::Cut
            | Command::Paste
            | Command::ReplaceProperties
            | Command::Group
            | Command::Ungroup
            | Command::Split
            | Command::SplitLeft
            | Command::RippleTrim
            | Command::Delete
            | Command::RippleCut
            | Command::Zoom => {
                let result = editor
                    .timeline
                    .key_action(KeyAction::from_shortcut(command));
                self.timeline_result(result);
                return;
            }
            Command::Import => {
                self.open_path(PathAction::ImportBin);
                return;
            }
            Command::CopyPreviewText => {
                if let Some(text) = editor.preview_selection() {
                    self.submit_clipboard(clipboard::Request::Write(
                        clipboard::CopyText::Selection(text),
                    ));
                }
                return;
            }
        };
        self.activate(action, event_loop);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn drop_path(&mut self, path: PathBuf) {
        if let Some(field) = self
            .ui
            .dialog
            .as_mut()
            .and_then(|dialog| dialog.input.as_mut())
        {
            *field = TextField::new(path.display().to_string());
            return;
        }
        let layout = self.layout();
        let point = self.ui.pointer.position;
        let result = match &mut self.screen {
            Screen::Launcher(_) => {
                self.launch_editor(path);
                Ok(())
            }
            Screen::Editor(editor) => {
                let tracks = layout.and_then(|layout| layout.tracks);
                if let Some((point, tracks)) = point
                    .zip(tracks)
                    .filter(|(point, tracks)| tracks.contains(*point))
                {
                    editor
                        .timeline
                        .enqueue_external_files(vec![path], Some(point - tracks.min))
                        .map(|started| self.confirm_remux(started))
                } else {
                    editor.add_bin_files(vec![path])
                }
            }
            Screen::Loading(_) | Screen::Revision(_) => return,
        };
        self.report_err(result);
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
            self.scroll_panel(target.bounds.center(), target.reveal_y, true);
        }
    }

    pub(super) fn scroll_lists(
        &mut self,
    ) -> impl Iterator<Item = (&'static str, &mut nori_ui::VirtualList)> {
        let lists = if let Some(popup) = self.ui.active_dropdown_mut() {
            [Some(("Options", &mut popup.state.list)), None, None]
        } else if let Some(dialog) = &mut self.ui.dialog {
            [
                Some(("Sidebar", &mut dialog.search_scroll)),
                Some(("Content", &mut dialog.scroll)),
                None,
            ]
        } else {
            match &mut self.screen {
                Screen::Launcher(launcher) => [
                    Some(("Sources", &mut launcher.sources)),
                    Some(("Projects", &mut launcher.projects)),
                    None,
                ],
                Screen::Editor(editor) => [
                    Some(("Inspector", &mut self.inspector_scroll)),
                    Some(("Preview controls", &mut editor.layers.playback.scroll)),
                    editor.scope.element_list().map(|list| ("Elements", list)),
                ],
                #[cfg(not(target_arch = "wasm32"))]
                Screen::Revision(revision) => [
                    Some(("Preview controls", &mut revision.controls.scroll)),
                    None,
                    None,
                ],
                #[cfg(not(target_arch = "wasm32"))]
                Screen::Loading(_) => [None, None, None],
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

    fn scroll_panel(&mut self, position: Vec2, delta: f32, reveal: bool) -> bool {
        let behavior = self.appearance().style.scroll_behavior();
        let input = self.scroll_input();
        let programmatic = reveal || self.ui.gesture.auto_scroll().is_some();
        let Some(list) = self.scroll_target(Some(position)) else {
            return false;
        };
        list.scroll_view(delta, behavior, input, programmatic);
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
            && let Some(t) =
                self.ui
                    .controls
                    .drag_slider(position, self.ui.modifiers.shift_key(), page)
        {
            self.set_paint_size(minimum + span * t);
        }
    }

    pub(super) fn paint_size(
        &self,
    ) -> Option<&shrimply_preview_interaction_nori::surface::paint_toolbar::Size> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(&editor.paint.as_ref()?.size)
    }

    pub(super) fn step_paint_size(&mut self, steps: i32) {
        use shrimply_project_document::project::{PAINT_PREVIEW_STATE, PaintPreviewState};
        if let Screen::Editor(editor) = &self.screen
            && let Some(state) = editor
                .surface
                .extension::<PaintPreviewState>(PAINT_PREVIEW_STATE)
        {
            self.set_paint_size(state.stepped_size(steps));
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

    fn dropdown_key(&mut self, key: &Key, event_loop: &ActiveEventLoop) {
        if matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::Escape))
            && self.ui.dropdown.as_mut().is_some_and(dropdown::Popup::back)
        {
            return;
        }
        if matches!(key, Key::Named(NamedKey::Escape))
            || matches!(key, Key::Named(NamedKey::Tab))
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
            if matches!(key, Key::Named(NamedKey::Enter | NamedKey::Space)) {
                self.close_dropdown();
                return;
            }
            let value = match SliderMove::from_key(key, self.ui.modifiers.control_key(), true) {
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
        let movement = match key {
            Key::Named(NamedKey::Tab) if self.ui.modifiers.shift_key() => Move::Previous,
            Key::Named(NamedKey::ArrowDown | NamedKey::Tab) => Move::Next,
            Key::Named(NamedKey::ArrowUp) => Move::Previous,
            Key::Named(NamedKey::PageUp) => Move::PageUp,
            Key::Named(NamedKey::PageDown) => Move::PageDown,
            Key::Named(NamedKey::Home) => Move::First,
            Key::Named(NamedKey::End) => Move::Last,
            Key::Named(NamedKey::Enter | NamedKey::Space) => Move::Activate,
            Key::Named(NamedKey::ArrowRight) => Move::OpenSubmenu,
            Key::Character(prefix) => Move::Prefix(prefix),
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

    fn focus_next(&mut self) -> Option<Action> {
        self.ui.controls.dispatch(ControlEvent::FocusNext {
            reverse: self.ui.modifiers.shift_key(),
        });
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
        Some(Transport {
            state: &editor.session.player_state,
            range: match player {
                Player::Main => None,
                Player::Inspect | Player::Waveform => Some(editor.inspection.as_ref()?.range?),
            },
        })
    }

    fn end_transport(&mut self) {
        if matches!(self.ui.gesture, Gesture::Seek(_) | Gesture::StepRepeat(..))
            && let Gesture::Seek(mut seek) = std::mem::take(&mut self.ui.gesture)
        {
            seek.flush();
        }
    }

    pub(super) fn repeat_step(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let Gesture::StepRepeat(action, next) = self.ui.gesture else {
            return false;
        };
        if self.ui.controls.captured() != Some(action) {
            self.ui.gesture = Gesture::None;
            return false;
        }
        let now = Instant::now();
        if now < next {
            return false;
        }
        self.ui.gesture = Gesture::StepRepeat(action, now + STEP_REPEAT_TICK);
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
                .drag_slider(position, self.ui.modifiers.shift_key(), seek.page)
        else {
            return;
        };
        seek.pending = Some((fraction * seek.end as f32).round() as u64);
    }

    fn seek_key(&self, player: Player, key: &Key) -> bool {
        let Some(transport) = self.transport(player) else {
            return false;
        };
        let (frame, end) = transport.frames();
        let next = match SliderMove::from_key(key, self.ui.modifiers.control_key(), false) {
            Some(SliderMove::Start) => 0,
            Some(SliderMove::End) => end,
            Some(SliderMove::Step(steps)) => frame.saturating_add_signed(steps.into()),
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

    fn revision_key(&mut self, event_loop: &ActiveEventLoop, key: Key, repeat: bool) {
        if self.seek_key(Player::Main, &key) {
            return;
        }
        let action = match key {
            Key::Named(NamedKey::Tab) => {
                self.focus_next();
                return;
            }
            _ if repeat => return,
            Key::Character(ref c) if self.primary() && c.eq_ignore_ascii_case("w") => {
                self.activate(Action::Window(window::Command::Close), event_loop);
                return;
            }
            Key::Named(NamedKey::Space | NamedKey::Enter) => self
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

fn arrow_reverse(key: &Key) -> Option<bool> {
    match key {
        Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => Some(true),
        Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) => Some(false),
        _ => None,
    }
}

fn shortcut(key: &Key, modifiers: ModifiersState, primary: bool) -> Option<Chord> {
    let key = match key {
        Key::Character(text) => text.chars().next()?,
        Key::Named(NamedKey::Space) => ' ',
        Key::Named(NamedKey::ArrowLeft) => shortcuts::LEFT,
        Key::Named(NamedKey::ArrowRight) => shortcuts::RIGHT,
        Key::Named(NamedKey::Backspace) => '\u{8}',
        Key::Named(NamedKey::Delete) => '\u{7f}',
        Key::Named(NamedKey::ArrowUp) => shortcuts::UP,
        Key::Named(NamedKey::ArrowDown) => shortcuts::DOWN,
        Key::Named(NamedKey::PageDown) => shortcuts::PAGE_DOWN,
        Key::Named(NamedKey::PageUp) => shortcuts::PAGE_UP,
        Key::Named(NamedKey::Home) => shortcuts::HOME,
        Key::Named(NamedKey::End) => shortcuts::END,
        Key::Named(k) if (NamedKey::F1..=NamedKey::F24).contains(k) => {
            char::from_u32(u32::from(shortcuts::F1) + (*k as u32 - NamedKey::F1 as u32))?
        }
        _ => return None,
    };
    Chord::new(
        key,
        shortcuts::Modifiers {
            primary,
            secondary: if cfg!(target_os = "macos") {
                modifiers.control_key()
            } else {
                modifiers.super_key()
            },
            alt: modifiers.alt_key(),
            shift: modifiers.shift_key(),
        },
    )
}
