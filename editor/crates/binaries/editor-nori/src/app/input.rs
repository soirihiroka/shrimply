use super::*;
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
    window::{CursorIcon, ResizeDirection},
};

const RESIZE_EDGE: f32 = 6.0;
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
        if self.dialog.is_some() {
            self.window().set_cursor(CursorIcon::Default);
            return;
        }
        let size = self.logical_size();
        let layout = self.layout();
        let mut cursor = self
            .resize_direction(position, size)
            .map_or(CursorIcon::Default, resize_cursor);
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
        self.controls.captured = None;
        self.pointer.pressed = false;
        self.pointer.position = None;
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
        let size = self.logical_size();
        let hit = self.controls.hit(position);
        if primary
            && press
            && native
            && let Some(direction) = self.resize_direction(position, size)
        {
            if self.window().drag_resize_window(direction).is_ok() {
                return;
            }
        }
        if primary {
            if press {
                self.controls.captured = hit;
                self.controls.focused = None;
                if hit.is_some() {
                    return;
                }
            } else if let Some(captured) = self.controls.captured.take() {
                if hit == Some(captured) {
                    self.activate(captured, event_loop);
                }
                return;
            }
        }
        if self.dialog.is_some() {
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
        if primary
            && press
            && view::title_drag_bounds(size, matches!(self.screen, Screen::Editor(_)))
                .contains(position)
        {
            if double {
                self.window().set_maximized(!self.maximized());
            } else if native {
                let _ = self.window().drag_window();
            }
            return;
        }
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

    fn resize_direction(&self, point: Vec2, size: Vec2) -> Option<ResizeDirection> {
        if cfg!(target_os = "macos") || self.maximized() {
            return None;
        }
        let west = point.x < RESIZE_EDGE;
        let east = point.x >= size.x - RESIZE_EDGE;
        let north = point.y < RESIZE_EDGE;
        let south = point.y >= size.y - RESIZE_EDGE;
        Some(match (west, east, north, south) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, _, _, _) => ResizeDirection::West,
            (_, true, _, _) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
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
        let rows = (delta.y.abs() / SCROLL_LINE).ceil() as usize;
        let scroll_rows = |offset: &mut usize, max: usize| {
            *offset = if delta.y < 0.0 {
                offset.saturating_add(rows).min(max)
            } else {
                offset.saturating_sub(rows)
            };
        };
        if let Some(dialog) = &mut self.dialog {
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
            self.scroll_projects(-delta.y, false);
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
        if self.dialog.is_none()
            && matches!(self.screen, Screen::Launcher(_))
            && let MouseScrollDelta::PixelDelta(delta) = delta
        {
            match phase {
                TouchPhase::Started | TouchPhase::Moved => {
                    self.scroll_projects(
                        -delta.to_logical::<f32>(self.window().scale_factor()).y,
                        true,
                    );
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    self.end_pull(phase == TouchPhase::Cancelled)
                }
            }
        } else {
            self.scroll(delta);
        }
    }

    pub(super) fn touch(&mut self, touch: Touch, event_loop: &ActiveEventLoop) {
        let position = touch
            .location
            .to_logical::<f32>(self.window().scale_factor());
        let point = Vec2::new(position.x, position.y);
        if self.dialog.is_none() && matches!(self.screen, Screen::Launcher(_)) {
            let in_list = view::launcher_list(self.logical_size()).contains(point);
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
        if let Screen::Launcher(launcher) = &self.screen {
            let viewport = (view::launcher_list(self.logical_size()).height() - 12.0).max(0.0);
            let max = nori::virtual_list::VirtualList::max_offset(
                launcher.project_count(),
                view::PROJECT_ROW,
                viewport,
            );
            self.launcher_list
                .scroll(delta, max, gesture && !self.refreshing_catalog);
        }
    }

    fn end_pull(&mut self, cancelled: bool) {
        if self.launcher_list.end_gesture(cancelled) {
            self.refresh_catalog();
        }
    }

    pub(super) fn text(&mut self, text: &str) {
        if let Some(input) = self
            .dialog
            .as_mut()
            .and_then(|dialog| dialog.input.as_mut())
        {
            input.insert(text);
        }
    }

    pub(super) fn key(
        &mut self,
        event_loop: &ActiveEventLoop,
        key: Key,
        text: Option<&str>,
        repeat: bool,
    ) {
        if key == Key::Named(NamedKey::Escape) {
            if self.dialog.is_some() {
                self.dismiss(event_loop);
            } else if let Screen::Editor(editor) = &mut self.screen {
                editor.fullscreen = false;
            }
            return;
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
            self.controls.focused = None;
            return;
        }
        if self.dialog.is_none()
            && key == Key::Named(NamedKey::Tab)
            && self.primary()
            && matches!(self.screen, Screen::Editor(_))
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
            self.controls.focus_next(self.modifiers.shift_key());
            return;
        }
        if !repeat
            && key == Key::Named(NamedKey::Enter)
            && let Some(action) = self.controls.focused.or_else(|| {
                self.dialog
                    .as_ref()
                    .filter(|dialog| dialog.input.is_some() && !dialog.choices.is_empty())
                    .map(|_| Action::Choice(0))
            })
        {
            self.activate(action, event_loop);
            return;
        }
        let primary = self.primary();
        if let Some(dialog) = &mut self.dialog {
            if let Some(field) = &mut dialog.input {
                field.key(&key, text, primary);
            }
            return;
        }
        let pos = self.pointer.position;
        let layout = self.layout();
        let focus = if self.pane_focus == Some(Pane::Timeline)
            || pos
                .zip(layout.as_ref().and_then(|layout| layout.tracks))
                .is_some_and(|(point, rect)| rect.contains(point))
        {
            Focus::Timeline
        } else {
            Focus::Preview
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
            Command::Preferences => Action::Appearance,
            Command::Shortcuts => {
                self.project_action(project_menu::Action::Shortcuts, event_loop);
                return;
            }
            Command::Inspector => Action::Inspector,
            Command::Timeline => Action::Timeline,
            Command::Fullscreen => Action::Fullscreen,
            Command::Close | Command::Quit => Action::Close,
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
}

fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::NsResize,
        ResizeDirection::West | ResizeDirection::East => CursorIcon::EwResize,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::NwseResize,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::NeswResize,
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

impl TextField {
    fn key(&mut self, key: &Key, text: Option<&str>, primary: bool) {
        let previous = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index);
        let next = self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |ch| self.cursor + ch.len_utf8());
        match key {
            Key::Character(key) if primary && key.eq_ignore_ascii_case("a") => self.selected = true,
            Key::Named(NamedKey::ArrowLeft) => {
                self.cursor = previous;
                self.selected = false;
            }
            Key::Named(NamedKey::ArrowRight) => {
                self.cursor = next;
                self.selected = false;
            }
            Key::Named(NamedKey::Home) => {
                self.cursor = 0;
                self.selected = false;
            }
            Key::Named(NamedKey::End) => {
                self.cursor = self.text.len();
                self.selected = false;
            }
            Key::Named(NamedKey::Backspace | NamedKey::Delete) if self.selected => self.insert(""),
            Key::Named(NamedKey::Backspace) => {
                self.text.drain(previous..self.cursor);
                self.cursor = previous;
            }
            Key::Named(NamedKey::Delete) => {
                self.text.drain(self.cursor..next);
            }
            _ if !primary => {
                if let Some(text) = text.filter(|text| !text.chars().any(char::is_control)) {
                    self.insert(text);
                }
            }
            _ => {}
        }
    }
}
