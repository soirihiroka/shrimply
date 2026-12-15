use super::{
    Action, ActiveTextTouch, App, Choice, Command, Pane, Screen, TextField, TextTarget,
    TextToolbarAction, clipboard,
};
use nori::input::{TouchChange, TouchPhase};
use nori_ui::text_entry::{
    DOUBLE_TAP_SLOP, DOUBLE_TAP_TIMEOUT, Movement, TOUCH_HIT_SLOP, ToolbarCapabilities,
    ToolbarItem, TouchEventResult, draw_text_overlay,
};
use panko::Vec2;
use shrimply_components_nori::Rect;
use web_time::Instant;
use winit::{
    event::MouseButton,
    event_loop::ActiveEventLoop,
    keyboard::{Key, NamedKey},
};

impl super::Dialog {
    fn is_inline_panel_edit(&self, focused: Option<Action>) -> bool {
        self.number_edit.is_some()
            || matches!(focused, Some(Action::Field(_))) && self.panel.is_some()
    }
}

impl Action {
    pub(super) fn is_named_text(self) -> bool {
        matches!(
            self,
            Self::Field(_) | Self::InspectorText(_) | Self::ExpressionText(..)
        )
    }
}

macro_rules! resolve_text_field_parts {
    ($dropdown:expr, $dialog:expr, $screen:expr, $action:expr, $($mut:ident)? ; $as_ref:ident, $deref:ident, $get:ident, $inspector:ident) => {{
        if let Some(popup) = $dropdown {
            popup.state.search.$deref()
        } else if let Some(dialog) = $dialog {
            if let Some(form) = dialog.form.$as_ref() {
                match $action {
                    Some(Action::Field(i)) => form.fields.$get(i),
                    _ => None,
                }
            } else if let Some(Action::Field(i)) = $action {
                dialog.panel.$as_ref().and_then(|p| p.fields.$get(i))
            } else {
                dialog
                    .number_edit
                    .$as_ref()
                    .map(|(_, field)| field)
                    .or(dialog.input.$as_ref())
            }
        } else {
            match $screen {
                Screen::Launcher(launcher) => Some(& $($mut)? launcher.search),
                Screen::Editor(editor) => {
                    if $action == Some(Action::PreviewText) {
                        editor.preview_text.$as_ref().map(|edit| & $($mut)? edit.entry)
                    } else if let Some(
                        action @ (Action::InspectorText(_) | Action::ExpressionText(..)),
                    ) = $action
                    {
                        editor.$inspector(action)
                    } else {
                        let has_bin = editor.document.media_bin().is_some();
                        editor
                            .rename
                            .$as_ref()
                            .or_else(|| {
                                editor.property_edit.$as_ref().map(|edit| & $($mut)? edit.field)
                            })
                            .or_else(|| has_bin.then_some(& $($mut)? editor.search))
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                _ => None,
            }
        }
    }};
}

fn expected_text_action(
    active_dropdown: Option<&super::dropdown::Popup>,
    dialog: Option<&super::Dialog>,
    screen: &Screen,
    focused: Option<Action>,
) -> Option<Action> {
    if let Some(popup) = active_dropdown {
        return popup.search.as_ref().map(|_| Action::DropdownSearch);
    }
    if let Some(dialog) = dialog {
        if let Some(form) = &dialog.form {
            return focused.filter(|a| {
                matches!(a, Action::Field(i) if *i < form.fields.len()) && !form.pending
            });
        }
        if let Some(action @ Action::Field(i)) = focused
            && dialog.panel.as_ref().is_some_and(|p| i < p.fields.len())
        {
            return Some(action);
        }
        if let Some((i, _)) = &dialog.number_edit {
            return Some(Action::Choice(*i));
        }
        return dialog.input.as_ref().map(|_| Action::Entry);
    }
    match screen {
        Screen::Launcher(_) => Some(Action::Search),
        Screen::Editor(editor) if editor.preview_text.is_some() => Some(Action::PreviewText),
        Screen::Editor(editor) if editor.rename.is_some() => Some(Action::Entry),
        Screen::Editor(editor) if editor.property_edit.is_some() => {
            editor.property_edit.as_ref().map(|edit| edit.action)
        }
        Screen::Editor(_)
            if matches!(
                focused,
                Some(Action::InspectorText(_) | Action::ExpressionText(..))
            ) =>
        {
            focused
        }
        Screen::Editor(editor) if editor.document.media_bin().is_some() => {
            Some(Action::MediaSearch)
        }
        _ => None,
    }
}

impl App {
    pub(super) fn ime(&mut self, event: winit::event::Ime) {
        use winit::event::Ime;
        if self.code_focused() {
            self.code_ime(event);
            return;
        }
        match event {
            Ime::Commit(text) => self.text(&text),
            Ime::Preedit(text, cursor) if self.accepts_text() => {
                if let Some(field) = self.input_field() {
                    field.set_preedit(&text, cursor);
                }
                if self.ui.controls.focused() == Some(Action::PreviewText) {
                    self.text_changed();
                }
            }
            Ime::Disabled => {
                let was_composing = self.text_field().is_some_and(TextField::composing);
                if let Some(field) = self.input_field() {
                    field.set_preedit("", None);
                }
                if was_composing && self.ui.controls.focused() == Some(Action::PreviewText) {
                    self.text_changed();
                }
            }
            _ => {}
        }
    }

    pub(super) fn update_ime(&self) {
        use winit::window::ImePurpose;
        let field = self.text_field();
        let enabled = self.accepts_text() && !field.is_some_and(TextField::is_read_only);
        self.window_host().set_ime(enabled.then(|| {
            if field.is_some_and(TextField::is_password) {
                ImePurpose::Password
            } else {
                ImePurpose::Normal
            }
        }));
        if self.code_focused()
            && let Some(draft) = self.focused_code()
        {
            self.window_host().ime_cursor(
                draft.caret.min + self.window_host().content_origin(),
                draft.caret.size().max(Vec2::ONE),
            );
        } else if enabled
            && let Some(geometry) = self.text_target()
            && let Some(caret) = field.and_then(TextField::caret_bounds)
        {
            let origin = geometry.transform.transform_point2(caret.min)
                + self.window_host().content_origin();
            let size = geometry
                .transform
                .transform_vector2(caret.size())
                .abs()
                .max(Vec2::ONE);
            self.window_host().ime_cursor(origin, size);
        }
    }

    pub(super) fn clear_search(&mut self) {
        let action = if self
            .ui
            .active_dropdown()
            .is_some_and(|p| p.search.is_some())
        {
            Action::DropdownSearch
        } else if let Some(dialog) = &mut self.ui.dialog {
            if dialog.is_inline_panel_edit(self.ui.controls.focused()) {
                self.finish_number_edit(0);
            }
            Action::Entry
        } else if matches!(self.screen, Screen::Launcher(_)) {
            Action::Search
        } else {
            Action::MediaSearch
        };
        self.ui.controls.focus(Some(action));
        if let Some(field) = self.input_field() {
            field.select_all();
            field.insert("");
            self.text_changed();
            if action == Action::Search
                && let Screen::Launcher(launcher) = &mut self.screen
            {
                launcher.apply_search();
            }
        }
    }

    pub(super) fn search_focused(&self) -> bool {
        self.ui.dialog.is_none() && self.ui.controls.focused() == Some(Action::Search)
    }

    pub(super) fn accepts_text(&self) -> bool {
        self.code_focused()
            || self
                .text_action()
                .is_some_and(|action| self.ui.controls.focused() == Some(action))
    }

    pub(super) fn text_action(&self) -> Option<Action> {
        expected_text_action(
            self.ui.active_dropdown(),
            self.ui.dialog.as_ref(),
            &self.screen,
            self.ui.controls.focused(),
        )
    }

    pub(super) fn text_field_for(&self, action: Option<Action>) -> Option<&TextField> {
        resolve_text_field_parts!(
            self.ui.active_dropdown(),
            self.ui.dialog.as_ref(),
            &self.screen,
            action,
            ;
            as_ref,
            as_deref,
            get,
            inspector_field
        )
    }

    pub(super) fn text_field(&self) -> Option<&TextField> {
        self.text_field_for(self.ui.controls.focused())
    }

    pub(super) fn text_entry(&self, target: TextTarget) -> Option<&TextField> {
        match target {
            TextTarget::Field(action) => self.text_field_for(Some(action)),
            TextTarget::PreviewOcr => match &self.screen {
                Screen::Editor(editor) => editor.ocr_text_entry(),
                #[cfg(not(target_arch = "wasm32"))]
                _ => None,
                #[cfg(target_arch = "wasm32")]
                _ => None,
            },
        }
    }

    pub(super) fn text_entry_mut(&mut self, target: TextTarget) -> Option<&mut TextField> {
        match target {
            TextTarget::Field(action) => self.input_for(Some(action)),
            TextTarget::PreviewOcr => match &mut self.screen {
                Screen::Editor(editor) => editor.ocr_text_entry_mut(),
                #[cfg(not(target_arch = "wasm32"))]
                _ => None,
                #[cfg(target_arch = "wasm32")]
                _ => None,
            },
        }
    }

    pub(super) fn on_text_toolbar(&self, point: Vec2) -> bool {
        self.ui
            .text_toolbar_bounds
            .is_some_and(|bounds| bounds.contains(point))
            || matches!(self.ui.controls.hit(point), Some(Action::TextToolbar(_)))
    }

    pub(super) fn text(&mut self, text: &str) {
        if self.code_focused() {
            self.edit_code(|draft| draft.editor.insert(text));
            return;
        }
        if self.accepts_text()
            && let Some(field) = self.input_field()
            && !field.is_read_only()
        {
            field.insert(text);
            self.text_changed();
        }
    }

    pub(super) fn text_changed(&mut self) {
        if self.ui.active_dropdown().is_some() {
            if matches!(self.ui.controls.captured(), Some(Action::DropdownOption(_))) {
                self.ui.cancel_controls();
            }
            self.ui.active_dropdown_mut().unwrap().filter();
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog {
            if dialog.caption.is_some()
                && let Some(Action::Field(i)) = self.ui.controls.focused()
            {
                let res = dialog.caption_text(i);
                self.report_err(res);
                return;
            }
            if dialog.creation.is_some() {
                dialog.validate_creation();
                return;
            }
            if dialog.is_inline_panel_edit(self.ui.controls.focused()) {
                return;
            }
            if let Some(form) = &mut dialog.form {
                form.changed();
            } else if let Some(fonts) = &mut dialog.fonts {
                fonts.search(dialog.input.as_ref().expect("font search").text());
                dialog.scroll.offset = 0.;
                self.ui.controls.focus(Some(Action::Entry));
            } else if dialog.picker.is_some() {
                dialog.edit_color();
            } else {
                self.update_settings_search();
            }
        } else {
            match &mut self.screen {
                Screen::Launcher(launcher) => launcher.update_search(),
                Screen::Editor(editor)
                    if editor.rename.is_none() && editor.property_edit.is_none() =>
                {
                    if self.ui.controls.focused() == Some(Action::PreviewText) {
                        let res = editor.sync_preview_text_edit();
                        self.report_err(res);
                    } else if let Some(Action::InspectorText(i)) = self.ui.controls.focused() {
                        let res = editor.update_text(i);
                        self.report_err(res);
                    } else {
                        self.inspector_scroll.reset();
                        editor.filter_files();
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn finish_edit(&mut self, commit: bool) {
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        let result = if editor.preview_text.is_some() {
            editor.finish_preview_text_edit(commit)
        } else if editor.inspector_state.pending_text.is_some() {
            editor.finish_text(commit)
        } else if let Some(edit) = editor.property_edit.take() {
            if !commit {
                return;
            }
            edit.commit(editor)
        } else if let Some(field) = editor.rename.take() {
            if !commit {
                return;
            }
            editor.session.rename_project(field.text()).map(|_| ())
        } else {
            return;
        };
        self.report_err(result);
    }

    pub(super) fn edit_text(&mut self, key: &Key, text: Option<&str>) -> bool {
        let (shift, control, alt) = (
            self.ui.modifiers.shift_key(),
            self.ui.modifiers.control_key(),
            self.ui.modifiers.alt_key(),
        );
        let primary = self.primary();
        let vertical = self.ui.controls.focused() == Some(Action::PreviewText)
            && matches!(
                &self.screen,
                Screen::Editor(editor) if editor.preview_text.as_ref().is_some_and(|e| e.vertical)
            );
        let field = self.input_field();
        let Some(field) = field else { return false };
        let word = control || (cfg!(target_os = "macos") && alt);
        let edited = match key {
            Key::Character(value) if primary => match value.to_ascii_lowercase().as_str() {
                "a" if shift => {
                    field.select_none();
                    false
                }
                "\\" => {
                    field.select_none();
                    false
                }
                "a" | "/" => {
                    field.select_all();
                    false
                }
                "z" | "y" if !field.is_read_only() => {
                    field.undo(shift || value.eq_ignore_ascii_case("y"));
                    true
                }
                _ => false,
            },
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) if vertical => {
                let dir = if *key == Key::Named(NamedKey::ArrowUp) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if word {
                        Movement::Word(dir)
                    } else {
                        Movement::Character(dir)
                    },
                    shift,
                );
                false
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) if vertical => {
                // vertical-rl: Left moves to the next column (+1), Right to the previous (-1).
                let dir = if *key == Key::Named(NamedKey::ArrowLeft) {
                    1
                } else {
                    -1
                };
                field.move_cursor(Movement::Line(dir), shift);
                false
            }
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown)
                if field.is_read_only() || field.is_multiline() =>
            {
                field.move_cursor(
                    Movement::Line(if *key == Key::Named(NamedKey::ArrowUp) {
                        -1
                    } else {
                        1
                    }),
                    shift,
                );
                false
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                let dir = if *key == Key::Named(NamedKey::ArrowLeft) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if word {
                        Movement::Word(dir)
                    } else {
                        Movement::Character(dir)
                    },
                    shift,
                );
                false
            }
            Key::Named(NamedKey::Home | NamedKey::End) => {
                let dir = if *key == Key::Named(NamedKey::Home) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if field.is_multiline() && !primary {
                        Movement::LineEnd(dir)
                    } else {
                        Movement::End(dir)
                    },
                    shift,
                );
                false
            }
            _ if field.is_read_only() => return false,
            Key::Named(NamedKey::Enter) if field.is_multiline() => {
                field.insert("\n");
                true
            }
            Key::Named(NamedKey::Backspace | NamedKey::Delete) => {
                field.delete(*key == Key::Named(NamedKey::Backspace), word);
                true
            }
            _ => {
                if let Some(text) = text.filter(|text| !text.chars().any(char::is_control)) {
                    field.insert(text);
                    true
                } else {
                    false
                }
            }
        };
        if edited {
            self.text_changed();
        }
        true
    }

    pub(super) fn text_target(&self) -> Option<nori_ui::text_entry::EntryGeometry> {
        let action = self.text_action()?;
        (action == Action::PreviewText || self.ui.has_target(action))
            .then(|| self.text_field()?.geometry())
            .flatten()
    }

    pub(super) fn text_hit(&self, position: Vec2) -> Option<Action> {
        if let Some(hit) = self.ui.controls.hit(position) {
            return (hit.is_named_text()
                || hit == Action::Entry
                || self.text_action() == Some(hit))
            .then_some(hit);
        }
        if self.ui.no_overlay()
            && let Screen::Editor(editor) = &self.screen
            && let Some(edit) = &editor.preview_text
            && edit.contains_window_point(
                position,
                if self.ui.touch_pointer.is_some() {
                    TOUCH_HIT_SLOP
                } else {
                    4.0
                },
            )
        {
            return Some(Action::PreviewText);
        }
        None
    }

    pub(super) fn input_field(&mut self) -> Option<&mut TextField> {
        self.input_for(self.ui.controls.focused())
    }

    pub(super) fn input_for(&mut self, action: Option<Action>) -> Option<&mut TextField> {
        resolve_text_field_parts!(
            self.ui.active_dropdown_mut(),
            self.ui.dialog.as_mut(),
            &mut self.screen,
            action,
            mut ;
            as_mut,
            as_deref_mut,
            get_mut,
            inspector_field_mut
        )
    }

    pub(super) fn text_press(&mut self, position: Vec2) -> bool {
        let Some(action) = self.text_hit(position) else {
            return false;
        };
        if action == Action::DropdownSearch
            && let Some(popup) = &mut self.ui.dropdown
        {
            popup.state.highlighted = None;
        }
        self.ui.controls.focus(Some(action));
        let now = Instant::now();
        let shift = self.ui.modifiers.shift_key();
        let clicks = self
            .ui
            .entry_press
            .filter(|(time, point, _)| {
                self.click_settings()
                    .continues_click(now.duration_since(*time), *point - position)
            })
            .map_or(1, |(_, _, clicks)| clicks + 1);
        let allow_scrollbar = self.ui.touch_pointer.is_none();
        let Some(field) = self.input_field() else {
            return false;
        };
        let Some(geometry) = field.geometry() else {
            return false;
        };
        field.press_at(
            geometry.content,
            geometry.transform.inverse().transform_point2(position),
            clicks,
            shift,
            allow_scrollbar,
        );
        self.ui.entry_press = (clicks < 3).then_some((now, position, clicks));
        true
    }

    pub(super) fn text_motion(&mut self, position: Vec2) -> bool {
        if let Some(field) = self.input_field()
            && field.dragging()
            && let Some(geometry) = field.geometry()
        {
            field.drag(
                geometry.content,
                geometry.transform.inverse().transform_point2(position),
            );
            return true;
        }
        self.text_hit(position).is_some()
    }

    pub(super) fn text_release(&mut self) -> bool {
        if let Some(field) = self.input_field()
            && field.dragging()
        {
            field.release();
            return true;
        }
        false
    }

    pub(super) fn text_toolbar_entries(
        caps: ToolbarCapabilities,
        ocr: bool,
    ) -> Vec<(std::borrow::Cow<'static, str>, TextToolbarAction)> {
        let mut out = Vec::with_capacity(4);
        if caps.cut {
            out.push((shrimply_i18n::text("Cut"), TextToolbarAction::Cut));
        }
        if caps.copy {
            out.push((shrimply_i18n::text("Copy"), TextToolbarAction::Copy));
        }
        if ocr && caps.copy {
            out.push((
                shrimply_i18n::text("Highlight"),
                TextToolbarAction::Highlight,
            ));
        }
        if caps.paste {
            out.push((shrimply_i18n::text("Paste"), TextToolbarAction::Paste));
        }
        if caps.select_all {
            out.push((
                shrimply_i18n::text("Select All"),
                TextToolbarAction::SelectAll,
            ));
        }
        out
    }

    pub(super) fn text_context_choices(
        target: TextTarget,
        caps: ToolbarCapabilities,
    ) -> Vec<Choice> {
        let ocr = target == TextTarget::PreviewOcr;
        Self::text_toolbar_entries(caps, ocr)
            .into_iter()
            .map(|(label, action)| Choice::new(label, Command::TextToolbar(target, action)))
            .collect()
    }

    pub(super) fn focus_text_action(&mut self, action: Action) {
        if let Some(prev) = self.ui.controls.focused()
            && prev != action
        {
            if let Some(field) = self.input_for(Some(prev)) {
                field.dismiss_touch_overlay();
            }
            if self.ui.dialog.is_none() {
                self.finish_edit(true);
            }
        }
        if let Some(ocr) = self.text_entry_mut(TextTarget::PreviewOcr) {
            ocr.dismiss_touch_overlay();
        }
        if action == Action::DropdownSearch
            && let Some(popup) = &mut self.ui.dropdown
        {
            popup.state.highlighted = None;
        }
        self.ui.controls.focus(Some(action));
        if self.ui.dialog.is_none()
            && matches!(
                action,
                Action::InspectorText(_) | Action::ExpressionText(..)
            )
        {
            self.pane_focus = Some(Pane::Inspector);
        }
        self.update_ime();
    }

    pub(super) fn dismiss_text_overlays(&mut self) {
        if let Some(active) = self.ui.touch_text
            && let Some(entry) = self.text_entry_mut(active.target)
        {
            entry.dismiss_touch_overlay();
        }
        if self.accepts_text()
            && !self.code_focused()
            && let Some(field) = self.input_field()
        {
            field.dismiss_touch_overlay();
        }
        if let Some(ocr) = self.text_entry_mut(TextTarget::PreviewOcr) {
            ocr.dismiss_touch_overlay();
        }
    }

    pub(super) fn cancel_text_touch(&mut self) {
        if let Some(active) = self.ui.touch_text.take()
            && let Some(entry) = self.text_entry_mut(active.target)
        {
            let _ = entry.touch(
                TouchChange {
                    id: active.id,
                    point: Vec2::ZERO,
                    phase: TouchPhase::Cancel,
                },
                Instant::now(),
                false,
            );
        }
    }

    pub(super) fn poll_text_touch(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        // Exit inline preview text editing if playback starts.
        if let Screen::Editor(editor) = &mut self.screen
            && editor.preview_text.is_some()
            && editor.is_preview_playing()
        {
            self.finish_edit(true);
            if self.ui.controls.focused() == Some(Action::PreviewText) {
                self.ui.controls.focus(None);
                self.update_ime();
            }
            changed = true;
        }
        if let Some(active) = self.ui.touch_text {
            let mut promoted = false;
            if let Some(entry) = self.text_entry_mut(active.target)
                && entry.poll_touch(now)
            {
                changed = true;
                promoted = entry.touch_active() || entry.overlay_snapshot(None).is_some();
            }
            if promoted {
                self.cancel_touch_scroll();
                match active.target {
                    TextTarget::Field(action) => self.focus_text_action(action),
                    TextTarget::PreviewOcr => {
                        self.finish_edit(true);
                        self.ui.controls.focus(None);
                        self.update_ime();
                        self.invalidate_preview_surface();
                    }
                }
            }
        } else {
            if self.accepts_text()
                && !self.code_focused()
                && let Some(field) = self.input_field()
            {
                changed |= field.poll_touch(now);
            }
            if let Some(ocr) = self.text_entry_mut(TextTarget::PreviewOcr)
                && ocr.poll_touch(now)
            {
                changed = true;
                self.invalidate_preview_surface();
            }
        }
        changed
    }

    pub(super) fn text_touch_deadline(&self) -> Option<Instant> {
        let active = self
            .ui
            .touch_text
            .and_then(|a| self.text_entry(a.target))
            .and_then(TextField::touch_deadline);
        let focused = (self.accepts_text() && !self.code_focused())
            .then(|| self.text_field())
            .flatten()
            .and_then(TextField::touch_deadline);
        let ocr = self
            .text_entry(TextTarget::PreviewOcr)
            .and_then(TextField::touch_deadline);
        [active, focused, ocr].into_iter().flatten().min()
    }

    fn invalidate_preview_surface(&mut self) {
        if let Screen::Editor(editor) = &mut self.screen {
            editor.surface.invalidate();
        }
    }

    pub(super) fn dispatch_preview_touch(
        &mut self,
        changes: &[TouchChange],
        event_loop: &ActiveEventLoop,
    ) {
        if let Some(layout) = self.layout()
            && let Screen::Editor(editor) = &mut self.screen
        {
            let local: Vec<_> = changes
                .iter()
                .map(|&c| TouchChange {
                    id: c.id,
                    point: c.point - layout.preview.min,
                    phase: c.phase,
                })
                .collect();
            match editor.preview_event(
                layout.preview.size(),
                shrimply_preview_interaction_nori::surface::Event::Touch(&local),
            ) {
                Ok(output) => {
                    if let Some(redo) = output.history {
                        self.project_action(
                            if redo {
                                super::project_menu::Action::Redo
                            } else {
                                super::project_menu::Action::Undo
                            },
                            event_loop,
                        );
                    }
                }
                Err(error) => self.status = error,
            }
        }
    }

    fn hit_active_text_handle(&self, point: Vec2) -> Option<TextTarget> {
        if self.accepts_text()
            && !self.code_focused()
            && let Some(action) = self.ui.controls.focused()
            && self
                .text_field()
                .is_some_and(|f| f.hit_handle(point).is_some())
        {
            return Some(TextTarget::Field(action));
        }
        if self.ui.no_overlay()
            && self.layout().is_some_and(|l| !l.preview_covered())
            && self
                .text_entry(TextTarget::PreviewOcr)
                .is_some_and(|e| e.hit_handle(point).is_some())
        {
            return Some(TextTarget::PreviewOcr);
        }
        None
    }

    /// Unified AOSP touch router for all text entries: Nori TextFields, inline PreviewText,
    /// and Preview OCR. Returns `Some(redraw)` when the touch event was handled.
    pub(super) fn handle_text_touch(
        &mut self,
        change: TouchChange,
        now: Instant,
        event_loop: &ActiveEventLoop,
    ) -> Option<bool> {
        if let Some(active) = self.ui.touch_text {
            if change.id != active.id {
                let dragging = self
                    .text_entry(active.target)
                    .is_some_and(TextField::touch_active);
                if change.phase == TouchPhase::Begin && !dragging {
                    self.cancel_text_touch();
                    if active.target == TextTarget::PreviewOcr {
                        self.ui.canvas_contacts.push((active.id, Pane::Preview));
                        self.pane_focus = Some(Pane::Preview);
                        self.dispatch_preview_touch(
                            &[TouchChange {
                                id: active.id,
                                point: active.origin,
                                phase: TouchPhase::Begin,
                            }],
                            event_loop,
                        );
                    }
                    return None;
                }
                return Some(false);
            }
            let Some(entry) = self.text_entry_mut(active.target) else {
                self.ui.touch_text = None;
                return None;
            };
            let was_active = entry.touch_active();
            let had_sel = !entry.selection().is_empty();
            let outcome = entry.touch(change, now, true);
            return match change.phase {
                TouchPhase::Move => match outcome {
                    TouchEventResult::Captured => {
                        self.cancel_touch_scroll();
                        if active.target == TextTarget::PreviewOcr {
                            self.invalidate_preview_surface();
                        }
                        Some(true)
                    }
                    TouchEventResult::Pending => Some(false),
                    TouchEventResult::ReleasedToScroll | TouchEventResult::Ignored => {
                        self.ui.touch_text = None;
                        if active.target == TextTarget::PreviewOcr {
                            self.ui.canvas_contacts.push((active.id, Pane::Preview));
                            self.pane_focus = Some(Pane::Preview);
                            self.dispatch_preview_touch(
                                &[
                                    TouchChange {
                                        id: active.id,
                                        point: active.origin,
                                        phase: TouchPhase::Begin,
                                    },
                                    change,
                                ],
                                event_loop,
                            );
                            return Some(true);
                        }
                        None
                    }
                },
                TouchPhase::End => {
                    self.ui.touch_text = None;
                    self.cancel_touch_scroll();
                    match active.target {
                        TextTarget::Field(action) => self.focus_text_action(action),
                        TextTarget::PreviewOcr => {
                            self.invalidate_preview_surface();
                            let still_empty = self
                                .text_entry(TextTarget::PreviewOcr)
                                .is_some_and(|e| e.selection().is_empty());
                            if !was_active && !had_sel && still_empty {
                                self.dispatch_preview_touch(
                                    &[
                                        TouchChange {
                                            id: active.id,
                                            point: active.origin,
                                            phase: TouchPhase::Begin,
                                        },
                                        change,
                                    ],
                                    event_loop,
                                );
                            }
                        }
                    }
                    Some(true)
                }
                TouchPhase::Cancel => {
                    self.ui.touch_text = None;
                    self.cancel_touch_scroll();
                    if active.target == TextTarget::PreviewOcr {
                        self.invalidate_preview_surface();
                    }
                    Some(true)
                }
                TouchPhase::Begin => None,
            };
        }

        if change.phase != TouchPhase::Begin
            || self.ui.touch_pointer.is_some()
            || !self.ui.canvas_contacts.is_empty()
        {
            return None;
        }
        let point = change.point;
        if self.on_text_toolbar(point) {
            self.cancel_touch_scroll();
            self.ui.touch_pointer = Some(change.id);
            self.motion(point);
            self.mouse(event_loop, MouseButton::Left, true, false);
            return Some(true);
        }

        // 1. Check active selection/insertion handles across focused field and Preview OCR.
        if let Some(target) = self.hit_active_text_handle(point) {
            let outcome = self
                .text_entry_mut(target)
                .map_or(TouchEventResult::Ignored, |e| e.touch(change, now, false));
            if outcome == TouchEventResult::Captured {
                self.cancel_touch_scroll();
                self.ui.touch_text = Some(ActiveTextTouch {
                    id: change.id,
                    target,
                    origin: point,
                });
                match target {
                    TextTarget::Field(action) => self.focus_text_action(action),
                    TextTarget::PreviewOcr => {
                        self.finish_edit(true);
                        self.ui.controls.focus(None);
                        self.update_ime();
                        self.invalidate_preview_surface();
                    }
                }
                return Some(true);
            }
        }

        // 2. Check direct hit on a TextField (including inline PreviewText) or Preview OCR text.
        let hit = if let Some(action) = self.text_hit(point) {
            let in_scroll = self.projects_at(point) || self.scroll_axes(point).is_some();
            Some((TextTarget::Field(action), in_scroll))
        } else if self.ui.no_overlay()
            && self
                .layout()
                .is_some_and(|l| !l.preview_covered() && l.preview_contains(point))
            && self.text_entry(TextTarget::PreviewOcr).is_some()
        {
            Some((TextTarget::PreviewOcr, true))
        } else {
            None
        };

        if let Some((target, in_scroll)) = hit
            && let Some(entry) = self.text_entry_mut(target)
        {
            match entry.touch(change, now, in_scroll) {
                TouchEventResult::Captured => {
                    self.cancel_touch_scroll();
                    self.ui.touch_text = Some(ActiveTextTouch {
                        id: change.id,
                        target,
                        origin: point,
                    });
                    match target {
                        TextTarget::Field(action) => self.focus_text_action(action),
                        TextTarget::PreviewOcr => {
                            self.finish_edit(true);
                            self.ui.controls.focus(None);
                            self.update_ime();
                            self.invalidate_preview_surface();
                        }
                    }
                    return Some(true);
                }
                TouchEventResult::Pending => {
                    self.cancel_touch_scroll();
                    self.ui.touch_text = Some(ActiveTextTouch {
                        id: change.id,
                        target,
                        origin: point,
                    });
                    if matches!(target, TextTarget::Field(_)) && in_scroll {
                        self.ui.touch_scroll.begin(change.id, point, now);
                        return Some(false);
                    }
                    return Some(target != TextTarget::PreviewOcr);
                }
                TouchEventResult::Ignored | TouchEventResult::ReleasedToScroll => {}
            }
        }

        // 3. Double-tap on a selected Preview TextItem enters inline editing.
        if self.ui.no_overlay()
            && let Some(layout) = self.layout()
            && layout.preview_contains(point)
            && let Some((prev_time, prev_point)) = self.ui.last_preview_tap
            && now.saturating_duration_since(prev_time) <= DOUBLE_TAP_TIMEOUT
            && prev_point.distance(point) <= DOUBLE_TAP_SLOP
            && let Screen::Editor(editor) = &mut self.screen
            && editor.begin_preview_text_edit(layout.preview, point, true)
        {
            self.ui.last_preview_tap = None;
            self.cancel_touch_scroll();
            self.focus_text_action(Action::PreviewText);
            return Some(true);
        }

        self.dismiss_text_overlays();
        None
    }

    pub(super) fn activate_floating_text_toolbar(&mut self, action: TextToolbarAction) {
        let target = if self.accepts_text()
            && !self.code_focused()
            && let Some(focused) = self.ui.controls.focused()
        {
            TextTarget::Field(focused)
        } else {
            TextTarget::PreviewOcr
        };
        self.activate_text_toolbar(target, action);
    }

    pub(super) fn activate_text_toolbar(&mut self, target: TextTarget, action: TextToolbarAction) {
        match target {
            TextTarget::Field(field_action) => {
                if self.ui.controls.focused() != Some(field_action) {
                    self.focus_text_action(field_action);
                }
                match action {
                    TextToolbarAction::Cut => {
                        self.clipboard_key("x");
                    }
                    TextToolbarAction::Copy => {
                        self.clipboard_key("c");
                        if let Some(field) = self.input_field() {
                            field.dismiss_touch_overlay();
                        }
                    }
                    TextToolbarAction::Paste => {
                        self.clipboard_key("v");
                    }
                    TextToolbarAction::SelectAll => {
                        if let Some(field) = self.input_field() {
                            field.select_all();
                        }
                    }
                    TextToolbarAction::Highlight => {}
                }
            }
            TextTarget::PreviewOcr => {
                let Screen::Editor(editor) = &mut self.screen else {
                    return;
                };
                match action {
                    TextToolbarAction::Copy => {
                        if let Some(text) = editor.preview_selection() {
                            editor.surface.clear_text_selection();
                            self.submit_clipboard(clipboard::Request::Write(
                                clipboard::CopyText::Selection(text),
                            ));
                        }
                    }
                    TextToolbarAction::SelectAll => {
                        editor.select_all_preview_text();
                    }
                    TextToolbarAction::Highlight => {
                        let res = editor.insert_preview_highlights();
                        self.report_err(res);
                    }
                    TextToolbarAction::Cut | TextToolbarAction::Paste => {}
                }
            }
        }
    }

    pub(crate) fn draw_active_text_overlay(
        screen: &Screen,
        dialog: Option<&super::Dialog>,
        dropdown: Option<&super::dropdown::Popup>,
        header_height: f32,
        ui: &mut crate::view::Ui<'_>,
        viewport: Rect,
    ) -> Option<Rect> {
        let focused = ui.controls.focused();
        let active_dropdown = dropdown.filter(|p| p.closed.is_none());
        let expected = expected_text_action(active_dropdown, dialog, screen, focused);
        let field = (focused.is_some() && focused == expected)
            .then(|| {
                resolve_text_field_parts!(
                    active_dropdown,
                    dialog,
                    screen,
                    focused,
                    ;
                    as_ref,
                    as_deref,
                    get,
                    inspector_field
                )
            })
            .flatten();
        let overlay = if let Some(field) = field {
            field
                .overlay_snapshot(None)
                .map(|snap| (snap, field.toolbar_capabilities(), false))
        } else if dialog.is_none()
            && dropdown.is_none()
            && let Screen::Editor(editor) = screen
        {
            let layout = editor.layout(viewport.size(), header_height);
            (!layout.preview_covered())
                .then(|| {
                    let entry = editor.ocr_text_entry()?;
                    entry
                        .overlay_snapshot(Some(editor.ocr_accent()))
                        .map(|snap| (snap, entry.toolbar_capabilities(), true))
                })
                .flatten()
        } else {
            None
        };
        let (snap, caps, ocr) = overlay?;
        let entries = Self::text_toolbar_entries(caps, ocr);
        let items: Vec<_> = entries
            .iter()
            .map(|(label, action)| ToolbarItem {
                label: label.as_ref(),
                action: Action::TextToolbar(*action),
            })
            .collect();
        draw_text_overlay(ui, viewport, &snap, &items)
    }
}
