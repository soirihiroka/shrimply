use super::*;
use nori_ui::{ControlEvent, Dispatch};
use shrimply_editor_state::preferences::shortcuts::{self, Chord, Command, Focus, Platform};
use shrimply_preview_interaction_nori::surface::{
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
const DOUBLE_CLICK: Duration = Duration::from_millis(450);
const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

impl App {
    fn timeline_modifiers(&self) -> TimelineModifiers {
        TimelineModifiers {
            ctrl: self.primary(),
            shift: self.modifiers.shift_key(),
        }
    }

    fn primary(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.modifiers.super_key()
        } else {
            self.modifiers.control_key()
        }
    }

    fn preview_input(&self, position: Vec2, button: PreviewButton, clicks: u32) -> PointerInput {
        let modifiers = [
            (self.modifiers.shift_key(), PreviewModifiers::SHIFT),
            (self.modifiers.control_key(), PreviewModifiers::CONTROL),
            (self.modifiers.alt_key(), PreviewModifiers::ALT),
            (self.modifiers.super_key(), PreviewModifiers::META),
        ]
        .into_iter()
        .filter(|(active, _)| *active)
        .fold(PreviewModifiers::NONE, |result, (_, modifier)| {
            result | modifier
        });
        PointerInput {
            sample: PointerSample {
                position,
                ..Default::default()
            },
            button,
            modifiers,
            click_count: clicks,
            ..Default::default()
        }
    }

    pub(super) fn motion(&mut self, position: Vec2) {
        self.pointer.position = Some(position);
        if self.auto_scroll.is_some() {
            self.window().set_cursor(CursorIcon::AllScroll);
            return;
        }
        if self
            .dropdown
            .as_ref()
            .is_some_and(|popup| popup.closed.is_none())
        {
            self.window().set_cursor(CursorIcon::Default);
            return;
        }
        if let Some(dialog) = &mut self.dialog
            && let Some(origin) = dialog.settings_drag_origin
        {
            let position = dialog
                .settings_bar_transform
                .inverse()
                .transform_point2(position);
            dialog
                .settings_slider
                .drag_by(f64::from(position.y - origin), |value| {
                    dialog.settings_scroll = value as f32
                });
            return;
        }
        if self.text_motion(position) {
            self.text_cursor = true;
            self.window().set_cursor(CursorIcon::Text);
            return;
        }
        self.text_cursor = false;
        let mut cursor = if self.controls.hit(position).is_none() {
            self.window_host()
                .resize_cursor(position)
                .unwrap_or(CursorIcon::Default)
        } else {
            CursorIcon::Default
        };
        if self.dialog.is_some() {
            self.window().set_cursor(cursor);
            return;
        }
        let layout = self.layout();
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref())
            && let Some(drag) = &self.divider
        {
            let bounds = if drag.axis == Axis::Horizontal {
                layout.top
            } else {
                layout.body
            };
            let leading = drag.drag.position(bounds, position);
            let position = layout.position(drag.axis, leading);
            match drag.axis {
                Axis::Horizontal => editor.view.inspector_width = position,
                Axis::Vertical => editor.view.timeline_fraction = position,
            }
            return;
        }
        let modifiers = self.timeline_modifiers();
        let input = self.preview_input(
            position
                - layout
                    .as_ref()
                    .map_or(Vec2::ZERO, |layout| layout.preview.min),
            if self.preview_capture {
                PreviewButton::Primary
            } else {
                PreviewButton::Other(0)
            },
            0,
        );
        if let (Screen::Editor(editor), Some(layout)) = (&mut self.screen, layout.as_ref()) {
            if let Some(tracks) = layout.tracks {
                if tracks.contains(position) || self.timeline_capture.is_some() {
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
                } else {
                    editor.timeline.event(TimelineEvent::Leave);
                }
            }
            if layout.preview.contains(position) || self.preview_capture {
                let event = if self.preview_capture {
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
            }
            if layout
                .inspector
                .as_ref()
                .is_some_and(|split| split.divider.contains(position))
            {
                cursor = CursorIcon::EwResize;
            } else if layout
                .timeline
                .as_ref()
                .is_some_and(|split| split.divider.contains(position))
            {
                cursor = CursorIcon::NsResize;
            }
        }
        self.window().set_cursor(cursor);
    }

    pub(super) fn leave(&mut self) {
        self.pointer.position = None;
        let size = self.layout().map(|layout| layout.preview.size());
        if let Screen::Editor(editor) = &mut self.screen {
            if self.timeline_capture.is_none() {
                editor.timeline.event(TimelineEvent::Leave);
            }
            if !self.preview_capture
                && let Some(size) = size
            {
                let _ = editor.preview_event(size, PointerEvent::Leave);
            }
        }
    }

    pub(super) fn cancel_input(&mut self) {
        self.controls.dispatch(ControlEvent::Cancel);
        self.end_pull(true);
        self.auto_scroll = None;
        self.text_release();
        self.pointer.pressed = false;
        self.pointer.position = None;
        if let Some(dialog) = &mut self.dialog {
            dialog.settings_drag_origin = None;
            dialog.settings_slider.end_drag();
        }
        let size = self.layout().map(|layout| layout.preview.size());
        if let Screen::Editor(editor) = &mut self.screen {
            if let Some(divider) = self.divider.take() {
                match divider.axis {
                    Axis::Horizontal => editor.view.inspector_width = divider.original,
                    Axis::Vertical => editor.view.timeline_fraction = divider.original,
                }
            }
            self.timeline_capture = None;
            editor.timeline.event(TimelineEvent::Cancel);
            if self.preview_capture
                && let Some(size) = size
            {
                let _ = editor.preview_event(size, PointerEvent::Cancel);
            }
        }
        self.preview_capture = false;
    }

    pub(super) fn mouse(
        &mut self,
        event_loop: &ActiveEventLoop,
        button: MouseButton,
        press: bool,
        native: bool,
    ) {
        let primary = button == MouseButton::Left;
        if primary {
            self.pointer.pressed = press;
            if press {
                self.pane_focus = None;
            }
        }
        if primary && !press && self.text_release() {
            return;
        }
        if primary && !press && self.divider.take().is_some() {
            if let Screen::Editor(editor) = &mut self.screen
                && let Err(error) = editor.save_view()
            {
                self.report(error);
            }
            return;
        }
        let Some(position) = self.pointer.position else {
            if !press {
                self.cancel_input();
            }
            return;
        };
        if press && self.auto_scroll.take().is_some() {
            self.motion(position);
            return;
        }
        if button == MouseButton::Middle && press && self.can_auto_scroll(position) {
            self.auto_scroll = Some(nori_ui::AutoScroll::new(position, Instant::now()));
            self.window().set_cursor(CursorIcon::AllScroll);
            return;
        }
        let control_event = if press {
            ControlEvent::Press(position)
        } else {
            ControlEvent::Release(position)
        };
        if let Some(popup) = self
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
                self.close_settings_dropdown();
            } else if primary
                && let Dispatch::Activate(action @ Action::DropdownOption(_)) =
                    self.controls.dispatch(control_event)
            {
                self.activate(action, event_loop);
            }
            return;
        }
        if primary
            && press
            && native
            && self.controls.hit(position).is_none()
            && self.window_host().resize_from_edge(position)
        {
            return;
        }
        if primary && let Some(dialog) = &mut self.dialog {
            if !press && dialog.settings_drag_origin.take().is_some() {
                dialog.settings_slider.end_drag();
                return;
            }
            let position = dialog
                .settings_bar_transform
                .inverse()
                .transform_point2(position);
            if press
                && let Some(bar) = dialog.settings_bar
                && dialog
                    .settings_slider
                    .begin(bar, position, |value| dialog.settings_scroll = value as f32)
                    == nori::slider::Begin::Drag
            {
                dialog.settings_drag_origin = Some(position.y);
                return;
            }
        }
        if press
            && button == MouseButton::Right
            && self.dialog.is_none()
            && let Some(action @ Action::MediaFile(_)) = self.controls.hit(position)
        {
            self.activate(action, event_loop);
            return;
        }
        if primary {
            if press && self.text_press(position) {
                return;
            }
            match self.controls.dispatch(control_event) {
                Dispatch::Activate(action) => {
                    self.activate(action, event_loop);
                    return;
                }
                Dispatch::Handled => return,
                Dispatch::Ignored => {}
            }
        }
        if let Some(dialog) = &self.dialog {
            if primary
                && press
                && (dialog
                    .modal_header
                    .is_some_and(|header| header.contains(position))
                    || self.appearance().style == Style::Adwaita
                        && dialog
                            .modal_bounds
                            .is_some_and(|surface| !surface.contains(position)))
            {
                self.window_host().drag(native);
            }
            return;
        }
        if primary
            && press
            && self
                .nodes
                .iter()
                .any(|(id, _, bounds)| *id == "window.title" && bounds.contains(position))
        {
            self.window
                .as_mut()
                .expect("active Nori window")
                .start_title_drag(position, native);
            return;
        }
        let double = if primary && press {
            let now = Instant::now();
            let double = self.last_press.is_some_and(|(last, point)| {
                now.duration_since(last) <= DOUBLE_CLICK
                    && point.distance(position) <= DOUBLE_CLICK_DISTANCE
            });
            self.last_press = if double { None } else { Some((now, position)) };
            double
        } else {
            false
        };
        let Some(layout) = self.layout() else { return };
        let modifiers = self.timeline_modifiers();
        let preview_input = self.preview_input(
            position - layout.preview.min,
            PreviewButton::Primary,
            if double { 2 } else { 1 },
        );
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        if primary && press {
            for (axis, split, original) in [
                (
                    Axis::Horizontal,
                    layout.inspector.as_ref(),
                    editor.view.inspector_width,
                ),
                (
                    Axis::Vertical,
                    layout.timeline.as_ref(),
                    editor.view.timeline_fraction,
                ),
            ] {
                if let Some(split) = split.filter(|split| split.divider.contains(position)) {
                    self.divider = Some(Divider {
                        axis,
                        drag: Drag::begin(axis, split, position),
                        original,
                    });
                    return;
                }
            }
        }
        if self.preview_capture {
            if primary && !press {
                self.preview_capture = false;
                if let Err(error) =
                    editor.preview_event(layout.preview.size(), PointerEvent::End(preview_input))
                {
                    self.status = error;
                }
            }
            return;
        }
        let timeline_button = match button {
            MouseButton::Left => Some(PointerButton::Primary),
            MouseButton::Middle => Some(PointerButton::Middle),
            _ => None,
        };
        if let Some(captured) = self.timeline_capture {
            if let Some(tracks) = layout.tracks
                && !press
                && timeline_button.is_some_and(|button| {
                    std::mem::discriminant(&button) == std::mem::discriminant(&captured)
                })
            {
                self.timeline_capture = None;
                editor.timeline.event(TimelineEvent::Release {
                    point: position - tracks.min,
                    button: captured,
                    modifiers,
                });
            }
            return;
        }
        if let Some(tracks) = layout.tracks.filter(|tracks| tracks.contains(position)) {
            let point = position - tracks.min;
            if press && button == MouseButton::Right {
                editor.timeline.event(TimelineEvent::ContextMenu {
                    point,
                    touch: false,
                });
            } else if press && let Some(button) = timeline_button {
                self.timeline_capture = Some(button);
                editor.timeline.event(TimelineEvent::Press {
                    point,
                    button,
                    double,
                    modifiers,
                });
            }
        } else if primary && press && layout.preview.contains(position) {
            self.preview_capture = true;
            if let Err(error) =
                editor.preview_event(layout.preview.size(), PointerEvent::Begin(preview_input))
            {
                self.status = error;
            }
        }
    }

    pub(super) fn scroll(&mut self, delta: MouseScrollDelta) {
        let Some(position) = self.pointer.position else {
            return;
        };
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

    fn can_auto_scroll(&self, position: Vec2) -> bool {
        if let Some(popup) = self
            .dropdown
            .as_ref()
            .filter(|popup| popup.closed.is_none())
        {
            return popup
                .state
                .bounds
                .is_some_and(|bounds| bounds.contains(position))
                && popup.state.can_scroll(popup.choices.len());
        }
        if let Some(dialog) = &self.dialog {
            return dialog.settings_bar.is_some_and(|bar| {
                bar.bounds.contains(
                    dialog
                        .settings_bar_transform
                        .inverse()
                        .transform_point2(position),
                )
            }) || dialog.hidden_message_lines > 0
                && self
                    .nodes
                    .iter()
                    .any(|(id, _, bounds)| *id == "dialog.message" && bounds.contains(position));
        }
        if let Screen::Launcher(launcher) = &self.screen {
            let layout = self.launcher_layout(self.logical_size());
            return (layout.projects.contains(position)
                && launcher.model.project_count() as f32 * view::PROJECT_ROW
                    > layout.projects.height())
                || layout.sources.contains(position);
        }
        self.layout().is_some_and(|layout| {
            layout
                .tracks
                .is_some_and(|bounds| bounds.contains(position))
                || layout
                    .inspector
                    .is_some_and(|pane| pane.leading.contains(position))
        })
    }

    pub(super) fn advance_auto_scroll(&mut self) -> bool {
        let Some(origin) = self.auto_scroll.as_ref().map(nori_ui::AutoScroll::origin) else {
            return false;
        };
        if !self.can_auto_scroll(origin) {
            self.auto_scroll = None;
            self.window().set_cursor(CursorIcon::Default);
            return true;
        }
        let delta = self
            .auto_scroll
            .as_mut()
            .expect("active autoscroll")
            .advance(self.pointer.position, Instant::now());
        if delta == Vec2::ZERO {
            return false;
        }
        self.scroll_at(origin, -delta, TimelineScrollInput::Surface);
        true
    }

    fn scroll_at(&mut self, position: Vec2, delta: Vec2, input: TimelineScrollInput) {
        if let Some(popup) = self
            .dropdown
            .as_mut()
            .filter(|popup| popup.closed.is_none())
        {
            if popup
                .state
                .bounds
                .is_some_and(|bounds| bounds.contains(position))
            {
                let rows = (delta.y.abs() / SCROLL_LINE).ceil() as isize;
                popup.state.scroll(
                    if delta.y > 0.0 { -rows } else { rows },
                    popup.choices.len(),
                );
            }
            return;
        }
        let rows = (delta.y.abs() / SCROLL_LINE).ceil() as usize;
        let scroll_rows = |offset: &mut usize, max: usize| {
            *offset = if delta.y < 0.0 {
                offset.saturating_add(rows).min(max)
            } else {
                offset.saturating_sub(rows)
            };
        };
        if let Some(dialog) = &mut self.dialog {
            if let Some((bounds, maximum)) = dialog.search_region
                && bounds.contains(position)
            {
                scroll_rows(&mut dialog.search_scroll, maximum);
                return;
            }
            if dialog.panel.is_some() {
                let inverse = dialog.settings_bar_transform.inverse();
                if dialog
                    .settings_bar
                    .is_some_and(|bar| bar.bounds.contains(inverse.transform_point2(position)))
                {
                    dialog.settings_scroll =
                        (dialog.settings_scroll - delta.y).clamp(0.0, dialog.settings_scroll_limit);
                }
                return;
            }
            let message = self
                .nodes
                .iter()
                .any(|(id, _, bounds)| *id == "dialog.message" && bounds.contains(position));
            if message || dialog.choices.is_empty() {
                scroll_rows(&mut dialog.message_offset, dialog.hidden_message_lines);
            } else {
                scroll_rows(&mut dialog.offset, dialog.choices.len().saturating_sub(1));
            }
            return;
        }
        if matches!(self.screen, Screen::Launcher(_)) {
            let layout = self.launcher_layout(self.logical_size());
            if layout.projects.contains(position) {
                self.scroll_projects(-delta.y, false);
            } else if !layout.compact
                && layout.sources.contains(position)
                && let Screen::Launcher(launcher) = &mut self.screen
            {
                let max = nori::virtual_list::VirtualList::max_offset(
                    launcher.model.sources().count(),
                    view::SOURCE_ROW,
                    layout.sources.height(),
                );
                launcher.sources.scroll(-delta.y, max, false);
            }
            return;
        }
        let Some(layout) = self.layout() else { return };
        let ctrl = self.primary();
        let sample = self.preview_input(position - layout.preview.min, PreviewButton::Other(0), 0);
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        if let Some(tracks) = layout.tracks.filter(|tracks| tracks.contains(position)) {
            editor
                .timeline
                .event(TimelineEvent::Scroll(TimelineScrollEvent {
                    delta: -delta,
                    ctrl,
                    pointer: Some(position - tracks.min),
                    input,
                }));
        } else if layout
            .inspector
            .as_ref()
            .is_some_and(|split| split.leading.contains(position))
        {
            scroll_rows(&mut self.inspector_scroll, self.inspector_limit);
        } else if layout.preview.contains(position)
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

    pub(super) fn scroll_gesture(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        if matches!(delta, MouseScrollDelta::PixelDelta(_))
            && matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled)
        {
            self.end_pull(phase == TouchPhase::Cancelled || self.dialog.is_some());
            return;
        }
        if self.dialog.is_none()
            && matches!(self.screen, Screen::Launcher(_))
            && self.pointer.position.is_some_and(|point| {
                self.launcher_layout(self.logical_size())
                    .projects
                    .contains(point)
            })
            && let MouseScrollDelta::PixelDelta(delta) = delta
        {
            self.scroll_projects(
                -delta.to_logical::<f32>(self.window().scale_factor()).y,
                true,
            );
        } else {
            self.scroll(delta);
        }
    }

    pub(super) fn touch(&mut self, touch: Touch, event_loop: &ActiveEventLoop) {
        let point = self.window_host().content_position(touch.location);
        if self.dialog.is_none() && matches!(self.screen, Screen::Launcher(_)) {
            let in_list = self
                .launcher_layout(self.logical_size())
                .projects
                .contains(point);
            match (&mut self.touch_scroll, touch.phase) {
                (None, TouchPhase::Started) if in_list => {
                    self.touch_scroll = Some((touch.id, point, point));
                    return;
                }
                (Some((id, origin, previous)), TouchPhase::Moved) if *id == touch.id => {
                    let delta = previous.y - point.y;
                    if origin.distance(point) > DOUBLE_CLICK_DISTANCE {
                        *previous = point;
                        self.scroll_projects(delta, true);
                    }
                    return;
                }
                (
                    Some((id, origin, previous)),
                    phase @ (TouchPhase::Ended | TouchPhase::Cancelled),
                ) if *id == touch.id => {
                    let tap = *origin == *previous && phase == TouchPhase::Ended;
                    self.touch_scroll = None;
                    self.end_pull(phase == TouchPhase::Cancelled);
                    if tap {
                        self.motion(point);
                        self.mouse(event_loop, MouseButton::Left, true, false);
                        self.mouse(event_loop, MouseButton::Left, false, false);
                    }
                    return;
                }
                (Some(_), _) => return,
                _ => {}
            }
        }
        self.motion(point);
        match touch.phase {
            TouchPhase::Started => self.mouse(event_loop, MouseButton::Left, true, false),
            TouchPhase::Ended => self.mouse(event_loop, MouseButton::Left, false, false),
            TouchPhase::Cancelled => self.cancel_input(),
            TouchPhase::Moved => {}
        }
    }

    fn scroll_projects(&mut self, delta: f32, gesture: bool) {
        let viewport = self.launcher_layout(self.logical_size()).projects.height();
        let behavior = self.appearance().style.scroll_behavior();
        if let Screen::Launcher(launcher) = &mut self.screen {
            let max = nori::virtual_list::VirtualList::max_offset(
                launcher.model.project_count(),
                view::PROJECT_ROW,
                viewport,
            );
            launcher.projects.set_scroll_behavior(behavior);
            launcher
                .projects
                .scroll(delta, max, gesture && !launcher.refreshing);
        }
    }

    fn end_pull(&mut self, cancelled: bool) {
        if let Screen::Launcher(launcher) = &mut self.screen
            && launcher.projects.end_gesture(cancelled)
        {
            self.refresh_catalog();
        }
    }

    pub(super) fn key(
        &mut self,
        event_loop: &ActiveEventLoop,
        key: Key,
        text: Option<&str>,
        repeat: bool,
    ) {
        if self.auto_scroll.is_some() && key == Key::Named(NamedKey::Escape) {
            self.auto_scroll = None;
            if let Some(position) = self.pointer.position {
                self.motion(position);
            }
            return;
        }
        if self
            .dropdown
            .as_ref()
            .is_some_and(|popup| popup.closed.is_none())
        {
            self.dropdown_key(&key, event_loop);
            return;
        }
        if self
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.panel.is_some())
        {
            let searching = self
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.input.is_some());
            if self.primary()
                && matches!(&key, Key::Character(key) if key.eq_ignore_ascii_case("f"))
                || searching && key == Key::Named(NamedKey::Escape)
            {
                self.toggle_settings_search();
                return;
            }
            if searching && key == Key::Named(NamedKey::Enter) {
                self.select_settings_search_result(0);
                return;
            }
        }
        if key == Key::Named(NamedKey::Escape) {
            if self.dialog.is_some() {
                self.dismiss(event_loop);
            } else if self.search_focused() {
                self.clear_search();
            } else if let Screen::Editor(editor) = &mut self.screen {
                editor.fullscreen = false;
            }
            return;
        }
        if self.dialog.is_none() && matches!(self.screen, Screen::Launcher(_)) {
            if key == Key::Named(NamedKey::F5) {
                self.refresh_catalog();
                return;
            }
            if self.primary()
                && matches!(&key, Key::Character(value) if value.eq_ignore_ascii_case("f"))
            {
                self.controls.focus(Some(Action::Search));
                return;
            }
            if self.search_focused() && !matches!(key, Key::Named(NamedKey::Tab | NamedKey::Enter))
            {
                self.edit_text(&key, text);
                return;
            }
        }
        if self.dialog.is_none()
            && key == Key::Named(NamedKey::F6)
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
                nori::navigation::cycle(&panes, self.pane_focus, self.modifiers.shift_key());
            self.controls.focus(None);
            return;
        }
        if self.dialog.is_none()
            && key == Key::Named(NamedKey::Tab)
            && self.primary()
            && self
                .layout()
                .is_some_and(|layout| layout.inspector.is_some())
        {
            self.inspector_tab = nori::navigation::cycle(
                &[
                    InspectorTab::Inspect,
                    InspectorTab::Files,
                    InspectorTab::Settings,
                ],
                Some(self.inspector_tab),
                self.modifiers.shift_key(),
            )
            .expect("inspector tabs");
            self.inspector_scroll = 0;
            self.pane_focus = Some(Pane::Inspector);
            return;
        }
        if key == Key::Named(NamedKey::Tab) {
            self.controls.dispatch(ControlEvent::FocusNext {
                reverse: self.modifiers.shift_key(),
            });
            return;
        }
        if !repeat
            && (key == Key::Named(NamedKey::Enter)
                || key == Key::Named(NamedKey::Space) && !self.accepts_text())
            && let Some(action) = self.controls.focused().or_else(|| {
                self.dialog
                    .as_ref()
                    .filter(|dialog| dialog.input.is_some() && !dialog.choices.is_empty())
                    .map(|_| Action::Choice(0))
            })
        {
            if let Dispatch::Activate(action) =
                self.controls.dispatch(ControlEvent::Activate(action))
            {
                self.activate(action, event_loop);
            }
            return;
        }
        let primary = self.primary();
        if self.dialog.is_some() {
            self.edit_text(&key, text);
            return;
        }
        let pos = self.pointer.position;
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
        let Some(chord) = shortcut(&key, self.modifiers, primary) else {
            return;
        };
        let platform = if cfg!(target_os = "macos") {
            Platform::AppKit
        } else {
            Platform::Nori
        };
        let Some(command) =
            shortcuts::resolve_in_focus(&editor.session.preferences, focus, platform, chord)
        else {
            return;
        };
        let action = match command {
            Command::NewProject => Action::NewProject,
            Command::OpenProject => Action::OpenProject,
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
            Command::Preferences => Action::Settings,
            Command::Shortcuts => {
                self.project_action(project_menu::Action::Shortcuts, event_loop);
                return;
            }
            Command::Inspector => Action::Inspector,
            Command::Timeline => Action::Timeline,
            Command::Fullscreen => Action::Fullscreen,
            Command::Close | Command::Quit => Action::Window(window::Command::Close),
            Command::PlayPause if !repeat => Action::Play,
            Command::PreviousFrame => Action::Previous,
            Command::NextFrame | Command::StepPlayback => Action::Next,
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
            _ => return,
        };
        self.activate(action, event_loop);
    }

    pub(super) fn drop_path(&mut self, path: PathBuf) {
        if let Some(field) = self
            .dialog
            .as_mut()
            .and_then(|dialog| dialog.input.as_mut())
        {
            *field = TextField::new(path.display().to_string());
            return;
        }
        let layout = self.layout();
        let point = self.pointer.position;
        let result = match &mut self.screen {
            Screen::Launcher(_) => {
                launcher::launch_editor(&path).map(|process| self.watch_child(process))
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
                        .map(|_| ())
                } else {
                    editor.add_bin_files(vec![path])
                }
            }
            Screen::Loading(_) => return,
        };
        if let Err(error) = result {
            self.report(error);
        }
    }
    fn dropdown_key(&mut self, key: &Key, event_loop: &ActiveEventLoop) {
        if matches!(key, Key::Named(NamedKey::Escape | NamedKey::Tab)) {
            self.close_settings_dropdown();
            return;
        }
        let popup = self.dropdown.as_mut().expect("open settings dropdown");
        let count = popup.choices.len();
        let current = popup.state.highlighted.unwrap_or(0);
        let enabled = |index: &usize| popup.choices[*index].enabled;
        let next = match key {
            Key::Named(NamedKey::ArrowDown) => (current + 1..count).find(enabled),
            Key::Named(NamedKey::ArrowUp) => (0..current).rev().find(enabled),
            Key::Named(NamedKey::Home) => (0..count).find(enabled),
            Key::Named(NamedKey::End) => (0..count).rev().find(enabled),
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                self.activate(Action::DropdownOption(current), event_loop);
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
        Key::Named(NamedKey::F11) => char::from_u32(u32::from(shortcuts::F1) + 10)?,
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
