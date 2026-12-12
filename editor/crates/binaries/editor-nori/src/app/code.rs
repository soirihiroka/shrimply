use super::*;
use crate::window::clipboard;
use shrimply_code_editor_ffi::nori::CodeField;
use shrimply_code_editor_ffi::{Command, KeyInput, Modifiers, Pointer, utf16_at_byte};
use shrimply_inspector_ffi::CategoryIcon;
use winit::{
    event::Ime,
    keyboard::{Key, NamedKey},
};

impl Editor {
    pub(super) fn field_mut(&mut self, id: CodeId) -> Option<&mut CodeField> {
        match id {
            CodeId::Script => Some(&mut self.code.current_mut()?.view),
            CodeId::Expression(i) => Some(
                &mut self
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get_mut(&i)?
                    .field,
            ),
        }
    }

    fn code_edited(&mut self, id: CodeId) {
        match id {
            CodeId::Script => self.code.current_mut().unwrap().edited(),
            CodeId::Expression(i) => self
                .inspector_state
                .graphs
                .expressions
                .active
                .get_mut(&i)
                .unwrap()
                .edited(&self.inspector),
        }
    }
}

impl App {
    // Switching documents can flush edits and publish new project revisions.
    // Do this outside both the frame and layer tracking scopes.
    pub(super) fn prepare_inspector(&mut self) {
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        let target_changed = editor.refresh_document();
        if let Some(dialog) = &mut self.ui.dialog
            && !dialog.refresh_properties(editor)
        {
            self.ui.dialog = None;
            self.ui.dropdown = None;
        }
        if target_changed && let Err(error) = editor.finish_text(true) {
            self.proxy.send_event(Event::ReportError(error)).ok();
        }
        if target_changed {
            self.inspector_scroll.reset();
            if let Some(scrub) = self.ui.scrub.take() {
                self.ui.pointer_lock = None;
                if let Err(error) = scrub.finish(editor, false) {
                    self.proxy.send_event(Event::ReportError(error)).ok();
                }
            }
            let state = &mut editor.inspector_state;
            state.tree.clear();
            state.transitions.clear();
            state.graphs.settle();
            state.unlocked.clear();
            self.inspector_tab = editor
                .document
                .categories
                .iter()
                .position(|tab| {
                    Some(tab.key) == state.list.active_category(&editor.document.target)
                })
                .unwrap_or(0);
            if self.ui.dialog.is_none() {
                self.ui.controls.focus(None);
                self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
            }
        }
        let tab = editor
            .document
            .categories
            .get(self.inspector_tab)
            .filter(|_| editor.view.inspector_visible && !editor.fullscreen)
            .map(|tab| tab.icon);
        if let Err(error) = editor.sync_controls(tab.map(|_| self.inspector_tab)) {
            self.proxy.send_event(Event::ReportError(error)).ok();
        }
        let live = &mut editor.inspector_state.performance;
        if tab == Some(CategoryIcon::Performance) {
            live.get_or_insert_with(|| {
                shrimply_components_nori::live_performance::LivePerformance::new(Instant::now())
            });
        } else {
            *live = None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        editor.inspect(tab == Some(CategoryIcon::Preview));
        let visible = tab == Some(CategoryIcon::Code);
        let changed = editor
            .code
            .mount(&editor.inspector, visible.then_some(&editor.document));
        let expanded = self.ui.dialog.as_ref().and_then(|d| d.expression.as_ref());
        let expanded = match expanded {
            Some(view)
                if editor
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&view.index)
                    .is_some_and(|e| e.property.same_control(&view.property)) =>
            {
                Some(view.index)
            }
            Some(_) => {
                self.ui.dialog = None;
                self.ui.controls.focus(None);
                self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
                None
            }
            None => None,
        };
        let focused = self.ui.controls.focused();
        if self.ui.dialog.is_none()
            && self.ui.dropdown.is_none()
            && editor.inspector_state.focused != focused
        {
            editor.inspector_state.focused = focused;
            if let Some(action) = focused
                && let Some(target) = self
                    .ui
                    .controls
                    .targets()
                    .iter()
                    .find(|t| t.action == action)
                && editor.focus_inspector_at(target.bounds.center())
            {
                self.pane_focus = Some(Pane::Inspector);
            }
        }
        let mut dirty = changed;
        if let Some(draft) = editor.code.current_mut() {
            dirty |= draft
                .view
                .focus(self.ui.dialog.is_none() && focused == Some(Action::Code(CodeId::Script)));
        }
        for (&i, expr) in &mut editor.inspector_state.graphs.expressions.active {
            dirty |= expr.focus(
                (self.ui.dialog.is_none() || expanded == Some(i))
                    && focused == Some(Action::Code(CodeId::Expression(i))),
            );
        }
        if dirty {
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn code_field(&self, id: CodeId) -> Option<&CodeField> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        match id {
            CodeId::Script => Some(&editor.code.current()?.view),
            CodeId::Expression(i) => Some(
                &editor
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&i)?
                    .field,
            ),
        }
    }

    pub(super) fn focused_code(&self) -> Option<&CodeField> {
        let Some(Action::Code(id)) = self.ui.controls.focused() else {
            return None;
        };
        if self
            .ui
            .dialog
            .as_ref()
            .is_some_and(|d| d.expression.as_ref().map(|v| CodeId::Expression(v.index)) != Some(id))
        {
            return None;
        }
        self.code_field(id)
    }

    pub(super) fn code_focused(&self) -> bool {
        self.ui.dropdown.is_none() && self.focused_code().is_some()
    }

    pub(super) fn edit_code(&mut self, edit: impl FnOnce(&mut CodeField)) {
        if let Some(Action::Code(id)) = self.ui.controls.focused()
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(field) = editor.field_mut(id)
        {
            field.focus(true);
            edit(field);
            editor.code_edited(id);
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn code_ime(&mut self, event: Ime) {
        self.edit_code(|draft| {
            let editor = &mut draft.editor;
            match event {
                Ime::Commit(text) => {
                    editor.cancel_composition();
                    editor.insert(&text);
                }
                Ime::Preedit(text, cursor) if !text.is_empty() => {
                    let (a, b) = cursor.unwrap_or((text.len(), text.len()));
                    editor.compose_utf16(
                        None,
                        &text,
                        utf16_at_byte(&text, a)..utf16_at_byte(&text, b),
                    );
                }
                Ime::Preedit(..) | Ime::Disabled => editor.cancel_composition(),
                Ime::Enabled => {}
            }
        });
    }

    fn code_modifiers(&self) -> Modifiers {
        let m = self.ui.modifiers;
        Modifiers {
            control: self.primary(),
            shift: m.shift_key(),
            alt: m.alt_key(),
            meta: m.super_key(),
        }
    }

    pub(super) fn code_key(&mut self, key: &Key, text: Option<&str>) -> bool {
        if !self.code_focused() {
            return false;
        }
        let modifiers = self.code_modifiers();
        if matches!(key, Key::Named(NamedKey::F6))
            || (modifiers.control && matches!(key, Key::Named(NamedKey::Tab)))
        {
            return false;
        }
        let mut error = None;
        let mut save = false;
        let mut handled = true;
        self.edit_code(|draft| {
            let editor = &mut draft.editor;
            if editor.composition_utf16().is_some() && !matches!(key, Key::Named(NamedKey::Escape))
            {
                return;
            }
            let primary = modifiers.control && !modifiers.alt;
            let shift = modifiers.shift;
            use Command::*;
            use Key::{Character, Named};
            let command = match key {
                #[cfg(not(target_arch = "wasm32"))]
                Named(NamedKey::Tab)
                    if !shift
                        && draft
                            .inline
                            .as_mut()
                            .is_some_and(|inline| inline.accept(editor)) =>
                {
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                Named(NamedKey::Escape)
                    if draft.inline.as_mut().is_some_and(|inline| inline.dismiss()) =>
                {
                    return;
                }
                Named(NamedKey::ArrowLeft) => Left,
                Named(NamedKey::ArrowRight) => Right,
                Named(NamedKey::ArrowUp) => Up,
                Named(NamedKey::ArrowDown) => Down,
                Named(NamedKey::Home) => Home,
                Named(NamedKey::End) => End,
                Named(NamedKey::Delete) => Delete,
                Named(NamedKey::Backspace) => Backspace,
                Named(NamedKey::Enter) => Newline,
                Named(NamedKey::Tab) => Tab,
                Named(NamedKey::Escape) => Dismiss,
                #[cfg(not(target_arch = "wasm32"))]
                Named(NamedKey::Space)
                    if primary
                        && shift
                        && draft
                            .inline
                            .as_mut()
                            .is_some_and(|inline| inline.request(editor)) =>
                {
                    Dismiss
                }
                Named(NamedKey::Space) if primary => Complete,
                Named(NamedKey::F3) => {
                    editor.shortcut(&KeyInput {
                        key: "F3".into(),
                        modifiers,
                    });
                    return;
                }
                Character(name)
                    if (primary || modifiers.alt)
                        && editor.shortcut(&KeyInput {
                            key: name.to_string(),
                            modifiers,
                        }) =>
                {
                    return;
                }
                Character(name) if primary => match name.to_ascii_lowercase().as_str() {
                    "c" | "x" => {
                        error = editor
                            .write_clipboard(name.eq_ignore_ascii_case("x"), clipboard::copy)
                            .err();
                        return;
                    }
                    "v" => {
                        error = clipboard::paste().map(|s| editor.paste_clipboard(&s)).err();
                        return;
                    }
                    "s" if !shift => {
                        save = true;
                        Format
                    }
                    "z" if !shift => Undo,
                    "z" | "y" => Redo,
                    "a" => SelectAll,
                    "/" => ToggleComment,
                    _ => return,
                },
                Character(name)
                    if modifiers.alt && !modifiers.control && name.eq_ignore_ascii_case("z") =>
                {
                    ToggleWordWrap
                }
                _ => {
                    if !primary
                        && !modifiers.meta
                        && let Some(value) =
                            text.filter(|value| !value.chars().any(char::is_control))
                    {
                        editor.type_text(value);
                    }
                    return;
                }
            };
            if !editor.command(command, shift, primary) && matches!(key, Named(NamedKey::Escape)) {
                handled = false;
            }
        });
        if save
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.code.current_mut()
        {
            draft.save(&editor.inspector);
        }
        if let Some(error) = error {
            self.report(error);
        }
        handled
    }

    pub(super) fn code_pointer(&mut self, id: CodeId, pos: Vec2, phase: winit::event::TouchPhase) {
        use winit::event::TouchPhase::*;
        static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
        let modifiers = self.code_modifiers();
        if let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
        {
            let point = draft.to_local.transform_point2(pos);
            let pointer = Pointer {
                x: point.x,
                y: point.y,
                touch: self.ui.touch_pointer.is_some(),
                time: START.elapsed().as_secs_f64() * 1000.,
                modifiers,
                ..Default::default()
            };
            match phase {
                Started => {
                    draft.focus(true);
                    draft.editor.pointer_down(pointer);
                }
                Moved => {
                    if !draft.editor.pointer_move(pointer) {
                        return;
                    }
                }
                Ended => {
                    draft.editor.pointer_up(pointer);
                }
                Cancelled => draft.editor.pointer_cancel(pointer),
            }
            if phase != Moved || self.ui.controls.captured() == Some(Action::Code(id)) {
                editor.code_edited(id);
            }
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }
}
