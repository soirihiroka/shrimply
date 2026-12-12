use super::*;

type SearchResults = dyn Fn(&str) -> Vec<Choice>;

pub(crate) struct Search {
    pub hint: String,
    pub results: Box<SearchResults>,
}

pub(crate) struct Popup {
    pub search: Option<Search>,
    pub(crate) anchor: Action,
    pub(crate) point: Option<Vec2>,
    pub(super) scale_scroll: f32,
    pub(crate) choices: Vec<Choice>,
    pub(crate) selected: Option<usize>,
    pub(crate) state: nori_ui::DropdownState,
    pub(crate) opened: Instant,
    pub(crate) closed: Option<Instant>,
}

impl App {
    pub(super) fn present_scale(&mut self, anchor: Action) {
        self.open_dropdown(anchor, Vec::new(), None);
    }

    pub(super) fn present_dropdown(&mut self, anchor: Action, choices: Vec<Choice>) {
        if choices.is_empty() {
            return;
        }
        self.open_dropdown(anchor, choices, None);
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
            choices,
            selected,
            state: nori_ui::DropdownState::default(),
            opened: Instant::now(),
            closed: None,
        });
    }

    pub(super) fn searchable_menu(&mut self, anchor: Action, search: Search) {
        let choices = (search.results)("");
        self.open_dropdown(anchor, choices, Some(search));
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
        self.close_dropdown().then_some(action)
    }
}
