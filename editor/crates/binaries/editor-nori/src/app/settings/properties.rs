use super::{
    model::{Category, Group, Row},
    *,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_cross_ui_core::history;
use shrimply_inspector_core::{ControlKind, InspectorTarget, info::metadata::Thumbnail};
use shrimply_inspector_ffi::{
    InspectorCategory, InspectorHost, properties, property_navigation, property_section,
};

use shrimply_editor_state::preferences::remote::{
    SettingsDocument, SettingsGroup, SettingsPage, SettingsRow,
};
use shrimply_inspector_core::project as project_model;
use shrimply_project_types::tags::TagEdit;
#[derive(Clone)]
pub(crate) enum ProjectSetting {
    Dimension(Rc<Property>, usize),
    Lock,
    Discard,
    Review,
    Apply,
    RemoveTag(String),
}

pub(crate) struct Properties {
    pub(super) locked: bool,
    dirty: bool,
    revision: (u64, u64),
    pub navigation: SettingsDocument,
    target: InspectorTarget,
    #[cfg(target_arch = "wasm32")]
    history: Option<std::convert::Infallible>,
    #[cfg(not(target_arch = "wasm32"))]
    history: Option<History>,
    categories: Vec<InspectorCategory>,
    // Search returns the row in the flat FFI section. Headings start a new group.
    positions: Vec<(usize, Option<usize>)>,
}

impl Properties {
    pub(super) fn is_project(&self) -> bool {
        self.target == InspectorTarget::Project
    }
    fn navigation(
        categories: &[InspectorCategory],
        target: &InspectorTarget,
        history: bool,
    ) -> SettingsDocument {
        if target == &InspectorTarget::Project {
            let location = &property_section(&categories[1])
                .controls
                .last()
                .expect("project location")
                .label;
            shrimply_settings_ffi::project_navigation("", location, history)
        } else {
            navigation_from_value(&property_navigation(categories, target))
        }
    }

    fn revision(editor: &Editor) -> (u64, u64) {
        (
            editor.mounted_revision,
            player_state::snapshot(&editor.session.player_state).revision,
        )
    }

    fn snapshot(editor: &Editor, target: &InspectorTarget) -> (Vec<InspectorCategory>, bool) {
        if target == &InspectorTarget::Project {
            return shrimply_inspector_ffi::project_properties(&editor.inspector);
        }
        (
            properties(
                &editor.inspector,
                target.clone(),
                crate::editor::NoriInspector::format_date,
            ),
            false,
        )
    }
}

impl Row {
    pub(in crate::app) fn dimensions(
        title: String,
        property: Rc<Property>,
        locked: bool,
        choices: &mut Vec<Choice>,
    ) -> Self {
        let control = &property.control;
        let lock = choices.len();
        choices.push(Choice {
            selected: locked,
            ..Choice::new(
                "Lock proportions",
                Command::ProjectSetting(ProjectSetting::Lock),
            )
            .selector("lock")
        });

        let edits = [0, 1].map(|axis| {
            let index = choices.len();
            choices.push(
                Choice::new(
                    control.components[axis].clone(),
                    Command::ProjectSetting(ProjectSetting::Dimension(property.clone(), axis)),
                )
                .selector(["width", "height"][axis]),
            );
            index
        });
        Row::Dimensions {
            title,
            lock,
            edits,
            property,
            split: Default::default(),
        }
    }
    pub(in crate::app) fn tags(values: &[String], field: usize, choices: &mut Vec<Choice>) -> Self {
        let model = shrimply_components_core::presentation::tag_editor(values);
        let title = model::text(&model, "label").into();
        let pills = model::items(&model["tags"])
            .iter()
            .enumerate()
            .map(|(n, tag)| {
                let index = choices.len();
                choices.push(
                    Choice::new(
                        model::text(tag, "remove_label"),
                        Command::ProjectSetting(ProjectSetting::RemoveTag(
                            model::text(tag, "value").into(),
                        )),
                    )
                    .selector(format!("remove-tag.{n}")),
                );
                (index, Rect::default())
            })
            .collect();
        Row::Entry {
            title,
            field,
            add: model::text(&model, "add_label").into(),
            pills,
            height: 0.,
        }
    }

    pub(in crate::app) fn detail(
        fields: &mut Vec<TextField>,
        label: String,
        value: String,
        folder: Option<usize>,
    ) -> Self {
        let field = fields.len();
        fields.push(TextField::new(value).read_only());
        Self::Detail {
            label,
            field,
            folder,
            layout: Default::default(),
        }
    }
}

impl Dialog {
    pub(crate) fn properties(&self) -> Option<&Properties> {
        self.panel.as_ref()?.properties.as_deref()
    }

    pub(crate) fn inspector_properties(editor: &Editor, target: InspectorTarget) -> Self {
        let (categories, dirty) = Properties::snapshot(editor, &target);
        #[cfg(not(target_arch = "wasm32"))]
        let history = if target == InspectorTarget::Project {
            editor.session.project_location().1.map(History::new)
        } else {
            None
        };
        #[cfg(target_arch = "wasm32")]
        let history = None;
        let navigation = Properties::navigation(&categories, &target, history.is_some());
        let key = categories[0].key;
        let mut dialog = Self::new("", Vec::new());
        dialog.panel = Some(Panel {
            category: Page::Properties(key),
            pages: categories
                .iter()
                .map(|c| c.key)
                .chain(history.as_ref().map(|_| "history"))
                .zip(&navigation.pages)
                .map(|(key, page)| Category {
                    page: Page::Properties(key),
                    id: key.into(),
                    label: page.label.clone(),
                    icon: page.icon.clone(),
                    color: page.color.clone(),
                })
                .collect(),
            properties: Some(Box::new(Properties {
                revision: Properties::revision(editor),
                locked: false,
                dirty,
                target,
                categories,
                history,
                navigation,
                positions: Vec::new(),
            })),
            layout: None,
            fields: Vec::new(),
            groups: Vec::new(),
            server_config: false,
            header_action: None,
        });
        dialog.property_page(key);
        dialog
    }

    pub(crate) fn refresh_properties(&mut self, editor: &Editor) -> bool {
        let Some(panel) = &mut self.panel else {
            return true;
        };
        let Some(state) = &mut panel.properties else {
            return true;
        };
        let revision = Properties::revision(editor);
        if state.revision == revision {
            return true;
        }
        if !state.target.available(&editor.session.project.borrow()) {
            return false;
        }
        let (next, dirty) = Properties::snapshot(editor, &state.target);
        state.revision = revision;
        if state.categories == next && state.dirty == dirty {
            return true;
        }
        if !state
            .categories
            .iter()
            .map(|c| c.key)
            .eq(next.iter().map(|c| c.key))
        {
            return false;
        }
        let key = panel.category.id();
        let changed = state.dirty != dirty
            || state
                .categories
                .iter()
                .zip(&next)
                .any(|(a, b)| a.key == key && a != b);
        state.navigation = Properties::navigation(&next, &state.target, state.history.is_some());
        state.dirty = dirty;
        state.categories = next;
        if changed {
            self.mount_properties();
        }
        if !self.search_query.is_empty() {
            let query = self.search_query.clone();
            let document = shrimply_settings_ffi::category_search(
                self.properties().unwrap().navigation.clone(),
                &query,
            );
            self.set_results(query, &document);
        }
        true
    }

    pub(super) fn property_page(&mut self, key: &'static str) {
        let panel = self.panel.as_mut().expect("properties panel");
        panel.category = Page::Properties(key);
        self.search_query.clear();
        self.search_results.clear();
        self.input = None;
        self.search_expanded = false;
        self.scroll.offset = 0.;
        self.mount_properties();
    }

    fn mount_properties(&mut self) {
        let panel = self.panel.as_mut().expect("properties panel");
        self.choices = panel.choices();
        let props = panel.properties.as_mut().expect("properties document");
        let index = panel
            .pages
            .iter()
            .position(|p| p.page == panel.category)
            .expect("valid properties category");
        self.title.clone_from(&panel.pages[index].label);
        let choices = &mut self.choices;
        let fields = &mut panel.fields;
        let groups = &mut panel.groups;
        groups.clear();
        let mut draft = fields.pop().filter(|f| !f.is_read_only());
        fields.clear();
        props.positions.clear();
        panel.layout = None;
        #[cfg(not(target_arch = "wasm32"))]
        if panel.category == Page::Properties("history") {
            props
                .history
                .as_ref()
                .expect("history page")
                .mount(choices, groups, fields);
            return;
        }
        let section = property_section(&props.categories[index]);
        let mut grouped = false;
        for control in section.controls.iter().filter(|c| c.visible) {
            let title = shrimply_i18n::text(&control.label).into_owned();
            let heading = matches!(
                control.kind,
                ControlKind::InfoHeading | ControlKind::InfoArtwork
            );
            if !grouped || control.kind != ControlKind::ReadOnly {
                groups.push(Group {
                    layer: None,
                    title: if heading {
                        title.clone()
                    } else {
                        String::new()
                    },
                    header: None,
                    rows: Vec::new(),
                });
            }
            grouped = matches!(
                control.kind,
                ControlKind::InfoHeading | ControlKind::ReadOnly
            );
            let index = groups.len() - 1;
            let rows = &mut groups[index].rows;
            props.positions.push((
                index,
                (control.kind != ControlKind::InfoHeading).then_some(rows.len()),
            ));
            let binding = || {
                Rc::new(Property {
                    target: props.target.clone(),
                    control: control.clone(),
                })
            };
            let mut bind = |command| {
                let choice = choices.len();
                choices.push(
                    Choice::new(property::value(control, 0), command)
                        .selector(control.path.trim_start_matches('/'))
                        .enabled(control.value_editable()),
                );
                choice
            };
            rows.push(match control.kind {
                ControlKind::InfoHeading => continue,
                ControlKind::InfoLoading => Row::Loading(title),
                ControlKind::InfoArtwork => {
                    let Thumbnail::Rgba { size, pixels } =
                        control.artwork.as_deref().expect("artwork thumbnail")
                    else {
                        unreachable!("expected in-memory artwork")
                    };
                    Row::Artwork(
                        ika::gpu::canvas::Bitmap::new(*size, pixels.clone())
                            .expect("validated thumbnail"),
                    )
                }
                ControlKind::ReadOnly | ControlKind::FileLocation => {
                    let folder = (control.kind == ControlKind::FileLocation).then(|| {
                        let index = choices.len();
                        choices.push(
                            Choice::new(
                                "Show in folder",
                                Command::ShowFolder(control.value.clone().into()),
                            )
                            .selector("show-folder")
                            .enabled(!control.value.is_empty() && control.sensitive),
                        );
                        index
                    });
                    Row::detail(fields, title, control.value.clone(), folder)
                }
                ControlKind::Vector2 if props.is_project() => {
                    Row::dimensions(title, binding(), props.locked, choices)
                }
                ControlKind::Tags => {
                    let field = fields.len();
                    fields.push(
                        draft
                            .take()
                            .unwrap_or_else(|| TextField::new(String::new())),
                    );
                    Row::tags(&control.values, field, choices)
                }
                ControlKind::Boolean => {
                    let checked = control.value == "true";
                    let choice = bind(Command::PropertyValue(
                        binding(),
                        Some((!checked).to_string()),
                    ));
                    choices[choice].label.clone_from(&title);
                    Row::Setting {
                        title,
                        subtitle: control.subtitle.clone(),
                        controls: vec![RowControl::Toggle { choice, checked }],
                    }
                }
                kind if kind.is_selector() => Row::Setting {
                    title,
                    subtitle: control.subtitle.clone(),
                    controls: vec![RowControl::Button {
                        choice: bind(Command::PropertyOptions(binding())),
                        icon: String::new(),
                        swatch: None,
                    }],
                },
                other => unreachable!("unsupported property section control {other:?}"),
            });
        }
        // Allocate conditional buttons last. A disappearing action must not
        // transfer its keyboard focus or pointer capture to a tag.
        if props.dirty
            && let Some(group) = groups
                .iter_mut()
                .find(|g| matches!(g.rows.first(), Some(Row::Dimensions { .. })))
        {
            let controls = [
                (
                    project_model::SETTINGS_DISCARD,
                    "discard",
                    ProjectSetting::Discard,
                ),
                (
                    project_model::SETTINGS_APPLY,
                    "apply",
                    ProjectSetting::Review,
                ),
            ]
            .into_iter()
            .map(|(label, id, op)| {
                model::push_button(
                    choices,
                    Choice {
                        primary: matches!(op, ProjectSetting::Review),
                        ..Choice::new(shrimply_i18n::text(label), Command::ProjectSetting(op))
                            .selector(id)
                    },
                    "",
                    None,
                )
            })
            .collect();
            group.rows.push(Row::Setting {
                title: String::new(),
                subtitle: String::new(),
                controls,
            });
        }
    }
}

impl App {
    pub(in crate::app) fn submit_tag(&mut self, field: usize) -> bool {
        let Some(dialog) = &mut self.ui.dialog else {
            return false;
        };
        if let Some(draft) = dialog.creation.as_mut() {
            if field != creation::TAG {
                return false;
            }
            let entry = &mut dialog.panel.as_mut().expect("creation panel").fields[field];
            draft.edit_tag(TagEdit::Add(entry.text()));
            entry.preview_value("");
            dialog.mount_creation();
            return true;
        }
        if !dialog.properties().is_some_and(Properties::is_project) {
            return false;
        }
        let Some(entry) = dialog
            .panel
            .as_mut()
            .and_then(|p| p.fields.get_mut(field))
            .filter(|f| !f.is_read_only())
        else {
            return false;
        };
        let Screen::Editor(editor) = &self.screen else {
            return false;
        };
        editor
            .inspector
            .edit_project_tag(TagEdit::Add(entry.text()));
        entry.preview_value("");
        true
    }

    pub(in crate::app) fn refresh_project_settings(&mut self) {
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        let Some(dialog) = &mut self.ui.dialog else {
            return;
        };
        let Some(state) = dialog
            .panel
            .as_mut()
            .and_then(|p| p.properties.as_mut())
            .filter(|p| p.is_project())
        else {
            return;
        };
        (state.categories, state.dirty) = Properties::snapshot(editor, &state.target);
        state.revision = Properties::revision(editor);
        dialog.mount_properties();
    }

    pub(in crate::app) fn project_setting(&mut self, op: ProjectSetting) -> Result<(), String> {
        use ProjectSetting::*;
        if let Some(dialog) = &mut self.ui.dialog
            && let Some(draft) = &mut dialog.creation
        {
            match op {
                Lock => draft.locked = !draft.locked,
                RemoveTag(tag) => {
                    draft.edit_tag(TagEdit::Remove(&tag));
                    self.ui.controls.focus(Some(Action::Field(creation::TAG)));
                }
                _ => unreachable!("invalid project creation action"),
            }
            dialog.mount_creation();
            return Ok(());
        }
        match op {
            Dimension(..) => unreachable!("inline numeric editor"),
            Lock => {
                let state = self
                    .ui
                    .dialog
                    .as_mut()
                    .and_then(|d| d.panel.as_mut())
                    .and_then(|p| p.properties.as_mut())
                    .ok_or("Project settings are closed")?;
                state.locked = !state.locked;
            }
            Discard => self.active_editor()?.inspector.discard_project_settings(),
            RemoveTag(tag) => {
                self.active_editor()?
                    .inspector
                    .edit_project_tag(TagEdit::Remove(&tag));
                self.ui.controls.focus(Some(Action::Field(0)));
            }
            Review => {
                self.ui.push_modal(
                    Dialog::new(
                        shrimply_i18n::text(project_model::SETTINGS_TITLE),
                        vec![
                            Choice::new(
                                shrimply_i18n::text(project_model::SETTINGS_APPLY),
                                Command::ProjectSetting(Apply),
                            )
                            .selector("confirm-apply"),
                        ],
                    )
                    .message(shrimply_i18n::text(project_model::SETTINGS_WARNING)),
                );
                self.ui.dialog.as_mut().unwrap().cancel = true;
                self.ui.controls.focus(Some(Action::Dismiss));
                return Ok(());
            }
            Apply => {
                self.active_editor()?
                    .inspector
                    .apply_staged_project_settings()?;
                self.pop_modal();
            }
        }
        self.refresh_project_settings();
        Ok(())
    }
}

impl Properties {
    pub(super) fn position(&self, row: usize) -> Option<(usize, Option<usize>)> {
        self.positions.get(row).copied()
    }
}

fn navigation_from_value(doc: &Value) -> SettingsDocument {
    let pages = model::items(&doc["controls"]).iter().map(|page| {
        let groups = model::items(&page["controls"])
            .iter()
            .map(|group| {
                let rows = model::items(&group["controls"])
                    .iter()
                    .map(|row| {
                        SettingsRow::text(model::text(row, "label"), model::text(row, "display"))
                            .subtitle(model::text(row, "subtitle"))
                    })
                    .collect();
                SettingsGroup {
                    id: "",
                    label: model::text(group, "label").into(),
                    header_action: None,
                    rows,
                }
            })
            .collect();
        SettingsPage {
            id: model::text(page, "id").into(),
            label: model::text(page, "label").into(),
            icon: model::text(page, "icon").into(),
            color: model::text(page, "color").into(),
            searchable: true,
            groups,
        }
    });
    SettingsDocument {
        pages: pages.collect(),
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod revisions {
    use super::*;
    pub(super) struct History {
        workspace: history::SharedWorkspace,
        entries: Vec<history::Revision>,
        next: Option<u64>,
        pending: Option<nori_signals::Task<Result<history::Page, String>>>,
        error: Option<String>,
        loaded: bool,
    }

    impl History {
        pub(super) fn new(workspace: history::SharedWorkspace) -> Self {
            Self {
                workspace,
                entries: Vec::new(),
                next: None,
                pending: None,
                error: None,
                loaded: false,
            }
        }

        fn load(&mut self, runtime: &Runtime, proxy: winit::event_loop::EventLoopProxy<Event>) {
            if self.pending.is_some() {
                return;
            }
            self.error = None;
            let workspace = self.workspace.clone();
            let before = self.next;
            self.pending = Some(runtime.task(
                move || {
                    let _ = proxy.send_event(Event::Wake);
                },
                move || {
                    history::page(
                        &workspace,
                        before,
                        crate::editor::NoriInspector::format_date,
                    )
                },
            ));
        }

        pub(super) fn mount(
            &self,
            choices: &mut Vec<Choice>,
            groups: &mut Vec<Group>,
            fields: &mut Vec<TextField>,
        ) {
            let mut append = |rows: Vec<Row>| {
                groups.push(Group {
                    layer: None,
                    header: None,
                    title: String::new(),
                    rows,
                })
            };
            if !self.entries.is_empty() {
                append(
                    self.entries
                        .iter()
                        .map(|entry| {
                            let choice = choices.len();
                            choices.push(
                                Choice::new(&entry.title, Command::History(Some(entry.revision)))
                                    .selector(format!("revision.{}", entry.revision)),
                            );
                            Row::Action {
                                choice,
                                subtitle: entry.subtitle.clone(),
                                icon: "window-new-symbolic",
                                tooltip: "Open read-only version",
                            }
                        })
                        .collect(),
                );
            }
            let more = if let Some(error) = &self.error {
                append(vec![Row::detail(
                    fields,
                    shrimply_i18n::text("History").into_owned(),
                    error.clone(),
                    None,
                )]);
                "Retry"
            } else if self.pending.is_some() || !self.loaded {
                append(vec![Row::Loading(
                    shrimply_i18n::text("Loading history…").into_owned(),
                )]);
                return;
            } else if self.entries.is_empty() {
                append(vec![Row::Setting {
                    title: shrimply_i18n::text("No project versions yet").into_owned(),
                    subtitle: String::new(),
                    controls: vec![],
                }]);
                return;
            } else if self.next.is_some() {
                "Load Older Versions"
            } else {
                return;
            };
            append(vec![Row::Footer(choices.len())]);
            choices.push(
                Choice::new(shrimply_i18n::text(more), Command::History(None))
                    .selector("history.more"),
            );
        }
    }

    impl Dialog {
        fn history(&mut self) -> Option<&mut History> {
            let panel = self.panel.as_mut()?;
            if panel.category != Page::Properties("history") {
                return None;
            }
            panel.properties.as_mut()?.history.as_mut()
        }
    }

    impl App {
        pub(in crate::app) fn history_command(
            &mut self,
            event_loop: &ActiveEventLoop,
            revision: Option<u64>,
        ) -> Result<(), String> {
            let dialog = self.ui.dialog.as_mut().ok_or("History closed")?;
            let history = dialog.history().ok_or("History unavailable")?;
            if let Some(revision) = revision {
                let workspace = history.workspace.clone();
                return self.open_revision(event_loop, workspace, revision);
            }
            history.load(&self.reactive, self.proxy.clone());
            dialog.mount_properties();
            Ok(())
        }

        pub(in crate::app) fn poll_history(&mut self) -> bool {
            let Some(dialog) = self.ui.dialog.as_mut() else {
                return false;
            };
            let Some(history) = dialog.history() else {
                return false;
            };
            if !history.loaded && history.pending.is_none() {
                history.load(&self.reactive, self.proxy.clone());
            }
            let Some(result) = history
                .pending
                .as_ref()
                .and_then(nori_signals::Task::try_take)
            else {
                return false;
            };
            history.pending = None;
            history.loaded = true;
            match result {
                Ok(page) => {
                    history.next = page.next_before;
                    history.entries.extend(page.revisions);
                }
                Err(error) => history.error = Some(error),
            }
            dialog.mount_properties();
            true
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
use revisions::History;
