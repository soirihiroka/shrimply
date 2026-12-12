use super::*;

type SearchResults = dyn Fn(&str) -> Vec<Choice>;

pub(crate) struct Search {
    pub hint: String,
    results: Option<Box<SearchResults>>,
}

type Page = (nori_ui::DropdownItems<Choice>, nori_ui::DropdownState);

pub(crate) struct Popup {
    pub search: Option<Search>,
    pub(crate) anchor: Action,
    pub(crate) point: Option<Vec2>,
    pub(super) scale_scroll: f32,
    pub(crate) choices: nori_ui::DropdownItems<Choice>,
    pub(crate) pages: Pages,
    pub(crate) selected: Option<usize>,
    pub(crate) state: nori_ui::DropdownState,
    pub(crate) opened: Instant,
    pub(crate) closed: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct Pages {
    parents: Vec<Page>,
    // While descending the parent is still on the stack. Only the return
    // transition needs to retain an extra page.
    leaving: Option<Page>,
    switched: Option<Instant>,
}

impl Pages {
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
    pub(super) fn filter(&mut self, appearance: Appearance) {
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
                shrimply_components_core::selector::matches_query(&choice.label, query)
            });
        }
        self.selected = self
            .choices
            .iter()
            .position(|choice| choice.is_selected(appearance));
        self.state.reset_results();
    }

    fn mark_submenus(&mut self) {
        for (i, choice) in self.choices.iter().enumerate() {
            if matches!(choice.action, ChoiceAction::Run(Command::Submenu(_))) {
                self.state.submenu(i);
            }
        }
    }
    pub(super) fn back(&mut self) -> bool {
        if let Some((choices, state)) = self.pages.parents.pop() {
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
    pub(super) fn project_menu(&mut self, anchor: Action) {
        use project_menu::Action as Item;
        use shrimply_project_document::project;
        let sections = project_menu::sections(|item| {
            item != Item::Import && (item != Item::Close || self.export.is_none())
        });
        let (undo, redo) = (project::can_undo(), project::can_redo());
        let mut state = nori_ui::DropdownState::default();
        let mut choices = Vec::new();
        for section in sections {
            state.section_before(choices.len());
            choices.extend(section.into_iter().map(|item| menu_entry(item, undo, redo)));
        }
        use shrimply_editor_state::preferences::shortcuts;
        let keymap = shortcuts::keymap(&self.settings_store());
        for (index, item) in choices.iter().enumerate() {
            if let ChoiceAction::Run(Command::Project(action)) = item.action
                && let Some(command) = shortcuts::Command::from_id(action.id())
                && let Some(chord) = keymap.bindings(command, settings::PLATFORM).next()
            {
                state.accelerator(index, chord.label(settings::PLATFORM));
            }
        }
        // Command menus retain their sections, mnemonics and submenus.
        self.open_dropdown(anchor, choices, None);
        let popup = self.ui.dropdown.as_mut().expect("project options");
        popup.state = state;
        popup.mark_submenus();
    }

    pub(super) fn present_scale(&mut self, anchor: Action) {
        self.open_dropdown(anchor, Vec::new(), None);
    }

    pub(super) fn present_dropdown(&mut self, anchor: Action, choices: Vec<Choice>) {
        if !choices.is_empty() {
            let search =
                shrimply_components_core::selector::searchable(choices.len()).then(|| Search {
                    hint: shrimply_i18n::text("Search").into_owned(),
                    results: None,
                });
            self.open_dropdown(anchor, choices, search);
        }
    }

    fn open_dropdown(&mut self, anchor: Action, choices: Vec<Choice>, search: Option<Search>) {
        let appearance = self.appearance();
        let selected = choices
            .iter()
            .position(|choice| choice.is_selected(appearance));
        self.ui.dropdown = Some(Popup {
            search,
            anchor,
            point: None,
            scale_scroll: 0.,
            choices: choices.into(),
            pages: Pages::default(),
            selected,
            state: nori_ui::DropdownState::default(),
            opened: Instant::now(),
            closed: None,
        });
    }

    pub(super) fn searchable_menu(
        &mut self,
        anchor: Action,
        hint: String,
        results: impl Fn(&str) -> Vec<Choice> + 'static,
    ) {
        self.open_dropdown(
            anchor,
            results(""),
            Some(Search {
                hint,
                results: Some(Box::new(results)),
            }),
        );
    }

    pub(super) fn close_dropdown(&mut self) -> bool {
        let Some(popup) = self
            .ui
            .dropdown
            .as_mut()
            .filter(|popup| popup.closed.is_none())
        else {
            return false;
        };
        self.ui.restore_dropdown_focus = Some(popup.anchor);
        if popup.anchor == Action::Paint(PaintAction::Size) {
            self.ui.dropdown = None;
        } else {
            popup.closed = Some(Instant::now());
        }
        self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
        true
    }

    pub(super) fn choose_dropdown(&mut self, index: usize) -> Option<ChoiceAction> {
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
            ChoiceAction::Run(Command::Submenu(children)) => {
                popup.state.highlight(index);
                popup.pages.switched = Some(Instant::now());
                popup.pages.leaving = None;
                popup.pages.parents.push((
                    std::mem::replace(&mut popup.choices, children.into()),
                    std::mem::take(&mut popup.state),
                ));
                popup.state.back_row();
                popup.state.section_before(1);
                popup.state.highlight(1);
                popup.mark_submenus();
                None
            }
            ChoiceAction::Run(Command::MenuBack) => {
                popup.back();
                None
            }
            other => self.close_dropdown().then_some(other),
        }
    }
}
