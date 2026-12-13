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

    fn scroll_target(
        &mut self,
        sidebar: bool,
    ) -> (
        &mut nori_ui::ScrollOverlay,
        &mut nori::virtual_list::VirtualList,
    ) {
        if sidebar {
            (&mut self.search_bar, &mut self.search_scroll)
        } else {
            (&mut self.scrollbar, &mut self.scroll)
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
        let (bar, scroll) = self.scroll_target(self.sidebar_action(target.action));
        if let Some(bounds) = bar.bounds() {
            let first = (range.end - bounds.height()).min(range.start);
            scroll.offset = scroll
                .offset
                .clamp(first, range.start)
                .clamp(0., bar.max_offset());
        }
    }
}

impl App {
    fn timeline_modifiers(&self) -> TimelineModifiers {
        TimelineModifiers {
            ctrl: self.primary(),
            shift: self.ui.modifiers.shift_key(),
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
        [
            (self.ui.modifiers.shift_key(), PreviewModifiers::SHIFT),
            (self.ui.modifiers.control_key(), PreviewModifiers::CONTROL),
            (self.ui.modifiers.alt_key(), PreviewModifiers::ALT),
            (self.ui.modifiers.super_key(), PreviewModifiers::META),
        ]
        .into_iter()
        .filter(|(active, _)| *active)
        .fold(PreviewModifiers::NONE, |result, (_, modifier)| {
            result | modifier
        })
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
            || self.ui.pointer_lock.is_some()
        {
            return;
        }
        if self.ui.scrub.as_ref().is_some_and(property::Scrub::moved) {
            self.ui.pointer_lock = self.window_host().lock_pointer(point);
            return;
        }
        if !matches!(self.ui.timeline_capture, Some(PointerButton::Middle)) {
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
        let Some(lock) = self
            .ui
            .window
            .as_ref()
            .and_then(|window| window.lock_pointer(point))
        else {
            return;
        };
        // Same GDK asset and hotspot as components-gtk::cursor. The bitmap
        // keeps a single GPU identity across grabs.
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
        self.ui.pointer_lock = Some(lock);
    }

    pub(super) fn relative_motion(&mut self, delta: Vec2) {
        if self.ui.scrub.is_some() {
            self.scrub_property(delta.x);
        } else if let Screen::Editor(editor) = &mut self.screen {
            editor
                .timeline
                .event(TimelineEvent::RelativeMotion { delta });
        }
    }

    fn release_timeline_pointer(&mut self) {
        if self.ui.scrub.is_some() {
            return;
        }
        if let Some(mut lock) = self.ui.pointer_lock.take()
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
        let layout = self.layout();
        if self.ui.preview_capture.is_none()
            && self.ui.dialog.is_none()
            && let Some(layout) = &layout
            && previous.is_some_and(|p| layout.preview.contains(p))
            && !layout.preview.contains(position)
        {
            self.leave_preview();
        }
        if self.ui.divider.is_none()
            && self.ui.controls.captured().is_none()
            && self.ui.timeline_capture.is_none()
            && self.ui.preview_capture.is_none()
            && self.ui.auto_scroll.is_none()
            && self.ui.scrub.is_none()
            && self.graph_motion(position)
        {
            return;
        }
        if self.ui.controls.captured() == Some(Action::PaintSize) {
            self.drag_paint_size(position);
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
        if self.ui.seeking.is_some() {
            self.seek_at(position);
            return;
        }
        if self.is_revision() {
            return;
        }
        if let Some(scroll) = &mut self.ui.auto_scroll {
            scroll.motion(position);
            self.window().set_cursor(CursorIcon::AllScroll);
            return;
        }
        if self
            .ui
            .dropdown
            .as_ref()
            .is_some_and(|popup| popup.closed.is_none())
        {
            let cursor = if self.text_motion(position) {
                CursorIcon::Text
            } else {
                CursorIcon::Default
            };
            self.window().set_cursor(cursor);
            return;
        }
        let (bar, scroll) = self.scroll_overlay(None);
        if bar.drag(position, scroll) {
            return;
        }
        if self.ui.divider.is_none()
            && self.ui.preview_capture.is_none()
            && self.ui.timeline_capture.is_none()
            && self.text_motion(position)
        {
            self.ui.text_cursor = true;
            self.window().set_cursor(CursorIcon::Text);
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
        if self.ui.auto_scroll.is_none()
            && self.ui.divider.is_none()
            && self.ui.preview_capture.is_none()
            && self.ui.timeline_capture.is_none()
            && let Some(Action::Code(id)) = code
        {
            self.code_pointer(id, position, TouchPhase::Moved);
            self.window().set_cursor(CursorIcon::Text);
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
            self.window().set_cursor(cursor);
            return;
        }
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref())
            && let Some(drag) = &self.ui.divider
        {
            if let Some(split) = layout.handle(drag.panel).filter(|s| s.axis == drag.axis) {
                let leading = drag.drag.position(split.bounds(), position);
                *drag.value(editor) = layout.position(drag.panel, split, leading);
            }
            return;
        }
        let modifiers = self.timeline_modifiers();
        let input = self.preview_input(
            position
                - layout
                    .as_ref()
                    .map_or(Vec2::ZERO, |layout| layout.preview.min),
            self.ui.preview_capture.unwrap_or(PreviewButton::Other(0)),
            0,
        );
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(split) = &layout.scopes {
                let rect = split.trailing;
                editor.scope.hover(
                    rect.contains(position).then_some(position.y - rect.top()),
                    rect.height(),
                );
            }
            if let Some(tracks) = layout.tracks {
                if tracks.contains(position) || self.ui.timeline_capture.is_some() {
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
            if (layout.preview.contains(position)
                && !(layout.overlay && layout.inspector.is_some()))
                || self.ui.preview_capture.is_some()
            {
                let event = if self.ui.preview_capture.is_some() {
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
        self.window().set_cursor(cursor);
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
        if self.ui.timeline_capture.is_none()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.timeline.event(TimelineEvent::Leave);
        }
        if self.ui.preview_capture.is_none() {
            self.leave_preview();
        }
    }

    fn sync_preview_cursor(&mut self) {
        let cursor = self.preview_cursor(CursorIcon::Default);
        self.window().set_cursor(cursor);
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
        self.window().set_cursor(CursorIcon::Default);
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Some(layout) = self.layout()
            && let Screen::Editor(editor) = &mut self.screen
        {
            let _ = editor.preview_event(layout.preview.size(), PointerEvent::Leave);
        }
    }

    pub(super) fn cancel_input(&mut self) {
        self.release_timeline_pointer();
        self.cancel_graph();
        if let Some(Action::Code(id)) = self.ui.controls.captured() {
            self.code_pointer(id, Vec2::ZERO, TouchPhase::Cancelled);
        }
        self.finish_scrub(false);
        self.ime(winit::event::Ime::Disabled);
        self.cancel_drag();
        self.ui.controls.dispatch(ControlEvent::Cancel);
        self.end_pull(true);
        self.ui.touch_scroll = Default::default();
        self.ui.trackpad = None;
        self.ui.canvas_contacts.clear();
        self.ui.touch_pointer = None;
        self.ui.auto_scroll = None;
        self.text_release();
        self.ui.pointer.pressed = false;
        self.ui.pointer.position = None;
        self.scroll_overlay(None).0.end();
        self.end_transport();
        if self.ui.presenter.is_some() {
            return;
        }
        if std::mem::take(&mut self.ui.cursor_hidden) {
            self.window().set_cursor_visible(true);
        }
        if let Screen::Editor(editor) = &mut self.screen {
            if let Some(divider) = self.ui.divider.take() {
                *divider.value(editor) = divider.original;
            }
            self.ui.timeline_capture = None;
            editor.timeline.event(TimelineEvent::Cancel);
            editor.cancel_preview();
        }
        self.ui.preview_capture = None;
    }

    pub(super) fn mouse(
        &mut self,
        event_loop: &ActiveEventLoop,
        button: MouseButton,
        press: bool,
        native: bool,
    ) {
        if press {
            self.ui.touch_scroll = Default::default();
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
        if primary && !press && (self.ui.seeking.is_some() || self.ui.step_repeat.is_some()) {
            self.end_transport();
            self.ui.controls.dispatch(ControlEvent::Cancel);
            return;
        }
        if primary && !press && self.text_release() {
            return;
        }
        if primary
            && !press
            && let Some(divider) = self.ui.divider.take()
        {
            if divider.panel != crate::editor::Panel::Scopes
                && let Screen::Editor(editor) = &mut self.screen
                && let Err(error) = editor.save_view()
            {
                self.report(error);
            }
            return;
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
            && let Some(scroll) = &self.ui.auto_scroll
        {
            if scroll.stop_on_release() {
                self.ui.auto_scroll = None;
                self.motion(position);
            }
            return;
        }
        if press && self.ui.auto_scroll.take().is_some() {
            self.motion(position);
            return;
        }
        if press
            && self.ui.dialog.is_none()
            && self.ui.dropdown.is_none()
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
        // AdwFloatingSheet's dimming widget is itself a GtkWindowHandle.
        // Give it the same gestures as the title bar, underneath interactive children.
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
            self.ui.auto_scroll = result.auto_scroll(position, || self.scroll_axes(position));
            if self.ui.auto_scroll.is_some() {
                self.window().set_cursor(CursorIcon::AllScroll);
            }
            return;
        }
        let control_event = if press {
            ControlEvent::Press(position)
        } else {
            ControlEvent::Release(position)
        };
        if let Some(popup) = self
            .ui
            .dropdown
            .as_ref()
            .filter(|popup| popup.closed.is_none())
        {
            if press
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
            } else if primary && press && self.text_press(position) {
                return;
            } else if primary
                && let Dispatch::Activate(
                    action @ (Action::DropdownOption(_) | Action::ClearSearch),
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
        if primary {
            let (bar, scroll) = self.scroll_overlay(press.then_some(position));
            if if press {
                bar.begin(position, scroll)
            } else {
                bar.end()
            } {
                return;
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
            if self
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
                self.ui.divider = Some(divider);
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
                && !(layout.overlay && layout.inspector.is_some())
                && (layout.preview.contains(position)
                    || layout.rail.is_some_and(|rail| rail.contains(position)))
                && let Screen::Editor(editor) = &self.screen
            {
                use shrimply_preview_render_core::playback::toolbar;
                #[cfg(not(target_arch = "wasm32"))]
                let can_capture = editor.frame.is_some() && self.can_capture();
                #[cfg(target_arch = "wasm32")]
                let can_capture = false;
                let choices = toolbar::context_menu(
                    &editor.session.preferences,
                    cfg!(not(target_arch = "wasm32")),
                )
                .into_iter()
                .map(|item| Choice {
                    selected: item.checked.unwrap_or(false),
                    enabled: item.checked.is_some() || can_capture,
                    ..Choice::new(item.label, super::Command::Preview(item.action))
                        .selector(item.action.id())
                })
                .collect();
                self.command_menu(
                    MenuAnchor::Context(position, None),
                    choices,
                    Default::default(),
                );
                return;
            }
            if !layout.overlay
                && let Some(split) = &layout.scopes
                && split.trailing.contains(position)
                && let Screen::Editor(editor) = &mut self.screen
            {
                #[cfg(not(target_arch = "wasm32"))]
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
                            Some(Choice {
                                selected: mode == active,
                                ..Choice::new(
                                    mode.menu_label(context)?,
                                    super::Command::Scope(mode),
                                )
                            })
                        })
                        .collect();
                    self.context_menu(Action::Scopes, position, choices);
                }
                return;
            }
        }
        if primary {
            if press {
                let hit = self.ui.controls.hit(position);
                if let Some((index, _)) =
                    self.ui.dialog.as_ref().and_then(|d| d.number_edit.as_ref())
                    && hit != Some(Action::Choice(*index))
                {
                    self.finish_number_edit(0);
                }
                if let Some(action @ Action::Choice(_)) = hit {
                    self.begin_number_edit(action, true);
                }
                if self.text_press(position) {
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
                                self.ui.scrub = property::Scrub::begin(
                                    editor,
                                    self.inspector_tab,
                                    index,
                                    axis,
                                    position.x,
                                );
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
                            Some(action @ (Action::Previous(player) | Action::Next(player))) => {
                                let delta = if action == Action::Next(player) {
                                    1
                                } else {
                                    -1
                                };
                                self.ui.step_repeat=Some((player,delta,Instant::now()+shrimply_preview_render_core::playback::toolbar::STEP_REPEAT_TICK));
                                self.activate(action, event_loop);
                            }
                            Some(Action::Seek(player)) => {
                                self.ui.controls.focus(Some(Action::Seek(player)));
                                self.ui.seeking = self
                                    .transport(player)
                                    .map(|transport| transport.begin_seek(player));
                                self.seek_at(position);
                            }
                            _ => {}
                        }
                    }
                    return;
                }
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
        if self.ui.dialog.is_some()
            || self
                .ui
                .dropdown
                .as_ref()
                .is_some_and(|p| p.closed.is_none())
        {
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
        if self.ui.preview_capture.is_some() {
            if !press && self.ui.preview_capture == Some(preview_button) {
                self.ui.preview_capture = None;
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
        if let Some(captured) = self.ui.timeline_capture {
            if !press
                && timeline_button.is_some_and(|button| {
                    std::mem::discriminant(&button) == std::mem::discriminant(&captured)
                })
            {
                self.ui.timeline_capture = None;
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
                self.ui.timeline_capture = Some(button);
                editor.timeline.event(TimelineEvent::Press {
                    point,
                    button,
                    double,
                    modifiers,
                });
            }
        } else if (primary || button == MouseButton::Middle)
            && press
            && layout.preview.contains(position)
            && !(layout.overlay && layout.inspector.is_some())
        {
            self.pane_focus = Some(Pane::Preview);
            match editor.preview_event(layout.preview.size(), PointerEvent::Begin(preview_input)) {
                Ok(result) if result.response.handled => {
                    self.ui.preview_capture = Some(preview_button);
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

    fn scroll_axes(&self, position: Vec2) -> Option<ScrollAxes> {
        let vertical = |available: bool| available.then_some(ScrollAxes::Vertical);
        if let Some(popup) = self
            .ui
            .dropdown
            .as_ref()
            .filter(|popup| popup.closed.is_none())
        {
            return vertical(
                popup.state.bounds?.contains(position)
                    && popup.state.can_scroll(popup.choices.len()),
            );
        }
        if let Some(dialog) = &self.ui.dialog {
            return vertical(
                dialog.scrollbar.contains(position) || dialog.search_bar.contains(position),
            );
        }
        if let Screen::Launcher(launcher) = &self.screen {
            let layout = self.launcher_layout(self.logical_size());
            return vertical(
                layout.project_viewport.contains(position)
                    && launcher.model.project_count() as f32 * layout.project_stride
                        > layout.projects.height()
                    || !layout.compact
                        && layout.sources.contains(position)
                        && launcher.model.sources().count() as f32 * layout.source_stride
                            > layout.sources.height(),
            );
        }
        if self
            .text_hit(position)
            .and_then(|a| self.named_field(a))
            .is_some_and(TextField::can_scroll)
        {
            return Some(ScrollAxes::Vertical);
        }
        if let Some(Action::Code(id)) = self.ui.controls.hit(position) {
            return self.code_field(id)?.axes;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Screen::Revision(revision) = &self.screen {
            return vertical(revision.controls.scrollable_at(position));
        }
        let layout = self.layout()?;
        if layout
            .inspector
            .is_some_and(|split| split.split.leading.contains(position))
        {
            return vertical(self.inspector_limit > 0.);
        }
        if layout.rail.is_some_and(|rail| rail.contains(position))
            && let Screen::Editor(editor) = &self.screen
        {
            return vertical(editor.layers.playback.scrollable_at(position));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !layout.overlay
            && let Some(split) = layout.scopes
            && split.trailing.contains(position)
            && let Screen::Editor(editor) = &self.screen
        {
            return vertical(editor.scope.can_scroll(split.trailing.height()));
        }
        None
    }

    pub(super) fn advance_scroll(&mut self) -> bool {
        if let Some((origin, delta)) = self.ui.touch_scroll.advance(Instant::now()) {
            if self.scroll_axes(origin).is_none() {
                self.ui.touch_scroll = Default::default();
                return false;
            }
            self.scroll_at(origin, delta, TimelineScrollInput::Surface);
            return true;
        }
        let Some(origin) = self
            .ui
            .auto_scroll
            .as_ref()
            .map(nori_ui::AutoScroll::origin)
        else {
            return false;
        };
        if self.scroll_axes(origin).is_none() {
            self.ui.auto_scroll = None;
            self.window().set_cursor(CursorIcon::Default);
            return true;
        }
        let delta = self
            .ui
            .auto_scroll
            .as_mut()
            .expect("active autoscroll")
            .advance(self.ui.pointer.position, Instant::now());
        if delta == Vec2::ZERO {
            return false;
        }
        self.scroll_at(origin, -delta, TimelineScrollInput::Surface);
        true
    }

    fn scroll_at(&mut self, position: Vec2, delta: Vec2, input: TimelineScrollInput) {
        let graph_delta = if matches!(input, TimelineScrollInput::Wheel) {
            delta / SCROLL_LINE
        } else {
            delta
        };
        if let Some((action, amount)) = self.ui.controls.slider_scroll(
            position,
            graph_delta,
            matches!(input, TimelineScrollInput::Wheel),
            self.ui.trackpad.as_mut(),
        ) {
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
        if let Some(popup) = self
            .ui
            .dropdown
            .as_mut()
            .filter(|popup| popup.closed.is_none())
        {
            if popup
                .state
                .bounds
                .is_some_and(|bounds| bounds.contains(position))
            {
                popup.state.scroll(-delta.y, popup.choices.len());
            }
            return;
        }
        let style = self.appearance().style;
        if let Some(dialog) = &mut self.ui.dialog {
            let pulling = self.ui.touch_scroll.owner().is_some() || self.ui.trackpad.is_some();
            let (bar, scroll) = dialog.scroll_target(dialog.search_bar.contains(position));
            if bar.contains(position) {
                scroll.scroll_view(
                    -delta.y,
                    bar.max_offset(),
                    style.scroll_behavior(),
                    pulling,
                    self.ui.auto_scroll.is_some(),
                );
            }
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
        if matches!(self.screen, Screen::Launcher(_)) {
            let layout = self.launcher_layout(self.logical_size());
            if layout.project_viewport.contains(position) {
                self.scroll_projects(-delta.y, false);
            } else if !layout.compact
                && layout.sources.contains(position)
                && let Screen::Launcher(launcher) = &mut self.screen
            {
                let max = nori::virtual_list::VirtualList::max_offset(
                    launcher.model.sources().count(),
                    layout.source_stride,
                    layout.sources.height(),
                );
                launcher.sources.scroll(-delta.y, max, false);
            }
            return;
        }
        if self.scroll_panel(position, -delta.y, false) {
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
        if !(layout.overlay && layout.inspector.is_some())
            && let Some(split) = &layout.scopes
            && split.trailing.contains(position)
        {
            editor.scope.scroll(-delta.y, split.trailing.height());
            return;
        }
        if let Some(tracks) = layout.tracks.filter(|tracks| tracks.contains(position)) {
            editor
                .timeline
                .event(TimelineEvent::Scroll(TimelineScrollEvent {
                    delta: -delta,
                    ctrl,
                    pointer: Some(position - tracks.min),
                    input,
                }));
        } else if !(layout.overlay && layout.inspector.is_some())
            && layout.preview.contains(position)
            && let Err(error) = editor.preview_event(
                layout.preview.size(),
                PointerEvent::Scroll {
                    input: sample,
                    delta: -delta,
                },
            )
        {
            self.status = error;
        }
    }

    fn projects_at(&self, point: Vec2) -> bool {
        self.ui.dialog.is_none()
            && self.ui.dropdown.is_none()
            && matches!(self.screen, Screen::Launcher(_))
            && self
                .launcher_layout(self.logical_size())
                .projects
                .contains(point)
    }

    fn pan(&mut self, origin: Vec2, delta: Vec2) {
        if self.projects_at(origin) {
            self.scroll_projects(-delta.y, true);
        } else {
            self.scroll_at(origin, delta, TimelineScrollInput::Surface);
        }
    }

    pub(super) fn scroll_gesture(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        self.ui.touch_scroll = Default::default();
        if let MouseScrollDelta::PixelDelta(pixels) = delta {
            if phase == TouchPhase::Started {
                self.ui.trackpad = self
                    .ui
                    .pointer
                    .position
                    .map(nori_ui::scale::ScrollGesture::new);
            }
            if phase != TouchPhase::Cancelled
                && let Some(origin) = self
                    .ui
                    .trackpad
                    .as_ref()
                    .map(|g| g.origin)
                    .or(self.ui.pointer.position)
            {
                let delta = pixels.to_logical::<f32>(self.window().scale_factor());
                if delta.x != 0. || delta.y != 0. {
                    self.pan(origin, Vec2::new(delta.x, delta.y));
                }
            }
            if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                self.ui.trackpad = None;
                self.end_pull(phase == TouchPhase::Cancelled || self.ui.dialog.is_some());
            }
        } else {
            self.ui.trackpad = None;
            self.scroll(delta);
        }
    }

    pub(super) fn touch(&mut self, touch: Touch, event_loop: &ActiveEventLoop) {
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
            return;
        }
        let now = Instant::now();
        if let Some(id) = self.ui.touch_scroll.owner() {
            if touch.id != id {
                return;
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
                        self.ui.touch_pointer = Some(id);
                        self.motion(origin);
                        self.mouse(event_loop, MouseButton::Left, true, false);
                        self.motion(point);
                    } else if let Some((origin, delta)) = self.ui.touch_scroll.motion(point, now) {
                        self.pan(origin, delta);
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    let cancelled = touch.phase == TouchPhase::Cancelled;
                    let tap = self.ui.touch_scroll.end(cancelled, now);
                    self.end_pull(cancelled);
                    if let Some(origin) = tap {
                        self.motion(origin);
                        self.mouse(event_loop, MouseButton::Left, true, false);
                        self.mouse(event_loop, MouseButton::Left, false, false);
                        self.leave();
                    }
                }
                TouchPhase::Started => {}
            }
            return;
        }
        if touch.phase == TouchPhase::Started {
            if self.ui.touch_pointer.is_some() {
                return;
            }
            self.ui.touch_scroll = Default::default();
            let canvas = self.layout().and_then(|layout| {
                if self.ui.dialog.is_some()
                    || self.ui.dropdown.is_some()
                    || self.ui.controls.hit(point).is_some()
                {
                    None
                } else if layout.tracks.is_some_and(|bounds| bounds.contains(point)) {
                    Some(Pane::Timeline)
                } else if layout.preview.contains(point)
                    && !(layout.overlay && layout.inspector.is_some())
                {
                    Some(Pane::Preview)
                } else {
                    None
                }
            });
            if let Some(pane) = canvas {
                if self
                    .ui
                    .canvas_contacts
                    .first()
                    .is_some_and(|&(_, owner)| owner != pane)
                {
                    return;
                }
                if self.ui.canvas_contacts.is_empty() {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                }
                self.ui.canvas_contacts.push((touch.id, pane));
                self.pane_focus = Some(pane);
            } else if !self.ui.canvas_contacts.is_empty() {
                return;
            } else if (self.projects_at(point) || self.scroll_axes(point).is_some())
                && !matches!(
                    self.ui.controls.hit(point),
                    Some(
                        Action::Code(_)
                            | Action::Seek(_)
                            | Action::PaintSize
                            | Action::Picker(PickerAction::Adjust(_))
                    )
                )
                && self.text_hit(point).is_none_or(|action| {
                    self.named_field(action)
                        .is_some_and(|field| field.is_read_only() || field.is_multiline())
                })
                && !self.scroll_overlay(Some(point)).0.hit(point)
            {
                self.ui.touch_scroll.begin(touch.id, point, now);
                return;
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
            if let Some(layout) = self.layout()
                && let Screen::Editor(editor) = &mut self.screen
            {
                let local = |bounds: Rect| TouchChange {
                    id: touch.id,
                    point: point - bounds.min,
                    phase,
                };
                if pane == Pane::Preview {
                    match editor.preview_event(
                        layout.preview.size(),
                        PreviewInput::Touch(&[local(layout.preview)]),
                    ) {
                        Ok(output) => {
                            if let Some(redo) = output.history {
                                self.project_action(
                                    if redo {
                                        project_menu::Action::Redo
                                    } else {
                                        project_menu::Action::Undo
                                    },
                                    event_loop,
                                );
                            }
                        }
                        Err(error) => self.status = error,
                    }
                } else if let Some(bounds) = layout.tracks {
                    editor
                        .timeline
                        .event(TimelineEvent::Touch(vec![local(bounds)]));
                }
            }
            return;
        }
        if self.ui.touch_pointer != Some(touch.id) {
            return;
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
    }

    fn scroll_projects(&mut self, delta: f32, gesture: bool) {
        let layout = self.launcher_layout(self.logical_size());
        let behavior = self.appearance().style.scroll_behavior();
        if let Screen::Launcher(launcher) = &mut self.screen {
            let max = nori::virtual_list::VirtualList::max_offset(
                launcher.model.project_count(),
                layout.project_stride,
                layout.projects.height(),
            );
            launcher.projects.set_scroll_behavior(behavior);
            if !gesture && self.ui.auto_scroll.is_none() {
                launcher.projects.wheel(delta, max);
            } else {
                launcher
                    .projects
                    .scroll(delta, max, gesture && !launcher.refreshing());
            }
        }
    }

    fn end_pull(&mut self, cancelled: bool) {
        self.inspector_scroll.end_gesture(true);
        if let Some(dialog) = self.ui.dialog.as_mut() {
            dialog.scroll.end_gesture(true);
            dialog.search_scroll.end_gesture(true);
        }
        if let Screen::Launcher(launcher) = &mut self.screen
            && launcher.projects.end_gesture(cancelled)
        {
            self.refresh_catalog();
        }
    }

    pub(super) fn preview_key(&mut self, key: &Key, pressed: bool, repeat: bool) -> bool {
        if self.pane_focus != Some(Pane::Preview)
            || self.ui.dialog.is_some()
            || self.ui.dropdown.is_some()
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
                    self.ui.preview_capture = None;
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
        if self.ui.scrub.is_some() {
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
            && let ChoiceAction::Run(super::Command::SettingsApply(request)) = &mut apply.action
            && request["action"] == "shortcut_set"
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
                request["chord"] = chord.to_string().into();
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
            && (self.ui.timeline_capture.is_some() || self.ui.divider.is_some())
        {
            self.cancel_input();
            return;
        }
        if self.accepts_text() && self.text_field().is_some_and(|field| field.composing()) {
            return;
        }
        if let Some((index, _)) = self.ui.dialog.as_ref().and_then(|d| d.number_edit.as_ref()) {
            let action = Action::Choice(*index);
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
                Key::Character(ref k) if self.primary() && k.eq_ignore_ascii_case("f") => {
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
            && !repeat
            && self.submit_tag(i)
        {
            return;
        }
        if matches!(self.ui.controls.focused(), Some(Action::Field(_)))
            && self.ui.dialog.as_ref().is_some_and(|d| d.form.is_some())
            && key == Key::Named(NamedKey::Enter)
        {
            if !repeat {
                self.submit_form();
            }
            return;
        }
        if self.font_key(&key) {
            return;
        }
        if !matches!(self.ui.drag, nori_ui::drag::DragDrop::Idle)
            && key == Key::Named(NamedKey::Escape)
        {
            self.cancel_drag();
            self.ui.controls.dispatch(ControlEvent::Cancel);
            self.window().set_cursor(CursorIcon::Default);
            return;
        }
        if self.ui.auto_scroll.is_some() && key == Key::Named(NamedKey::Escape) {
            self.ui.auto_scroll = None;
            if let Some(position) = self.ui.pointer.position {
                self.motion(position);
            }
            return;
        }
        if self
            .ui
            .dropdown
            .as_ref()
            .is_some_and(|popup| popup.closed.is_none())
        {
            if self.accepts_text()
                && !matches!(
                    key,
                    Key::Named(
                        NamedKey::Escape
                            | NamedKey::Tab
                            | NamedKey::ArrowUp
                            | NamedKey::ArrowDown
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
            if let Key::Named(
                direction @ (NamedKey::ArrowLeft
                | NamedKey::ArrowUp
                | NamedKey::ArrowRight
                | NamedKey::ArrowDown),
            ) = key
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
                    matches!(direction, NamedKey::ArrowLeft | NamedKey::ArrowUp),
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
            && !self.primary()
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
                    self.finish_edit(false);
                    self.ui.controls.focus(None);
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    self.finish_edit(true);
                    self.ui.controls.focus(None);
                    return;
                }
                Key::Named(NamedKey::Tab) => self.finish_edit(true),
                _ => {
                    if matches!(key, Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown))
                        && let Screen::Editor(editor) = &mut self.screen
                        && let Some(edit) = &mut editor.property_edit
                        && edit.step(key == Key::Named(NamedKey::ArrowUp))
                    {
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
            if let Some(chord) = shortcut(&key, self.ui.modifiers, self.primary())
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
            if self.primary()
                && matches!(&key, Key::Character(value) if value.eq_ignore_ascii_case("f"))
            {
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
            let panes = [
                layout.inspector.is_some().then_some(Pane::Inspector),
                Some(Pane::Preview),
                layout.tracks.is_some().then_some(Pane::Timeline),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            self.pane_focus =
                nori::navigation::cycle(&panes, self.pane_focus, self.ui.modifiers.shift_key());
            self.ui.controls.focus(None);
            return;
        }
        if self.ui.dialog.is_none()
            && key == Key::Named(NamedKey::Tab)
            && self.primary()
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
            let sidebar = dialog.search_bar.bounds().is_some()
                && (dialog.navigation == nori_ui::NavigationPage::Sidebar
                    || self
                        .ui
                        .controls
                        .focused()
                        .is_some_and(|a| a == Action::Entry || dialog.sidebar_action(a)));
            let (bar, scroll) = dialog.scroll_target(sidebar);
            if let Some(bounds) = bar.bounds() {
                let direction = if key == Key::Named(NamedKey::PageDown) {
                    1.
                } else {
                    -1.
                };
                scroll.scroll(direction * bounds.height() * 0.9, bar.max_offset(), false);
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
            self.ui.controls.dispatch(ControlEvent::FocusNext {
                reverse: self.ui.modifiers.shift_key(),
            });
            if let Some(action) = self.ui.controls.focused() {
                self.reveal_control(action);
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
            && matches!(
                key,
                Key::Named(
                    NamedKey::ArrowLeft
                        | NamedKey::ArrowRight
                        | NamedKey::ArrowUp
                        | NamedKey::ArrowDown
                )
            )
        {
            let reverse = matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp));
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
            Command::Save => {
                self.project_action(project_menu::Action::Save, event_loop);
                return;
            }
            Command::SaveAs => {
                self.project_action(project_menu::Action::SaveAs, event_loop);
                return;
            }
            Command::Undo | Command::Redo => {
                self.project_action(
                    if command == Command::Undo {
                        project_menu::Action::Undo
                    } else {
                        project_menu::Action::Redo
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
        if let Err(error) = result {
            self.report(error);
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
            self.scroll_panel(target.bounds.center(), target.reveal_y, true);
        }
    }

    fn scroll_overlay(
        &mut self,
        point: Option<Vec2>,
    ) -> (
        &mut nori_ui::ScrollOverlay,
        &mut nori::virtual_list::VirtualList,
    ) {
        if let Some(dialog) = &mut self.ui.dialog {
            dialog.scroll_target(
                dialog.search_bar.dragging() || point.is_some_and(|p| dialog.search_bar.hit(p)),
            )
        } else if let Screen::Launcher(launcher) = &mut self.screen {
            if launcher.source_bar.dragging() || point.is_some_and(|p| launcher.source_bar.hit(p)) {
                (&mut launcher.source_bar, &mut launcher.sources)
            } else {
                (&mut launcher.project_bar, &mut launcher.projects)
            }
        } else {
            (&mut self.ui.inspector_bar, &mut self.inspector_scroll)
        }
    }

    fn scroll_panel(&mut self, position: Vec2, delta: f32, reveal: bool) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Screen::Revision(revision) = &mut self.screen {
            return revision.controls.scroll_at(position, delta);
        }
        let Some(layout) = self.layout() else {
            return false;
        };
        if layout
            .inspector
            .as_ref()
            .is_some_and(|split| split.split.leading.contains(position))
        {
            self.inspector_scroll.scroll_view(
                delta,
                self.inspector_limit,
                self.appearance().style.scroll_behavior(),
                self.ui.touch_scroll.owner().is_some() || self.ui.trackpad.is_some(),
                reveal || self.ui.auto_scroll.is_some(),
            );
            return true;
        }
        if let Screen::Editor(editor) = &mut self.screen {
            return editor.layers.playback.scroll_at(position, delta);
        }
        false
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
            if let Err(error) = self
                .active_editor()
                .and_then(|editor| editor.paint_action(PaintAction::Size, Some(value)))
            {
                self.report(error);
            }
        }
    }

    fn dropdown_key(&mut self, key: &Key, event_loop: &ActiveEventLoop) {
        if matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::Escape))
            && self.ui.dropdown.as_mut().is_some_and(dropdown::Popup::back)
        {
            return;
        }
        if matches!(key, Key::Named(NamedKey::Escape | NamedKey::Tab)) {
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
        let popup = self.ui.dropdown.as_mut().expect("open dropdown");
        if popup.choices.is_empty() {
            return;
        }
        let count = popup.choices.len();
        let current = popup.state.highlighted.unwrap_or(0);
        if *key == Key::Named(NamedKey::ArrowRight)
            && matches!(
                popup.choices[current].action,
                ChoiceAction::Run(super::Command::Submenu(_))
            )
        {
            self.activate(Action::DropdownOption(current), event_loop);
            return;
        }
        let enabled = |index: &usize| popup.choices[*index].enabled;
        let next = match key {
            Key::Named(NamedKey::ArrowDown) => {
                (popup.state.highlighted.map_or(0, |i| i + 1)..count).find(enabled)
            }
            Key::Named(NamedKey::ArrowUp) => (0..popup.state.highlighted.unwrap_or(count))
                .rev()
                .find(enabled),
            Key::Named(NamedKey::Home) => (0..count).find(enabled),
            Key::Named(NamedKey::End) => (0..count).rev().find(enabled),
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                if let Some(index) = popup
                    .state
                    .highlighted
                    .or(popup.selected.filter(enabled))
                    .or_else(|| (0..count).find(enabled))
                {
                    self.activate(Action::DropdownOption(index), event_loop);
                }
                return;
            }
            Key::Character(prefix) => {
                let prefix = prefix.to_lowercase();
                (current + 1..count)
                    .chain(0..=current)
                    .filter(enabled)
                    .find(|&index| {
                        popup.choices[index]
                            .label
                            .to_lowercase()
                            .starts_with(&prefix)
                    })
            }
            _ => None,
        };
        if let Some(index) = next {
            popup.state.highlight(index);
        }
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

impl App {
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
            range: editor.playback_range(player),
        })
    }

    fn end_transport(&mut self) {
        self.ui.step_repeat = None;
        if let Some(mut seek) = self.ui.seeking.take() {
            seek.flush();
        }
    }

    pub(super) fn repeat_step(&mut self) -> bool {
        let Some((player, delta, next)) = self.ui.step_repeat else {
            return false;
        };
        let now = Instant::now();
        if now >= next
            && let Some(transport) = self.transport(player)
        {
            shrimply_preview_render_core::playback::step_in_range(
                transport.state,
                delta,
                transport.range,
            );
            self.ui.step_repeat = Some((
                player,
                delta,
                now + shrimply_preview_render_core::playback::toolbar::STEP_REPEAT_TICK,
            ));
        }
        true
    }

    fn seek_at(&mut self, position: Vec2) {
        let Some(seek) = &mut self.ui.seeking else {
            return;
        };
        let fraction = if seek.player == Player::Waveform {
            let Some(target) = self
                .ui
                .controls
                .targets()
                .iter()
                .find(|t| t.action == Action::Seek(seek.player))
            else {
                return;
            };
            let bounds = target.bounds;
            ((position.x - bounds.left()) / bounds.width().max(1.)).clamp(0., 1.)
        } else if let Some(value) =
            self.ui
                .controls
                .drag_slider(position, self.ui.modifiers.shift_key(), seek.page)
        {
            value
        } else {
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
                self.ui.controls.dispatch(ControlEvent::FocusNext {
                    reverse: self.ui.modifiers.shift_key(),
                });
                if let Some(action) = self.ui.controls.focused() {
                    self.reveal_control(action);
                }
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
