use super::shortcuts::register;
use super::*;
use crate::editor::code::CodeField;
use ebi_editor::{Command, FindAction, FindOption};
use nori::input::shortcut::Handler::Sync;
use nori::input::{Key, KeyboardEvent, PointerInput, PointerTool, TouchPhase};
use nori_ui::CodeEditor;
use shrimply_inspector_core::CategoryIcon;
use winit::event::Ime;

register! { Code {
    CODE_FORMAT ("code-format", "Format document"): ["Alt+Shift+F"] once => Sync(|app, _| app.code_command(Command::Format));
    CODE_REPLACE ("code-replace", "Find and replace"): { Apple: ["Primary+Alt+F"], Standard: ["Primary+H"] } once => Sync(|app, _| app.find_action(FindAction::OpenReplace));
    CODE_NEXT_OCCURRENCE ("code-select-next-occurrence", "Select next occurrence"): ["Primary+D"] => Sync(|app, _| app.edit_code(|draft| { draft.editor.select_next_occurrence(); }));

    CODE_MENU ("code-context-menu", "Show Context Menu"): ["Shift+F10"] once => Sync(|app, _| {
        if let Some(Action::Code(id)) = app.ui.controls.focused() {
            app.code_context_menu(id, None, false);
        }
    });
    CODE_FIND ("code-find", "Find"): ["Primary+F"] => Sync(|app, _| app.code_command(Command::Find));
    CODE_NEXT ("code-find-next", "Find next"): { Apple: ["F3", "Primary+G"], Standard: ["F3"] } => Sync(|app, _| app.code_command(Command::FindNext));
    CODE_PREVIOUS ("code-find-previous", "Find previous"): { Apple: ["Shift+F3", "Primary+Shift+G"], Standard: ["Shift+F3"] } => Sync(|app, _| app.code_command(Command::FindPrevious));
    CODE_COMMENT ("code-comment", "Toggle comment"): ["Primary+/"] => Sync(|app, _| app.code_command(Command::ToggleComment));
    CODE_WRAP ("code-wrap", "Toggle word wrap"): ["Alt+Z"] => Sync(|app, _| app.code_command(Command::ToggleWordWrap));
    CODE_COMPLETE ("code-complete", "Show completions"): ["Primary+Space"] => Sync(|app, _| app.code_command(Command::Complete));
    #[cfg(not(target_arch = "wasm32"))]
    CODE_INLINE ("code-inline", "Request inline suggestion"): ["Primary+Shift+Space"] => Sync(|app, _| app.edit_field(|draft| {
        if draft.inline.as_mut().is_some_and(|inline| inline.request(&draft.widget.editor)) {
            draft.widget.editor.command(Command::Dismiss, false, false);
        }
    }));
    CODE_FOLD ("code-fold", "Fold"): ["Primary+[", "Primary+{"] => Sync(|app, _| app.code_command(Command::Fold));
    CODE_UNFOLD ("code-unfold", "Unfold"): ["Primary+]", "Primary+}"] => Sync(|app, _| app.code_command(Command::Unfold));
}}

register! { CodeFind {
    FIND_TOGGLE_REPLACE ("code-find-toggle-replace", "Toggle replace field"): [] once => Sync(|app, _| app.find_action(FindAction::ToggleReplace));
    FIND_REPLACE ("code-replace-current", "Replace current match"): [] once => Sync(|app, _| app.find_action(FindAction::Replace { all: false }));
    FIND_REPLACE_ALL ("code-replace-all", "Replace all matches"): ["Primary+Alt+Enter"] once => Sync(|app, _| app.find_action(FindAction::Replace { all: true }));
    FIND_CASE ("code-find-case", "Match case"): ["Alt+C"] once => Sync(|app, _| app.find_action(FindAction::Toggle { option: FindOption::CaseSensitive }));
    FIND_WORD ("code-find-word", "Match whole word"): ["Alt+W"] once => Sync(|app, _| app.find_action(FindAction::Toggle { option: FindOption::WholeWord }));
    FIND_REGEX ("code-find-regex", "Use regular expression"): ["Alt+R"] once => Sync(|app, _| app.find_action(FindAction::Toggle { option: FindOption::Regex }));
}}

register! { Text {
    CODE_SELECT_ALL ("code-select-all", "Select All"): ["Primary+A"] => Sync(|app, _| {
        if app.code_focused() {
            app.code_command(Command::SelectAll);
        } else if let Some(field) = app.input_field() {
            field.select_all();
        }
    });
    DESELECT_TEXT ("text-deselect", "Deselect text"): ["Primary+Shift+A", "Primary+\\"] => Sync(|app, _| {
        if app.code_focused() {
            app.edit_code(|draft| {
                let caret = draft.editor.caret_utf16();
                draft.editor.select_utf16(caret, caret);
            });
        } else if let Some(field) = app.input_field() {
            field.select_none();
        }
    });
}}

// Nori and Ebi already implement these editing gestures. Route a custom
// binding to the original gesture without sending it through dispatch again.
macro_rules! editing_keys {
    ($scope:ident { $($name:ident $meta:tt : $keys:tt;)+ }) => {
        register! { $scope {
            $($name $meta: $keys => Sync(|app, _| {
                static EVENT: std::sync::LazyLock<KeyboardEvent> = std::sync::LazyLock::new(|| {
                    let keys = (register!(@keys $keys))(shortcuts::ShortcutStyle::CURRENT).unwrap();
                    keys[0].parse().expect("registered editing gesture")
                });
                if app.code_focused() {
                    app.code_key(*EVENT, None);
                } else {
                    app.edit_text(*EVENT, None);
                }
            });)+
        }}
    };
}

editing_keys! { Text {
    WORD_LEFT ("text-word-left", "Move left one word"): { Apple: ["Alt+Left"], Standard: ["Primary+Left"] };
    WORD_RIGHT ("text-word-right", "Move right one word"): { Apple: ["Alt+Right"], Standard: ["Primary+Right"] };
    SELECT_WORD_LEFT ("text-select-word-left", "Select word to the left"): { Apple: ["Alt+Shift+Left"], Standard: ["Primary+Shift+Left"] };
    SELECT_WORD_RIGHT ("text-select-word-right", "Select word to the right"): { Apple: ["Alt+Shift+Right"], Standard: ["Primary+Shift+Right"] };
    DELETE_WORD_LEFT ("text-delete-word-left", "Delete previous word"): { Apple: ["Alt+Backspace"], Standard: ["Primary+Backspace"] };
    DELETE_WORD_RIGHT ("text-delete-word-right", "Delete next word"): { Apple: ["Alt+Delete"], Standard: ["Primary+Delete"] };
    DOCUMENT_START ("text-start", "Move to document start"): ["Primary+Home"];
    DOCUMENT_END ("text-end", "Move to document end"): ["Primary+End"];
    SELECT_TO_START ("text-select-start", "Select to document start"): ["Primary+Shift+Home"];
    SELECT_TO_END ("text-select-end", "Select to document end"): ["Primary+Shift+End"];
}}

editing_keys! { Code {
    SELECT_LINE ("code-select-line", "Select line"): ["Primary+L"];
    SELECT_OCCURRENCES ("code-select-occurrences", "Select all occurrences"): ["Primary+Shift+L", "Primary+F2"];
    CURSOR_UNDO ("code-cursor-undo", "Undo last cursor change"): ["Primary+U"];
    CURSOR_ABOVE ("code-cursor-above", "Add cursor above"): ["Primary+Alt+Up"];
    CURSOR_BELOW ("code-cursor-below", "Add cursor below"): ["Primary+Alt+Down"];
    LINE_END_CURSORS ("code-line-end-cursors", "Add cursors at line ends"): ["Alt+Shift+I"];
    EXPAND_SELECTION ("code-expand-selection", "Expand selection"): { Apple: ["Primary+Secondary+Shift+Right"], Standard: ["Alt+Shift+Right"] };
    SHRINK_SELECTION ("code-shrink-selection", "Shrink selection"): { Apple: ["Primary+Secondary+Shift+Left"], Standard: ["Alt+Shift+Left"] };
    COLUMN_LEFT ("code-column-left", "Extend column selection left"): ["Primary+Alt+Shift+Left"];
    COLUMN_RIGHT ("code-column-right", "Extend column selection right"): ["Primary+Alt+Shift+Right"];
    COLUMN_UP ("code-column-up", "Extend column selection up"): ["Primary+Alt+Shift+Up"];
    COLUMN_DOWN ("code-column-down", "Extend column selection down"): ["Primary+Alt+Shift+Down"];
    COLUMN_PAGE_UP ("code-column-page-up", "Extend column selection one page up"): ["Primary+Alt+Shift+Page Up"];
    COLUMN_PAGE_DOWN ("code-column-page-down", "Extend column selection one page down"): ["Primary+Alt+Shift+Page Down"];
    MOVE_LINE_UP ("code-move-line-up", "Move lines up"): ["Alt+Up"];
    MOVE_LINE_DOWN ("code-move-line-down", "Move lines down"): ["Alt+Down"];
    DUPLICATE_UP ("code-duplicate-up", "Duplicate lines above"): ["Alt+Shift+Up"];
    DUPLICATE_DOWN ("code-duplicate-down", "Duplicate lines below"): ["Alt+Shift+Down"];
    INSERT_ABOVE ("code-insert-above", "Insert line above"): ["Primary+Shift+Enter"];
    INSERT_BELOW ("code-insert-below", "Insert line below"): ["Primary+Enter"];
    DELETE_LINE ("code-delete-line", "Delete lines"): ["Primary+Shift+K"];
    JOIN_LINES ("code-join-lines", "Join lines"): { Apple: ["Secondary+J"], Standard: ["Primary+Shift+J"] };
    BLOCK_COMMENT ("code-block-comment", "Toggle block comment"): ["Alt+Shift+A"];
}}

editing_keys! { CodeFind {
    FIND_SELECT_ALL ("code-find-select-all", "Select all matches"): ["Alt+Enter"];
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
            editor.code.preview = false;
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
        let source = tab == Some(CategoryIcon::Preview);
        let visible = source && editor.document.ebi.is_some() && !editor.code.preview;
        let changed = editor
            .code
            .mount(&editor.inspector, visible.then_some(&editor.document));
        editor.inspect(source && !visible);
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
                .widget
                .focus(self.ui.dialog.is_none() && focused == Some(Action::Code(CodeId::Script)));
        }
        for (&i, expr) in &mut editor.inspector_state.graphs.expressions.active {
            dirty |= expr.focus(
                (self.ui.dialog.is_none() || expanded == Some(i))
                    && focused == Some(Action::Code(CodeId::Expression(i))),
                &editor.inspector,
            );
        }
        if dirty {
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn code_field(&self, id: CodeId) -> Option<&CodeEditor> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        Some(&editor.field(id)?.widget)
    }

    pub(super) fn focused_code(&self) -> Option<&CodeEditor> {
        let Some(Action::Code(id)) = self.ui.controls.focused() else {
            return None;
        };
        if self.popup_active()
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

    pub(super) fn edit_code(&mut self, edit: impl FnOnce(&mut CodeEditor)) {
        self.edit_field(|field| edit(&mut field.widget));
    }

    fn edit_field(&mut self, edit: impl FnOnce(&mut CodeField)) {
        if let Some(Action::Code(id)) = self.ui.controls.focused()
            && let Screen::Editor(editor) = &mut self.screen
            && let Some(field) = editor.field_mut(id)
        {
            field.widget.focus(true);
            edit(field);
            editor.code_edited(id);
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }

    pub(super) fn code_ime(&mut self, event: Ime) {
        self.edit_code(|field| match event {
            Ime::Commit(text) => field.commit(&text),
            Ime::Preedit(text, cursor) => field.preedit(&text, cursor),
            Ime::Disabled => field.editor.cancel_composition(),
            Ime::Enabled => {}
        });
    }

    fn find_action(&mut self, action: FindAction) {
        self.edit_code(|draft| {
            draft.editor.find_action(action);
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
        self.edit_field(|draft| {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(inline) = &mut draft.inline {
                let editor = &mut draft.widget.editor;
                if editor.composition_utf16().is_none()
                    && key == Key::Tab
                    && !modifiers.shift
                    && inline.accept(editor)
                    || key == Key::Escape && inline.dismiss()
                {
                    return;
                }
            }
            handled = draft.widget.edit_key(event, text);
        });
        handled
    }

    pub(super) fn code_context_menu(&mut self, id: CodeId, point: Option<Vec2>, touch: bool) {
        let Screen::Editor(editor) = &mut self.screen else {
            return;
        };
        let Some(field) = editor.field_mut(id) else {
            return;
        };
        let Some(point) = field.widget.prepare_context_menu(point, touch) else {
            return;
        };
        if touch {
            field
                .widget
                .pointer(PointerInput::touch(point), TouchPhase::Cancel);
            self.ui.cancel_controls();
            self.ui.touch_pointer = None;
        }
        self.ui.pointer.pressed = false;
        editor.code_edited(id);
        invalidate_code(editor, self.ui.dialog.as_ref());
        self.ui.controls.focus(Some(Action::Code(id)));
        self.pane_focus = Some(Pane::Inspector);
        self.show_code_menu(id, point, touch);
    }

    fn show_code_menu(&mut self, id: CodeId, point: Vec2, touch: bool) {
        use shortcuts::Command as Shortcut;
        let Some(field) = self.focused_code() else {
            return;
        };
        let editor = &field.editor;
        let Some(stamp) = editor.input_stamp() else {
            return;
        };
        let choice = |key: Shortcut| {
            Choice::new(
                shrimply_i18n::text(key.entry().label),
                super::Command::CodeMenu(id, stamp, key),
            )
            .selector(key.0)
        };
        let mut state = nori_ui::DropdownState::default();
        state.bottom_sheet = touch;
        let mut items = vec![
            choice(Shortcut::UNDO).enabled(editor.can_undo()),
            choice(Shortcut::REDO).enabled(editor.can_redo()),
        ];
        state.section_before(items.len());
        let copy = !editor.input_text().is_empty() && !editor.clipboard_text().is_empty();
        items.extend([
            choice(Shortcut::TEXT_CUT).enabled(copy),
            choice(Shortcut::TEXT_COPY).enabled(copy),
            choice(Shortcut::TEXT_PASTE),
            choice(Shortcut::CODE_SELECT_ALL).enabled(!editor.input_text().is_empty()),
        ]);
        if !editor.find_focused() {
            state.section_before(items.len());
            items.push(choice(Shortcut::CODE_FIND));
            if id == CodeId::Script {
                items.push(choice(Shortcut::CODE_COMMENT));
                state.checkable(items.len());
                items.push(choice(Shortcut::CODE_WRAP).selected(editor.word_wrap()));
            }
        }
        self.command_menu(
            MenuAnchor::Context(point, Some(Action::Code(id))),
            items,
            state,
        );
    }

    pub(super) fn poll_code_touch(&mut self, now: Instant) -> bool {
        if let Some((id, point, _)) = self.ui.touch_code.take_if(|(_, _, at)| now >= *at)
            && self.ui.touch_pointer.is_some()
            && self.ui.controls.captured() == Some(Action::Code(id))
            && !self.popup_active()
        {
            self.code_context_menu(id, Some(point), true);
            return true;
        }
        false
    }

    pub(super) fn code_pointer(&mut self, id: CodeId, pos: Vec2, phase: TouchPhase) {
        if self.ui.touch_pointer.is_some() {
            match phase {
                TouchPhase::Begin => {
                    self.ui.touch_code =
                        Some((id, pos, Instant::now() + nori::input::long_press_delay()))
                }
                TouchPhase::Move
                    if self
                        .ui
                        .touch_code
                        .is_some_and(|(_, start, _)| nori::input::touch_dragged(start, pos)) =>
                {
                    self.ui.touch_code = None
                }
                TouchPhase::End | TouchPhase::Cancel => self.ui.touch_code = None,
                _ => {}
            }
        }
        if let Screen::Editor(editor) = &mut self.screen
            && let Some(draft) = editor.field_mut(id)
        {
            let mut input = PointerInput::new(pos, self.ui.modifiers);
            if self.ui.touch_pointer.is_some() {
                input.tool = PointerTool::Touch;
            }
            if !draft.widget.pointer(input, phase) {
                return;
            }
            if phase != TouchPhase::Move || self.ui.controls.captured() == Some(Action::Code(id)) {
                editor.code_edited(id);
            }
            invalidate_code(editor, self.ui.dialog.as_ref());
        }
    }
}
