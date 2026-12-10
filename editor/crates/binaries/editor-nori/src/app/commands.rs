use super::*;
use shrimply_export_core::{
    job::{Outcome, Update},
    output,
    video::settings::parse_configuration,
};
use shrimply_inspector_core::MediaSyncAction;
use shrimply_project_document::project;
use shrimply_project_types::{DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, PROJECT_PRESETS};
use shrimply_timeline_nori::{
    self as timeline, ContextMenuRequest, TimelineTool, TimelineTools, TrackAddMenuEntry,
    TrackAddOutcome,
};
use std::path::Path;

const EXPORT_PROGRESS_TITLE: &str = "Exporting video";

impl App {
    pub(super) fn activate(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        let result = self.activate_checked(action, event_loop);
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
                if self.window_host().apply(command) == window::Outcome::CloseRequested {
                    self.close(event_loop)?;
                }
            }
            Action::NewProject => self.open_path(PathAction::New),
            Action::OpenProject => self.open_path(PathAction::Open),
            Action::Search => self.controls.focus(Some(Action::Search)),
            Action::ClearSearch => self.clear_search(),
            Action::ImportBin => self.open_path(PathAction::ImportBin),
            Action::MediaFile(index) => {
                let editor = self.active_editor()?;
                let path = editor
                    .media_files()
                    .get(index)
                    .ok_or("The media file no longer exists")?
                    .0
                    .clone();
                let properties = editor.inspector.media_file_properties(&path)?;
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
                let details = properties
                    .fields
                    .into_iter()
                    .map(|(label, value)| format!("{}  {value}", shrimply_i18n::text(label)))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.dialog = Some(Dialog::new(&path, choices).message(details));
            }
            Action::Export => self.open_path(PathAction::Export),
            Action::Dismiss => self.dismiss(event_loop),
            Action::SettingsSearchResult(index) => self.select_settings_search_result(index),
            Action::DropdownOption(index) => match self.choose_settings_dropdown(index) {
                Some(ChoiceAction::Callback(callback)) => callback(),
                Some(ChoiceAction::Run(command)) => {
                    if let Some(dialog) = &self.dialog {
                        self.settings.offset = dialog.settings_scroll;
                    }
                    self.command(command, None, event_loop)?;
                }
                None => {}
            },
            Action::Project(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    self.watch_child(launcher::launch_listed_project(entry)?);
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
                    self.dialog = Some(Dialog::new("Project Sources", choices));
                }
            }
            Action::ProjectOptions(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    self.dialog = Some(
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
            Action::ProjectMenu | Action::AddTrack => {
                let choices = project_menu::Action::ALL
                    .iter()
                    .copied()
                    .filter(|&candidate| {
                        if action == Action::AddTrack {
                            action_is_track_menu(candidate)
                        } else {
                            !action_is_track_menu(candidate)
                                && !matches!(
                                    candidate,
                                    project_menu::Action::Import
                                        | project_menu::Action::RestartService
                                )
                                && (candidate != project_menu::Action::Close
                                    || self.export.is_none())
                        }
                    })
                    .map(|action| {
                        Choice::new(
                            shrimply_i18n::text(action.label()),
                            Command::Project(action),
                        )
                    })
                    .collect();
                self.dialog = Some(Dialog::new(
                    if action == Action::AddTrack {
                        "Add track"
                    } else {
                        "Project"
                    },
                    choices,
                ));
            }
            Action::Choice(index) => {
                let mut dialog = self.dialog.take().ok_or("No active dialog")?;
                let choice = dialog
                    .choices
                    .get(index)
                    .ok_or("Dialog choice is no longer available")?;
                if !choice.enabled {
                    self.dialog = Some(dialog);
                    return Ok(());
                }
                if let ChoiceAction::Run(Command::Settings(page)) = choice.action
                    && (page.is_dropdown() || page == settings::Page::Search)
                {
                    self.dialog = Some(dialog);
                    self.show_settings(page);
                    return Ok(());
                }
                if dialog.panel.is_some()
                    && let ChoiceAction::Run(Command::SettingsChoices(_, values)) = &choice.action
                {
                    let choices = Self::settings_choice_items(values);
                    self.dialog = Some(dialog);
                    self.present_settings_dropdown(Action::Choice(index), choices);
                    return Ok(());
                }
                if dialog.panel.is_some() {
                    self.settings.offset = dialog.settings_scroll;
                }
                let command = match &choice.action {
                    ChoiceAction::Run(command) => command.clone(),
                    ChoiceAction::Callback(_) => {
                        self.dialog = Some(dialog);
                        return Ok(());
                    }
                };
                let input = dialog.input.take();
                if let Err(error) =
                    self.command(command, input.as_ref().map(TextField::text), event_loop)
                {
                    if input.is_some() {
                        dialog.message = error;
                        dialog.input = input;
                        self.dialog = Some(dialog);
                    } else {
                        return Err(error);
                    }
                } else if let Some(next) = &mut self.dialog {
                    if next.title == dialog.title
                        || (next.panel.is_some() && dialog.panel.is_some())
                    {
                        next.opened_at = dialog.opened_at;
                    } else if next.settings_return.is_some()
                        && (dialog.panel.is_some() || dialog.settings_return.is_some())
                    {
                        dialog.input = input;
                        self.modal_parents.push(dialog);
                    }
                }
            }
            Action::InspectorTab(tab) => {
                self.inspector_tab = tab;
                self.inspector_scroll = 0;
            }
            Action::Property(index) => self.edit_property(index)?,
            Action::ProjectSettings => {
                let mut choices = vec![Choice::new("Rename…", Command::Path(PathAction::Rename))];
                choices.extend(
                    PROJECT_PRESETS
                        .iter()
                        .enumerate()
                        .map(|(index, preset)| Choice::new(preset.label, Command::Preset(index))),
                );
                self.dialog = Some(Dialog::new("Project settings", choices));
            }
            Action::Inspector
            | Action::Timeline
            | Action::Play
            | Action::Previous
            | Action::Next
            | Action::Fullscreen
            | Action::Tool(_) => {
                let editor = self.active_editor()?;
                match action {
                    Action::Inspector => {
                        editor.view.inspector_visible = !editor.view.inspector_visible;
                        editor.save_view()?;
                    }
                    Action::Timeline => {
                        editor.view.timeline_visible = !editor.view.timeline_visible;
                        editor.save_view()?;
                    }
                    Action::Play => player_state::toggle_playing(&editor.session.player_state),
                    Action::Previous => step(editor, -1),
                    Action::Next => step(editor, 1),
                    Action::Fullscreen => editor.fullscreen = !editor.fullscreen,
                    Action::Tool(index) => {
                        TimelineTool::ALL[index]
                            .activate(&TimelineTools::new(editor.session.preferences.clone()));
                    }
                    _ => unreachable!(),
                }
            }
        }
        Ok(())
    }

    fn edit_property(&mut self, index: usize) -> Result<(), String> {
        use shrimply_inspector_core::ControlKind;
        let property = self
            .properties
            .get(index)
            .cloned()
            .ok_or("The property is no longer visible")?;
        let control = &property.control;
        self.dialog = Some(match control.kind {
            ControlKind::Boolean | ControlKind::LayeredBoolean => {
                let current = control.value == "true";
                let inspector = &self.active_editor()?.inspector;
                let value = if current { "false" } else { "true" };
                inspector.set_basic_control_value(&property.target, control, value)?;
                inspector.commit_basic_control(&property.target, control)?;
                return Ok(());
            }
            ControlKind::Selector
            | ControlKind::OptionalSelector
            | ControlKind::LayeredSelector => {
                let choices = control
                    .values
                    .iter()
                    .enumerate()
                    .map(|(index, value)| Choice {
                        selected: value == &control.value,
                        ..Choice::new(
                            control.labels.get(index).unwrap_or(value),
                            Command::PropertyValue(Some(value.clone())),
                        )
                    })
                    .collect();
                Dialog::new(&control.label, choices)
            }
            _ => Dialog::new(
                &control.label,
                vec![Choice::new("Apply", Command::PropertyValue(None))],
            )
            .input(control.value.clone()),
        });
        self.pending_property = Some(property);
        Ok(())
    }

    fn active_editor(&mut self) -> Result<&mut Editor, String> {
        match &mut self.screen {
            Screen::Editor(editor) => Ok(editor),
            _ => Err("Open a project first".into()),
        }
    }

    pub(super) fn dismiss(&mut self, event_loop: &ActiveEventLoop) {
        if self.close_settings_dropdown() {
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
        if matches!(self.screen, Screen::Loading(_)) {
            if self.exit_status == 0 {
                self.exit_status = launcher::EDITOR_OPEN_CANCELED_EXIT_CODE;
            }
            event_loop.exit();
        } else {
            let closing = self.dialog.take();
            self.animate_closed_dialog(closing);
            if let Some(request) = self.pending_trust.take() {
                let _ = request
                    .response
                    .send(Err("Trust approval was canceled".into()));
            }
        }
    }

    pub(super) fn animate_closed_dialog(&mut self, mut closing: Option<Dialog>) {
        if let Some(dialog) = &mut closing {
            dialog.closed_at = Some(Instant::now());
        }
        self.exiting_dialog = closing;
    }

    fn open_path(&mut self, action: PathAction) {
        let current = project::active_project_path();
        let suggested = match action {
            PathAction::New => std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("Untitled.shrimp"),
            PathAction::SaveAs => shrimply_cross_ui_core::editor::suggested_save_as_path(),
            PathAction::Export => current.with_extension("mp4"),
            _ => PathBuf::new(),
        };
        let (title, label) = match action {
            PathAction::New => ("New project location", "Create"),
            PathAction::Open => ("Open project file", "Open"),
            PathAction::SaveAs => ("Save project copy", "Save"),
            PathAction::ImportBin | PathAction::ImportTrack => ("Import media file", "Import"),
            PathAction::Rename => ("Rename project", "Rename"),
            PathAction::Export => ("Export MP4", "Export"),
            _ => unreachable!("opens through its own dialog"),
        };
        let value = if matches!(action, PathAction::Rename) {
            self.active_editor()
                .map(|editor| editor.session.project.borrow().name.clone())
                .unwrap_or_default()
        } else {
            suggested.display().to_string()
        };
        self.dialog = Some(
            Dialog::new(
                title,
                vec![Choice {
                    primary: true,
                    ..Choice::new(label, Command::Path(action))
                }],
            )
            .input(value),
        );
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
        let Some(action) = self
            .active_editor()?
            .session
            .activate_project_menu(action)?
        else {
            return Ok(());
        };
        match action {
            Project::NewProject | Project::OpenProject => launcher::launch_project_dialog(action)?,
            Project::SaveAs => self.open_path(PathAction::SaveAs),
            Project::Preferences => self.activate_checked(Action::Settings, event_loop)?,
            Project::Shortcuts => {
                let keymap = shrimply_editor_state::preferences::shortcuts::keymap(
                    &self.active_editor()?.session.preferences,
                );
                use shrimply_editor_state::preferences::shortcuts::{Command, Platform};
                let platform = if cfg!(target_os = "macos") {
                    Platform::AppKit
                } else {
                    Platform::Nori
                };
                let keys = Command::ALL
                    .iter()
                    .filter_map(|&command| {
                        let keys = keymap
                            .bindings(command, platform)
                            .map(|key| key.label(platform))
                            .collect::<Vec<_>>();
                        (!keys.is_empty())
                            .then(|| format!("{}  {}", command.label(), keys.join(", ")))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.dialog = Some(Dialog::new("Keyboard shortcuts", Vec::new()).message(keys));
            }
            Project::About => {
                self.dialog = Some(Dialog::new("Shrimply", Vec::new()).message(launcher::version()))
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
        if let Screen::Loading(loader) = &mut self.screen {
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
                Command::Path(PathAction::ImportProject) => {
                    loader.choose_destination(Some(required_path(input)?))
                }
                _ => return Err("Wait for the project to load".into()),
            };
            self.load_event(event, event_loop);
            return Ok(());
        }
        match command {
            Command::Project(action) => self.project_action_checked(action, event_loop)?,
            Command::Trust(kind) => {
                let request = self
                    .pending_trust
                    .take()
                    .ok_or("The media approval has expired")?;
                let _ = request.response.send(request.review.approve(kind));
            }
            Command::PropertyValue(value) => {
                let property = self
                    .pending_property
                    .clone()
                    .ok_or("The property editor was closed")?;
                let value = value.as_deref().or(input).ok_or("Enter a value")?;
                let inspector = &self.active_editor()?.inspector;
                inspector.set_basic_control_value(&property.target, &property.control, value)?;
                inspector.commit_basic_control(&property.target, &property.control)?;
                self.pending_property = None;
            }
            Command::Path(action) => self.path_action(action, input)?,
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
                    self.dialog = Some(
                        Dialog::new(
                            shrimply_i18n::text(action.label()),
                            vec![Choice::new(
                                "Choose Location",
                                Command::MediaSyncLocation(sync),
                            )],
                        )
                        .input(suggested.display().to_string()),
                    );
                }
                MediaSyncAction::Show => {
                    if let Some(binding) = &sync.binding {
                        show_media_folder(&binding.path)?;
                    }
                }
                _ => sync.update(action)?,
            },
            Command::MediaSyncLocation(sync) => sync.select_location(&required_path(input)?)?,
            Command::Settings(page) => self.show_settings(page),
            Command::ThemeColor(accent) => self.change_theme_color(accent, input)?,
            Command::SelectSource(index) => {
                self.activate_checked(Action::Source(index), event_loop)?
            }
            Command::DeleteProject(entry) => {
                self.dialog = Some(
                    Dialog::new(
                        "Delete project?",
                        vec![Choice::new(
                            "Delete Project",
                            Command::ConfirmDeleteProject(entry.clone()),
                        )],
                    )
                    .message(entry.name),
                );
            }
            Command::ConfirmDeleteProject(entry) => {
                launcher::delete_project(&entry)?;
                if let Screen::Launcher(launcher) = &mut self.screen {
                    launcher.set_catalog(launcher::local_catalog()?);
                }
                self.refresh_catalog();
            }
            Command::SettingsApply(request) => self.settings_apply(request)?,
            Command::SettingsInput(request, kind) => self.settings_input(request, kind, input)?,
            Command::SettingsEditor(title, value, request, kind) => {
                self.open_settings_editor(title, value, request, kind)
            }
            Command::SettingsChoices(title, values) => {
                self.open_settings_choices(title, values);
            }
            Command::Preset(index) => {
                let preset = PROJECT_PRESETS[index];
                self.active_editor()?
                    .inspector
                    .apply_project_settings(preset.canvas_size, preset.fps)?;
            }
            Command::Timeline(action) => {
                let result = self
                    .active_editor()?
                    .timeline
                    .activate_context_menu_action(action);
                self.timeline_result(result);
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
            Command::CancelExport => {
                if let Some(job) = &self.export {
                    job.cancel();
                }
            }
            _ => return Err("No project is waiting for this response".into()),
        }
        Ok(())
    }

    fn path_action(&mut self, action: PathAction, input: Option<&str>) -> Result<(), String> {
        match action {
            PathAction::New => {
                if input.is_none() {
                    self.open_path(action);
                    return Ok(());
                }
                self.create_launcher_project(required_path(input)?)?;
            }
            PathAction::Open => self.watch_child(launcher::launch_editor(&required_path(input)?)?),
            PathAction::SaveAs => {
                self.active_editor()?
                    .session
                    .save_as(required_path(input)?)?;
            }
            PathAction::ImportBin => {
                let editor = self.active_editor()?;
                editor.add_bin_files(vec![required_path(input)?])?;
            }
            PathAction::ImportTrack => {
                let request = self
                    .pending_add
                    .as_ref()
                    .ok_or("The import destination expired")?;
                let targets = request.import_targets.clone();
                let position = request.position;
                self.active_editor()?.timeline.import_track_file_at(
                    required_path(input)?,
                    &targets,
                    position,
                )?;
                self.pending_add = None;
            }
            PathAction::Rename => {
                if input.is_none() {
                    self.open_path(action);
                    return Ok(());
                }
                self.active_editor()?
                    .session
                    .rename_project(input.unwrap_or_default())?;
            }
            PathAction::Export => self.begin_export(required_path(input)?)?,
            PathAction::Speed => {
                let percentage = input
                    .unwrap_or_default()
                    .parse()
                    .map_err(|_| "Enter a percentage")?;
                let timeline = &mut self.active_editor()?.timeline;
                timeline.apply_clip_speed(&timeline.clip_speed_adjustment()?, percentage)?;
            }
            PathAction::ImportProject => {
                return Err("The timeline import is no longer waiting for a path".into());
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
            ContextMenuRequest::SetTimelineClipboardMarker => {}
            ContextMenuRequest::PasteFromClipboard => {
                let result = self
                    .active_editor()
                    .and_then(|editor| editor.timeline.paste_context_clipboard());
                if let Err(error) = result {
                    self.report(error);
                }
            }
            ContextMenuRequest::DeleteTracks { clip_count } => {
                let Screen::Editor(editor) = &self.screen else {
                    return;
                };
                self.pending_delete = Some(editor.timeline.track_deletion());
                self.dialog = Some(
                    Dialog::new(
                        "Delete selected tracks?",
                        vec![Choice::new("Delete", Command::DeleteTracks)],
                    )
                    .message(format!("{clip_count} clips will be removed.")),
                );
            }
            ContextMenuRequest::DeleteFoldedTrack { clip_count } => {
                self.dialog = Some(
                    Dialog::new(
                        "Delete folded track?",
                        vec![Choice::new("Delete", Command::DeleteFoldedTrack)],
                    )
                    .message(format!("{clip_count} clips will be removed.")),
                );
            }
            ContextMenuRequest::AdjustClipSpeed => {
                let Ok(editor) = self.active_editor() else {
                    return;
                };
                match editor.timeline.clip_speed_adjustment() {
                    Ok(adjustment) => {
                        self.dialog = Some(
                            Dialog::new(
                                "Clip speed (%)",
                                vec![Choice::new("Apply", Command::Path(PathAction::Speed))],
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
                if let Some(path) = path
                    && let Err(error) = show_media_folder(&path)
                {
                    self.report(error);
                }
            }
            _ => self.report("This timeline action needs a dedicated dialog."),
        }
    }

    pub(super) fn take_timeline_requests(&mut self) -> bool {
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        let requests = editor.timeline.take_requests();
        if requests.pause_playback {
            player_state::set_playing(&editor.session.player_state, false);
        }
        if let Some(request) = requests.audio_record
            && let Err(error) = editor
                .timeline
                .toggle_audio_recording_at(request.key, request.position)
        {
            self.status = error;
        }
        if self.dialog.is_some() {
            return false;
        }
        if let Some((point, touch)) = requests.context_menu {
            let menu = editor.timeline.prepare_context_menu_for_input(point, touch);
            let choices = menu
                .actions()
                .filter(|item| item.enabled && context_supported(item.action))
                .map(|item| Choice {
                    selected: item.checked.unwrap_or(false),
                    ..Choice::new(item.action.text(), Command::Timeline(item.action))
                })
                .collect::<Vec<_>>();
            if !choices.is_empty() {
                self.dialog = Some(Dialog::new("Timeline", choices));
            }
        } else if let Some(request) = requests.track_add {
            let choices = timeline::track_add_menu(request.key.kind)
                .iter()
                .filter_map(|entry| match entry {
                    TrackAddMenuEntry::Action(action) => Some(Choice::new(
                        action.label(request.key.kind),
                        Command::Add(*action),
                    )),
                    TrackAddMenuEntry::Separator => None,
                })
                .collect();
            self.pending_add = Some(request);
            self.dialog = Some(Dialog::new("Add to track", choices));
        }
        self.dialog.is_some()
    }

    fn begin_export(&mut self, destination: PathBuf) -> Result<(), String> {
        if self.export.is_some() {
            return Err("An export is already running".into());
        }
        let editor = self.active_editor()?;
        let project = editor.session.project.borrow().clone();
        let preferences = shrimply_editor_state::preferences::snapshot(&editor.session.preferences);
        let path = output::ensure_extension(destination, "mp4");
        let proxy = self.proxy.clone();
        self.export = Some(Job::spawn(
            move |cancelled, progress| {
                #[cfg(not(target_os = "macos"))]
                use shrimply_export_core::vulkan as backend;
                #[cfg(target_os = "macos")]
                use shrimply_export_metal as backend;
                let configuration = parse_configuration(
                    &project,
                    path.clone(),
                    &serde_json::json!({
                        "kind": "video", "container": "mp4"
                    }),
                    backend::settings_backend(),
                )?;
                #[cfg(target_os = "macos")]
                backend::export_configured(
                    project,
                    configuration,
                    preferences.temporal_decoder_pool_size as usize,
                    cancelled,
                    progress,
                )?;
                #[cfg(not(target_os = "macos"))]
                backend::export_project(
                    project,
                    backend::configure(
                        configuration,
                        backend::RenderResourceConfig {
                            maximum_temporal_decoders: preferences.temporal_decoder_pool_size
                                as usize,
                            gpu_host_memory_gib: preferences.gpu_host_memory_gib,
                        },
                    ),
                    cancelled,
                    progress,
                )?;
                Ok(path)
            },
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
        )?);
        self.dialog = Some(Dialog::new(
            EXPORT_PROGRESS_TITLE,
            vec![Choice::new("Cancel export", Command::CancelExport)],
        ));
        Ok(())
    }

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
                    Outcome::Complete(path) => Dialog::new("Export complete", Vec::new())
                        .message(path.display().to_string()),
                    Outcome::Cancelled => Dialog::new("Export cancelled", Vec::new()),
                    Outcome::Failed(error) => {
                        Dialog::new("Export failed", Vec::new()).message(error)
                    }
                };
                if self
                    .dialog
                    .as_ref()
                    .is_none_or(|dialog| dialog.title == EXPORT_PROGRESS_TITLE)
                {
                    self.dialog = Some(result);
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

fn action_is_track_menu(action: project_menu::Action) -> bool {
    action.edit().is_some()
}

fn context_supported(action: ContextMenuAction) -> bool {
    !matches!(
        action,
        ContextMenuAction::CopyFrame
            | ContextMenuAction::SaveFrame
            | ContextMenuAction::ExportAudio
            | ContextMenuAction::Transcribe
            | ContextMenuAction::RemoveSilences
            | ContextMenuAction::GenerateSpeech
            | ContextMenuAction::RecordVideo
            | ContextMenuAction::SelectRecordingSource(_)
    )
}

fn step(editor: &Editor, frames: i32) {
    player_state::set_playing(&editor.session.player_state, false);
    player_state::step_frames(&editor.session.player_state, frames);
}

fn required_path(input: Option<&str>) -> Result<PathBuf, String> {
    input
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(Path::new)
        .map(Path::to_path_buf)
        .ok_or("Enter a file path".into())
}

fn show_media_folder(path: &Path) -> Result<(), String> {
    let directory = path.parent().unwrap_or(path);
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(directory)
        .spawn()
        .map(drop)
        .map_err(|error| error.to_string())
}
