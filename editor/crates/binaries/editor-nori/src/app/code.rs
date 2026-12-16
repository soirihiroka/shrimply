use super::shortcuts::register;
use super::*;
use crate::editor::code::CodeField;
use ebi_editor::{Command, FindAction, FindOption, utf16_at_byte};
use nori::input::shortcut::Handler::Sync;
use nori::input::{Key, KeyboardEvent, PointerInput, PointerTool, TouchPhase};
use shrimply_inspector_core::CategoryIcon;
use winit::event::Ime;

register! { Code {
    CODE_FIND ("code-find", "Find"): ["Primary+F"] => Sync(|app, _| app.code_command(Command::Find));
    CODE_NEXT ("code-find-next", "Find next"): { Apple: ["F3", "Primary+G"], Standard: ["F3"] } => Sync(|app, _| app.code_command(Command::FindNext));
    CODE_PREVIOUS ("code-find-previous", "Find previous"): { Apple: ["Shift+F3", "Primary+Shift+G"], Standard: ["Shift+F3"] } => Sync(|app, _| app.code_command(Command::FindPrevious));
    CODE_COMMENT ("code-comment", "Toggle comment"): ["Primary+/"] => Sync(|app, _| app.code_command(Command::ToggleComment));
    CODE_WRAP ("code-wrap", "Toggle word wrap"): ["Alt+Z"] => Sync(|app, _| app.code_command(Command::ToggleWordWrap));
    CODE_COMPLETE ("code-complete", "Show completions"): ["Primary+Space"] => Sync(|app, _| app.code_command(Command::Complete));
    #[cfg(not(target_arch = "wasm32"))]
    CODE_INLINE ("code-inline", "Request inline suggestion"): ["Primary+Shift+Space"] => Sync(|app, _| app.edit_code(|draft| {
        if draft.inline.as_mut().is_some_and(|inline| inline.request(&draft.editor)) {
            draft.editor.command(Command::Dismiss, false, false);
        }
    }));
    CODE_FOLD ("code-fold", "Fold"): ["Primary+[", "Primary+{"] => Sync(|app, _| app.code_command(Command::Fold));
    CODE_UNFOLD ("code-unfold", "Unfold"): ["Primary+]", "Primary+}"] => Sync(|app, _| app.code_command(Command::Unfold));
}}

register! { CodeFind {
    FIND_CASE ("code-find-case", "Match case"): ["Alt+C"] once => Sync(|app, _| app.toggle_find(FindOption::CaseSensitive));
    FIND_WORD ("code-find-word", "Match whole word"): ["Alt+W"] once => Sync(|app, _| app.toggle_find(FindOption::WholeWord));
    FIND_REGEX ("code-find-regex", "Use regular expression"): ["Alt+R"] once => Sync(|app, _| app.toggle_find(FindOption::Regex));
}}

impl Editor {
    fn field(&self, id: CodeId) -> Option<&CodeField> {
        match id {
            CodeId::Script => Some(&self.code.current()?.view),
            CodeId::Expression(i) => Some(
                &self
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&i)?
                    .field,
            ),
        }
    }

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
        let proxy = &self.proxy;
        if target_changed {
            if let Err(error) = editor.finish_text(true) {
                let _ = proxy.send_event(Event::ReportError(error));
            }
            self.inspector_scroll.reset();
            if self.ui.gesture.is_scrub()
                && let Gesture::Scrub { scrub, .. } = std::mem::take(&mut self.ui.gesture)
                && let Err(error) = scrub.finish(editor, false)
            {
                let _ = proxy.send_event(Event::ReportError(error));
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
                self.ui.cancel_controls();
            }
        }
        let tab = editor
            .document
            .categories
            .get(self.inspector_tab)
            .filter(|_| editor.panel_layout.get().inspector_visible && !editor.fullscreen)
            .map(|tab| tab.icon);
        if let Err(error) = editor.sync_controls(tab.map(|_| self.inspector_tab)) {
            let _ = proxy.send_event(Event::ReportError(error));
        }
        let live = &mut editor.inspector_state.performance;
        if tab == Some(CategoryIcon::Performance) {
            live.get_or_insert_with(|| {
                shrimply_components_nori::live_performance::LivePerformance::new(Instant::now())
            });
        } else {
            *live = None;
        }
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
                self.ui.cancel_controls();
                None
            }
            None => None,
        };
        let focused = self.ui.controls.focused();
        if self.ui.no_overlay() && editor.inspector_state.focused != focused {
            editor.inspector_state.focused = focused;
            if let Some(bounds) = focused.and_then(|a| self.ui.target_bounds(a))
                && editor.focus_inspector_at(bounds.center())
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
        editor.field(id)
    }

    pub(super) fn focused_code(&self) -> Option<&CodeField> {
        let Some(Action::Code(id)) = self.ui.controls.focused() else {
            return None;
        };
        if self.ui.dropdown.is_some()
            || self.ui.dialog.as_ref().is_some_and(|d| {
                d.expression.as_ref().map(|v| CodeId::Expression(v.index)) != Some(id)
            })
        {
            return None;
        }
        self.code_field(id)
    }

    pub(super) fn code_focused(&self) -> bool {
        self.focused_code().is_some()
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

    fn toggle_find(&mut self, option: FindOption) {
        self.edit_code(|draft| {
            draft.editor.find_action(FindAction::Toggle { option });
        });
    }

    pub(super) fn code_command(&mut self, command: Command) {
        self.edit_code(|draft| {
            draft.editor.command(command, false, false);
        });
    }

    pub(super) fn code_key(&mut self, event: KeyboardEvent, text: Option<&str>) -> bool {
        let KeyboardEvent { key, modifiers, .. } = event;
        if !self.code_focused()
            || key == Key::Function(6)
            || (modifiers.primary() && key == Key::Tab)
        {
            return false;
        }
        let mut handled = true;
        self.edit_code(|draft| {
            let editor = &mut draft.editor;
            if editor.composition_utf16().is_some() && key != Key::Escape {
                return;
            }
            let primary = modifiers.primary() && !modifiers.alt;
            let shift = modifiers.shift;
            use Command::*;
            let command = match key {
                #[cfg(not(target_arch = "wasm32"))]
                Key::Tab
                    if !shift
                        && draft
                            .inline
                            .as_mut()
                            .is_some_and(|inline| inline.accept(editor)) =>
                {
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                Key::Escape if draft.inline.as_mut().is_some_and(|inline| inline.dismiss()) => {
                    return;
                }
                Key::ArrowLeft => Left,
                Key::ArrowRight => Right,
                Key::ArrowUp => Up,
                Key::ArrowDown => Down,
                Key::Home => Home,
                Key::End => End,
                Key::Delete => Delete,
                Key::Backspace => Backspace,
                Key::Enter => Newline,
                Key::Tab => Tab,
                Key::Escape => Dismiss,
                Key::Character('a' | 'A') if primary => SelectAll,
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
            if !editor.command(command, shift, primary) && key == Key::Escape {
                handled = false;
            }
        });
        handled
    }

    pub(super) fn code_pointer(&mut self, id: CodeId, pos: Vec2, phase: TouchPhase) {
        if let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
        {
            let point = draft.to_local.transform_point2(pos);
            let mut input = PointerInput::new(point, self.ui.modifiers);
            if self.ui.touch_pointer.is_some() {
                input.tool = PointerTool::Touch;
            }
            if phase == TouchPhase::Begin {
                draft.focus(true);
            }
            if !draft.editor.pointer_event(input.event(phase)) {
                return;
            }
            if phase != TouchPhase::Move || self.ui.controls.captured() == Some(Action::Code(id)) {
                editor.code_edited(id);
            }
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }
}
