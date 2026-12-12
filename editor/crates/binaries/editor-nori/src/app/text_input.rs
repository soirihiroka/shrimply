use super::{Action, App, Screen, TextField};
use crate::window::clipboard;
use nori_ui::text_entry::Movement;
use panko::Vec2;
use std::time::Instant;
use winit::keyboard::{Key, NamedKey};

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
            }
            Ime::Disabled => {
                if let Some(field) = self.input_field() {
                    field.set_preedit("", None);
                }
            }
            _ => {}
        }
    }

    pub(super) fn update_ime(&self) {
        use winit::window::ImePurpose;
        let enabled =
            self.accepts_text() && !self.text_field().is_some_and(TextField::is_read_only);
        self.window_host().set_ime(enabled.then(|| {
            if self.text_field().is_some_and(TextField::is_password) {
                ImePurpose::Password
            } else {
                ImePurpose::Normal
            }
        }));
        if self.code_focused()
            && let Some(draft) = self.focused_code()
        {
            self.window_host().ime_cursor(
                draft.caret.min + Vec2::splat(self.window_host().inset()),
                draft.caret.size().max(Vec2::ONE),
            );
        } else if enabled
            && let Some(geometry) = self.text_target()
            && let Some(caret) = self.text_field().and_then(TextField::caret_bounds)
        {
            let origin = geometry.transform.transform_point2(caret.min)
                + Vec2::splat(self.window_host().inset());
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
            .dropdown
            .as_ref()
            .is_some_and(|p| p.search.is_some() && p.closed.is_none())
        {
            Action::DropdownSearch
        } else if let Some(dialog) = &mut self.ui.dialog {
            if dialog.number_edit.is_some()
                || matches!(self.ui.controls.focused(), Some(Action::Field(_)))
                    && dialog.panel.is_some()
            {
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
        if let Some(popup) = self.ui.dropdown.as_ref().filter(|p| p.closed.is_none()) {
            return popup.search.as_ref().map(|_| Action::DropdownSearch);
        }
        if let Some(dialog) = &self.ui.dialog {
            if let Some(form) = &dialog.form {
                return self.ui.controls.focused().filter(|a| {
                    matches!(a,Action::Field(i) if *i<form.fields.len()) && !form.pending
                });
            }
            if let Some(action @ Action::Field(i)) = self.ui.controls.focused()
                && dialog.panel.as_ref().is_some_and(|p| i < p.fields.len())
            {
                return Some(action);
            }
            if let Some((i, _)) = &dialog.number_edit {
                return Some(Action::Choice(*i));
            }
            return dialog.input.as_ref().map(|_| Action::Entry);
        }
        match &self.screen {
            Screen::Launcher(_) => Some(Action::Search),
            Screen::Editor(editor) if editor.rename.is_some() => Some(Action::Entry),
            Screen::Editor(editor) if editor.property_edit.is_some() => {
                editor.property_edit.as_ref().map(|edit| edit.action)
            }
            Screen::Editor(_)
                if matches!(
                    self.ui.controls.focused(),
                    Some(Action::InspectorText(_) | Action::ExpressionText(..))
                ) =>
            {
                self.ui.controls.focused()
            }
            Screen::Editor(editor) if editor.document.media_bin().is_some() => {
                Some(Action::MediaSearch)
            }
            _ => None,
        }
    }

    pub(super) fn named_field(&self, action: Action) -> Option<&TextField> {
        match action {
            Action::Field(i) => {
                let dialog = self.ui.dialog.as_ref()?;
                dialog
                    .form
                    .as_ref()
                    .and_then(|f| f.fields.get(i))
                    .or_else(|| dialog.panel.as_ref()?.fields.get(i))
            }
            Action::InspectorText(i) => {
                let Screen::Editor(editor) = &self.screen else {
                    return None;
                };
                Some(&editor.inspector_state.fields.get(&i)?.field)
            }
            Action::ExpressionText(i, part) => {
                let Screen::Editor(editor) = &self.screen else {
                    return None;
                };
                Some(
                    editor
                        .inspector_state
                        .graphs
                        .expressions
                        .active
                        .get(&i)?
                        .text(part),
                )
            }
            _ => None,
        }
    }

    pub(super) fn text_field(&self) -> Option<&TextField> {
        if let Some(popup) = self.ui.dropdown.as_ref().filter(|p| p.closed.is_none()) {
            return popup.state.search.as_deref();
        }
        if let Some(
            action @ (Action::Field(_) | Action::InspectorText(_) | Action::ExpressionText(..)),
        ) = self.ui.controls.focused()
        {
            return self.named_field(action);
        }
        if let Some(dialog) = &self.ui.dialog {
            return dialog
                .number_edit
                .as_ref()
                .map(|(_, field)| field)
                .or(dialog.input.as_ref());
        }
        match &self.screen {
            Screen::Launcher(launcher) => Some(&launcher.search),
            Screen::Editor(editor) => editor
                .rename
                .as_ref()
                .or_else(|| editor.property_edit.as_ref().map(|edit| &edit.field))
                .or_else(|| {
                    editor
                        .document
                        .media_bin()
                        .is_some()
                        .then_some(&editor.search)
                }),
            _ => None,
        }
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
        if let Some(popup) = self.ui.dropdown.as_mut().filter(|p| p.closed.is_none()) {
            if let (Some(search), Some(input)) = (&popup.search, &popup.state.search) {
                // Filtering can assign a different command to a pressed row.
                if matches!(self.ui.controls.captured(), Some(Action::DropdownOption(_))) {
                    self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
                }
                popup.choices = (search.results)(input.text());
                let appearance = self.appearance.get();
                popup.selected = popup
                    .choices
                    .iter()
                    .position(|choice| choice.is_selected(appearance));
                popup.state.reset_results();
            }
            return;
        }
        if let Some(dialog) = &mut self.ui.dialog {
            if dialog.number_edit.is_some()
                || matches!(self.ui.controls.focused(), Some(Action::Field(_)))
                    && dialog.panel.is_some()
            {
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
                    if let Some(Action::InspectorText(i)) = self.ui.controls.focused() {
                        if let Err(error) = editor.update_text(i) {
                            self.report(error);
                        }
                    } else {
                        self.inspector_scroll.reset();
                        editor.layers.inspector.invalidate();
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
        let result = if editor.inspector_state.pending_text.is_some() {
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
        if let Err(error) = result {
            self.report(error);
        }
    }

    pub(super) fn edit_text(&mut self, key: &Key, text: Option<&str>) -> bool {
        let (shift, control, alt) = (
            self.ui.modifiers.shift_key(),
            self.ui.modifiers.control_key(),
            self.ui.modifiers.alt_key(),
        );
        let primary = if cfg!(target_os = "macos") {
            self.ui.modifiers.super_key()
        } else {
            control
        };
        let field = self.input_field();
        let Some(field) = field else { return false };
        let word = control || (cfg!(target_os = "macos") && alt);
        let edited = match key {
            Key::Character(value) if primary => match value.to_ascii_lowercase().as_str() {
                "a" if shift => {
                    field.select_none();
                    false
                }
                "a" | "/" => {
                    field.select_all();
                    false
                }
                "\\" => {
                    field.select_none();
                    false
                }
                "z" | "y" if !field.is_read_only() => {
                    field.undo(shift || value.eq_ignore_ascii_case("y"));
                    true
                }
                "c" | "x" if !field.is_password() && !field.selection().is_empty() => {
                    match clipboard::copy(field.selected_text()) {
                        Ok(()) if !field.is_read_only() && value.eq_ignore_ascii_case("x") => {
                            field.insert("");
                            true
                        }
                        Ok(()) => false,
                        Err(error) => {
                            tracing::warn!(%error, "Text clipboard");
                            false
                        }
                    }
                }
                "v" if !field.is_read_only() => match clipboard::paste() {
                    Ok(text) => {
                        field.insert(&text);
                        true
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Text clipboard");
                        false
                    }
                },
                _ => false,
            },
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
                let direction = if *key == Key::Named(NamedKey::ArrowLeft) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if word {
                        Movement::Word(direction)
                    } else {
                        Movement::Character(direction)
                    },
                    shift,
                );
                false
            }
            Key::Named(NamedKey::Home | NamedKey::End) => {
                let direction = if *key == Key::Named(NamedKey::Home) {
                    -1
                } else {
                    1
                };
                field.move_cursor(
                    if field.is_multiline() && !primary {
                        Movement::LineEnd(direction)
                    } else {
                        Movement::End(direction)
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
        self.ui
            .controls
            .targets()
            .iter()
            .find(|target| target.action == action)?;
        self.text_field()?.geometry()
    }

    pub(super) fn text_hit(&self, position: Vec2) -> Option<Action> {
        self.ui.controls.hit(position).filter(|&target| {
            matches!(
                target,
                Action::Field(_)
                    | Action::InspectorText(_)
                    | Action::ExpressionText(..)
                    | Action::Entry
            ) || self.text_action() == Some(target)
        })
    }

    pub(super) fn input_field(&mut self) -> Option<&mut TextField> {
        if let Some(popup) = self.ui.dropdown.as_mut().filter(|p| p.closed.is_none()) {
            return popup.state.search.as_deref_mut();
        }
        if let Some(dialog) = &mut self.ui.dialog {
            if let Some(form) = &mut dialog.form {
                let Action::Field(i) = self.ui.controls.focused()? else {
                    return None;
                };
                return form.fields.get_mut(i);
            }
            if let Some(Action::Field(i)) = self.ui.controls.focused() {
                return dialog.panel.as_mut()?.fields.get_mut(i);
            }
            return dialog
                .number_edit
                .as_mut()
                .map(|(_, field)| field)
                .or(dialog.input.as_mut());
        }
        match &mut self.screen {
            Screen::Launcher(launcher) => Some(&mut launcher.search),
            Screen::Editor(editor) => {
                if let Some(Action::InspectorText(i)) = self.ui.controls.focused() {
                    return Some(&mut editor.inspector_state.fields.get_mut(&i)?.field);
                }
                if let Some(Action::ExpressionText(i, part)) = self.ui.controls.focused() {
                    return Some(
                        editor
                            .inspector_state
                            .graphs
                            .expressions
                            .active
                            .get_mut(&i)?
                            .text_mut(part),
                    );
                }
                editor
                    .rename
                    .as_mut()
                    .or_else(|| editor.property_edit.as_mut().map(|edit| &mut edit.field))
                    .or(Some(&mut editor.search))
            }
            _ => None,
        }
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
        let Some(geometry) = self.text_field().and_then(TextField::geometry) else {
            return false;
        };
        let now = Instant::now();
        let clicks = self
            .ui
            .entry_press
            .filter(|(time, point, _)| {
                self.click_settings()
                    .continues_click(now.duration_since(*time), *point - position)
            })
            .map_or(1, |(_, _, clicks)| clicks + 1);
        self.ui.entry_press = (clicks < 3).then_some((now, position, clicks));
        let shift = self.ui.modifiers.shift_key();
        if let Some(field) = self.input_field() {
            field.press(
                geometry.content,
                geometry.transform.inverse().transform_point2(position),
                clicks,
                shift,
            );
        }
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
}
