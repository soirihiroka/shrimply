use super::*;

type SearchResults = dyn Fn(&str) -> Vec<Choice>;

pub(crate) struct Search {
    pub hint: String,
    results: Option<Box<SearchResults>>,
}

type Page = (nori_ui::DropdownItems<Choice>, nori_ui::DropdownState);

#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Control(Action),
    Context(Vec2, Option<Action>),
    Bounds(Rect),
}

impl Anchor {
    pub(crate) fn owner(self) -> Option<Action> {
        match self {
            Self::Control(action) => Some(action),
            Self::Context(_, owner) => owner,
            Self::Bounds(_) => None,
        }
    }
}

pub(crate) struct Popup {
    pub search: Option<Search>,
    pub(crate) anchor: Anchor,
    pub(crate) choices: nori_ui::DropdownItems<Choice>,
    pub(crate) pages: Pages,
    pub(crate) selected: Option<usize>,
    pub(crate) state: nori_ui::DropdownState,
    pub(crate) opened: Instant,
    pub(crate) closed: Option<Instant>,
    pub(crate) exit_preview: Option<nori_ui::BackPreview>,
}

#[derive(Default)]
pub(crate) struct Pages {
    parents: Vec<Page>,
    // While descending the parent is still on the stack. Only the return
    // transition needs to retain an extra page.
    pub(super) leaving: Option<Page>,
    switched: Option<Instant>,
}

impl Pages {
    #[cfg(target_os = "android")]
    pub(super) fn depth(&self) -> usize {
        self.parents.len()
    }

    pub(crate) fn outgoing(&mut self, duration: Duration) -> Option<(&Page, Duration, bool)> {
        if let Some(elapsed) = self.switched.map(|t| t.elapsed()).filter(|&t| t < duration) {
            self.leaving
                .as_ref()
                .or_else(|| self.parents.last())
                .map(|p| (p, elapsed, self.leaving.is_none()))
        } else {
            self.leaving = None;
            self.switched = None;
            None
        }
    }
}

impl Popup {
    pub(super) fn filter(&mut self) {
        let (Some(search), Some(input)) = (&self.search, &self.state.search) else {
            return;
        };
        let query = input.text().trim();
        if let Some(results) = &search.results {
            self.choices = results(query).into();
        } else if query.is_empty() {
            self.choices.reset();
        } else {
            self.choices.filter(|choice| {
                shrimply_components_nori::selector::matches_query(&choice.label, query)
            });
        }
        self.selected = self.choices.iter().position(|choice| choice.selected);
        self.state.reset_results();
    }

    fn mark_commands(&mut self) {
        for (i, choice) in self.choices.iter().enumerate() {
            if matches!(choice.action, Command::Submenu(_)) {
                self.state.submenu(i);
            }
        }
    }

    pub(super) fn back(&mut self) -> bool {
        if let Some((choices, mut state)) = self.pages.parents.pop() {
            state.inherit_surface(&self.state);
            self.pages.leaving = Some((
                std::mem::replace(&mut self.choices, choices),
                std::mem::replace(&mut self.state, state),
            ));
            self.pages.switched = Some(Instant::now());
            true
        } else {
            false
        }
    }
}

fn menu_entry(entry: project_menu::Entry, undo: bool, redo: bool) -> Choice {
    let label = shrimply_i18n::text(entry.label());
    match entry {
        project_menu::Entry::Action(action) => Choice::new(label, Command::Project(action))
            .selector(action.id())
            .enabled(action.enabled(undo, redo)),
        project_menu::Entry::Submenu(_, items) => {
            let mut children = vec![Choice::new(label.clone(), Command::MenuBack).selector("back")];
            children.extend(items.into_iter().map(|e| menu_entry(e, undo, redo)));
            Choice::new(label, Command::Submenu(children))
        }
    }
}

impl App {
    pub(super) fn popup_active(&self) -> bool {
        self.ui.active_dropdown().is_some()
    }

    pub(super) fn project_menu(&mut self, anchor: Action) {
        use project_menu::Action as Item;
        let sections = project_menu::sections(|item| {
            item != Item::Import
                && (!cfg!(any(target_os = "android", target_arch = "wasm32"))
                    || item != Item::RestartService)
                && (item != Item::Close || self.export.is_none())
        });
        let (undo, redo) = match &self.screen {
            Screen::Editor(editor) => editor.timeline.history_availability(),
            _ => (false, false),
        };
        let mut state = nori_ui::DropdownState::default();
        let mut choices = Vec::new();
        for section in sections {
            state.section_before(choices.len());
            choices.extend(section.into_iter().map(|item| menu_entry(item, undo, redo)));
        }
        self.command_menu(Anchor::Control(anchor), choices, state);
    }

    pub(super) fn command_menu(
        &mut self,
        anchor: Anchor,
        choices: Vec<Choice>,
        mut state: nori_ui::DropdownState,
    ) {
        use crate::app::shortcuts::{self, Command as Shortcut};
        use ContextMenuAction as Item;
        if choices.is_empty() {
            return;
        }
        let keymap = self.shortcuts.get();
        for (index, item) in choices.iter().enumerate() {
            let shortcut = match item.action {
                Command::Project(action) => Shortcut::from_id(action.id()),
                Command::CodeMenu(_, _, shortcut) => Some(shortcut),
                Command::Timeline(action) => match action {
                    Item::Copy => Some(Shortcut::COPY),
                    Item::Cut => Some(Shortcut::CUT),
                    Item::Paste => Some(Shortcut::PASTE),
                    Item::ReplaceProperties => Some(Shortcut::REPLACE_PROPERTIES),
                    Item::SplitAll => Some(Shortcut::SPLIT),
                    Item::SplitSelected => Some(Shortcut::SPLIT_SELECTED),
                    Item::AdjustClipSpeed => Some(Shortcut::SPEED),
                    Item::FreezeFrame => Some(Shortcut::FREEZE_FRAME),
                    Item::CopyFrame => Some(Shortcut::COPY_FRAME),
                    Item::SaveFrame => Some(Shortcut::SAVE_FRAME),
                    Item::PasteModifiers => Some(Shortcut::PASTE_MODIFIERS),
                    Item::ShowTrackControls => Some(Shortcut::TRACK_CONTROLS),
                    Item::ShowTools => Some(Shortcut::TOOLS),
                    Item::ShowAudioMonitor => Some(Shortcut::AUDIO_MONITOR),
                    Item::ShowBeats => Some(Shortcut::BEATS),
                    Item::Group => Some(Shortcut::GROUP),
                    Item::Ungroup => Some(Shortcut::UNGROUP),
                    Item::FoldSequence => Some(Shortcut::FOLD_SEQUENCE),
                    Item::OpenSequence => Some(Shortcut::OPEN_SEQUENCE),
                    _ => None,
                },
                _ => None,
            };
            if let Some(command) = shortcut
                && let Some(chord) = keymap.bindings(command).next()
            {
                state.accelerator(index, chord.label(shortcuts::ShortcutStyle::CURRENT));
            }
        }
        #[cfg(target_os = "macos")]
        if self.appearance().style == Style::LiquidGlass
            && !state.bottom_sheet
            && let Anchor::Context(point, _) = anchor
        {
            self.close_dropdown();
            self.show_macos_context_menu(point, &choices, &state);
            return;
        }
        state.command_menu();
        self.open_dropdown(anchor, choices, None, state);
        self.ui.dropdown.as_mut().unwrap().mark_commands();
    }

    pub(super) fn context_menu(
        &mut self,
        owner: Action,
        point: Vec2,
        choices: Vec<Choice>,
        touch: bool,
    ) {
        let mut state = nori_ui::DropdownState::default();
        state.bottom_sheet = touch;
        self.command_menu(Anchor::Context(point, Some(owner)), choices, state);
    }

    pub(super) fn present_dropdown(&mut self, anchor: Action, choices: Vec<Choice>) {
        self.present_dropdown_at(Anchor::Control(anchor), choices, false);
    }

    pub(super) fn present_dropdown_at(
        &mut self,
        anchor: Anchor,
        choices: Vec<Choice>,
        touch: bool,
    ) {
        if !choices.is_empty() {
            let search =
                shrimply_components_nori::selector::searchable(choices.len()).then(|| Search {
                    hint: shrimply_i18n::text("Search").into_owned(),
                    results: None,
                });
            let mut state = nori_ui::DropdownState::default();
            state.bottom_sheet = touch;
            self.open_dropdown(anchor, choices, search, state);
        }
    }

    pub(super) fn open_dropdown(
        &mut self,
        anchor: Anchor,
        choices: Vec<Choice>,
        search: Option<Search>,
        mut state: nori_ui::DropdownState,
    ) {
        if !choices.is_empty() || search.is_some() {
            state.bottom_sheet |= shrimply_components_nori::layout::menu_uses_bottom_sheet(
                if self.ui.touch_pointer.is_some() {
                    "touch"
                } else {
                    "pointer"
                },
            );
        }
        let selected = choices.iter().position(|choice| choice.selected);
        self.ui.dropdown = Some(Popup {
            search,
            anchor,
            choices: choices.into(),
            pages: Pages::default(),
            selected,
            state,
            opened: Instant::now(),
            closed: None,
            exit_preview: None,
        });
    }

    pub(super) fn searchable_menu(
        &mut self,
        anchor: Action,
        hint: String,
        results: impl Fn(&str) -> Vec<Choice> + 'static,
    ) {
        self.searchable_menu_at(Anchor::Control(anchor), hint, results);
    }

    pub(super) fn searchable_menu_at(
        &mut self,
        anchor: Anchor,
        hint: String,
        results: impl Fn(&str) -> Vec<Choice> + 'static,
    ) {
        let mut state = nori_ui::DropdownState::default();
        state.command_menu();
        self.open_dropdown(
            anchor,
            results(""),
            Some(Search {
                hint,
                results: Some(Box::new(results)),
            }),
            state,
        );
    }

    pub(super) fn close_dropdown(&mut self) -> bool {
        let Some(popup) = self.ui.active_dropdown_mut() else {
            return false;
        };
        let owner = popup.anchor.owner();
        if owner == Some(Action::Paint(PaintAction::Size)) {
            self.ui.dropdown = None;
        } else {
            popup.closed = Some(Instant::now());
        }
        self.ui.restore_dropdown_focus = owner;
        self.ui.cancel_controls();
        true
    }

    pub(super) fn choose_dropdown(&mut self, index: usize) -> Option<Command> {
        let action = self
            .ui
            .dropdown
            .as_ref()?
            .choices
            .get(index)
            .filter(|choice| choice.enabled)?
            .action
            .clone();
        let popup = self.ui.dropdown.as_mut()?;
        match action {
            Command::Submenu(children) => {
                let child = popup.state.submenu_page(index);
                popup.pages.switched = Some(Instant::now());
                popup.pages.leaving = None;
                popup.pages.parents.push((
                    std::mem::replace(&mut popup.choices, children.into()),
                    std::mem::replace(&mut popup.state, child),
                ));
                popup.mark_commands();
                None
            }
            Command::MenuBack => {
                popup.back();
                None
            }
            other => self.close_dropdown().then_some(other),
        }
    }
}

#[cfg(target_os = "macos")]
impl App {
    fn show_macos_context_menu(
        &mut self,
        point: Vec2,
        choices: &[Choice],
        state: &nori_ui::DropdownState,
    ) {
        use nori_winit::popup::NativeMenuItem;

        fn build(
            choices: &[Choice],
            state: Option<&nori_ui::DropdownState>,
            commands: &mut Vec<Command>,
            bindings: &shortcuts::Keymap,
        ) -> Vec<NativeMenuItem> {
            let mut items = Vec::with_capacity(choices.len());
            for (index, choice) in choices.iter().enumerate() {
                if matches!(choice.action, Command::MenuBack) {
                    continue;
                }
                if state.is_some_and(|s| s.has_section_before(index)) && !items.is_empty() {
                    items.push(NativeMenuItem::Separator);
                }
                match &choice.action {
                    Command::Submenu(children) => {
                        let sub = build(children, None, commands, bindings);
                        items.push(NativeMenuItem::Submenu {
                            label: choice.label.clone(),
                            enabled: choice.enabled,
                            items: sub,
                        });
                    }
                    action => {
                        let id = commands.len();
                        commands.push(action.clone());
                        items.push(NativeMenuItem::Action {
                            label: choice.label.clone(),
                            enabled: choice.enabled,
                            checked: choice.selected.then_some(true),
                            id,
                            shortcut: match action {
                                Command::CodeMenu(_, _, key) => bindings.bindings(*key).next(),
                                _ => None,
                            },
                        });
                    }
                }
            }
            items
        }

        let mut commands = Vec::new();
        let items = build(choices, Some(state), &mut commands, &self.shortcuts.get());
        if items.is_empty() {
            return;
        }
        if let Some(id) = self.window_host().show_context_menu(point, &items)
            && id < commands.len()
        {
            self.ui.pending_menu_command = Some(commands.swap_remove(id));
            let _ = self.proxy.send_event(Event::Wake);
        }
    }
}
