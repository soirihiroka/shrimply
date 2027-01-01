use super::shortcuts::{Scope, register};
use super::{
    clipboard::{CopyText, Request},
    *,
};
use ebi_editor::Command as Code;
use nori::input::shortcut::{Handler::Sync, Pending};
use project_menu::Action as Project;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_export::job::{Outcome, Update};
use shrimply_inspector::InspectorTarget;
use shrimply_keyframe_graph::FrameGraphKey as Graph;
use shrimply_preview_render::playback::toolbar::STEP_REPEAT_TICK;
use shrimply_project_document::project::BinItem;
use shrimply_timeline::{
    self as timeline, ContextMenuAction as Clip, ContextMenuRequest, TrackAddMenuEntry,
    TrackAddOutcome,
};
use shrimply_timeline::{TimelineTool as Tool, scene::TimelineCommand as Timeline};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

register! { Editor {
    NEW_PROJECT NewProject: ["Primary+N"] => Sync(|app, el| app.activate(Action::NewProject, el));
    OPEN_PROJECT OpenProject: ["Primary+O"] => Sync(|app, el| app.activate(Action::OpenProject, el));
    SAVE_AS SaveAs: ["Primary+Shift+S"] => Sync(|app, el| app.project_action(Project::SaveAs, el));
    IMPORT Import: ["Primary+I"] => Sync(|app, _| app.open_path(PathAction::ImportBin));
    RENAME_PROJECT ("rename-project", "Rename project"): [] once => Sync(|app, el| app.activate(Action::Rename, el));
    FOCUS_INSPECTOR ("focus-inspector", "Focus inspector"): [] once => Sync(|app, el| app.focus_pane(Pane::Inspector, el));
    FOCUS_TRANSFORM ("preview-focus-transform", "Focus transform controls"): ["Primary+T"] once => Sync(|app, el| app.focus_transform(el));
    QUICK_ADD_MODIFIER ("inspector-add-modifier", "Quick search effects and presets"): ["Primary+Shift+P"] once => Sync(|app, _| app.open_quick_modifier_search());
    FOCUS_TIMELINE ("focus-timeline", "Focus timeline"): [] once => Sync(|app, el| app.focus_pane(Pane::Timeline, el));
    FOCUS_PREVIEW ("focus-preview", "Focus preview"): [] once => Sync(|app, el| app.focus_pane(Pane::Preview, el));
    PROJECT_SETTINGS ("project-settings", "Project Settings"): [] once => Sync(|app, el| app.activate(Action::ProjectSettings, el));
    SHOW_SCOPES ("show-scopes", "Toggle Video Scopes"): [] once => Sync(|app, el| app.activate(Action::Scopes, el));
    PERFORMANCE ("show-performance", "Performance Inspector"): [] once => Sync(|app, el| app.activate(Action::Performance, el));
    ABOUT About: [] once => Sync(|app, el| app.project_action(Project::About, el));
    NEW_VIDEO_TRACK NewVideoTrack: [] once => Sync(|app, el| app.project_action(Project::NewVideoTrack, el));
    NEW_AUDIO_TRACK NewAudioTrack: [] once => Sync(|app, el| app.project_action(Project::NewAudioTrack, el));
    NEW_CAPTION_TRACK NewCaptionTrack: [] once => Sync(|app, el| app.project_action(Project::NewCaptionTrack, el));
    NEW_COMMENT_TRACK NewCommentTrack: [] once => Sync(|app, el| app.project_action(Project::NewCommentTrack, el));
    EXPORT ("export", "Export media"): ["Primary+E"] => Sync(|app, el| app.activate(Action::Export, el));
    UNDO Undo: ["Primary+Z"] => Sync(|app, el| app.history_shortcut(false, el));
    REDO Redo: { Apple: ["Primary+Shift+Z"], Standard: ["Primary+Shift+Z", "Primary+Y"] } => Sync(|app, el| app.history_shortcut(true, el));
    SETTINGS Settings: ["Primary+,"] => Sync(|app, el| app.activate(Action::Settings, el));
    SHORTCUTS Shortcuts: { Apple: ["Primary+Alt+/"], Standard: ["Primary+?"] } => Sync(|app, el| app.project_action(Project::Shortcuts, el));
    INSPECTOR ("toggle-inspector", "Toggle Inspector"): ["Primary+1"] => Sync(|app, el| app.activate(Action::Inspector, el));
    TIMELINE ("toggle-timeline", "Toggle Timeline"): ["Primary+2"] => Sync(|app, el| app.activate(Action::Timeline, el));
    RESET_TRACK_HEIGHT ("timeline-reset-track-height", "Reset track height"): { Apple: ["Primary+0", "Secondary+0"], Standard: ["Primary+0"] } once => Sync(|app, _| app.timeline_command(Timeline::ResetTrackHeight));
    FULLSCREEN ("fullscreen-preview", "Fullscreen Preview"): { Apple: ["Primary+Secondary+F"], Standard: ["F11"] } => Sync(|app, el| app.activate(Action::Fullscreen, el));
    CLOSE ("close", "Close Window"): ["Primary+W"] once => Sync(|app, el| {
        if let Screen::Editor(editor) = &app.screen
            && (editor.timeline.in_roll() || editor.session.project.borrow().active_sequence().is_some())
        {
            app.activate(Action::SequenceBack, el);
        } else {
            app.activate(Action::Window(window::Command::Close), el);
        }
    });
    QUIT ("quit", "Quit Shrimply"): ["Primary+Q"] => Sync(|app, el| app.activate(Action::Window(window::Command::Close), el));
}}

#[cfg(not(target_arch = "wasm32"))]
impl Choice {
    fn media_sync(sync: &Arc<MediaFileSync>, action: MediaSyncAction) -> Self {
        let label = shrimply_i18n::text(action.label());
        if matches!(action, MediaSyncAction::Show) {
            let binding = sync.binding.as_ref().expect("synced file location");
            return Self::new(label, Command::ShowFolder(binding.path.clone()))
                .selector("show-folder");
        }
        let choice = Self::new(label, Command::MediaFileSync(sync.clone(), action));
        match action {
            MediaSyncAction::Enable => choice.selector("sync"),
            MediaSyncAction::Download => choice.selector("download"),
            MediaSyncAction::Stop => choice.selector("unsync"),
            _ => choice,
        }
    }

    pub(super) fn clip_actions(sync: &Arc<MediaFileSync>) -> (&Path, [Self; 2]) {
        let (path, actions) = sync.clip_actions();
        (path, actions.map(|action| Self::media_sync(sync, action)))
    }
}

impl About {
    fn dialog(self) -> Dialog {
        use shrimply_nori_components::about;
        let link =
            |(label, url)| Choice::new(shrimply_i18n::text(label), Command::About(Self::Link(url)));
        let back = || Choice::new(shrimply_i18n::text("Back"), Command::About(Self::Overview));
        let (title, choices) = match self {
            Self::Overview => (
                "About Shrimply",
                vec![
                    Choice::new(launcher::about_version(), Command::About(Self::Version)),
                    Choice::new(
                        shrimply_i18n::text("Details"),
                        Command::About(Self::Details),
                    ),
                    link(about::REPORT_ISSUE),
                    Choice::new(
                        shrimply_i18n::text("Credits"),
                        Command::About(Self::Credits),
                    ),
                    Choice::new(shrimply_i18n::text("Legal"), Command::About(Self::Legal)),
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
        let mut dialog = Dialog::new(shrimply_i18n::text(title), choices);
        dialog.about = Some(self);
        // The dialog description is also exposed by the AccessKit root.
        dialog.message = match self {
            Self::Overview => about::DEVELOPER.to_owned(),
            Self::Credits => about::CREDIT_SECTIONS
                .iter()
                .map(|(title, entries)| {
                    format!(
                        "{}\n{}",
                        shrimply_i18n::text(title),
                        entries
                            .iter()
                            .map(|entry| shrimply_i18n::text(entry))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
            Self::Details => shrimply_i18n::text(about::DESCRIPTION).into_owned(),
            Self::Legal => "GNU General Public License version 3".into(),
            _ => unreachable!("About navigation target"),
        };
        dialog
    }
}

impl Dialog {
    pub(crate) fn is_export_progress(&self) -> bool {
        !self.export_rows.is_empty()
    }

    pub(super) fn export_progress() -> Self {
        let mut dialog = Self::single(
            shrimply_i18n::text("Exporting"),
            shrimply_i18n::text("Cancel export"),
            Command::CancelExport,
        );
        dialog.set_export_rows(vec![shrimply_export::media::ProgressRow {
            label: shrimply_i18n::text("Preparing").into_owned(),
            ..Default::default()
        }]);
        dialog
    }

    pub(super) fn set_export_rows(&mut self, rows: Vec<shrimply_export::media::ProgressRow>) {
        self.message = rows
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        self.export_rows = rows;
    }
}

impl App {
    pub(super) fn activate(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        let result = self.activate_checked(action, event_loop);
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let result = result.and_then(|()| {
            if self.ui.presenter.is_none() && self.ui.is_picker() {
                self.open_picker_window(event_loop)?;
            }
            Ok(())
        });
        self.report_err(result);
    }

    pub(super) fn media_file_choices(&mut self, index: usize) -> Result<Vec<Choice>, String> {
        let editor = self.active_editor()?;
        let file = editor
            .document
            .media_bin()
            .and_then(|(_, files)| files.get(index))
            .ok_or("The media item no longer exists")?;
        if let Some(id) = file.target_id {
            return Ok(vec![
                Choice::new(
                    shrimply_i18n::text("Open Sequence"),
                    Command::OpenSequence(id),
                ),
                Choice::new(
                    shrimply_i18n::text("Delete Sequence…"),
                    Command::RemoveBin(BinItem::Sequence(id), None),
                ),
            ]);
        }
        let path = &file.path;
        #[cfg(not(target_arch = "wasm32"))]
        let choices = MediaFileSync::for_file(&editor.session.project.borrow(), path)?.map_or_else(
            Vec::new,
            |sync| {
                sync.actions()
                    .iter()
                    .map(|&action| Choice::media_sync(&sync, action))
                    .collect()
            },
        );
        #[cfg(target_arch = "wasm32")]
        let choices = if let Some(asset) = editor.session.project.borrow().asset_files.get(path) {
            Choice::download(&editor.media.sources, asset.path())
                .into_iter()
                .chain([Choice::new(
                    shrimply_i18n::text("Relink…"),
                    Command::Relink(path.clone()),
                )])
                .collect()
        } else {
            Vec::new()
        };
        let mut choices: Vec<Choice> = choices;
        choices.push(Choice::new(
            shrimply_i18n::text("Properties…"),
            Command::FileProperties(path.as_str().into()),
        ));
        #[cfg(not(target_arch = "wasm32"))]
        if editor
            .session
            .project
            .borrow()
            .asset_files
            .get(path)
            .is_some_and(|asset| !asset.is_available())
        {
            choices.push(Choice::new(
                Project::MissingMedia.label(),
                Command::Project(Project::MissingMedia),
            ));
        }
        choices.push(Choice::new(
            shrimply_i18n::text("Remove from Media Bin…"),
            Command::RemoveBin(BinItem::File(path.as_str().into()), None),
        ));
        Ok(choices)
    }

    fn activate_checked(
        &mut self,
        action: Action,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        match action {
            Action::DismissToast => self.ui.toasts.dismiss(),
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
                let locations = std::iter::once(shrimply_i18n::text("Local").into_owned())
                    .chain(app_settings::snapshot(&self.app_settings).project_server_urls)
                    .collect();
                #[cfg(target_arch = "wasm32")]
                let locations = std::iter::once(shrimply_i18n::text("This browser").into_owned())
                    .chain(
                        browser::can_pick_save()
                            .then(|| shrimply_i18n::text("Local file").into_owned()),
                    )
                    .collect();
                self.ui.push_modal(Dialog::create_project(locations));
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
            | Action::MediaSearch
            | Action::PaintSize
            | Action::Seek(_)
            | Action::Code(_)
            | Action::Graph(_)
            | Action::CurvePoint(_)
            | Action::EqPlot(_)
            | Action::EqBand(..) => self.ui.controls.focus(Some(action)),
            Action::ColorGrading(index, inner) => {
                self.activate_color_grading(index, inner)?;
            }
            Action::Picker(action) => {
                if let Some(dialog) = &mut self.ui.dialog
                    && !matches!(action, PickerAction::Adjust(_))
                {
                    dialog.update_color(|p| p.activate(action));
                }
            }
            #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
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
            #[cfg(not(target_arch = "wasm32"))]
            Action::RecordNotes => {
                self.active_editor()?.timeline.record_notes()?;
                self.pane_focus = Some(Pane::Timeline);
            }
            Action::SequenceBack => {
                let timeline = &mut self.active_editor()?.timeline;
                if !timeline.leave_roll() {
                    timeline.navigate_sequence(None)?;
                }
                self.pane_focus = Some(Pane::Timeline);
            }
            Action::MediaFile(index) => {
                let shift = self.ui.modifiers.shift;
                let additive = self.ui.modifiers.ctrl || self.ui.modifiers.meta;
                let editor = self.active_editor()?;
                editor.select_file(index, shift, additive);
                editor.layers.inspector.invalidate();
            }
            Action::Export => self.open_export(None)?,
            Action::Dismiss => self.dismiss(event_loop),
            Action::SettingsBack => {
                if let Some(dialog) = &mut self.ui.dialog {
                    dialog.navigation = nori_ui::NavigationPage::Sidebar;
                    self.ui.controls.focus(None);
                }
            }
            Action::SettingsSearchResult(index) => self.select_settings_search_result(index),
            Action::DropdownOption(index) => {
                if let Some(command) = self.choose_dropdown(index) {
                    if let Some(dialog) = &self.ui.dialog
                        && dialog.properties().is_none()
                    {
                        self.settings.offset = dialog.scroll.offset;
                    }
                    self.command(command, None, event_loop)?;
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
                        .map(|(index, source)| {
                            Choice::new(source.name, Command::SelectSource(index))
                                .selected(launcher.model.source() == source.url)
                        })
                        .collect();
                    self.ui.dialog =
                        Some(Dialog::new(shrimply_i18n::text("Project Sources"), choices));
                }
            }
            Action::Project(index) | Action::ProjectOptions(index) => {
                if let Screen::Launcher(launcher) = &self.screen
                    && let Some(entry) = launcher.model.project(index)
                {
                    // Catalog refreshes can reorder rows while the menu is open.
                    let entry = Rc::new(entry.clone());
                    let edit = Command::EditProject(entry.clone());
                    if action == Action::Project(index) {
                        return self.command(edit, None, event_loop);
                    }
                    let mut state = nori_ui::DropdownState::default();
                    let mut items = vec![
                        Choice::new(shrimply_i18n::text("Edit"), edit).selector("edit"),
                        Choice::new(
                            shrimply_i18n::text("Properties…"),
                            Command::ProjectProperties(entry.clone()),
                        )
                        .selector("properties"),
                    ];
                    state.section_before(items.len());
                    items.push(
                        Choice::new(
                            shrimply_i18n::text("Delete Project…"),
                            Command::DeleteProject(entry),
                        )
                        .selector("delete"),
                    );
                    self.command_menu(MenuAnchor::Control(action), items, state);
                }
            }
            Action::Settings => self.show_settings(settings::Page::Category(
                app_settings::SettingPage::Appearance,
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
                        let model = shrimply_inspector::control::action(control);
                        Choice::new(
                            shrimply_i18n::text(model.label),
                            Command::BinAction(control.action.expect("media bin action")),
                        )
                        .enabled(model.enabled)
                    })
                    .chain([Choice::new(
                        shrimply_i18n::text("New Sequence…"),
                        Command::NewSequence,
                    )])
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
                self.ui.dialog = Some(
                    Dialog::error(shrimply_i18n::text("Save failed"), Vec::new()).message(error),
                );
            }
            Action::Rename => {
                self.exit_fullscreen(event_loop);
                let editor = self.active_editor()?;
                let mut field = TextField::new(editor.session.project.borrow().name.clone());
                field.select_all();
                editor.rename = Some(field);
            }
            Action::Performance => {
                let editor = self.active_editor()?;
                if editor.session.toggle_performance_inspector() {
                    app_settings::update_editor_layout(&editor.session.app_settings, |layout| {
                        layout.inspector_visible = true
                    })?;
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
            Action::Scope(mode) => {
                let editor = self.active_editor()?;
                editor.scope.select(mode);
                if editor.scope.is_console() {
                    editor.console.refresh();
                } else {
                    editor.console_scroll.detach();
                }
            }
            Action::CopyConsole => {
                let log = &self.active_editor()?.console;
                let contents = log
                    .entries
                    .iter()
                    .map(|(_, message)| message.as_ref())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.submit_clipboard(Request::Write(CopyText::Selection(contents)));
            }
            Action::ClearConsole => self.active_editor()?.console.clear(),
            Action::ScopeMenu => {
                let editor = self.active_editor()?;
                let (context, active) = editor.scope.menu();
                let choices = editor
                    .scope_tabs
                    .overflow
                    .iter()
                    .filter_map(|&mode| {
                        Some(
                            Choice::new(mode.menu_label(context)?, Command::Scope(mode))
                                .selected(mode == active),
                        )
                    })
                    .collect();
                self.present_dropdown(action, choices);
            }
            Action::PickElement => {
                self.activate_checked(Action::Scope(ScopeMode::Selection), event_loop)?;
                let tree = &mut self.active_editor()?.scope.tree;
                tree.picking = !tree.picking;
            }
            Action::SelectElement(index, part) => {
                self.active_editor()?.scope.tree.select_part(index, part)
            }
            Action::FoldElement(index) => self.active_editor()?.scope.tree.toggle(index),
            Action::ToggleControlTree(index) => {
                let tab = self.inspector_tab;
                let editor = self.active_editor()?;
                let Some(tree) = editor
                    .inspector_control(tab, index)
                    .and_then(|control| control.tree.as_ref())
                    .filter(|tree| tree.has_children)
                else {
                    return Ok(());
                };
                let key = tree.key.clone();
                let default = tree.default_expanded;
                let target = &editor.document.target;
                let expanded = editor
                    .inspector_state
                    .list
                    .expanded_or(target, &key, default);
                editor
                    .inspector_state
                    .list
                    .set_expanded(target, &key, !expanded);
                editor.layers.inspector.invalidate();
            }
            Action::Scopes => {
                let editor = self.active_editor()?;
                editor.scopes_visible = !editor.scopes_visible;
                if !editor.scopes_visible {
                    editor.scope.suspend();
                }
            }
            Action::TextToolbar(action) => self.activate_floating_text_toolbar(action),
            Action::Toast | Action::PreviewText => {}
            Action::TextSelection => {
                let editor = self.active_editor()?;
                app_settings::set_preview_ocr_enabled(
                    &editor.session.app_settings,
                    editor.render_prefs.with(|prefs| !prefs.preview_ocr_enabled),
                );
            }
            Action::Paint(PaintAction::Size) => self.open_dropdown(
                MenuAnchor::Control(action),
                Vec::new(),
                None,
                Default::default(),
            ),
            Action::Paint(tool) => {
                self.active_editor()?.paint_action(tool, None)?;
                self.pane_focus = Some(Pane::Preview);
            }
            Action::InspectInfo => {
                let editor = self.active_editor()?;
                use shrimply_inspector::InspectorTarget;
                let target = match &editor.document.target {
                    InspectorTarget::Transition { item, .. } => InspectorTarget::Item(item.clone()),
                    target => target.clone(),
                };
                self.ui.dialog = Some(Dialog::inspector_properties(editor, target));
            }
            Action::Fullscreen => {
                let editor = self.active_editor()?;
                editor.fullscreen = !editor.fullscreen;
                editor.reveal_controls();
                #[cfg(not(target_os = "android"))]
                let fullscreen = editor
                    .fullscreen
                    .then_some(winit::window::Fullscreen::Borderless(None));
                if editor.fullscreen {
                    self.pane_focus = Some(Pane::Preview);
                }
                #[cfg(not(target_os = "android"))]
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
            Action::Choice(index) => self.activate_choice(index, event_loop)?,
            Action::InspectNode(index) => {
                let editor = self.active_editor()?;
                let state = &mut editor.inspector_state;
                if let Some(row) = state.tree.get(index)
                    && row.toggle(&mut state.list, &editor.document.target)
                {
                    state.tree.clear();
                    state.tree_hovered = None;
                    editor.layers.inspector.invalidate();
                }
            }
            Action::SelectInspectNode(index) => {
                let editor = self.active_editor()?;
                let state = &mut editor.inspector_state;
                if let Some(row) = state.tree.get(index) {
                    let key = row.key().to_owned();
                    let start = row.node.range.map(|[start, _]| start);
                    if state.tree_selected.as_deref() != Some(key.as_str()) {
                        state.tree_selected = Some(key);
                        editor.layers.inspector.invalidate();
                    }
                    if let (Some(start), Some(inspection)) = (start, &editor.inspection) {
                        let time = inspection
                            .range
                            .map_or(start, |[lo, hi]| start.clamp(lo, hi));
                        playback_state::seek_step(&inspection.state, time);
                    }
                }
            }
            Action::ExpandExpression(index) => {
                let mut dialog = Dialog::new(shrimply_i18n::text("Expression"), Vec::new());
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
            Action::EbiPreview(_) | Action::Category(_) => {
                let editor = self.active_editor()?;
                if let Action::Category(tab) = action {
                    let doc = &editor.document;
                    let Some(category) = doc.categories.get(tab) else {
                        return Ok(());
                    };
                    editor
                        .inspector_state
                        .list
                        .set_active_category(&doc.target, category.key);
                    self.inspector_tab = tab;
                } else if let Action::EbiPreview(preview) = action {
                    if preview && let Some(draft) = editor.code.current_mut() {
                        draft.save_for_preview(&editor.inspector)?;
                    }
                    editor.code.preview = preview;
                }
                self.inspector_scroll.reset();
                self.ui.cancel_controls();
                self.ui.controls.focus(Some(action));
            }
            Action::ExpandSection(i) | Action::Section(i, _) => {
                let tab = self.inspector_tab;
                let editor = self.active_editor()?;
                let doc = &editor.document;
                let Some(shrimply_inspector::InspectorListItem::Item(item)) = doc
                    .categories
                    .get(tab)
                    .and_then(|category| category.items.get(i))
                else {
                    return Err("The inspector section is no longer available".into());
                };
                if let Action::Section(_, command) = action {
                    let message = item.apply_header(&editor.inspector, &doc.target, command)?;
                    if command == shrimply_inspector::HeaderCommand::ButtonToggle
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
                        self.ui.toasts.push(message);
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
                use shrimply_inspector::control::TimelineToggle::*;
                let graphs = &mut editor.inspector_state.graphs;
                match toggle {
                    Expression => graphs.expressions.transition(index),
                    Keyframes => graphs.rows.transition(index),
                    Automatic => {}
                }
            }
            Action::GraphCommand(i, command) => {
                self.graph_input(i, |core| core.command(command));
            }
            Action::ProjectSettings => {
                self.ui.dialog = Some(Dialog::inspector_properties(
                    self.active_editor()?,
                    InspectorTarget::Project,
                ));
            }
            Action::Play(player) | Action::Previous(player) | Action::Next(player) => {
                let Some(transport) = self.transport(player) else {
                    return Ok(());
                };
                let range = transport.range;
                let state = transport.state;
                if action == Action::Play(player) {
                    playback_state::toggle_playing(state, range);
                } else {
                    // An OS repeat can arrive after a click or focus change canceled the hold.
                    if matches!(self.ui.dispatching_key, Some((_, true))) {
                        return Ok(());
                    }
                    playback_state::step_frames(
                        state,
                        if action == Action::Next(player) {
                            1
                        } else {
                            -1
                        },
                        range,
                    );
                    let key = match self.ui.gesture {
                        Gesture::StepRepeat(_, _, key) => key,
                        Gesture::None => self.ui.dispatching_key.map(|(key, _)| key),
                        _ => return Ok(()),
                    };
                    if key.is_some() || self.ui.controls.captured() == Some(action) {
                        self.ui.gesture =
                            Gesture::StepRepeat(action, Instant::now() + STEP_REPEAT_TICK, key);
                    }
                }
            }
            Action::Inspector | Action::Timeline => {
                let editor = self.active_editor()?;
                let layout =
                    app_settings::update_editor_layout(&editor.session.app_settings, |layout| {
                        if action == Action::Inspector {
                            layout.inspector_visible = !layout.inspector_visible;
                        } else {
                            layout.timeline_visible = !layout.timeline_visible;
                        }
                    })?;
                if action == Action::Inspector && !layout.inspector_visible {
                    editor.session.dismiss_performance_inspector();
                }
                if matches!(self.pane_focus, Some(Pane::Timeline) if !layout.timeline_visible)
                    || matches!(self.pane_focus, Some(Pane::Inspector) if !layout.inspector_visible)
                {
                    self.pane_focus = Some(Pane::Preview);
                    self.ui.controls.focus(None);
                }
            }
        }
        Ok(())
    }

    fn activate_choice(
        &mut self,
        index: usize,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.ui.dialog.as_ref().is_some_and(Dialog::has_location) {
            return self.location_action(index);
        }
        let action = Action::Choice(index);
        if self.begin_number_edit(action, false) {
            return Ok(());
        }
        let dialog = self.ui.dialog.as_ref().ok_or("No active dialog")?;
        let choice = dialog
            .choices
            .get(index)
            .ok_or("Dialog choice is no longer available")?;
        if !choice.enabled {
            return Ok(());
        }
        let command = choice.action.clone();
        let has_panel = dialog.panel.is_some();
        let has_export = dialog.export_page.is_some();
        let is_properties = dialog.properties().is_some();
        let category = dialog.panel.as_ref().map(|p| p.category);
        let scroll_offset = dialog.scroll.offset;
        let picker_blocked = dialog
            .picker
            .as_ref()
            .is_some_and(|session| !session.valid || session.sampling());
        match command {
            Command::CreateProject => self.submit_creation(),
            #[cfg(target_arch = "wasm32")]
            Command::Relink(path) if category == Some(settings::Page::MissingMedia) => {
                self.open_path(PathAction::Relink(path));
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::RecoverMedia(action) => self.recover_media(action, event_loop),
            Command::Caption(edit) => self.edit_caption(edit),
            Command::ChooseExport if has_export => self.choose_export(),
            Command::ExportSet(key, value) if has_export => {
                self.export_set(&key, &value);
                Ok(())
            }
            Command::SettingsApply(app_settings::remote::SettingsCommand::Shortcut(
                app_settings::remote::ShortcutCommand::Presets,
            )) => {
                self.shortcut_presets(action);
                Ok(())
            }
            Command::Settings(page) if has_panel => {
                self.show_settings(page);
                Ok(())
            }
            Command::SettingsForm(model)
                if matches!(category, Some(settings::Page::Shortcuts(_))) =>
            {
                let next = settings::shortcut_prompt(category.unwrap(), &model);
                self.settings.offset = scroll_offset;
                self.ui.push_modal(next);
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::History(revision) => self.history_command(event_loop, revision),
            Command::ProjectSetting(op) => self.project_setting(op),
            Command::About(About::Version) => {
                self.submit_clipboard(Request::Write(CopyText::Version));
                Ok(())
            }
            Command::About(About::Link(url)) => open_external(url),
            Command::About(page) => {
                let mut current = self.ui.dialog.take().unwrap();
                let mut next = if page == About::Overview {
                    *current.previous_page.take().expect("About overview")
                } else {
                    page.dialog()
                };
                next.opened_at = current.opened_at;
                next.slide = std::mem::take(&mut current.slide);
                current.previous_page = None;
                next.previous_page = Some(Box::new(current));
                self.ui.dialog = Some(next);
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::ShowFolder(path) => {
                self.show_media_folder(&path);
                Ok(())
            }
            Command::PropertyValue(property, Some(value)) if is_properties => {
                property.set_value(&self.active_editor()?.inspector, &value)
            }
            Command::Submenu(items) => {
                self.command_menu(MenuAnchor::Control(action), items, Default::default());
                Ok(())
            }
            Command::Options(items) => {
                self.present_dropdown(action, items);
                Ok(())
            }
            Command::PropertyOptions(property) => {
                self.present_dropdown(action, property.choices());
                Ok(())
            }
            command => {
                if picker_blocked {
                    return Ok(());
                }
                if has_panel && !is_properties {
                    self.settings.offset = scroll_offset;
                }
                let mut dialog = self.ui.dialog.take().unwrap();
                let picked = dialog.picker.as_ref().and_then(|session| {
                    let reset = session.reset
                        && dialog
                            .input
                            .as_ref()
                            .expect("picker entry")
                            .text()
                            .trim()
                            .is_empty();
                    (!reset).then(|| session.picker.color())
                });
                let normalized =
                    picked.map(|color| shrimply_nori_components::color::color_hex(color, true));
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
                            crate::app::screen_color::remember_color(color);
                        }
                    })
                {
                    if dialog.shortcut_recording().is_some() {
                        dialog.choices[0].enabled = false;
                    } else if dialog.input.is_none() {
                        return Err(error);
                    }
                    dialog.message = error;
                    self.ui.dialog = Some(dialog);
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
                Ok(())
            }
        }
    }

    pub(super) fn active_editor(&mut self) -> Result<&mut Editor, String> {
        match &mut self.screen {
            Screen::Editor(editor) => Ok(editor),
            _ => Err("Open a project first".into()),
        }
    }

    pub(super) fn dismiss(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(request) = self.pending_trust.take() {
            self.ui.dialog = None;
            let _ = request
                .response
                .send(Err("Trust approval was canceled".into()));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.pending_file_op {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if self.export.is_some()
            && self
                .ui
                .dialog
                .as_ref()
                .is_some_and(Dialog::is_export_progress)
        {
            self.cancel_export();
            return;
        }
        if self.close_dropdown() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(location) = self.ui.dialog.as_ref().and_then(|d| d.location.as_ref()) {
            let cancel = location.picker.cancel.clone();
            let res = self.apply_settings_command(cancel, None);
            self.report_err(res);
            return;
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
        if self.exit_status != 0 || matches!(self.screen, Screen::Loading(_)) {
            if self.exit_status == 0 {
                self.exit_status = launcher::EDITOR_OPEN_CANCELED_EXIT_CODE;
            }
            event_loop.exit();
            return;
        }
        let closing = self.ui.dialog.take();
        self.animate_closed_dialog(closing);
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
        self.ui.exiting_dialog = closing.filter(|dialog| dialog.opened_at.is_some());
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn open_path(&mut self, action: PathAction) {
        if let PathAction::ShortcutFile(file) = action {
            self.choose_file(
                action,
                nori_sys::FileDialog::new()
                    .set_title(file.label())
                    .add_filter("TOML", &["toml"]),
                match file {
                    shortcuts::FileAction::Import => nori_sys::Selection::Open,
                    shortcuts::FileAction::Export => nori_sys::Selection::Save,
                },
                matches!(file, shortcuts::FileAction::Export)
                    .then(|| Path::new(shortcuts::FileAction::NAME)),
            );
            return;
        }
        let suggested = match action {
            PathAction::New(ref request) => {
                PathBuf::from(launcher::default_project_filename(&request.name))
            }
            PathAction::SaveAs(ext) => crate::app::session::suggested_save_as_path(ext),
            _ => PathBuf::new(),
        };
        let title = match action {
            PathAction::New(_) => "Create Project",
            PathAction::Open => "Open project file",
            PathAction::SaveAs(_) => "Save As",
            PathAction::ImportBin | PathAction::ImportTrack => "Import media file",
            _ => unreachable!("opens through its own dialog"),
        };
        let title = shrimply_i18n::text(title);
        if matches!(action, PathAction::New(_) | PathAction::SaveAs(_)) {
            return self.choose_project_destination(action, &title, &suggested);
        }
        let mut dialog = nori_sys::FileDialog::new().set_title(title);
        if matches!(action, PathAction::Open) {
            dialog = dialog
                .add_filter(
                    shrimply_i18n::text("Projects and timelines"),
                    &crate::app::session::project_extensions(),
                )
                .add_filter(shrimply_i18n::text("All files"), &["*"]);
        }
        self.choose_file(action, dialog, nori_sys::Selection::Open, None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn choose_project_destination(
        &mut self,
        action: PathAction,
        title: &str,
        path: &Path,
    ) {
        use shrimply_project_document::project::DATABASE_EXTENSION;
        let (extension, mode) = match action {
            PathAction::SaveAs(ext) => (ext, nori_sys::Selection::Save),
            #[cfg(target_os = "android")]
            PathAction::New(_) | PathAction::ImportProject(_) => {
                (DATABASE_EXTENSION, nori_sys::Selection::LocalProject)
            }
            _ => (DATABASE_EXTENSION, nori_sys::Selection::Save),
        };
        let dialog = nori_sys::FileDialog::new()
            .set_title(title)
            .add_filter("Shrimply", &[extension]);
        self.choose_file(action, dialog, mode, Some(path));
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
        self.report_err(result);
        self.window().request_redraw();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn complete_picker(
        &mut self,
        action: PathAction,
        path: Option<PathBuf>,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        if let PathAction::Settings(picker) = action {
            let command = if path.is_some() {
                picker.complete
            } else {
                picker.cancel
            };
            return self.apply_settings_command(command, path.as_deref());
        }
        let Some(path) = path else {
            if let PathAction::ImportProject(None) = action
                && let Screen::Loading(loading) = &mut self.screen
            {
                let event = loading.loader.choose_destination(None);
                self.load_event(event, event_loop);
            }
            return Ok(());
        };
        // A native overwrite prompt covers only the exact path it returned.
        let destination = match action {
            PathAction::SaveAs("shrimp") => {
                shrimply_export::output::ensure_extension(path.clone(), "shrimp")
            }
            PathAction::New(_) | PathAction::ImportProject(_) | PathAction::SaveAs(_) => {
                let path = shrimply_export::output::ensure_extension(
                    path,
                    shrimply_project_document::project::DATABASE_EXTENSION,
                );
                return self.path_action(action, path, event_loop);
            }
            PathAction::ShortcutFile(shortcuts::FileAction::Export) => {
                shrimply_export::output::ensure_extension(path.clone(), "toml")
            }
            PathAction::SaveFrame(_) => {
                shrimply_export::output::ensure_extension(path.clone(), "png")
            }
            PathAction::Export(extension) => {
                shrimply_export::output::ensure_extension(path.clone(), extension)
            }
            _ => return self.path_action(action, path, event_loop),
        };
        if destination != path && destination.try_exists().map_err(|e| e.to_string())? {
            let message = destination.display().to_string();
            self.ui.push_modal(
                Dialog::single(
                    shrimply_i18n::text("Replace existing file?"),
                    shrimply_i18n::text("Replace"),
                    Command::ReplaceFile(action, destination),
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
        let res = self.project_action_checked(action, event_loop);
        self.report_err(res);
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
                    .push_modal(settings::shortcuts_dialog(&self.app_settings, "all"));
                return Ok(());
            }
            Project::About => {
                self.ui.push_modal(About::Overview.dialog());
                return Ok(());
            }
            _ => {}
        }
        let editor = self.active_editor()?;
        if let Some(redo) = action.history() {
            editor.timeline.change_history(redo);
            return Ok(());
        }
        let Some(action) = editor.session.activate_project_menu(action)? else {
            return Ok(());
        };
        match action {
            #[cfg(target_os = "android")]
            Project::NewProject | Project::OpenProject => {
                let target = if action == Project::NewProject {
                    "new"
                } else {
                    "open"
                };
                self.return_to_launcher(target.to_string(), event_loop)?;
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Project::NewProject | Project::OpenProject => launcher::launch_project_dialog(action)?,
            #[cfg(target_arch = "wasm32")]
            Project::NewProject => self.activate_checked(Action::NewProject, event_loop)?,
            #[cfg(target_arch = "wasm32")]
            Project::OpenProject => self.open_path(PathAction::Open),
            Project::MissingMedia => self.show_missing_media(true),
            Project::Save => self.run_pending(Self::save_project)?,
            #[cfg(target_arch = "wasm32")]
            Project::SaveAs => self.open_path(PathAction::SaveAs("shrimp")),
            #[cfg(not(target_arch = "wasm32"))]
            Project::SaveAs => {
                use shrimply_project_document::project::DATABASE_EXTENSION;
                // Several native pickers only return the filename, not the selected filter.
                self.ui.push_modal(
                    Dialog::new(
                        shrimply_i18n::text("Save As"),
                        vec![
                            Choice::new(
                                shrimply_i18n::text("Project (.shrimplydb)"),
                                Command::SaveAs(DATABASE_EXTENSION),
                            )
                            .primary(),
                            Choice::new(
                                shrimply_i18n::text("Snapshot (.shrimp)"),
                                Command::SaveAs("shrimp"),
                            ),
                        ],
                    )
                    .cancel(),
                );
            }
            Project::Settings => self.activate_checked(Action::Settings, event_loop)?,
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Project::RestartService => {
                let path = shrimply_project_document::project::active_project_path();
                let proxy = self.proxy.clone();
                shrimply_rpc::spawn_blocking(move || {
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

    pub(super) fn command(
        &mut self,
        command: Command,
        input: Option<&str>,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        if let Command::SetProjectOption(field, index) = command {
            return self.set_project_option(field, index);
        }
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
                Command::Repair => loader.confirm_frame_grid_repair(),
                Command::ImportWarnings => loader.acknowledge_warnings(),
                _ => return Err("Wait for the project to load".into()),
            };
            self.load_event(event, event_loop);
            return Ok(());
        }
        match command {
            Command::TextToolbar(target, action) => self.activate_text_toolbar(target, action),
            Command::CodeMenu(id, stamp, shortcut) => {
                // Menu navigation owns focus until dismissal. Restore the
                // original code field before running its normal key binding.
                if self
                    .code_field(id)
                    .and_then(|field| field.editor.input_stamp())
                    == Some(stamp)
                {
                    self.ui.controls.focus(Some(Action::Code(id)));
                    if self.code_focused() {
                        self.dispatch_command(shortcut, false, event_loop);
                    }
                }
            }
            Command::Preview(action) => {
                if let Some(request) = action.activate(&self.active_editor()?.session.app_settings)
                {
                    self.capture_frame(None, request)?;
                }
            }
            Command::Scope(mode) => self.activate_checked(Action::Scope(mode), event_loop)?,
            Command::RecoverScript(path, discard) => {
                if let Some(text) = self.active_editor()?.code.recover(&path, discard)? {
                    self.submit_clipboard(Request::Write(CopyText::Selection(text)));
                } else {
                    self.close(event_loop)?;
                }
            }
            Command::RetryClose => self.close(event_loop)?,
            Command::PromptQuitWithoutSaving => {
                self.ui.dialog = Some(
                    Dialog::single(
                        shrimply_i18n::text("Quit without saving?"),
                        shrimply_i18n::text("Quit anyway"),
                        Command::QuitWithoutSaving,
                    )
                    .warning()
                    .message(shrimply_i18n::text("Unsaved changes will be lost.")),
                );
            }
            Command::QuitWithoutSaving => {
                #[cfg(not(target_arch = "wasm32"))]
                self.finish_close(event_loop, false);
                #[cfg(target_arch = "wasm32")]
                self.finish_close_project();
            }
            Command::Caption(edit) => self.edit_caption(edit)?,
            Command::BinAction(shrimply_inspector::InspectorControlAction::AddBinFile) => {
                self.open_path(PathAction::ImportBin)
            }
            Command::BinAction(action) => {
                let editor = self.active_editor()?;
                let control = editor
                    .document
                    .media_bin()
                    .and_then(|(actions, _)| actions.iter().find(|c| c.action == Some(action)))
                    .ok_or("Media Bin is no longer selected")?;
                editor.render_prefs.with(|prefs| {
                    editor.inspector.activate_control(
                        &editor.document.target,
                        control,
                        &prefs.compute_server_urls,
                    )
                })?;
                #[cfg(target_arch = "wasm32")]
                if action == shrimply_inspector::InspectorControlAction::CreateEbiBinFile {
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
            #[cfg(not(target_arch = "wasm32"))]
            Command::History(op) => return self.history_command(event_loop, op),
            #[cfg(not(target_arch = "wasm32"))]
            Command::PromptReloadBranch => {
                self.ui.dialog = Some(Dialog::single(shrimply_i18n::text("Discard your local edits?"), shrimply_i18n::text("Reload Branch"), Command::ReloadBranch)
                    .warning().message(shrimply_i18n::text("Reloading replaces your unsaved work with the current shared branch. This cannot be undone.")));
            }
            #[cfg(not(target_arch = "wasm32"))]
            action @ (Command::ReloadBranch | Command::SaveConflictBranch) => {
                use shrimply_project_document::project;
                let editor = self.active_editor()?;
                let save = matches!(action, Command::SaveConflictBranch);
                let draft = save.then(|| editor.session.project.borrow().clone());
                let path = project::active_project_path();
                let revision = project::history_revision();
                self.begin_file_op(
                    if save {
                        "Saving branch…"
                    } else {
                        "Reloading branch…"
                    },
                    async move {
                        Event::BranchResolved(
                            nori_signals::run_blocking(move || {
                                shrimply_editing_runtime::attached::resolve_branch(
                                    &path, revision, draft,
                                )
                            })
                            .await,
                        )
                    },
                );
            }
            Command::Spin(..)
            | Command::CreateProject
            | Command::Options(_)
            | Command::ProjectSetting(_)
            | Command::PropertyOptions(_)
            | Command::About(_) => {
                unreachable!("in-place panel action")
            }
            Command::InspectorBasic(action) => {
                let editor = self.active_editor()?;
                let target = editor.document.target.clone();
                if let Some(message) = editor.inspector.apply_basic_action(&target, &action)? {
                    self.ui.toasts.push(message);
                }
            }
            Command::ApplyPreset(id) => {
                let editor = self.active_editor()?;
                let target = editor.document.target.clone();
                editor.inspector.apply_effect_preset(&target, id)?;
            }
            Command::PromptRenamePreset(id, current) => {
                let mut dialog = Dialog::single(
                    shrimply_i18n::text("Rename preset"),
                    shrimply_i18n::text("Rename"),
                    Command::RenamePreset(id),
                )
                .input(current);
                if let Some(field) = &mut dialog.input {
                    field.select_all();
                }
                self.ui.dialog = Some(dialog);
            }
            Command::RenamePreset(id) => {
                let name = input.unwrap_or_default();
                let saved = self
                    .active_editor()?
                    .inspector
                    .rename_effect_preset(id, name)?;
                self.ui.toasts.push(shrimply_i18n::text_args(
                    "Renamed preset: %{name}",
                    &[("name", saved)],
                ));
            }
            Command::DeletePreset(id) => {
                let removed = self.active_editor()?.inspector.delete_effect_preset(id)?;
                self.ui.toasts.push(shrimply_i18n::text_args(
                    "Removed preset: %{name}",
                    &[("name", removed)],
                ));
            }
            Command::ResetPropertyAtPlayhead(property) => {
                let editor = self.active_editor()?;
                editor
                    .inspector
                    .reset_control_at_playhead(&property.target, &property.control)?;
            }
            Command::ClearPropertyKeyframes(property) => {
                let editor = self.active_editor()?;
                editor.inspector.set_control_keyframes(
                    &property.target,
                    &property.control,
                    false,
                )?;
            }
            #[cfg(target_arch = "wasm32")]
            Command::Relink(path) => self.open_path(PathAction::Relink(path)),
            #[cfg(target_arch = "wasm32")]
            Command::Download(file) => {
                browser::download_file(&file).map_err(crate::editor::browser::error)?
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::ShowFolder(path) => self.show_media_folder(&path),
            Command::ClearSpeechAudio(property) => {
                self.active_editor()?.inspector.apply_speech_control(
                    &property.target,
                    &property.control,
                    shrimply_inspector::tts::Change::Audio(None),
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

            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Command::PasteText(request) => {
                self.pop_modal();
                self.active_editor()?
                    .timeline
                    .paste_text_at(&request.target, request.text.clone())?;
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Command::PasteMedia(request) => {
                self.pop_modal();
                self.active_editor()?
                    .timeline
                    .paste_media_at(&request.target, &request.link)?;
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Command::CopyLog(path) => self.submit_clipboard(Request::Write(CopyText::Log(path))),
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            Command::ShowDump(path) => open_external(path)?,
            Command::NewSequence => self.prompt_sequence(false),
            Command::CreateSequence { from_selection } => {
                self.active_editor()?
                    .timeline
                    .create_sequence(input.unwrap_or_default(), from_selection)?;
            }
            Command::OpenSequence(id) => {
                self.active_editor()?.timeline.navigate_sequence(Some(id))?;
                self.pane_focus = Some(Pane::Timeline);
            }
            Command::FileProperties(path) => {
                self.ui.dialog = Some(Dialog::file_properties(self.active_editor()?, path)?);
            }
            Command::RemoveBin(item, confirmed) => {
                let revision = shrimply_project_document::project::history_revision();
                let editor = self.active_editor()?;
                let name = match &item {
                    BinItem::Sequence(id) => editor
                        .session
                        .project
                        .borrow()
                        .sequence_name(*id)
                        .ok_or("Sequence not found")?
                        .into_owned(),
                    BinItem::File(path) => path.to_string(),
                };
                if let Some(count) = editor
                    .timeline
                    .remove_bin_item(&item, confirmed == Some(revision))?
                {
                    let message = if count == 0 {
                        shrimply_i18n::text_args(
                            "Remove “%{name}” from the project?",
                            &[("name", name.to_string())],
                        )
                    } else {
                        let mut message = shrimply_i18n::text_args(
                            "Removing “%{name}” also deletes clips across the project. Clips affected: %{count}.",
                            &[("name", name.to_string()), ("count", count.to_string())],
                        );
                        if matches!(&item, BinItem::File(_)) {
                            message.push(' ');
                            message.push_str(&shrimply_i18n::text(
                                "This includes clips that use the file as an input or texture.",
                            ));
                        }
                        message
                    };
                    self.ui.dialog = Some(
                        Dialog::single(
                            shrimply_i18n::text("Remove from Media Bin?"),
                            shrimply_i18n::text("Remove"),
                            Command::RemoveBin(item, Some(revision)),
                        )
                        .warning()
                        .message(message),
                    );
                }
            }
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
                | MediaSyncAction::Download
                | MediaSyncAction::ChangeLocation
                | MediaSyncAction::Locate => {
                    let suggested = match &sync.binding {
                        Some(binding) if !matches!(action, MediaSyncAction::Download) => {
                            &binding.path
                        }
                        _ => &sync.name,
                    };
                    let mode = if matches!(action, MediaSyncAction::Locate) {
                        nori_sys::Selection::Open
                    } else {
                        nori_sys::Selection::Save
                    };
                    self.choose_file(
                        PathAction::MediaSync(sync.clone(), action),
                        nori_sys::FileDialog::new().set_title(shrimply_i18n::text(action.label())),
                        mode,
                        Some(suggested),
                    );
                }
                _ => sync.update(action)?,
            },
            Command::Settings(page) => self.show_settings(page),
            Command::Appearance(selection) => self.set_appearance_selection(selection)?,
            Command::ThemeColor => self.change_theme_color(input)?,
            Command::SelectSource(index) => {
                self.activate_checked(Action::Source(index), event_loop)?
            }
            Command::EditProject(entry) => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(link) = &entry.remote {
                    let link = link.clone();
                    self.begin_file_op(
                        "Opening project…",
                        nori_signals::run_blocking(move || {
                            Event::DefaultBranch(link.default_branch().map(|b| b.session_path()))
                        }),
                    );
                } else {
                    self.launch_editor(entry.destination()?);
                }
                #[cfg(target_arch = "wasm32")]
                self.open_listed(&entry, false)?;
            }
            Command::ProjectProperties(entry) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let path = entry.destination()?;
                    self.begin_file_op(
                        "Loading project…",
                        nori_signals::run_blocking(move || {
                            Event::ProjectProperties(launcher::SavedProperties::load(&path))
                        }),
                    );
                }
                #[cfg(target_arch = "wasm32")]
                self.open_listed(&entry, true)?;
            }
            Command::DeleteProject(entry) => {
                self.ui.dialog = Some(
                    Dialog::single(
                        shrimply_i18n::text("Delete project?"),
                        shrimply_i18n::text("Delete Project"),
                        Command::ConfirmDeleteProject(entry.clone()),
                    )
                    .warning()
                    .message(format!(
                        "{}\n{}",
                        entry.name,
                        launcher::project_details(&entry)
                    )),
                );
            }
            Command::ConfirmDeleteProject(entry) => {
                let entry = Rc::unwrap_or_clone(entry);
                #[cfg(target_arch = "wasm32")]
                self.delete_project(entry)?;
                #[cfg(not(target_arch = "wasm32"))]
                self.begin_file_op(
                    "Deleting project…",
                    nori_signals::run_blocking(move || {
                        Event::ProjectDeleted(launcher::delete_project(&entry))
                    }),
                );
            }
            Command::SettingsApply(command) => self.apply_settings_command(command, None)?,
            Command::UseShortcuts(map) => self.use_shortcuts(map)?,
            #[cfg(not(target_arch = "wasm32"))]
            Command::SaveAs(extension) => self.open_path(PathAction::SaveAs(extension)),
            Command::ShortcutFile(action) => self.open_path(PathAction::ShortcutFile(action)),
            Command::ExportSet(key, value) => self.export_set(&key, &value),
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
            Command::Add(action @ (TrackAddAction::Browser | TrackAddAction::WebAnimation))
                if input.is_none() =>
            {
                #[cfg(not(target_arch = "wasm32"))]
                if shrimply_browser::binary().is_none() {
                    return Err(
                        shrimply_i18n::text("Choose a browser in Settings → Integrations")
                            .into_owned(),
                    );
                }
                let (title, message) = match action {
                    TrackAddAction::Browser => (
                        "Browser",
                        "Enter a webpage URL. The page runs live, even when playback is paused.",
                    ),
                    _ => (
                        "Web Animation",
                        "Enter a Shrimply plugin URL. Start the development server first.",
                    ),
                };
                self.ui.dialog = Some(
                    Dialog::single(
                        shrimply_i18n::text(title),
                        shrimply_i18n::text("Add"),
                        Command::Add(action),
                    )
                    .message(shrimply_i18n::text(message))
                    .input(String::new()),
                );
            }
            Command::Add(action) => {
                let request = self
                    .pending_add
                    .as_ref()
                    .ok_or("The add item menu is closed")?;
                let (key, position) = (request.key, request.position);
                match self
                    .active_editor()?
                    .timeline
                    .activate_track_add_at(key, action, position, input)?
                {
                    TrackAddOutcome::Import => self.open_path(PathAction::ImportTrack),
                    TrackAddOutcome::Unchanged => {
                        return Err(
                            "Cannot add a clip here. Choose an empty frame on the track.".into(),
                        );
                    }
                    TrackAddOutcome::Changed => {}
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
            PathAction::SaveAs(_) => {
                self.start_save_as(path)?;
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
            PathAction::ShortcutFile(shortcuts::FileAction::Import) => {
                use std::io::Read;
                let limit = shrimply_project_document::project::MAX_TEXT_FILE_BYTES;
                let mut source = String::new();
                std::fs::File::open(&path)
                    .and_then(|file| file.take(limit as u64 + 1).read_to_string(&mut source))
                    .map_err(|e| e.to_string())?;
                if source.len() > limit {
                    return Err(format!(
                        "{} exceeds the text file size limit",
                        path.display()
                    ));
                }
                self.import_shortcuts(&source)?;
            }
            PathAction::ShortcutFile(shortcuts::FileAction::Export) => {
                std::fs::write(&path, self.export_shortcuts()?).map_err(|e| e.to_string())?;
                #[cfg(target_os = "android")]
                shrimply_project_document::project::publish_document(&path)?;
                if self.ui.dialog.is_none() {
                    self.ui.dialog = self.ui.modal_parents.pop();
                }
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
            PathAction::LocateMedia(index) => self.locate_media(index, path)?,
            PathAction::ImportProject(request) => {
                let Screen::Loading(loading) = &mut self.screen else {
                    return Err("Import has closed".into());
                };
                self.ui.modal_parents.clear();
                let event = match request {
                    Some(request) => loading.loader.configure_import(
                        path,
                        request.name,
                        request.tags,
                        request.settings.settings().expect("valid frame rate"),
                    ),
                    None => loading.loader.choose_destination(Some(path)),
                };
                self.load_event(event, event_loop);
            }
            PathAction::MediaSync(sync, MediaSyncAction::Download) => {
                self.begin_file_op("Downloading…", async move {
                    Event::MediaDownloaded(sync.download(&path).await)
                });
            }
            PathAction::MediaSync(sync, _) => {
                sync.select_location(&path)?;
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .and_then(Dialog::properties)
                    .is_some()
                {
                    self.ui.dialog = None;
                }
            }
            PathAction::Puppet {
                target,
                modifier_id,
            } => self
                .active_editor()?
                .inspector
                .set_puppet(&target, modifier_id, &path)?,
            PathAction::GenerationMedia {
                target,
                model,
                input,
            } => self
                .active_editor()?
                .inspector
                .add_video_generation_media(&target, model, input, &path)?,
            PathAction::CaptionAudio(i) => {
                self.edit_caption(caption::Edit::Audio(i, Some(path)))?
            }
            PathAction::SpeechAudio(property) => {
                self.active_editor()?.inspector.apply_speech_control(
                    &property.target,
                    &property.control,
                    shrimply_inspector::tts::Change::Audio(Some(path)),
                )?
            }
            PathAction::Settings(_) => {
                unreachable!("handled on completion")
            }
        }
        Ok(())
    }

    pub(super) fn preset_action_choices(&self, id: uuid::Uuid, name: String) -> Vec<Choice> {
        vec![
            Choice::new(
                shrimply_i18n::text("Apply preset"),
                Command::ApplyPreset(id),
            ),
            Choice::new(
                shrimply_i18n::text("Rename preset…"),
                Command::PromptRenamePreset(id, name),
            ),
            Choice::new(
                shrimply_i18n::text("Remove preset"),
                Command::DeletePreset(id),
            ),
        ]
    }

    pub(super) fn manage_presets_submenu(&self) -> Option<Choice> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        let presets = editor.inspector.list_effect_presets();
        if presets.is_empty() {
            return None;
        }
        let title = shrimply_i18n::text("Manage Presets");
        let mut children = vec![Choice::new(title.clone(), Command::MenuBack).selector("back")];
        for preset in presets {
            let label = preset.name.clone();
            let mut sub = vec![Choice::new(label.clone(), Command::MenuBack).selector("back")];
            sub.extend(self.preset_action_choices(preset.id, label.clone()));
            children.push(Choice::new(label, Command::Submenu(sub)));
        }
        Some(Choice::new(title, Command::Submenu(children)))
    }

    pub(super) fn section_context_choices(&self, section_index: usize) -> Vec<Choice> {
        use shrimply_inspector::{BasicInspectorAction as A, InspectorListItem};
        let Screen::Editor(editor) = &self.screen else {
            return Vec::new();
        };
        let Some(InspectorListItem::Item(item)) = editor
            .document
            .categories
            .get(self.inspector_tab)
            .and_then(|c| c.items.get(section_index))
        else {
            return Vec::new();
        };
        let key = item.presentation.key.as_str();
        let keyframed = item.section.controls.iter().any(|c| c.layered.keyframes);
        let mut choices = Vec::new();
        if key == "transform" {
            choices.push(Choice::new(
                shrimply_i18n::text("Save transform as preset"),
                Command::InspectorBasic(A::SaveTransformPreset),
            ));
            choices.push(Choice::new(
                shrimply_i18n::text("Reset transform at playhead (keep keyframes)"),
                Command::InspectorBasic(A::ResetTransformAtPlayhead),
            ));
            if keyframed {
                choices.push(Choice::new(
                    shrimply_i18n::text("Clear keyframes (keep value)"),
                    Command::InspectorBasic(A::ClearKeyframes { modifier_id: None }),
                ));
            }
        } else if let Some(id_str) = key
            .strip_prefix("modifier:")
            .or_else(|| key.strip_prefix("audio-modifier:"))
            && let Ok(id) = uuid::Uuid::parse_str(id_str)
        {
            choices.push(Choice::new(
                shrimply_i18n::text("Save modifier as preset"),
                Command::InspectorBasic(A::SaveModifierPreset { id }),
            ));
            choices.push(Choice::new(
                shrimply_i18n::text("Save all modifiers as preset"),
                Command::InspectorBasic(A::SaveAllModifiersPreset),
            ));
            if keyframed {
                choices.push(Choice::new(
                    shrimply_i18n::text("Clear keyframes (keep value)"),
                    Command::InspectorBasic(A::ClearKeyframes {
                        modifier_id: Some(id),
                    }),
                ));
            }
        }
        if !choices.is_empty()
            && let Some(manage) = self.manage_presets_submenu()
        {
            choices.push(manage);
        }
        choices
    }

    pub(super) fn property_context_choices(&self, index: usize) -> Vec<Choice> {
        use shrimply_inspector::{BasicInspectorAction as A, ControlKind};
        let Screen::Editor(editor) = &self.screen else {
            return Vec::new();
        };
        let Some(control) = editor.inspector_control(self.inspector_tab, index) else {
            return Vec::new();
        };
        if control.kind.is_modifier_menu() {
            let mut choices = vec![Choice::new(
                shrimply_i18n::text("Save all modifiers as preset"),
                Command::InspectorBasic(A::SaveAllModifiersPreset),
            )];
            if let Some(manage) = self.manage_presets_submenu() {
                choices.push(manage);
            }
            return choices;
        }
        let layered = matches!(
            control.kind,
            ControlKind::LayeredNumber
                | ControlKind::LayeredVector2
                | ControlKind::LayeredVector3
                | ControlKind::LayeredColor
                | ControlKind::LayeredSelector
                | ControlKind::LayeredBoolean
                | ControlKind::LayeredText
        );
        if !layered {
            return Vec::new();
        }
        let property = Rc::new(Property {
            target: editor.document.target.clone(),
            control: control.clone(),
        });
        let mut choices = vec![Choice::new(
            shrimply_i18n::text("Reset at playhead (keep keyframes)"),
            Command::ResetPropertyAtPlayhead(property.clone()),
        )];
        if control.layered.keyframes {
            choices.push(Choice::new(
                shrimply_i18n::text("Clear all keyframes (keep value)"),
                Command::ClearPropertyKeyframes(property),
            ));
        }
        choices
    }

    fn prompt_sequence(&mut self, from_selection: bool) {
        let sequence_name = |number: usize| {
            shrimply_i18n::text_args("Sequence %{number}", &[("number", number.to_string())])
        };
        let name = if let Screen::Editor(editor) = &self.screen {
            let project = editor.session.project.borrow();
            let mut index = project.folded_sequences.len() + 1;
            loop {
                let candidate = sequence_name(index);
                if !project
                    .folded_sequences
                    .iter()
                    .any(|s| s.name.as_ref() == candidate)
                {
                    break candidate;
                }
                index += 1;
            }
        } else {
            sequence_name(1)
        };
        let mut dialog = Dialog::single(
            shrimply_i18n::text("Sequence name"),
            shrimply_i18n::text("Create"),
            Command::CreateSequence { from_selection },
        )
        .input(name);
        if let Some(field) = &mut dialog.input {
            field.select_all();
        }
        self.ui.dialog = Some(dialog);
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
            ContextMenuRequest::CreateSequence => self.prompt_sequence(true),
            ContextMenuRequest::DeleteTracks { clip_count } => {
                let Screen::Editor(editor) = &self.screen else {
                    return;
                };
                self.pending_delete = Some(editor.timeline.track_deletion());
                self.ui.dialog = Some(
                    Dialog::single(
                        shrimply_i18n::text("Delete selected tracks?"),
                        shrimply_i18n::text("Delete"),
                        Command::DeleteTracks,
                    )
                    .warning()
                    .message(shrimply_i18n::text_args(
                        "Number of clips to remove: %{count}",
                        &[("count", clip_count.to_string())],
                    )),
                );
            }
            ContextMenuRequest::CopyFrame(selection) | ContextMenuRequest::SaveFrame(selection) => {
                use shrimply_preview_render::playback::toolbar::ContextRequest;
                let action = if matches!(request, ContextMenuRequest::SaveFrame(_)) {
                    ContextRequest::SaveImage
                } else {
                    ContextRequest::CopyImage
                };
                let res = self.capture_frame(Some(selection), action);
                self.report_err(res);
            }
            ContextMenuRequest::Export(selection) => {
                let res = self.open_export(Some(selection));
                self.report_err(res);
            }
            ContextMenuRequest::GenerateSpeech => {
                let res = self.open_caption();
                self.report_err(res);
            }
            ContextMenuRequest::AdjustClipSpeed => {
                let Ok(editor) = self.active_editor() else {
                    return;
                };
                match editor.timeline.clip_speed_adjustment() {
                    Ok(adjustment) => {
                        self.ui.dialog = Some(
                            Dialog::single(
                                shrimply_i18n::text("Clip speed (%)"),
                                shrimply_i18n::text("Apply"),
                                Command::Speed,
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
        shrimply_rpc::spawn_blocking(move || {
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
        if let Some(request) = requests.track_record {
            #[cfg(target_arch = "wasm32")]
            self.record(request);
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(error) = editor.timeline.toggle_recording(request) {
                self.ui.toasts.push(error);
            }
            return true;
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
                        #[cfg(target_arch = "wasm32")]
                        if item.action == ContextMenuAction::ShowInFolder {
                            if let Some(path) = editor.timeline.context_file_path() {
                                choices.extend(Choice::download(&editor.media.sources, &path));
                            }
                            continue;
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        if item.action == ContextMenuAction::ShowInFolder
                            && let Some(address) = editor.timeline.context_item()
                            && let Some(sync) =
                                MediaFileSync::for_item(&editor.session.project.borrow(), address)
                        {
                            match sync {
                                Ok(sync) => choices.extend(Choice::clip_actions(&sync).1),
                                Err(error) => self.ui.toasts.push(error),
                            }
                            continue;
                        }
                        let enabled = item.enabled
                            && (!matches!(
                                item.action,
                                ContextMenuAction::CopyFrame | ContextMenuAction::SaveFrame
                            ) || can_capture);
                        if item.checked.is_some() {
                            state.checkable(choices.len());
                        }
                        choices.push(
                            Choice::new(menu.label(item), Command::Timeline(item.action))
                                .selected(item.checked.unwrap_or(false))
                                .enabled(enabled)
                                .selector(item.key()),
                        );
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
            Update::Progress(rows) => {
                if let Some(dialog) = self.ui.dialog.as_mut().filter(|d| d.is_export_progress()) {
                    dialog.set_export_rows(rows);
                }
            }
            Update::Finished(outcome) => {
                self.export = None;
                if self
                    .ui
                    .dialog
                    .as_ref()
                    .is_some_and(Dialog::is_export_progress)
                {
                    self.ui.dialog = None;
                }
                match outcome {
                    Outcome::Complete(done) => {
                        #[cfg(target_os = "android")]
                        let (action, display) = (
                            "Open",
                            done.path
                                .file_name()
                                .expect("export file")
                                .to_string_lossy()
                                .into_owned(),
                        );
                        #[cfg(not(target_os = "android"))]
                        let (action, display) = ("Show in Folder", done.path.display().to_string());
                        if self.ui.dialog.is_none() {
                            self.ui.dialog = Some(
                                Dialog::single(
                                    done.title,
                                    shrimply_i18n::text(action),
                                    Command::ShowFolder(done.path),
                                )
                                .message(display),
                            );
                        } else {
                            self.ui.toasts.push(format!("{} · {display}", done.title));
                        }
                    }
                    Outcome::Cancelled => self
                        .ui
                        .toasts
                        .push(shrimply_i18n::text("Export cancelled").into_owned()),
                    Outcome::Failed(error) => self.alert("Export failed", error),
                }
            }
        }
        true
    }
}

fn context_supported(action: ContextMenuAction) -> bool {
    use ContextMenuAction::*;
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
        use crate::app::desktop_open::{Action, prepare};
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

// The native menu, keyboard, project commands and Save As fallback all start
// the same history operation. Only explicit code-editor saves target a draft.
register! { Editor {
    SAVE Save: ["Primary+S"] once => nori::input::shortcut::Handler::Async(|app, _| {
        if app.code_focused() {
            app.code_command(Code::Format);
            if let Screen::Editor(editor) = &mut app.screen
                && let Some(draft) = editor.code.current_mut()
            {
                draft.save(&editor.inspector);
            }
            return Ok(None);
        }
        app.save_project()
    });
}}

impl App {
    pub(super) fn save_project(&mut self) -> Result<Option<Pending>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            self.attach_generated_audio(true)?;
            Ok(None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.pending_file_op {
                return Ok(None);
            }
            let Some(save) = self.save_result(shrimply_project_document::project::request_save())
            else {
                return Ok(None);
            };
            Ok(Some(Box::pin(nori_signals::run_blocking(move || {
                save.wait()
            }))))
        }
    }

    fn exit_fullscreen(&mut self, event_loop: &ActiveEventLoop) {
        if matches!(&self.screen, Screen::Editor(editor) if editor.fullscreen) {
            self.activate(Action::Fullscreen, event_loop);
        }
    }

    fn focus_pane(&mut self, pane: Pane, event_loop: &ActiveEventLoop) {
        if pane != Pane::Preview {
            self.exit_fullscreen(event_loop);
        }
        let Screen::Editor(editor) = &self.screen else {
            return;
        };
        let layout = editor.panel_layout.get();
        match pane {
            Pane::Inspector if !layout.inspector_visible => {
                self.activate(Action::Inspector, event_loop)
            }
            Pane::Timeline if !layout.timeline_visible => {
                self.activate(Action::Timeline, event_loop)
            }
            _ => {}
        }
        self.ui.controls.focus(None);
        self.pane_focus = Some(pane);
    }

    fn history_shortcut(&mut self, redo: bool, event_loop: &ActiveEventLoop) {
        if self.code_focused() {
            self.code_command(if redo { Code::Redo } else { Code::Undo });
        } else if self.accepts_text() {
            if let Some(field) = self.input_field()
                && !field.is_read_only()
                && !field.composing()
            {
                field.undo(redo);
                self.text_changed();
            }
        } else {
            self.project_action(if redo { Project::Redo } else { Project::Undo }, event_loop);
        }
    }
}

register! { Playback {
    PLAY_PAUSE ("play-pause", "Play / Pause"): ["Space"] once => Sync(|app, el| app.playback_shortcut(Graph::TogglePlayback, Action::Play(Player::Main), el));
    PLAY_FROM_START ("play-from-start", "Play from start"): [] once => Sync(|app, _| {
        if let Some(transport) = app.transport(Player::Main) {
            transport.seek_frame(0);
            playback_state::set_playing(transport.state, true);
        }
    });
    PAUSE ("pause", "Pause"): ["K"] once => Sync(|app, _| {
        if let Some(transport) = app.transport(Player::Main) { playback_state::set_playing(transport.state, false); }
    });
    BACK_FIVE ("back-five-frames", "Back five frames"): ["Shift+Left"] => Sync(|app, _| app.step_frames(-5));
    FORWARD_FIVE ("forward-five-frames", "Forward five frames"): ["Shift+Right"] => Sync(|app, _| app.step_frames(5));
    BACK_TEN ("back-ten-frames", "Back ten frames"): [] => Sync(|app, _| app.step_frames(-10));
    FORWARD_TEN ("forward-ten-frames", "Forward ten frames"): [] => Sync(|app, _| app.step_frames(10));
    BACK_SECOND ("back-one-second", "Back one second"): [] => Sync(|app, _| app.step_second(false));
    FORWARD_SECOND ("forward-one-second", "Forward one second"): [] => Sync(|app, _| app.step_second(true));
    PROJECT_START ("project-start", "Go to project start"): ["Primary+Home"] => Sync(|app, _| app.seek_boundary(false));
    PROJECT_END ("project-end", "Go to project end"): ["Primary+End"] => Sync(|app, _| app.seek_boundary(true));
    STEP_PLAYBACK_REVERSE ("step-playback-reverse", "Play reverse / increase reverse speed"): ["J"] => Sync(|app, _| { if let Some(transport) = app.transport(Player::Main) { playback_state::step_playback_speed_reverse(transport.state); } });
    STEP_PLAYBACK ("step-playback", "Play forward / increase speed"): ["L"] => Sync(|app, _| { if let Some(transport) = app.transport(Player::Main) { playback_state::step_playback_speed_forward(transport.state); } });
    PREVIOUS_FRAME ("previous-frame", "Previous Frame"): ["Left"] => Sync(|app, el| app.playback_shortcut(Graph::PreviousFrame, Action::Previous(Player::Main), el));
    NEXT_FRAME ("next-frame", "Next Frame"): ["Right"] => Sync(|app, el| app.playback_shortcut(Graph::NextFrame, Action::Next(Player::Main), el));
    TOGGLE_GUIDES ("toggle-preview-guides", "Toggle preview guides"): [] once => Sync(|app, _| {
        if matches!(app.screen, Screen::Editor(_)) {
            let visible = !app_settings::snapshot(&app.app_settings).preview_guides_visible;
            app_settings::set_preview_guides_visible(&app.app_settings, visible);
        }
    });
    LEAVE_SEQUENCE ("timeline-leave-sequence", "Leave sequence"): [] once => Sync(|app, el| app.activate(Action::SequenceBack, el));
}}

impl App {
    fn step_frames(&self, frames: i32) {
        if let Some(transport) = self.transport(Player::Main) {
            playback_state::step_frames(transport.state, frames, transport.range);
        }
    }

    fn step_second(&self, forward: bool) {
        if let Some(transport) = self.transport(Player::Main) {
            let state = playback_state::snapshot(transport.state);
            let step = shrimply_project_document::project::Time::from_seconds(1);
            playback_state::seek_time(
                transport.state,
                if forward {
                    state
                        .position
                        .saturating_add(step)
                        .min(playback_state::last_frame_time(
                            state.duration,
                            state.frame_rate,
                        ))
                } else {
                    state.position.saturating_sub(step)
                },
            );
        }
    }

    fn seek_boundary(&self, end: bool) {
        if let Some(transport) = self.transport(Player::Main) {
            let target = if end {
                let state = playback_state::snapshot(transport.state);
                playback_state::last_frame_time(state.duration, state.frame_rate)
            } else {
                shrimply_project_document::project::Time::ZERO
            };
            playback_state::seek_time(transport.state, target);
        }
    }

    fn playback_shortcut(&mut self, graph: Graph, action: Action, event_loop: &ActiveEventLoop) {
        if self.shortcut_focus() == Scope::Graph {
            self.graph_command(graph);
        } else {
            self.activate(action, event_loop);
        }
    }
}

register! { Timeline {
    TOGGLE_TOOL ("timeline-toggle-tool", "Switch between move and razor"): ["Alt+X"] once => Sync(|app, _| app.timeline_command(Timeline::ToggleTool));
    SNAP ("timeline-snap", "Toggle snapping"): ["N"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::Magnet)));
    POINTER ("timeline-pointer", "Selection / move tool"): ["V"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::Pointer)));
    RAZOR ("timeline-razor", "Razor / cut tool"): ["C"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::Cut)));
    OVERWRITE ("timeline-overwrite", "Overwrite when dragging"): ["Alt+O"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::Overwrite)));
    BLOCK ("timeline-block", "Block overlapping clips"): ["Alt+B"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::Block)));
    NEW_TRACK ("timeline-drag-new-track", "Move overlapping clips to a new track"): ["Alt+N"] once => Sync(|app, _| app.timeline_command(Timeline::Tool(Tool::NewTrack)));
    COPY ("timeline-copy", "Copy selection"): ["Primary+C"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::Copy)));
    CUT ("timeline-cut", "Cut selection"): ["Primary+X"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::Cut)));
    PASTE ("timeline-paste", "Paste"): ["Primary+V"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::Paste)));
    REPLACE_PROPERTIES ("timeline-replace-properties", "Replace selected item properties"): ["Primary+Shift+V"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::ReplaceProperties)));
    GROUP ("timeline-group", "Group selection"): ["Primary+G"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::Group)));
    UNGROUP ("timeline-ungroup", "Ungroup selection"): ["Primary+Shift+G"] => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::Ungroup)));
    FOLD_SEQUENCE ("timeline-fold-sequence", "Create sequence"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::FoldSequence)));
    OPEN_SEQUENCE ("timeline-open-sequence", "Open sequence"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::OpenSequence)));
    TOGGLE_ENABLED ("timeline-toggle-enabled", "Enable / disable selection"): [] once => Sync(|app, _| app.timeline_command(Timeline::ToggleEnabled));
    ADD_COMMENT ("timeline-add-comment", "Add comment at playhead"): ["M"] once => Sync(|app, _| app.timeline_command(Timeline::AddComment));
    APPLY_AUDIO_TRANSITION ("timeline-apply-audio-transition", "Apply default audio crossfade"): [] once => Sync(|app, _| app.timeline_command(Timeline::ApplyAudioTransition));
    SELECTION_FOLLOWS_PLAYHEAD ("timeline-selection-follows-playhead", "Toggle selection follows playhead"): [] once => Sync(|app, _| {
        let next = !app_settings::snapshot(&app.app_settings).timeline_selection_follows_playhead;
        app_settings::set_timeline_selection_follows_playhead(&app.app_settings, next);
    });
    DUPLICATE ("timeline-duplicate", "Duplicate selected clips"): ["Primary+D"] once => Sync(|app, _| app.timeline_command(Timeline::Duplicate));
    SELECT_ALL ("timeline-select-all", "Select all clips"): ["Primary+A"] => Sync(|app, _| app.timeline_command(Timeline::SelectAll));
    DESELECT ("timeline-deselect", "Deselect all clips"): ["Primary+Shift+A"] => Sync(|app, _| app.timeline_command(Timeline::Deselect));
    SELECT_FORWARD ("timeline-select-forward", "Select clips forward from playhead"): [] once => Sync(|app, _| app.timeline_command(Timeline::SelectForward));
    SPLIT_AT_CURSOR ("timeline-split-at-cursor", "Split selection or all clips at playhead"): [] once => Sync(|app, _| app.timeline_command(Timeline::SplitAtCursor));
    SPLIT_SELECTED ("timeline-split-selected", "Split selected clips at playhead"): ["Primary+K"] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::SplitSelected)));
    SPEED ("timeline-speed", "Adjust clip speed"): ["Primary+R"] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::AdjustClipSpeed)));
    FREEZE_FRAME ("timeline-freeze-frame", "Insert freeze frame"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::FreezeFrame)));
    PASTE_MODIFIERS ("timeline-paste-modifiers", "Paste modifiers"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::PasteModifiers)));
    COPY_FRAME ("timeline-copy-frame", "Copy video frame"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::CopyFrame)));
    SAVE_FRAME ("timeline-save-frame", "Save video frame"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::SaveFrame)));
    TRACK_CONTROLS ("timeline-track-controls", "Toggle track controls"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::ShowTrackControls)));
    TOOLS ("timeline-tools", "Toggle timeline tools"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::ShowTools)));
    AUDIO_MONITOR ("timeline-audio-monitor", "Toggle audio monitor"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::ShowAudioMonitor)));
    BEATS ("timeline-beats", "Toggle beat grid"): [] once => Sync(|app, _| app.timeline_command(Timeline::Context(Clip::ShowBeats)));
    PREVIOUS_EDIT ("timeline-previous-edit", "Previous edit point"): ["Up"] => Sync(|app, _| app.timeline_command(Timeline::PreviousEdit));
    NEXT_EDIT ("timeline-next-edit", "Next edit point"): ["Down"] => Sync(|app, _| app.timeline_command(Timeline::NextEdit));
    CLIP_START ("timeline-clip-start", "Go to selected clip start"): ["Home"] => Sync(|app, _| app.timeline_command(Timeline::ClipStart));
    CLIP_END ("timeline-clip-end", "Go to selected clip end"): ["End"] => Sync(|app, _| app.timeline_command(Timeline::ClipEnd));
    SCROLL_UP ("timeline-scroll-up", "Scroll up one track"): [] => Sync(|app, _| app.timeline_command(Timeline::ScrollUp));
    SCROLL_DOWN ("timeline-scroll-down", "Scroll down one track"): [] => Sync(|app, _| app.timeline_command(Timeline::ScrollDown));
    FIT ("timeline-fit", "Zoom to fit timeline"): [] => Sync(|app, _| app.timeline_command(Timeline::Fit));
    ZOOM_IN ("timeline-zoom-in", "Zoom in"): ["Primary++", "Primary+="] => Sync(|app, _| app.timeline_command(Timeline::ZoomIn));
    ZOOM_OUT ("timeline-zoom-out", "Zoom out"): ["Primary+-"] => Sync(|app, _| app.timeline_command(Timeline::ZoomOut));
    TRIM_START ("timeline-trim-start", "Trim clip start to playhead"): [] once => Sync(|app, _| app.timeline_command(Timeline::TrimStart));
    TRIM_END ("timeline-trim-end", "Trim clip end to playhead"): [] once => Sync(|app, _| app.timeline_command(Timeline::TrimEnd));
    RIPPLE_TRIM_END ("timeline-ripple-trim-end", "Ripple trim from playhead to clip end"): ["W"] once => Sync(|app, _| app.timeline_command(Timeline::RippleTrimEnd));
    SPLIT ("timeline-split", "Split all clips at playhead"): ["S"] => Sync(|app, _| app.timeline_command(Timeline::Split));
    SPLIT_LEFT ("timeline-split-left", "Split all clips and select left"): ["Shift+S"] => Sync(|app, _| app.timeline_command(Timeline::SplitLeft));
    RIPPLE_TRIM ("timeline-ripple-trim", "Ripple trim from clip start to playhead"): ["Q"] => Sync(|app, _| app.timeline_command(Timeline::RippleTrim));
    DELETE ("timeline-delete", "Delete selection"): ["D", "Delete", "Backspace"] => Sync(|app, _| app.timeline_command(Timeline::Delete));
    RIPPLE_CUT ("timeline-ripple-cut", "Ripple cut"): ["Shift+D", "Shift+Delete", "Shift+Backspace"] => Sync(|app, _| app.timeline_command(Timeline::RippleCut));
    ZOOM ("timeline-zoom", "Toggle timeline zoom"): ["Z"] => Sync(|app, _| app.timeline_command(Timeline::Zoom));
}}

impl App {
    fn timeline_command(&mut self, command: Timeline) {
        if let Screen::Editor(editor) = &mut self.screen {
            let result = editor.timeline.key_action(command);
            self.timeline_result(result);
        }
    }
}

impl App {
    fn focus_transform(&mut self, event_loop: &ActiveEventLoop) {
        self.finish_edit(true);
        let Ok(editor) = self.active_editor() else {
            return;
        };
        let Some(address) = shrimply_timeline_edit::selection_state::focused_video_address(
            &editor.session.selection_state,
            &editor.session.project.borrow(),
        ) else {
            return;
        };
        let target = shrimply_inspector::InspectorTarget::Item(address);
        let focus_spec = shrimply_inspector::item::ControlPreviewFocus::new(
            "transform",
            shrimply_inspector::item::PreviewFocusTarget::facet(
                shrimply_project_document::project::ITEM_PREVIEW_FACET,
            ),
        );
        if let Some(focused) = editor.inspector.resolve_preview_focus(&target, &focus_spec) {
            editor
                .inspector_state
                .list
                .set_expanded(&target, "transform", true);
            editor.set_preview_focus(Some(focused));
            editor.layers.inspector.invalidate();
        }
        self.focus_pane(Pane::Preview, event_loop);
    }

    fn open_quick_modifier_search(&mut self) {
        let Ok(editor) = self.active_editor() else {
            return;
        };
        let doc = editor.document.clone();
        let found = doc
            .categories
            .iter()
            .find_map(|cat| cat.controls().find(|c| c.kind.is_modifier_menu()).cloned());
        let Some(control) = found else {
            return;
        };
        let property = Rc::new(Property {
            target: doc.target.clone(),
            control,
        });
        let size = self.logical_size();
        let width = (size.x * 0.4).clamp(240.0, 420.0);
        let anchor = Rect::from_min_size(
            Vec2::new((size.x - width) * 0.5, 48.0),
            Vec2::new(width, 0.0),
        );
        let hint = shrimply_i18n::text("Search modifiers and presets").into_owned();
        self.searchable_menu_at(MenuAnchor::Bounds(anchor), hint, move |query| {
            property::modifier_menu_choices(&property, query)
        });
    }
}
