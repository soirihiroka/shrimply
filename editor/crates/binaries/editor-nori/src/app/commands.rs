use super::*;
use shrimply_export_core::{
    job::{Outcome, Update},
    output,
    video::settings::parse_configuration,
};
use shrimply_project_document::project;
use shrimply_project_types::{DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, PROJECT_PRESETS};
use shrimply_timeline_nori::{
    self as timeline, ContextMenuRequest, TimelineTool, TimelineTools, TrackAddMenuEntry,
    TrackAddOutcome,
};
use std::path::Path;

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
            Action::Minimize => self.window().set_minimized(true),
            Action::Maximize => self.window().set_maximized(!self.maximized()),
            Action::Close => self.close(event_loop),
            Action::NewProject => self.open_path(PathAction::New),
            Action::OpenProject => self.open_path(PathAction::Open),
            Action::Search => self.open_path(PathAction::Search),
            Action::Refresh => self.refresh_catalog(),
            Action::ImportBin => self.open_path(PathAction::ImportBin),
            Action::Export => self.open_path(PathAction::Export),
            Action::Dismiss => self.dismiss(event_loop),
            Action::Project(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.project(index)
                {
                    self.watch_child(launcher::launch_listed_project(entry)?);
                }
            }
            Action::Appearance => {
                let choices = Style::ALL
                    .into_iter()
                    .map(|style| Choice {
                        selected: style == self.style,
                        ..Choice::new(style.label(), Command::Appearance(style))
                    })
                    .collect();
                self.dialog = Some(Dialog::new("Appearance", choices));
            }
            Action::ProjectMenu | Action::AddTrack => {
                let filter = |action: project_menu::Action| {
                    if action == project_menu::Action::Import {
                        return false;
                    }
                    if action == project_menu::Action::RestartService {
                        return false;
                    }
                    if matches!(
                        action,
                        project_menu::Action::NewCommentTrack
                            | project_menu::Action::NewCaptionTrack
                            | project_menu::Action::NewVideoTrack
                            | project_menu::Action::NewAudioTrack
                    ) {
                        return action_is_track_menu(action);
                    }
                    action != project_menu::Action::Close || self.export.is_none()
                };
                let choices = project_menu::Action::ALL
                    .iter()
                    .copied()
                    .filter(|&candidate| {
                        if action == Action::AddTrack {
                            action_is_track_menu(candidate)
                        } else {
                            filter(candidate) && !action_is_track_menu(candidate)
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
                let command = choice.command.clone();
                let input = dialog.input.take();
                if let Err(error) = self.command(
                    command,
                    input.as_ref().map(|input| input.text.as_str()),
                    event_loop,
                ) {
                    if input.is_some() {
                        dialog.message = error;
                        dialog.input = input;
                        self.dialog = Some(dialog);
                    } else {
                        return Err(error);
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
        if matches!(self.screen, Screen::Loading(_)) {
            if self.exit_status == 0 {
                self.exit_status = launcher::EDITOR_OPEN_CANCELED_EXIT_CODE;
            }
            event_loop.exit();
        } else {
            self.dialog = None;
        }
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
            PathAction::Search => ("Search projects", "Search"),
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
            Project::Preferences => self.activate_checked(Action::Appearance, event_loop)?,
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
            Project::Close => self.close(event_loop),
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
            Command::Appearance(style) => self.style = style,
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
                let path = required_path(input)?;
                let name = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .ok_or("Enter a project filename")?;
                let destination = launcher::create_project(
                    launcher::ProjectLocation::Local(path.clone()),
                    name,
                    (DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS),
                    &[],
                )?;
                self.watch_child(launcher::launch_editor(&destination)?);
                self.refresh_catalog();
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
            PathAction::Search => {
                if let Screen::Launcher(launcher) = &mut self.screen {
                    launcher.set_search(input.unwrap_or_default());
                    self.launcher_list.reset();
                }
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
                self.report("The timeline clipboard has no clip to paste.");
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
                if let Some(path) = path {
                    let directory = path.parent().unwrap_or(&path);
                    let program = if cfg!(windows) {
                        "explorer.exe"
                    } else if cfg!(target_os = "macos") {
                        "open"
                    } else {
                        "xdg-open"
                    };
                    if let Err(error) = std::process::Command::new(program).arg(directory).spawn() {
                        self.report(error.to_string());
                    }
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
            "Exporting video",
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
                    .filter(|dialog| dialog.title == "Exporting video")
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
                self.dialog = Some(match outcome {
                    Outcome::Complete(path) => Dialog::new("Export complete", Vec::new())
                        .message(path.display().to_string()),
                    Outcome::Cancelled => Dialog::new("Export cancelled", Vec::new()),
                    Outcome::Failed(error) => {
                        Dialog::new("Export failed", Vec::new()).message(error)
                    }
                });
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
