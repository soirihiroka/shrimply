use super::*;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_export_core::job::{Outcome, Update};
use shrimply_inspector_core::InspectorTarget;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_inspector_core::MediaSyncAction;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_types::{DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS};
use shrimply_timeline_nori::{
    self as timeline, ContextMenuRequest, TrackAddMenuEntry, TrackAddOutcome,
};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

pub(super) const EXPORT_PROGRESS_TITLE: &str = "Exporting";

impl About {
    fn dialog(self) -> Dialog {
        use shrimply_components_core::about;
        let link = |(label, url)| Choice::new(label, Command::About(Self::Link(url)));
        let back = || Choice::new("Back", Command::About(Self::Overview));
        let (title, choices) = match self {
            Self::Overview => (
                "About Shrimply",
                vec![
                    Choice::new(launcher::about_version(), Command::About(Self::Version)),
                    Choice::new("Details", Command::About(Self::Details)),
                    link(about::REPORT_ISSUE),
                    Choice::new("Credits", Command::About(Self::Credits)),
                    Choice::new("Legal", Command::About(Self::Legal)),
                ],
            ),
            Self::Details => (
                "Details",
                std::iter::once(back())
                    .chain(
                        about::LINKS
                            .iter()
                            .copied()
                            .filter(|&item| item != about::REPORT_ISSUE)
                            .map(link),
                    )
                    .collect(),
            ),
            Self::Legal => ("Legal", vec![back(), link(about::LICENSE)]),
            Self::Credits => ("Credits", vec![back()]),
            _ => unreachable!("About navigation target"),
        };
        let mut dialog = Dialog::new(title, choices);
        dialog.about = Some(self);
        // The dialog description is also exposed by the AccessKit root.
        dialog.message = match self {
            Self::Overview => about::DEVELOPER.to_owned(),
            Self::Credits => about::CREDIT_SECTIONS
                .iter()
                .map(|(title, entries)| format!("{title}\n{}", entries.join("\n")))
                .collect::<Vec<_>>()
                .join("\n\n"),
            Self::Details => about::DESCRIPTION.into(),
            Self::Legal => "GNU General Public License version 3".into(),
            _ => unreachable!("About navigation target"),
        };
        dialog
    }
}

use super::clipboard::{CopyText, Request};

impl App {
    pub(super) fn activate(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        let result = self.activate_checked(action, event_loop).and_then(|()| {
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            if self.ui.presenter.is_none() && self.ui.is_picker() {
                self.open_picker_window(event_loop)?;
            }
            Ok(())
        });
        if let Err(error) = result {
            self.report(error);
        }
    }

    fn activate_checked(
        &mut self,
        action: Action,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        match action {
            Action::Window(command) => {
                if self.window_host().apply(match command {
                    window::Command::Close => nori_winit::Command::Close,
                    window::Command::Minimize => nori_winit::Command::Minimize,
                    window::Command::Maximize => nori_winit::Command::Maximize,
                }) == window::Outcome::CloseRequested
                {
                    self.close(event_loop)?;
                }
            }
            Action::NewProject => {
                #[cfg(not(target_arch = "wasm32"))]
                let servers = preferences::snapshot(&self.preferences).project_server_urls;
                #[cfg(target_arch = "wasm32")]
                let servers = Vec::new();
                self.ui.push_modal(Dialog::create_project(servers));
            }
            Action::OpenProject => self.open_path(PathAction::Open),
            Action::Nearby => self.nearby_menu(),
            Action::SubmitForm => self.submit_form(),
            Action::Entry
            | Action::DropdownSearch
            | Action::Field(_)
            | Action::InspectorText(_)
            | Action::ExpressionText(..)
            | Action::Search
            | Action::MediaSearch => self.ui.controls.focus(Some(action)),
            Action::Picker(action) => {
                if let Some(dialog) = &mut self.ui.dialog
                    && !matches!(action, PickerAction::Adjust(_))
                {
                    dialog.update_color(|p| p.activate(action));
                }
            }
            Action::SampleScreen => self.sample_screen(),
            Action::ResetColor => {
                if let Some(dialog) = &mut self.ui.dialog
                    && dialog.picker.as_ref().is_some_and(|s| s.reset)
                {
                    dialog.input = Some(TextField::new(String::new()));
                    dialog.edit_color();
                    self.activate_checked(Action::Choice(0), event_loop)?;
                }
            }
            Action::ClearSearch => self.clear_search(),
            Action::MediaFile(index) => {
                let shift = self.ui.modifiers.shift_key();
                let additive = self.ui.modifiers.control_key() || self.ui.modifiers.super_key();
                let editor = self.active_editor()?;
                editor.select_file(index, shift, additive);
                editor.layers.inspector.invalidate();
            }
            Action::FileProperties(index) => {
                let editor = self.active_editor()?;
                let path = editor
                    .document
                    .media_bin()
                    .and_then(|(_, files)| files.get(index))
                    .ok_or("The media file no longer exists")?
                    .path
                    .clone();
                let properties = editor.inspector.media_file_properties(&path)?;
                #[cfg(not(target_arch = "wasm32"))]
                let choices = properties.sync.map_or_else(Vec::new, |sync| {
                    let sync = Rc::new(sync);
                    sync.actions()
                        .into_iter()
                        .map(|action| {
                            Choice::new(
                                shrimply_i18n::text(action.label()),
                                Command::MediaFileSync(sync.clone(), action),
                            )
                        })
                        .collect()
                });
                #[cfg(target_arch = "wasm32")]
                let choices = if editor
                    .session
                    .project
                    .borrow()
                    .asset_files
                    .contains_key(&path)
                {
                    vec![Choice::new("Relink…", Command::Relink(path.clone()))]
                } else {
                    Vec::new()
                };
                let details = properties
                    .fields
                    .into_iter()
                    .map(|(label, value)| format!("{}  {value}", shrimply_i18n::text(label)))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.ui.dialog = Some(Dialog::new(&path, choices).message(details));
            }
            Action::Export => self.open_export(false)?,
            Action::Dismiss => self.dismiss(event_loop),
            Action::SettingsBack => {
                if let Some(dialog) = &mut self.ui.dialog {
                    dialog.navigation = nori_ui::NavigationPage::Sidebar;
                    self.ui.controls.focus(None);
                }
            }
            Action::SettingsSearchResult(index) => self.select_settings_search_result(index),
            Action::DropdownOption(index) => match self.choose_dropdown(index) {
                Some(ChoiceAction::Callback(callback)) => callback(),
                Some(ChoiceAction::Run(command)) => {
                    if let Some(dialog) = &self.ui.dialog
                        && dialog.properties().is_none()
                    {
                        self.settings.offset = dialog.scroll.offset;
                    }
                    self.command(command, None, event_loop)?;
                }
                None => {}
            },
            Action::Project(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    #[cfg(not(target_arch = "wasm32"))]
                    self.launch_editor(entry.destination()?);
                    #[cfg(target_arch = "wasm32")]
                    self.open_listed(&entry.clone())?;
                }
            }
            Action::Source(index) => {
                if let Screen::Launcher(launcher) = &mut self.screen {
                    launcher.select_source(index);
                }
            }
            Action::Sources => {
                if let Screen::Launcher(launcher) = &self.screen {
                    let choices = launcher
                        .model
                        .sources()
                        .enumerate()
                        .map(|(index, source)| Choice {
                            selected: launcher.model.source() == source.url,
                            ..Choice::new(source.name, Command::SelectSource(index))
                        })
                        .collect();
                    self.ui.dialog = Some(Dialog::new("Project Sources", choices));
                }
            }
            Action::ProjectOptions(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    self.ui.dialog = Some(
                        Dialog::new(
                            &entry.name,
                            vec![Choice::new(
                                "Delete Project…",
                                Command::DeleteProject(entry.clone()),
                            )],
                        )
                        .message(launcher::project_details(entry)),
                    );
                }
            }
            Action::Settings => self.show_settings(settings::Page::Category(
                preferences::PreferencePage::Appearance,
            )),
            Action::ProjectMenu => self.project_menu(action),
            Action::BinMenu => {
                let (actions, _) = self
                    .active_editor()?
                    .document
                    .media_bin()
                    .ok_or("Media Bin is no longer selected")?;
                let choices = actions
                    .iter()
                    .map(|control| {
                        let model = shrimply_inspector_ffi::control::action(control);
                        Choice::new(
                            shrimply_i18n::text(model.label),
                            Command::BinAction(control.action.expect("media bin action")),
                        )
                        .enabled(model.enabled)
                    })
                    .collect();
                self.command_menu(MenuAnchor::Control(action), choices, Default::default());
            }
            Action::SaveError => {
                let error = self
                    .active_editor()?
                    .title
                    .save_error
                    .clone()
                    .ok_or("No save error")?;
                self.ui.dialog = Some(Dialog::error("Save failed", Vec::new()).message(error));
            }
            Action::Rename => {
                let editor = self.active_editor()?;
                let mut field = TextField::new(editor.title.name.clone());
                field.select_all();
                editor.rename = Some(field);
            }
            Action::Performance => {
                let editor = self.active_editor()?;
                if editor.session.toggle_performance_inspector() && !editor.view.inspector_visible {
                    editor.view.inspector_visible = true;
                    editor.save_view()?;
                }
            }
            Action::CopyPerformance => {
                self.submit_clipboard(Request::Write(CopyText::Performance));
            }
            Action::ClearPerformance => {
                let editor = self.active_editor()?;
                if let Some(live) = &mut editor.inspector_state.performance {
                    live.clear();
                    editor.layers.inspector.invalidate();
                    self.inspector_scroll.reset();
                }
            }
            Action::Scopes => {
                let editor = self.active_editor()?;
                editor.scopes_visible = !editor.scopes_visible;
                if !editor.scopes_visible {
                    editor.scope.suspend();
                }
                #[cfg(not(target_arch = "wasm32"))]
                editor.media.sync_scope_selection(
                    editor
                        .scopes_visible
                        .then_some(&editor.session.selection_state),
                );
            }
            Action::TextSelection => {
                let prefs = &self.active_editor()?.session.preferences;
                preferences::set_preview_ocr_enabled(
                    prefs,
                    !preferences::snapshot(prefs).preview_ocr_enabled,
                );
            }
            Action::Paint(PaintAction::Size) => self.present_scale(action),
            Action::Paint(tool) => {
                self.active_editor()?.paint_action(tool, None)?;
                self.pane_focus = Some(Pane::Preview);
            }
            Action::PaintSize | Action::Seek(_) => self.ui.controls.focus(Some(action)),
            Action::InspectInfo => {
                let editor = self.active_editor()?;
                self.ui.dialog = Some(Dialog::inspector_properties(
                    editor,
                    editor.document.target.clone(),
                ));
            }
            Action::Fullscreen => {
                let editor = self.active_editor()?;
                editor.fullscreen = !editor.fullscreen;
                editor.reveal_controls();
                let fullscreen = editor
                    .fullscreen
                    .then_some(winit::window::Fullscreen::Borderless(None));
                self.window().set_fullscreen(fullscreen);
                self.ui.controls.focus(None);
            }
            Action::Guides | Action::Tool(_) => unreachable!("component handles activation"),
            Action::FontFamily(i, action) => self.font_family(i, action)?,
            Action::Font(index) => {
                if let Some(fonts) = self.ui.dialog.as_mut().and_then(|d| d.fonts.as_mut()) {
                    fonts.choose(index)?;
                }
            }
            Action::Choice(index) => {
                #[cfg(not(target_arch = "wasm32"))]
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.location.is_some())
                {
                    return self.location_action(index);
                }
                if self.begin_number_edit(action, false) {
                    return Ok(());
                }
                let mut dialog = self.ui.dialog.take().ok_or("No active dialog")?;
                let choice = dialog
                    .choices
                    .get(index)
                    .ok_or("Dialog choice is no longer available")?;
                if !choice.enabled {
                    self.ui.dialog = Some(dialog);
                    return Ok(());
                }
                if matches!(choice.action, ChoiceAction::Run(Command::CreateProject)) {
                    self.ui.dialog = Some(dialog);
                    return self.submit_creation();
                }
                if let ChoiceAction::Run(Command::Caption(edit)) = &choice.action {
                    let edit = edit.clone();
                    self.ui.dialog = Some(dialog);
                    return self.edit_caption(edit);
                }
                if dialog.export_page.is_some() {
                    match &choice.action {
                        ChoiceAction::Run(Command::ChooseExport) => {
                            self.ui.dialog = Some(dialog);
                            return self.choose_export();
                        }
                        ChoiceAction::Run(Command::SettingsApply(request)) => {
                            let request = request.clone();
                            dialog.update_export(&request);
                            self.ui.dialog = Some(dialog);
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                if let ChoiceAction::Run(Command::Settings(page)) = choice.action
                    && dialog.panel.is_some()
                {
                    self.ui.dialog = Some(dialog);
                    self.show_settings(page);
                    return Ok(());
                }
                if let Some(page @ settings::Page::Shortcuts(_)) =
                    dialog.panel.as_ref().map(|p| p.category)
                    && let ChoiceAction::Run(Command::SettingsForm(model)) = &choice.action
                {
                    let next = settings::shortcut_prompt(page, model);
                    self.settings.offset = dialog.scroll.offset;
                    self.ui.dialog = Some(dialog);
                    self.ui.push_modal(next);
                    return Ok(());
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let ChoiceAction::Run(Command::History(revision)) = choice.action {
                    self.ui.dialog = Some(dialog);
                    return self.history_command(event_loop, revision);
                }
                if let ChoiceAction::Run(Command::ProjectSetting(op)) = &choice.action {
                    let op = op.clone();
                    self.ui.dialog = Some(dialog);
                    return self.project_setting(op);
                }
                if let ChoiceAction::Run(Command::About(target)) = choice.action {
                    let result = match target {
                        About::Version => {
                            self.submit_clipboard(Request::Write(CopyText::Version));
                            Ok(())
                        }
                        About::Link(url) => open_external(url),
                        page => {
                            let mut next = if page == About::Overview {
                                *dialog.previous_page.take().expect("About overview")
                            } else {
                                page.dialog()
                            };
                            next.opened_at = dialog.opened_at;
                            next.slide = std::mem::take(&mut dialog.slide);
                            dialog.previous_page = None;
                            next.previous_page = Some(Box::new(dialog));
                            dialog = next;
                            Ok(())
                        }
                    };
                    self.ui.dialog = Some(dialog);
                    return result;
                }
                if let ChoiceAction::Run(Command::ShowFolder(path)) = &choice.action {
                    self.show_media_folder(path);
                    self.ui.dialog = Some(dialog);
                    return Ok(());
                }
                if dialog.properties().is_some()
                    && let ChoiceAction::Run(Command::PropertyValue(property, Some(value))) =
                        &choice.action
                {
                    let result = property.set_value(&self.active_editor()?.inspector, value);
                    self.ui.dialog = Some(dialog);
                    return result;
                }
                let options = match &choice.action {
                    ChoiceAction::Run(Command::Submenu(items)) => {
                        let items = items.clone();
                        self.ui.dialog = Some(dialog);
                        self.command_menu(
                            MenuAnchor::Control(Action::Choice(index)),
                            items,
                            Default::default(),
                        );
                        return Ok(());
                    }
                    ChoiceAction::Run(Command::Options(items)) => Some(items.clone()),
                    ChoiceAction::Run(Command::SettingsChoices(_, values))
                        if dialog.panel.is_some() =>
                    {
                        Some(Self::settings_choice_items(values))
                    }
                    ChoiceAction::Run(Command::PropertyOptions(property)) => {
                        Some(property.choices())
                    }
                    _ => None,
                };
                if let Some(choices) = options {
                    self.ui.dialog = Some(dialog);
                    self.present_dropdown(Action::Choice(index), choices);
                    return Ok(());
                }
                if dialog.panel.is_some() && dialog.properties().is_none() {
                    self.settings.offset = dialog.scroll.offset;
                }
                let command = match &choice.action {
                    ChoiceAction::Run(command) => command.clone(),
                    ChoiceAction::Callback(_) => {
                        self.ui.dialog = Some(dialog);
                        return Ok(());
                    }
                };
                let picked = if let Some(session) = &dialog.picker {
                    if !session.valid || session.sampling() {
                        self.ui.dialog = Some(dialog);
                        return Ok(());
                    }
                    let reset = session.reset
                        && dialog
                            .input
                            .as_ref()
                            .expect("picker entry")
                            .text()
                            .trim()
                            .is_empty();
                    (!reset).then(|| session.picker.color())
                } else {
                    None
                };
                let normalized =
                    picked.map(|color| shrimply_components_core::color::color_hex(color, true));
                // Panel input is the live search query, never a response to a row action.
                let input = dialog.input.as_ref().filter(|_| dialog.panel.is_none());
                if let Err(error) = self
                    .command(
                        command,
                        normalized.as_deref().or_else(|| input.map(TextField::text)),
                        event_loop,
                    )
                    .inspect(|_| {
                        if let Some(color) = picked {
                            shrimply_cross_ui_core::screen_color::remember_color(color);
                        }
                    })
                {
                    if dialog.input.is_some()
                        || matches!(dialog.settings_return, Some(settings::Page::Shortcuts(_)))
                    {
                        dialog.message = error;
                        self.ui.dialog = Some(dialog);
                    } else {
                        return Err(error);
                    }
                } else if self.ui.file_picker.is_some()
                    && self.ui.dialog.is_none()
                    && dialog.panel.is_some()
                {
                    self.ui.dialog = Some(dialog);
                } else if let Some(next) = &mut self.ui.dialog {
                    if next.title == dialog.title
                        || (next.panel.is_some() && dialog.panel.is_some())
                    {
                        next.inherit_navigation(&mut dialog);
                    } else if next.settings_return.is_some()
                        && (dialog.panel.is_some() || dialog.settings_return.is_some())
                    {
                        self.ui.modal_parents.push(dialog);
                    }
                }
            }
            Action::InspectNode(index) => {
                let editor = self.active_editor()?;
                let state = &mut editor.inspector_state;
                if let Some(row) = state.tree.get(index)
                    && row.toggle(&mut state.list, &editor.document.target)
                {
                    state.tree.clear();
                    editor.layers.inspector.invalidate();
                }
            }
            Action::Code(_) => self.ui.controls.focus(Some(action)),
            Action::ExpandExpression(index) => {
                let mut dialog = Dialog::new("Expression", Vec::new());
                let property = self
                    .active_editor()?
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&index)
                    .ok_or("Expression no longer available")?
                    .property
                    .clone();
                dialog.expression = Some(crate::editor::expression::Expanded {
                    index,
                    property,
                    layer: self.ui.controls.mount().expect("mounted editor").layer(),
                });
                self.ui.dialog = Some(dialog);
                self.ui.restore_dropdown_focus = Some(Action::Code(CodeId::Expression(index)));
            }
            Action::DiscardScript => {
                let editor = self.active_editor()?;
                if let Some(draft) = editor.code.current_mut() {
                    draft.discard(&editor.inspector)?;
                    editor.layers.inspector.invalidate();
                }
            }
            Action::Category(tab) => {
                let editor = self.active_editor()?;
                let doc = &editor.document;
                let Some(category) = doc.categories.get(tab) else {
                    return Ok(());
                };
                editor
                    .inspector_state
                    .list
                    .set_active_category(&doc.target, category.key);
                self.inspector_tab = tab;
                self.inspector_scroll.reset();
                self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
                self.ui.controls.focus(Some(action));
            }
            Action::ExpandSection(i) | Action::Section(i, _) => {
                let tab = self.inspector_tab;
                let editor = self.active_editor()?;
                let doc = &editor.document;
                let Some(shrimply_inspector_ffi::InspectorListItem::Item(item)) = doc
                    .categories
                    .get(tab)
                    .and_then(|category| category.items.get(i))
                else {
                    return Err("The inspector section is no longer available".into());
                };
                if let Action::Section(_, command) = action {
                    let message = item.apply_header(&editor.inspector, &doc.target, command)?;
                    if command == shrimply_inspector_ffi::HeaderCommand::ButtonToggle
                        && let Some(toggle) = &item.button_toggle
                        && let Some(focus) = editor.inspector.toggle_preview_focus(
                            &doc.target,
                            &toggle.activate,
                            !toggle.active,
                        )
                    {
                        editor.set_preview_focus(Some(focus));
                    }
                    if let Some(message) = message {
                        self.status = message;
                    }
                } else {
                    let state = &mut editor.inspector_state.list;
                    let key = &item.presentation.key;
                    state.set_expanded(&doc.target, key, !state.expanded(&doc.target, key));
                    editor.layers.inspector.invalidate();
                }
            }
            Action::LockComponents(i) => {
                let key = self
                    .inspector_control(i)
                    .ok_or("The property is no longer visible")?
                    .path
                    .clone();
                let editor = self.active_editor()?;
                let unlocked = &mut editor.inspector_state.unlocked;
                if !unlocked.remove(&key) {
                    unlocked.insert(key);
                }
                editor.layers.inspector.invalidate();
            }
            Action::Property(index, axis) => self.edit_property(index, axis)?,
            Action::Animation(index, toggle) => {
                let tab = self.inspector_tab;
                let editor = self.active_editor()?;
                let control = editor
                    .inspector_control(tab, index)
                    .ok_or("Property no longer available")?;
                let model = toggle
                    .presentation(control)
                    .ok_or("Property cannot be animated")?;
                toggle.apply(
                    &editor.inspector,
                    &editor.document.target,
                    control,
                    !model.selected,
                )?;
                use shrimply_inspector_ffi::control::TimelineToggle::*;
                let graphs = &mut editor.inspector_state.graphs;
                match toggle {
                    Expression => graphs.expressions.transition(index),
                    Keyframes => graphs.rows.transition(index),
                    Automatic => {}
                }
            }
            Action::Graph(i) => self.ui.controls.focus(Some(Action::Graph(i))),
            Action::GraphCommand(i, command) => {
                self.graph_input(i, |core, _| core.command(command));
            }
            Action::ProjectSettings => {
                self.ui.dialog = Some(Dialog::inspector_properties(
                    self.active_editor()?,
                    InspectorTarget::Project,
                ));
            }
            Action::Play(player) | Action::Previous(player) | Action::Next(player) => {
                use shrimply_preview_render_core::playback::{step_in_range, toggle_in_range};
                let Some(transport) = self.transport(player) else {
                    return Ok(());
                };
                let range = transport.range;
                let state = transport.state;
                if action == Action::Play(player) {
                    toggle_in_range(state, range);
                } else {
                    step_in_range(
                        state,
                        if action == Action::Next(player) {
                            1
                        } else {
                            -1
                        },
                        range,
                    );
                }
            }
            Action::Inspector | Action::Timeline => {
                let editor = self.active_editor()?;
                if action == Action::Inspector {
                    editor.view.inspector_visible = !editor.view.inspector_visible;
                    if !editor.view.inspector_visible {
                        editor.session.dismiss_performance_inspector();
                    }
                } else {
                    editor.view.timeline_visible = !editor.view.timeline_visible;
                }
                editor.save_view()?;
            }
        }
        Ok(())
    }

    pub(super) fn active_editor(&mut self) -> Result<&mut Editor, String> {
        match &mut self.screen {
            Screen::Editor(editor) => Ok(editor),
            _ => Err("Open a project first".into()),
        }
    }

    pub(super) fn dismiss(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        if self.export.is_some()
            && self
                .ui
                .dialog
                .as_ref()
                .is_some_and(|d| d.title == EXPORT_PROGRESS_TITLE)
        {
            self.cancel_export();
            return;
        }
        if self.close_dropdown() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(location) = self.ui.dialog.as_ref().and_then(|d| d.location.as_ref()) {
            let cancel = location.request["cancel"].clone();
            if let Err(error) = self.apply_settings_path(cancel, None) {
                self.report(error);
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ChoiceAction::Run(Command::ConfirmRemux(batch))) = self
            .ui
            .dialog
            .as_ref()
            .and_then(|d| d.choices.first())
            .map(|c| &c.action)
        {
            let batch = *batch;
            if let Err(error) = self
                .active_editor()
                .and_then(|ed| ed.timeline.confirm_import_remux(batch, false))
            {
                self.report(error);
                return;
            }
        }
        if !self.ui.modal_parents.is_empty()
            && self.ui.dialog.as_ref().is_some_and(|d| {
                d.settings_return.is_none() && !d.panel.as_ref().is_some_and(|p| p.server_config)
            })
        {
            self.pop_modal();
            return;
        }
        if let Some(dialog) = self.ui.dialog.as_mut()
            && let Some(job) = dialog.speech_job.as_mut()
        {
            job.cancel();
            dialog.message = shrimply_i18n::text("Cancelling…").into_owned();
            return;
        }
        if self.ui.presenter.is_some() {
            self.ui.dialog = None;
            return;
        }
        match self.dismiss_settings() {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                self.report(error);
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(self.screen, Screen::Loading(_)) {
            if self.exit_status == 0 {
                self.exit_status = launcher::EDITOR_OPEN_CANCELED_EXIT_CODE;
            }
            event_loop.exit();
            return;
        }
        {
            let closing = self.ui.dialog.take();
            self.animate_closed_dialog(closing);
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(request) = self.pending_trust.take() {
                let _ = request
                    .response
                    .send(Err("Trust approval was canceled".into()));
            }
        }
    }

    pub(super) fn pop_modal(&mut self) {
        let closing = self.ui.dialog.take();
        self.ui.dialog = self.ui.modal_parents.pop();
        self.animate_closed_dialog(closing);
    }

    pub(super) fn animate_closed_dialog(&mut self, mut closing: Option<Dialog>) {
        if let Some(dialog) = &mut closing {
            if let Some(view) = &dialog.expression
                && let Screen::Editor(editor) = &self.screen
            {
                editor.layers.inspector.invalidate();
                self.ui.restore_dropdown_focus = Some(Action::Code(CodeId::Expression(view.index)));
            }
            dialog.closed_at = Some(Instant::now());
        }
        self.ui.exiting_dialog = closing;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn open_path(&mut self, action: PathAction) {
        let suggested = match action {
            PathAction::New(ref request) => {
                PathBuf::from(launcher::default_project_filename(&request.name))
            }
            PathAction::SaveAs => shrimply_cross_ui_core::editor::suggested_save_as_path(),
            _ => PathBuf::new(),
        };
        let title = match action {
            PathAction::New(_) => "Create Project",
            PathAction::Open => "Open project file",
            PathAction::SaveAs => "Save project copy",
            PathAction::ImportBin | PathAction::ImportTrack => "Import media file",
            _ => unreachable!("opens through its own dialog"),
        };
        let mut dialog = nori_sys::FileDialog::new().set_title(title);
        let save = matches!(action, PathAction::New(_) | PathAction::SaveAs);
        if save || matches!(action, PathAction::Open) {
            dialog = dialog.add_filter("Shrimply", &["shrimp"]);
            if !save {
                dialog = dialog.add_filter("All files", &["*"]);
            }
        }
        let mode = if save {
            nori_sys::Selection::Save
        } else {
            nori_sys::Selection::Open
        };
        self.choose_file(action, dialog, mode, save.then_some(suggested.as_path()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn choose_file(
        &mut self,
        action: PathAction,
        mut dialog: nori_sys::FileDialog,
        mode: nori_sys::Selection,
        suggested: Option<&Path>,
    ) {
        if self.ui.file_picker.is_some() {
            return;
        }
        if let Some(path) = suggested {
            if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                dialog = dialog.set_directory(dir);
            }
            if let Some(name) = path.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy());
            }
        }
        let proxy = self.proxy.clone();
        let parent = self.window_host().surface_handle();
        let id = self.window().id();
        let task = self.reactive.spawn_local(async move {
            let path = nori_sys::choose_file(dialog, parent, mode).await;
            let _ = proxy.send_event(Event::FileChosen(id, path));
        });
        self.ui.file_picker = Some((action, task));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn file_chosen(&mut self, path: Option<PathBuf>, event_loop: &ActiveEventLoop) {
        let Some((action, _)) = self.ui.file_picker.take() else {
            return;
        };
        let result = if std::mem::take(&mut self.ui.close_after_picker) {
            self.close(event_loop)
        } else {
            self.complete_picker(action, path, event_loop)
        };
        if let Err(error) = result {
            self.report(error);
        }
        self.window().request_redraw();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn complete_picker(
        &mut self,
        action: PathAction,
        path: Option<PathBuf>,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        if let PathAction::Settings(mut picker) = action {
            let key = if path.is_some() { "complete" } else { "cancel" };
            return self.apply_settings_path(picker[key].take(), path.as_deref());
        }
        let Some(path) = path else {
            if let PathAction::ImportProject = action
                && let Screen::Loading(loading) = &mut self.screen
            {
                let event = loading.loader.choose_destination(None);
                self.load_event(event, event_loop);
            }
            return Ok(());
        };
        // A native overwrite prompt covers only the exact path it returned.
        let destination = match action {
            PathAction::New(_) | PathAction::SaveAs | PathAction::ImportProject => {
                shrimply_project_document::project::with_project_extension(path.clone())
            }
            PathAction::SaveFrame(_) => {
                shrimply_export_core::output::ensure_extension(path.clone(), "png")
            }
            PathAction::Export(extension) => {
                shrimply_export_core::output::ensure_extension(path.clone(), extension)
            }
            _ => return self.path_action(action, path, event_loop),
        };
        if destination != path && destination.try_exists().map_err(|e| e.to_string())? {
            let message = destination.display().to_string();
            self.ui.push_modal(
                Dialog::new(
                    "Replace existing file?",
                    vec![Choice::new(
                        "Replace",
                        Command::ReplaceFile(action, destination),
                    )],
                )
                .warning()
                .message(message),
            );
            return Ok(());
        }
        self.path_action(action, destination, event_loop)
    }

    pub(super) fn project_action(
        &mut self,
        action: project_menu::Action,
        event_loop: &ActiveEventLoop,
    ) {
        if let Err(error) = self.project_action_checked(action, event_loop) {
            self.report(error);
        }
    }

    fn project_action_checked(
        &mut self,
        action: project_menu::Action,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        use project_menu::Action as Project;
        match action {
            Project::Shortcuts => {
                self.ui
                    .push_modal(settings::shortcuts_dialog(&self.preferences, "all"));
                return Ok(());
            }
            Project::About => {
                self.ui.push_modal(About::Overview.dialog());
                return Ok(());
            }
            _ => {}
        }
        let Some(action) = self
            .active_editor()?
            .session
            .activate_project_menu(action)?
        else {
            return Ok(());
        };
        match action {
            #[cfg(target_os = "android")]
            Project::NewProject | Project::OpenProject => {
                self.close(event_loop)?;
                if !event_loop.exiting() {
                    return Ok(());
                }
                nori_sys::android::call(
                    "launcher",
                    if action == Project::NewProject {
                        "new"
                    } else {
                        "open"
                    },
                )?;
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Project::NewProject | Project::OpenProject => launcher::launch_project_dialog(action)?,
            #[cfg(target_arch = "wasm32")]
            Project::NewProject => self.activate_checked(Action::NewProject, event_loop)?,
            #[cfg(target_arch = "wasm32")]
            Project::OpenProject => self.open_path(PathAction::Open),
            #[cfg(target_arch = "wasm32")]
            Project::Save => self.attach_generated_audio(true)?,
            Project::SaveAs => self.open_path(PathAction::SaveAs),
            Project::Preferences => self.activate_checked(Action::Settings, event_loop)?,
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Project::RestartService => {
                let path = shrimply_project_document::project::active_project_path();
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    if let Err(error) = launcher::restart_local_service(&path) {
                        let _ = proxy.send_event(Event::ReportError(error));
                    }
                });
            }
            Project::Close => self.close(event_loop)?,
            _ => return Err(format!("{} is unavailable in this window", action.label())),
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Command,
        input: Option<&str>,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Command::ReplaceFile(action, path) = command {
            return self.path_action(action, path, event_loop);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Screen::Loading(loading) = &mut self.screen {
            let loader = &mut loading.loader;
            let event = match command {
                Command::Trust(kind) => loader.confirm_trust(Some(kind)),
                Command::VersionForce => loader.confirm_version(VersionChoice::Force),
                Command::VersionMatch => loader.confirm_version(VersionChoice::Match),
                Command::ImportKdenlive => loader.confirm_kdenlive(true),
                Command::ImportOtio => {
                    loader.choose_otio_settings(Some((DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS)))
                }
                Command::Repair => loader.confirm_frame_grid_repair(true),
                Command::ImportWarnings => loader.acknowledge_warnings(),
                _ => return Err("Wait for the project to load".into()),
            };
            self.load_event(event, event_loop);
            return Ok(());
        }
        match command {
            Command::Preview(action) => {
                if let Some(request) = action.activate(&self.active_editor()?.session.preferences) {
                    self.capture_frame(None, request)?;
                }
            }
            Command::Scope(mode) => self.active_editor()?.scope.select(mode),
            Command::RecoverScript(path, discard) => {
                if let Some(text) = self.active_editor()?.code.recover(&path, discard)? {
                    self.submit_clipboard(Request::Write(CopyText::Selection(text)));
                } else {
                    self.close(event_loop)?;
                }
            }
            Command::Caption(edit) => self.edit_caption(edit)?,
            Command::SetProjectOption(field, index) => self.set_project_option(field, index)?,
            Command::BinAction(shrimply_inspector_core::InspectorControlAction::AddBinFile) => {
                self.open_path(PathAction::ImportBin)
            }
            Command::BinAction(action) => {
                let editor = self.active_editor()?;
                let control = editor
                    .document
                    .media_bin()
                    .and_then(|(actions, _)| actions.iter().find(|c| c.action == Some(action)))
                    .ok_or("Media Bin is no longer selected")?;
                editor.inspector.activate_control(
                    &editor.document.target,
                    control,
                    &preferences::snapshot(&editor.session.preferences).compute_server_url,
                )?;
                #[cfg(target_arch = "wasm32")]
                if action == shrimply_inspector_core::InspectorControlAction::CreateEbiBinFile {
                    self.prepare_ebi_resources()?;
                }
            }
            Command::Project(action) => self.project_action_checked(action, event_loop)?,
            #[cfg(not(target_arch = "wasm32"))]
            Command::Trust(kind) => {
                let request = self
                    .pending_trust
                    .take()
                    .ok_or("The media approval has expired")?;
                let _ = request.response.send(request.review.approve(kind));
            }
            Command::History(_)
            | Command::Spin(..)
            | Command::CreateProject
            | Command::Options(_)
            | Command::ProjectSetting(_)
            | Command::PropertyOptions(_)
            | Command::About(_) => {
                unreachable!("in-place panel action")
            }
            #[cfg(target_arch = "wasm32")]
            Command::Relink(path) => self.open_path(PathAction::Relink(path)),
            Command::ShowFolder(path) => self.show_media_folder(&path),
            Command::ClearSpeechAudio(property) => {
                self.active_editor()?.inspector.apply_speech_control(
                    &property.target,
                    &property.control,
                    shrimply_inspector_core::tts::Change::Audio(None),
                )?
            }
            Command::Graph(i, property, menu) => self.graph_menu(i, &property, menu)?,
            Command::PropertyValue(property, value) => {
                let inspector = &self.active_editor()?.inspector;
                if let Some(value) = value {
                    if property.target == InspectorTarget::Project
                        && property.control.path == "frame_rate"
                    {
                        inspector.stage_project_frame_rate(
                            value.parse().map_err(|_| "Invalid frame rate")?,
                        )?;
                        self.refresh_project_settings();
                    } else {
                        property.set_value(inspector, &value)?;
                    }
                } else {
                    let color = input
                        .and_then(panko::parse_css_color)
                        .ok_or("Invalid color")?;
                    inspector.set_basic_control_components(
                        &property.target,
                        &property.control,
                        &color.to_array().map(f64::from),
                    )?;
                    inspector.commit_basic_control(&property.target, &property.control)?;
                }
            }

            #[cfg(not(target_arch = "wasm32"))]
            Command::ConfirmRemux(batch) => {
                self.active_editor()?
                    .timeline
                    .confirm_import_remux(batch, true)?;
                self.pop_modal();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::CopyLog(path) => self.submit_clipboard(Request::Write(CopyText::Log(path))),
            Command::ShowDump(path) => open_external(path)?,
            Command::Speed => {
                let percentage = input
                    .unwrap_or_default()
                    .parse()
                    .map_err(|_| "Enter a percentage")?;
                let timeline = &mut self.active_editor()?.timeline;
                timeline.apply_clip_speed(&timeline.clip_speed_adjustment()?, percentage)?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::MediaFileSync(sync, action) => match action {
                MediaSyncAction::Enable
                | MediaSyncAction::ChangeLocation
                | MediaSyncAction::Locate => {
                    let suggested = match &sync.binding {
                        Some(binding) => binding.path.clone(),
                        None => std::env::current_dir()
                            .map_err(|error| error.to_string())?
                            .join(&sync.name),
                    };
                    let mode = if matches!(action, MediaSyncAction::Locate) {
                        nori_sys::Selection::Open
                    } else {
                        nori_sys::Selection::Save
                    };
                    self.choose_file(
                        PathAction::MediaSync(sync),
                        nori_sys::FileDialog::new().set_title(shrimply_i18n::text(action.label())),
                        mode,
                        Some(&suggested),
                    );
                }
                MediaSyncAction::Show => {
                    if let Some(binding) = &sync.binding {
                        self.show_media_folder(&binding.path);
                    }
                }
                _ => sync.update(action)?,
            },
            Command::Settings(page) => self.show_settings(page),
            Command::ThemeColor(accent) => self.change_theme_color(accent, input)?,
            Command::SelectSource(index) => {
                self.activate_checked(Action::Source(index), event_loop)?
            }
            Command::DeleteProject(entry) => {
                self.ui.dialog = Some(
                    Dialog::new(
                        "Delete project?",
                        vec![Choice::new(
                            "Delete Project",
                            Command::ConfirmDeleteProject(entry.clone()),
                        )],
                    )
                    .warning()
                    .message(entry.name),
                );
            }
            Command::ConfirmDeleteProject(entry) => {
                #[cfg(target_arch = "wasm32")]
                self.delete_project(entry)?;
                #[cfg(not(target_arch = "wasm32"))]
                launcher::delete_project(&entry)?;
                self.refresh_catalog();
            }
            Command::SettingsApply(request) => self.settings_apply(request)?,
            Command::ApplyColor(request) => self.apply_color(request, input)?,
            Command::SettingsForm(model) => self.open_form(model)?,
            Command::UseServer(url) => {
                if let Some(form) = self.ui.dialog.as_mut().and_then(|d| d.form.as_mut()) {
                    form.fields[0].select_all();
                    form.fields[0].insert(&url);
                    form.changed();
                    self.ui.restore_dropdown_focus = Some(Action::Field(0));
                }
            }
            Command::OpenFonts(name, google) => self.open_fonts((name, google), None),
            Command::EditColor(title, value, request) => self.edit_color(title, value, request),
            Command::SettingsChoices(title, values) => {
                self.open_settings_choices(title, values);
            }
            Command::Timeline(ContextMenuAction::ExportAudio) => self.open_export(true)?,
            Command::Timeline(action) => {
                let editor = self.active_editor()?;
                let result = editor.timeline.activate_context_menu_action(action);
                if action == ContextMenuAction::InspectProperties && result.is_ok() {
                    let target = InspectorTarget::from_context(
                        editor.timeline.context_item(),
                        editor.timeline.context_track(),
                    )
                    .filter(|target| target.available(&editor.session.project.borrow()))
                    .ok_or("The selected item is no longer available")?;
                    self.ui.dialog = Some(Dialog::inspector_properties(editor, target));
                } else {
                    self.timeline_result(result);
                }
            }
            Command::Add(action) => {
                let request = self
                    .pending_add
                    .as_ref()
                    .ok_or("The add item menu is closed")?;
                let (key, position) = (request.key, request.position);
                if self
                    .active_editor()?
                    .timeline
                    .activate_track_add_at(key, action, position)?
                    == TrackAddOutcome::Import
                {
                    self.open_path(PathAction::ImportTrack);
                }
            }
            Command::DeleteTracks => {
                let deletion = self
                    .pending_delete
                    .take()
                    .ok_or("Deletion request expired")?;
                self.active_editor()?
                    .timeline
                    .confirm_delete_selected_tracks(deletion)?;
            }
            Command::DeleteFoldedTrack => self
                .active_editor()?
                .timeline
                .delete_context_folded_track()?,
            #[cfg(target_arch = "wasm32")]
            Command::CancelExport => self.cancel_export(),
            #[cfg(target_arch = "wasm32")]
            Command::RepairCopy(source, project) => self.repair_copy(source, project),
            #[cfg(not(target_arch = "wasm32"))]
            Command::CancelExport => {
                if let Some(job) = &self.export {
                    job.cancel();
                }
            }
            _ => return Err("No project is waiting for this response".into()),
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn path_action(
        &mut self,
        action: PathAction,
        path: PathBuf,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        match action {
            PathAction::New(request) => {
                self.create_launcher_project(launcher::ProjectLocation::Local(path), request)
            }
            PathAction::Open => self.launch_editor(path),
            PathAction::SaveAs => {
                self.active_editor()?.session.save_as(path)?;
            }
            PathAction::ImportBin => {
                let editor = self.active_editor()?;
                editor.add_bin_files(vec![path])?;
            }
            PathAction::ImportTrack => {
                let request = self
                    .pending_add
                    .as_ref()
                    .ok_or("The import destination expired")?;
                let targets = request.import_targets.clone();
                let position = request.position;
                self.active_editor()?
                    .timeline
                    .import_track_file_at(path, &targets, position)?;
                self.pending_add = None;
            }
            PathAction::SaveFrame(snapshot) => {
                self.start_capture(Rc::unwrap_or_clone(snapshot), Some(path))?
            }
            PathAction::Export(_) => {
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.export_page.is_some())
                {
                    let page = self.ui.dialog.take().unwrap();
                    self.ui.modal_parents.push(page);
                }
                self.begin_export(path)?;
            }
            PathAction::ImportProject => {
                let Screen::Loading(loading) = &mut self.screen else {
                    return Err("Import has closed".into());
                };
                let event = loading.loader.choose_destination(Some(path));
                self.load_event(event, event_loop);
            }
            PathAction::MediaSync(sync) => sync.select_location(&path)?,
            PathAction::CaptionAudio(i) => {
                self.edit_caption(caption::Edit::Audio(i, Some(path)))?
            }
            PathAction::SpeechAudio(property) => {
                self.active_editor()?.inspector.apply_speech_control(
                    &property.target,
                    &property.control,
                    shrimply_inspector_core::tts::Change::Audio(Some(path)),
                )?
            }
            PathAction::Settings(_) => {
                unreachable!("handled on completion")
            }
        }
        Ok(())
    }

    pub(super) fn timeline_result(&mut self, result: Result<Option<ContextMenuRequest>, String>) {
        let request = match result {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => {
                self.report(error);
                return;
            }
        };
        match request {
            ContextMenuRequest::SetTimelineClipboardMarker => {
                self.submit_clipboard(Request::Write(CopyText::Marker))
            }
            ContextMenuRequest::PasteFromClipboard => {
                if let Screen::Editor(editor) = &self.screen {
                    self.submit_clipboard(Request::Paste(editor.timeline.clipboard_paste()));
                }
            }
            ContextMenuRequest::DeleteTracks { clip_count } => {
                let Screen::Editor(editor) = &self.screen else {
                    return;
                };
                self.pending_delete = Some(editor.timeline.track_deletion());
                self.ui.dialog = Some(
                    Dialog::new(
                        "Delete selected tracks?",
                        vec![Choice::new("Delete", Command::DeleteTracks)],
                    )
                    .warning()
                    .message(format!("{clip_count} clips will be removed.")),
                );
            }
            ContextMenuRequest::DeleteFoldedTrack { clip_count } => {
                self.ui.dialog = Some(
                    Dialog::new(
                        "Delete folded track?",
                        vec![Choice::new("Delete", Command::DeleteFoldedTrack)],
                    )
                    .warning()
                    .message(format!("{clip_count} clips will be removed.")),
                );
            }
            ContextMenuRequest::CopyFrame(selection) | ContextMenuRequest::SaveFrame(selection) => {
                use shrimply_preview_render_core::playback::toolbar::ContextRequest;
                let action = if matches!(request, ContextMenuRequest::SaveFrame(_)) {
                    ContextRequest::SaveImage
                } else {
                    ContextRequest::CopyImage
                };
                if let Err(error) = self.capture_frame(Some(selection), action) {
                    self.report(error);
                }
            }
            ContextMenuRequest::GenerateSpeech => {
                if let Err(error) = self.open_caption() {
                    self.report(error);
                }
            }
            ContextMenuRequest::AdjustClipSpeed => {
                let Ok(editor) = self.active_editor() else {
                    return;
                };
                match editor.timeline.clip_speed_adjustment() {
                    Ok(adjustment) => {
                        self.ui.dialog = Some(
                            Dialog::new(
                                "Clip speed (%)",
                                vec![Choice::new("Apply", Command::Speed)],
                            )
                            .input(adjustment.percentage.to_string()),
                        )
                    }
                    Err(error) => self.report(error),
                }
            }
            ContextMenuRequest::ShowInFolder => {
                let path = self
                    .active_editor()
                    .ok()
                    .and_then(|editor| editor.timeline.context_file_path());
                if let Some(path) = path {
                    self.show_media_folder(&path);
                }
            }
            _ => self.report("This timeline action needs a dedicated dialog."),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn show_media_folder(&self, path: &Path) {
        let path = path.to_owned();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            if let Err(error) = show_media_folder(&path) {
                let _ = proxy.send_event(Event::ReportError(error));
            }
        });
    }

    pub(super) fn can_capture(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.capture.is_none() && self.ui.file_picker.is_none();
        #[cfg(target_arch = "wasm32")]
        return !self.browser.busy && !self.browser.recording() && self.export.is_none();
    }

    pub(super) fn take_timeline_requests(&mut self) -> bool {
        let can_capture = self.can_capture();
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        let requests = editor.timeline.take_requests();
        if requests.pause_playback {
            player_state::set_playing(&editor.session.player_state, false);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(request) = requests.audio_record.or(requests.video_record) {
            self.record(request);
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(request) = requests.audio_record
            && let Err(error) = editor
                .timeline
                .toggle_audio_recording_at(request.key, request.position)
        {
            self.status = error;
        }
        if self.ui.dialog.is_some() {
            return false;
        }
        let mut choices = Vec::new();
        let mut state = nori_ui::DropdownState::default();
        let (point, button, touch) = if let Some((point, touch)) = requests.context_menu {
            #[cfg(not(target_arch = "wasm32"))]
            let menu = editor.timeline.prepare_context_menu_for_input(point, touch);
            #[cfg(target_arch = "wasm32")]
            let menu = editor.timeline.prepare_context_menu_with_sources(
                point,
                touch,
                browser::recording_sources,
            );
            for section in &menu.sections {
                state.section_before(choices.len());
                for entry in section {
                    if let timeline::ContextMenuEntry::Action(item) = *entry
                        && context_supported(item.action)
                    {
                        let enabled = item.enabled
                            && (!matches!(
                                item.action,
                                ContextMenuAction::CopyFrame | ContextMenuAction::SaveFrame
                            ) || can_capture);
                        if item.checked.is_some() {
                            state.checkable(choices.len());
                        }
                        choices.push(Choice {
                            selected: item.checked.unwrap_or(false),
                            ..Choice::new(menu.label(item), Command::Timeline(item.action))
                                .enabled(enabled)
                                .selector(item.key())
                        });
                    }
                }
            }
            (point, None, touch)
        } else if let Some(request) = requests.track_add {
            for entry in timeline::track_add_menu(request.key.kind) {
                match entry {
                    TrackAddMenuEntry::Action(action) => choices.push(Choice::new(
                        action.label(request.key.kind),
                        Command::Add(*action),
                    )),
                    TrackAddMenuEntry::Separator => state.section_before(choices.len()),
                }
            }
            let anchor = (request.point, request.button_bounds, request.touch);
            self.pending_add = Some(request);
            anchor
        } else {
            return false;
        };
        let Some(tracks) = self.layout().and_then(|l| l.tracks) else {
            return false;
        };
        let anchor = button.map_or_else(
            || MenuAnchor::Context(tracks.min + point, None),
            |bounds| MenuAnchor::Bounds(bounds.translated(tracks.min)),
        );
        state.bottom_sheet = touch;
        self.command_menu(anchor, choices, state);
        self.ui.dropdown.is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_export(&mut self) -> bool {
        let Some(update) = self.export.as_mut().and_then(Job::poll) else {
            return false;
        };
        match update {
            Update::Progress { rows, cancelling } => {
                let message = rows
                    .into_iter()
                    .map(|row| row.text)
                    .collect::<Vec<_>>()
                    .join("\n");
                self.status = message.clone();
                if let Some(dialog) = self
                    .ui
                    .dialog
                    .as_mut()
                    .filter(|dialog| dialog.title == EXPORT_PROGRESS_TITLE)
                {
                    dialog.message = if cancelling {
                        "Cancelling…".into()
                    } else {
                        message
                    };
                }
            }
            Update::Finished(outcome) => {
                self.export = None;
                self.status.clear();
                let result = match outcome {
                    Outcome::Complete(done) => Dialog::new(
                        done.title,
                        vec![Choice::new(
                            "Show in Folder",
                            Command::ShowFolder(done.path.clone()),
                        )],
                    )
                    .message(done.path.display().to_string()),
                    Outcome::Cancelled => Dialog::new("Export cancelled", Vec::new()),
                    Outcome::Failed(error) => {
                        Dialog::error("Export failed", Vec::new()).message(error)
                    }
                };
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .is_none_or(|dialog| dialog.title == EXPORT_PROGRESS_TITLE)
                {
                    self.ui.dialog = Some(result);
                } else {
                    self.status = [result.title.as_str(), result.message.as_str()]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                }
            }
        }
        true
    }
}

fn context_supported(action: ContextMenuAction) -> bool {
    use ContextMenuAction::*;
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(action, RecordVideo | SelectRecordingSource(_)) {
        return false;
    }
    !matches!(action, Transcribe | RemoveSilences)
}

#[cfg(target_os = "android")]
pub(super) fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    nori_sys::android::call("external", &target.as_ref().to_string_lossy()).map(drop)
}

#[cfg(target_os = "android")]
fn show_media_folder(path: &Path) -> Result<(), String> {
    nori_sys::android::call("showFolder", &path.to_string_lossy()).map(drop)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(super) fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    system_opener()
        .arg(target)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn system_opener() -> std::process::Command {
    std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn show_media_folder(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = system_opener();
        if !path.is_dir() {
            command.arg("-R");
        }
        command.arg(path);
        command
    };
    #[cfg(not(target_os = "macos"))]
    let mut command = {
        use shrimply_cross_ui_core::desktop_open::{Action, prepare};
        let Action::Open(folder) = prepare(path, None)? else {
            return Ok(());
        };
        let mut command = system_opener();
        command.arg(folder);
        command
    };
    command.spawn().map(drop).map_err(|e| e.to_string())
}
#[cfg(target_arch = "wasm32")]

pub(super) fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let url = url::Url::parse(&target.as_ref().to_string_lossy()).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("Only web links can be opened".into());
    }
    web_sys::window()
        .unwrap()
        .open_with_url_and_target_and_features(url.as_str(), "_blank", "noopener")
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}
