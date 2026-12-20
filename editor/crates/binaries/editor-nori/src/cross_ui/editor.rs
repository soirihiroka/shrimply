#[cfg(not(target_arch = "wasm32"))]
use panko_core::Fraction;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editing_runtime::attached::{self, OpenError};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_editing_runtime::attached::{MatchVersion, VersionMismatch, VersionPrompt};
use shrimply_editor_state::{player_state, preferences, preview_focus};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{self, CanvasSize, Project, ProjectValidationOutcome};
#[cfg(target_arch = "wasm32")]
use shrimply_project_document::project::{self, Project};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_resource_pipeline::CancelToken;
pub use shrimply_timeline_edit::project_menu;
use shrimply_timeline_edit::selection_state;
use std::cell::{Cell, RefCell};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditorTitle {
    pub name: String,
    pub text: String,
    pub saving: bool,
    pub save_error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct PreparedSaveAs {
    pub path: PathBuf,
    pub source: Project,
    pub flush: project::PendingSave,
}

#[derive(Default)]
pub struct SessionUpdate {
    pub audio_playback_stopped: Option<String>,
    pub recording_error: Option<String>,
    pub version_notice: Option<String>,
    pub title: Option<EditorTitle>,
}

pub struct EditorSession {
    #[cfg(not(target_arch = "wasm32"))]
    history_supported: bool,
    #[cfg(not(target_arch = "wasm32"))]
    editing: RefCell<Option<attached::Editor>>,
    #[cfg(not(target_arch = "wasm32"))]
    branch_label: RefCell<Option<String>>,
    #[cfg(target_os = "android")]
    _owner: shrimply_editing_runtime::embedded::Lease,
    pub project: Rc<RefCell<Project>>,
    pub player_state: player_state::SharedPlayerState,
    pub playback_performance: shrimply_playback_performance::SharedCollector,
    pub selection_state: selection_state::SharedSelectionState,
    pub preview_focus: preview_focus::SharedPreviewFocus,
    pub preferences: preferences::SharedPreferences,
    #[cfg(not(target_arch = "wasm32"))]
    pub audio_levels: shrimply_audio_engine::SharedAudioLevels,
    #[cfg(not(target_arch = "wasm32"))]
    pub audio_player: Rc<shrimply_audio_engine::AudioPlayer>,
    pub property_clipboard: shrimply_property_transfer::SharedClipboard,
    #[cfg(not(target_arch = "wasm32"))]
    asset_changes: async_channel::Receiver<shrimply_asset::AssetChange>,
    pending_cursor: Rc<Cell<Option<project::Time>>>,
    commit_status: Rc<RefCell<project::CommitStatus>>,
    project_metadata: RefCell<(String, Vec<String>)>,
    title_dirty: Rc<Cell<bool>>,
    #[cfg(not(target_arch = "wasm32"))]
    sync_error: RefCell<Option<String>>,
    #[cfg(not(target_arch = "wasm32"))]
    live_coordinator:
        RefCell<Option<shrimply_editing_runtime::live_recording::LiveRecordingCoordinator>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn connect_audio(
    project: &Rc<RefCell<Project>>,
    player_state: &player_state::SharedPlayerState,
    audio_levels: shrimply_audio_engine::SharedAudioLevels,
) -> Result<Rc<shrimply_audio_engine::AudioPlayer>, String> {
    let audio_player = Rc::new(shrimply_audio_engine::AudioPlayer::new(
        &project.borrow(),
        audio_levels,
    )?);
    player_state::connect_audio_playback(project, player_state, &audio_player);
    Ok(audio_player)
}

impl EditorSession {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn history_workspace(&self) -> Option<super::history::SharedWorkspace> {
        super::history::SharedWorkspace::open(&project::active_project_path())
            .ok()
            .flatten()
            .filter(|_| self.history_supported)
    }

    pub fn rename_project(&self, name: &str) -> Result<(), String> {
        self.project.borrow_mut().rename(name)
    }

    pub fn performance_inspector_active(&self) -> bool {
        selection_state::performance_inspector(&self.selection_state)
    }

    pub fn toggle_performance_inspector(&self) -> bool {
        selection_state::toggle_performance_inspector(&self.selection_state)
    }

    pub fn dismiss_performance_inspector(&self) {
        selection_state::set_performance_inspector(&self.selection_state, false);
    }

    pub fn activate_project_menu(
        &self,
        action: project_menu::Action,
    ) -> Result<Option<project_menu::Action>, String> {
        if let Some(edit) = action.edit() {
            let kind = {
                let mut project = self.project.borrow_mut();
                let kind = edit.apply(&mut project)?;
                project::commit_edit(&project, project_menu::Edit::DESCRIPTION);
                kind
            };
            player_state::refresh_project(
                &self.player_state,
                player_state::ProjectChange {
                    audio: kind == project::ItemKind::Audio,
                    video: kind == project::ItemKind::Video,
                    captions: kind == project::ItemKind::Caption,
                    inspector: true,
                    ..Default::default()
                },
            );
        } else if let Some(redo) = action.history() {
            shrimply_editor_state::change_history(
                &self.project,
                &self.player_state,
                &self.selection_state,
                redo,
            );
        } else {
            return Ok(Some(action));
        }
        Ok(None)
    }

    pub fn with_preferences(
        project: Project,
        #[cfg(not(target_arch = "wasm32"))] forced: &[VersionMismatch],
        preferences: preferences::SharedPreferences,
    ) -> Result<Self, String> {
        let playback_performance = shrimply_playback_performance::open(Arc::new(project.clone()));
        let (duration, fps, cursor, meta) = (
            project.duration(),
            project.fps,
            project.cursor_position,
            (project.name.clone(), project.tags.clone()),
        );
        let project = Rc::new(RefCell::new(project));
        let player_state = player_state::new(duration, fps);
        if let Some(position) = cursor {
            player_state::seek_time(&player_state, position.max(project::Time::ZERO));
        }

        let pending_cursor = Rc::new(Cell::new(None));
        let (cursor_target, cursor_player) = (pending_cursor.clone(), player_state.clone());
        player_state::connect_named(&player_state, "persist project cursor", move |event| {
            if matches!(event, player_state::PlayerEvent::State(_)) {
                cursor_target.set(Some(
                    player_state::snapshot(&cursor_player)
                        .position
                        .max(project::Time::ZERO),
                ));
            }
        });

        let commit_status = Rc::new(RefCell::new(project::CommitStatus::Idle));
        let title_dirty = Rc::new(Cell::new(true));
        let (current_commit_status, changed_title) = (commit_status.clone(), title_dirty.clone());
        project::connect_commit_status(move |status| {
            *current_commit_status.borrow_mut() = status;
            changed_title.set(true);
        });
        let selection_state = selection_state::new();

        #[cfg(not(target_arch = "wasm32"))]
        let (audio_levels, audio_player, editing) = {
            project.borrow().watch_assets()?;
            let watched_project = project.clone();
            player_state::connect_named(&player_state, "watch project assets", move |event| {
                if matches!(
                    event,
                    player_state::PlayerEvent::Project(change)
                        if !change.live_preview
                            || change.inspector
                            || change.asset_contents
                            || change.remote_media_reconnected
                ) && let Err(error) = watched_project.borrow().watch_assets()
                {
                    tracing::error!(%error, "could not watch project assets");
                }
            });
            let preference = preferences::snapshot(&preferences);
            shrimply_blender_core::set_binary(preference.blender_binary);
            shrimply_motion_canvas_core::set_binary(preference.chrome_binary);
            shrimply_audio_engine::pneuma::set_server_urls(&preference.compute_server_urls);
            let audio_levels = Arc::new(shrimply_audio_engine::AudioLevels::default());
            let audio_player = connect_audio(&project, &player_state, audio_levels.clone())?;
            let editing = attached::Editor::new(
                &project::active_project_path(),
                project.clone(),
                player_state.clone(),
                selection_state.clone(),
                forced,
            )?;
            (audio_levels, audio_player, editing)
        };

        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            history_supported: !forced.iter().any(|mismatch| {
                matches!(mismatch, VersionMismatch::Remote { service, .. } if !service.supports_history())
            }),
            #[cfg(not(target_arch = "wasm32"))]
            editing: RefCell::new(Some(editing)),
            #[cfg(not(target_arch = "wasm32"))]
            branch_label:RefCell::default(),
            #[cfg(target_os = "android")]
            _owner: shrimply_editing_runtime::embedded::Lease::open(&project::active_project_path())?,
            project,
            player_state,
            playback_performance,
            selection_state,
            preview_focus: preview_focus::new(),
            preferences,
            #[cfg(not(target_arch = "wasm32"))]
            audio_levels,
            #[cfg(not(target_arch = "wasm32"))]
            audio_player,
            property_clipboard: shrimply_property_transfer::new_clipboard(),
            #[cfg(not(target_arch = "wasm32"))]
            asset_changes: shrimply_asset::subscribe(),
            pending_cursor,
            commit_status,
            project_metadata: RefCell::new(meta),
            title_dirty,
            #[cfg(not(target_arch = "wasm32"))]
            sync_error: RefCell::new(None),
            #[cfg(not(target_arch = "wasm32"))]
            live_coordinator: RefCell::new(Some(
                shrimply_editing_runtime::live_recording::LiveRecordingCoordinator::new(),
            )),
        })
    }

    pub fn poll(&self, advance_playback: bool) -> SessionUpdate {
        #[cfg(not(target_arch = "wasm32"))]
        let version_notice = {
            let editing = self.editing.borrow();
            let Some(editing) = editing.as_ref() else {
                return SessionUpdate::default();
            };
            let notice = editing.poll();
            let branch = editing.branch_label();
            if *self.branch_label.borrow() != branch {
                self.branch_label.replace(branch);
                self.title_dirty.set(true);
            }
            let error = editing.sync_error();
            let mut current_error = self.sync_error.borrow_mut();
            if *current_error != error {
                *current_error = error;
                self.title_dirty.set(true);
            }
            notice
        };
        #[cfg(target_arch = "wasm32")]
        project::poll_autosave();
        project::poll_commit_status();
        if advance_playback {
            player_state::tick(&self.player_state);
        }

        #[cfg(not(target_arch = "wasm32"))]
        let audio_playback_stopped = {
            self.live_coordinator
                .borrow_mut()
                .as_mut()
                .expect("active editor has a live coordinator")
                .poll(&self.project, &self.player_state, &self.selection_state);
            let stopped = self.audio_player.take_failure();
            if stopped.is_some() {
                player_state::set_playing(&self.player_state, false);
            }
            self.poll_asset_changes();
            stopped
        };

        {
            let project = self.project.borrow();
            let mut metadata = self.project_metadata.borrow_mut();
            if metadata.0 != project.name || metadata.1 != project.tags {
                if metadata.0 != project.name {
                    self.title_dirty.set(true);
                }
                *metadata = (project.name.clone(), project.tags.clone());
                #[cfg(not(target_arch = "wasm32"))]
                register_project_async(
                    project::active_project_path(),
                    metadata.0.clone(),
                    metadata.1.clone(),
                );
            }
        }
        if let Some(position) = self.pending_cursor.take() {
            let mut project = self.project.borrow_mut();
            if project.cursor_position != Some(position) {
                project.cursor_position = Some(position);
                project::save_view_state(&project);
            }
        }
        SessionUpdate {
            #[cfg(not(target_arch = "wasm32"))]
            audio_playback_stopped,
            #[cfg(target_arch = "wasm32")]
            audio_playback_stopped: None,
            recording_error: shrimply_editor_state::live_state::take_recording_error(),
            #[cfg(not(target_arch = "wasm32"))]
            version_notice,
            #[cfg(target_arch = "wasm32")]
            version_notice: None,
            title: self.title_dirty.replace(false).then(|| self.title()),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn branch_conflict(&self) -> Option<String> {
        self.editing.borrow().as_ref()?.branch_conflict()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn reload_branch(&self, resolution: attached::BranchResolution) -> Result<(), String> {
        self.editing
            .borrow()
            .as_ref()
            .ok_or("Editor closed")?
            .reload_branch(resolution)
    }

    pub fn title(&self) -> EditorTitle {
        let project = self.project.borrow();
        let status = self.commit_status.borrow();
        let name = &project.name;
        #[cfg(not(target_arch = "wasm32"))]
        let branch_name = self
            .branch_label
            .borrow()
            .as_ref()
            .map(|branch| format!("{name}  ·  {branch}"));
        #[cfg(not(target_arch = "wasm32"))]
        let name = branch_name.as_ref().unwrap_or(name);
        #[cfg(not(target_arch = "wasm32"))]
        if !matches!(*status, project::CommitStatus::SaveFailed(_))
            && let Some(error) = self.sync_error.borrow().as_ref()
        {
            return editor_title(name, &project::CommitStatus::SaveFailed(error.clone()));
        }
        editor_title(name, &status)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_asset_changes(&self) {
        while let Ok(change) = self.asset_changes.try_recv() {
            let (audio, video, registered) = {
                let mut project = self.project.borrow_mut();
                let registered = project
                    .asset_files
                    .values()
                    .any(|asset| asset.path() == change.path);
                if registered {
                    project.asset_source_revision = project.asset_source_revision.wrapping_add(1);
                }
                (
                    project.uses_audio_asset(&change.path),
                    project.uses_video_asset(&change.path),
                    registered,
                )
            };
            if audio || video || registered {
                tracing::info!(
                    path = %change.path.display(),
                    revision = change.revision,
                    audio,
                    video,
                    "project asset changed"
                );
                player_state::refresh_project(
                    &self.player_state,
                    player_state::ProjectChange {
                        audio,
                        audio_beats: audio,
                        audio_waveforms: audio,
                        video,
                        asset_contents: audio || video,
                        inspector: true,
                        ..Default::default()
                    },
                );
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn close(&self, save: bool) -> Result<(), String> {
        if save {
            project::shutdown_history()?;
        } else {
            project::discard_history();
        }
        self.live_coordinator.borrow_mut().take();
        self.editing.borrow_mut().take();
        self.audio_player.stop();
        project::clear_project_file_locks();
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_save_as(&self, path: PathBuf) -> Result<Option<PreparedSaveAs>, String> {
        let path = project::with_project_extension(path);
        let current = project::active_project_path();
        if project::normalized_project_path(&path) == project::normalized_project_path(&current) {
            return Ok(None);
        }
        let flush = project::request_flush()?;
        Ok(Some(PreparedSaveAs {
            path,
            source: self.project.borrow().clone(),
            flush,
        }))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish_save_as(
        &self,
        path: PathBuf,
        candidate: Option<Box<Project>>,
    ) -> Result<(), String> {
        #[cfg(target_os = "android")]
        let _ = (path, candidate);
        #[cfg(not(target_os = "android"))]
        if let Some(candidate) = candidate {
            let candidate = *candidate;
            let editing = attached::Editor::new(
                &path,
                self.project.clone(),
                self.player_state.clone(),
                self.selection_state.clone(),
                &[],
            )?;
            project::shutdown_history()?;
            attached::activate(&path, &candidate);
            let (name, tags) = (candidate.name.clone(), candidate.tags.clone());
            *self.project.borrow_mut() = candidate;
            self.editing.replace(Some(editing));
            player_state::set_collaborators(&self.player_state, Vec::new());
            register_project_async(path, name, tags);
            player_state::refresh_project(
                &self.player_state,
                player_state::ProjectChange {
                    inspector: true,
                    audio_waveforms: true,
                    ..Default::default()
                },
            );
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn register_project_async(path: PathBuf, name: String, tags: Vec<String>) {
    shrimply_rpc::spawn_blocking(move || {
        if let Err(error) =
            shrimply_project_service::catalog::register_metadata(&path, &name, &tags)
        {
            tracing::warn!(%error, "could not register project");
        }
    });
}

fn editor_title(project_name: &str, status: &project::CommitStatus) -> EditorTitle {
    let with_project =
        |template| shrimply_i18n::text_args(template, &[("project", project_name.to_owned())]);
    let text = match status {
        project::CommitStatus::InProgress(action) => shrimply_i18n::text_args(
            "%{project} — %{action}",
            &[
                ("project", project_name.to_owned()),
                ("action", shrimply_i18n::text(action).into_owned()),
            ],
        ),
        project::CommitStatus::SavePending => with_project("%{project} — Unsaved"),
        project::CommitStatus::Saving => with_project("%{project} — Saving"),
        project::CommitStatus::SaveFailed(_) => with_project("%{project} — Unsaved — Save failed"),
        project::CommitStatus::Idle => project_name.to_string(),
    };
    EditorTitle {
        name: project_name.to_owned(),
        text,
        saving: matches!(
            status,
            project::CommitStatus::SavePending
                | project::CommitStatus::Saving
                | project::CommitStatus::InProgress(_)
        ),
        save_error: match status {
            project::CommitStatus::SaveFailed(error) => Some(error.clone()),
            _ => None,
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;

    const PROJECT_READING: &str = "Loading project…";
    const PROJECT_WRITING: &str = "Writing Shrimply project…";
    const IMPORT_READING: &str = "Reading and converting timeline…";

    impl Drop for EditorSession {
        fn drop(&mut self) {
            self.audio_player.stop();
        }
    }

    pub fn suggested_save_as_path() -> PathBuf {
        let current = project::active_project_path();
        if shrimply_project_service::SharedWorkspace::open(&current)
            .is_ok_and(|workspace| workspace.is_some())
        {
            let name = project::committed_project().map_or_else(
                || "project".into(),
                |project| project::creation::filename_stem(&project.name),
            );
            let directory = shrimply_path_core::documents_directory();
            return directory.join(format!("{name} copy.shrimp"));
        }
        let stem = current
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("project");
        current.with_file_name(format!("{stem} copy.shrimp"))
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum ImportKind {
        Kdenlive,
        Otio,
        Premiere,
        FinalCut,
        Xml,
        Resolve,
        Vegas,
    }

    const IMPORT_EXTENSIONS: &[(&str, ImportKind)] = &[
        ("kdenlive", ImportKind::Kdenlive),
        ("otio", ImportKind::Otio),
        ("prproj", ImportKind::Premiere),
        ("fcpxml", ImportKind::FinalCut),
        ("fcpxmld", ImportKind::FinalCut),
        ("xml", ImportKind::Xml),
        ("drp", ImportKind::Resolve),
        ("drt", ImportKind::Resolve),
        ("veg", ImportKind::Vegas),
    ];

    pub fn project_extensions() -> Vec<&'static str> {
        std::iter::once("shrimp")
            .chain(IMPORT_EXTENSIONS.iter().map(|&(ext, _)| ext))
            .collect()
    }

    impl ImportKind {
        fn for_path(path: &Path) -> Option<Self> {
            let extension = path.extension()?;
            IMPORT_EXTENSIONS
                .iter()
                .find_map(|(ext, kind)| extension.eq_ignore_ascii_case(ext).then_some(*kind))
        }

        fn error_heading(self) -> &'static str {
            match self {
                Self::Kdenlive => "Could not import Kdenlive project",
                Self::Otio => "Could not import OTIO",
                Self::Premiere => "Could not import Premiere Pro project",
                Self::FinalCut => "Could not import FCPXML",
                Self::Xml => "Could not import timeline XML",
                Self::Resolve => "Could not import DaVinci Resolve project",
                Self::Vegas => "Could not import VEGAS Pro project",
            }
        }
    }

    #[derive(Debug)]
    pub enum LoadEvent {
        ConfirmTrust(shrimply_trust_core::Review),
        ConfirmVersion(Box<VersionPrompt>),
        ConfigureImport {
            name: String,
            tags: Vec<String>,
            settings: Option<(CanvasSize, Fraction)>,
        },
        Progress(&'static str),
        ConfirmFrameGridRepair,
        ChooseDestination {
            title: &'static str,
            suggested_name: String,
        },
        ImportWarnings(Vec<String>),
        Ready {
            project: Box<Project>,
            forced: Vec<VersionMismatch>,
        },
        Error {
            heading: &'static str,
            body: String,
        },
        Canceled,
        HandedOff,
    }

    pub enum VersionChoice {
        Force,
        Match,
    }

    enum SaveKind {
        Repair,
        Import(Vec<String>),
    }

    struct ImportTarget {
        path: PathBuf,
        name: String,
        tags: Vec<String>,
    }

    struct SaveRequest {
        project: Project,
        error_heading: &'static str,
        save_kind: SaveKind,
    }

    enum Pending {
        Load(Result<Option<ProjectValidationOutcome>, OpenError>),
        Import {
            kind: ImportKind,
            result: Result<(ProjectValidationOutcome, Vec<String>), String>,
        },
        Save {
            result: Result<PathBuf, String>,
            error_heading: &'static str,
            save_kind: SaveKind,
        },
    }

    enum State {
        Idle,
        WaitingForTrust {
            project: Project,
            review: shrimply_trust_core::Review,
        },
        WaitingForOtioSettings,
        WaitingForVersion(Box<VersionPrompt>),
        Working(Receiver<Pending>),
        WaitingForRepair(SaveRequest),
        WaitingForDestination(SaveRequest),
        WaitingForWarnings(PathBuf),
        Finished,
    }

    pub struct ProjectLoader {
        #[cfg(target_os = "android")]
        owner: Arc<std::sync::OnceLock<shrimply_editing_runtime::embedded::Lease>>,
        path: PathBuf,
        state: State,
        import_target: Option<ImportTarget>,
        cancellation: CancelToken,
        forced_versions: Vec<VersionMismatch>,
    }

    impl Drop for ProjectLoader {
        fn drop(&mut self) {
            self.cancellation.cancel();
        }
    }

    impl ProjectLoader {
        pub fn new(path: PathBuf) -> Self {
            Self {
                path,
                #[cfg(target_os = "android")]
                owner: Arc::default(),
                state: State::Idle,
                import_target: None,
                cancellation: CancelToken::default(),
                forced_versions: Vec::new(),
            }
        }

        pub fn begin(&mut self) -> LoadEvent {
            assert!(
                matches!(self.state, State::Idle),
                "project loader already started"
            );
            match ImportKind::for_path(&self.path) {
                Some(kind @ ImportKind::Kdenlive) => self.start_import(kind, |source| {
                    shrimply_kdenlive_parser::from_file(source).map_err(|error| error.to_string())
                }),
                Some(ImportKind::Otio) => {
                    self.state = State::WaitingForOtioSettings;
                    LoadEvent::ConfigureImport {
                        name: shrimply_media_import::interchange::project_name(
                            None,
                            &self.path,
                            "Imported OTIO",
                        ),
                        tags: Vec::new(),
                        settings: None,
                    }
                }
                Some(kind @ ImportKind::Premiere) => {
                    self.start_import(kind, shrimply_premiere_parser::from_file)
                }
                Some(kind @ ImportKind::FinalCut) => {
                    self.start_import(kind, shrimply_fcpxml_parser::from_file)
                }
                Some(kind @ ImportKind::Xml) => self.start_import(kind, import_xml),
                Some(kind @ ImportKind::Resolve) => {
                    self.start_import(kind, shrimply_resolve_parser::from_file)
                }
                Some(kind @ ImportKind::Vegas) => {
                    self.start_import(kind, shrimply_vegas_parser::from_file)
                }
                None => self.start_native_load(None),
            }
        }

        pub fn confirm_trust(&mut self, kind: Option<shrimply_trust_core::Kind>) -> LoadEvent {
            let State::WaitingForTrust { project, review } =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("trust response without a pending confirmation");
            };
            let Some(kind) = kind else {
                return LoadEvent::Canceled;
            };
            if let Err(body) = review.approve(kind) {
                return self.fail("Could not save trust", body);
            }
            self.finish_native_load(Ok(Some(ProjectValidationOutcome::Valid(project))))
        }

        pub fn configure_import(
            &mut self,
            path: PathBuf,
            name: String,
            tags: Vec<String>,
            (canvas, fps): (CanvasSize, Fraction),
        ) -> LoadEvent {
            self.import_target = Some(ImportTarget { path, name, tags });
            match std::mem::replace(&mut self.state, State::Finished) {
                State::WaitingForOtioSettings => self
                    .start_import(ImportKind::Otio, move |source| {
                        shrimply_otio_parser::from_file(source, canvas, fps)
                    }),
                State::WaitingForDestination(mut request) => {
                    let project = &mut request.project;
                    let changed_rate = project.fps != fps;
                    if let Err(error) = project.set_video_settings(canvas, fps) {
                        return self.fail(request.error_heading, error);
                    }
                    if changed_rate && project.repair_frame_grid() {
                        self.state = State::WaitingForRepair(request);
                        return LoadEvent::ConfirmFrameGridRepair;
                    }
                    self.prepare_destination(request)
                }
                _ => panic!("import settings without a pending import"),
            }
        }

        pub fn confirm_frame_grid_repair(&mut self) -> LoadEvent {
            let State::WaitingForRepair(request) =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("repair response without a pending confirmation");
            };
            self.prepare_destination(request)
        }

        fn prepare_destination(&mut self, mut request: SaveRequest) -> LoadEvent {
            let event = match &request.save_kind {
                SaveKind::Repair => LoadEvent::ChooseDestination {
                    title: "Save Fixed Project",
                    suggested_name: fixed_project_filename(&self.path),
                },
                SaveKind::Import(_) => {
                    if let Some(target) = self.import_target.take() {
                        request.project.name = target.name;
                        request.project.tags = target.tags;
                        return self.save(request, target.path);
                    }
                    LoadEvent::ConfigureImport {
                        name: request.project.name.clone(),
                        tags: request.project.tags.clone(),
                        settings: Some((request.project.canvas_size, request.project.fps)),
                    }
                }
            };
            self.state = State::WaitingForDestination(request);
            event
        }

        pub fn choose_destination(&mut self, destination: Option<PathBuf>) -> LoadEvent {
            let State::WaitingForDestination(request) =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("destination response without a pending request");
            };
            match destination {
                Some(path) => self.save(request, path),
                None => LoadEvent::Canceled,
            }
        }

        fn save(&mut self, request: SaveRequest, destination: PathBuf) -> LoadEvent {
            let SaveRequest {
                project,
                error_heading,
                save_kind,
            } = request;
            let destination = project::with_project_extension(destination);
            let cancellation = self.cancellation.clone();
            self.start_worker(move || {
                let result = match &save_kind {
                    SaveKind::Import(_) => shrimply_media_import::save_interchange_project(
                        &destination,
                        project,
                        cancellation,
                    ),
                    SaveKind::Repair => project::create_project_file(&destination, &project),
                }
                .map(|()| destination);
                Pending::Save {
                    result,
                    error_heading,
                    save_kind,
                }
            });
            LoadEvent::Progress(PROJECT_WRITING)
        }

        pub fn acknowledge_warnings(&mut self) -> LoadEvent {
            let State::WaitingForWarnings(path) =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("warning acknowledgement without pending warnings");
            };
            self.path = path;
            self.start_native_load(None)
        }

        pub fn confirm_version(&mut self, choice: VersionChoice) -> LoadEvent {
            let State::WaitingForVersion(prompt) =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("project loader is not waiting for a version choice");
            };
            let action = match choice {
                VersionChoice::Force if prompt.can_open_anyway() => {
                    self.forced_versions.push(prompt.mismatch);
                    None
                }
                VersionChoice::Force => return LoadEvent::Canceled,
                VersionChoice::Match => {
                    Some(prompt.action.expect("version match action is available"))
                }
            };
            self.start_native_load(action)
        }

        pub fn poll(&mut self) -> Option<LoadEvent> {
            let result = match &self.state {
                State::Working(receiver) => match receiver.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => return None,
                    Err(TryRecvError::Disconnected) => {
                        return Some(self.fail(
                            "Could not open project",
                            "The project worker stopped unexpectedly.".to_string(),
                        ));
                    }
                },
                _ => return None,
            };
            Some(match result {
                Pending::Load(result) => self.finish_native_load(result),
                Pending::Import { kind, result } => self.finish_import(kind, result),
                Pending::Save {
                    result,
                    error_heading,
                    save_kind,
                } => self.finish_save(result, error_heading, save_kind),
            })
        }

        fn fail(&mut self, heading: &'static str, body: String) -> LoadEvent {
            self.state = State::Finished;
            LoadEvent::Error { heading, body }
        }

        fn start_import(
            &mut self,
            kind: ImportKind,
            parse: impl FnOnce(&Path) -> Result<project::InterchangeDocument, String> + Send + 'static,
        ) -> LoadEvent {
            let source = self.path.clone();
            self.start_worker(move || {
                let result = (|| {
                    let path = std::path::absolute(&source).map_err(|error| {
                        format!("Could not resolve {}: {error}", source.display())
                    })?;
                    let import = parse(&path)?;
                    let project = project::from_json_value_with_frame_grid_repair(import.project)?;
                    Ok((project, import.warnings))
                })();
                Pending::Import { kind, result }
            });
            LoadEvent::Progress(IMPORT_READING)
        }

        fn start_native_load(&mut self, action: Option<MatchVersion>) -> LoadEvent {
            let path = self.path.clone();
            let forced = self.forced_versions.clone();
            #[cfg(target_os = "android")]
            let owner = self.owner.clone();
            self.start_worker(move || {
                let result = match attached::open(
                    &path,
                    &forced,
                    action,
                    #[cfg(target_os = "android")]
                    &owner,
                ) {
                    Ok(project) => Ok(project.map(ProjectValidationOutcome::Valid)),
                    Err(error @ OpenError::Failed(_)) => {
                        match project::read_project_for_editor(&path) {
                            Ok(outcome @ ProjectValidationOutcome::FrameGridRepair(_)) => {
                                Ok(Some(outcome))
                            }
                            _ => Err(error),
                        }
                    }
                    Err(error) => Err(error),
                };
                Pending::Load(result)
            });
            LoadEvent::Progress(PROJECT_READING)
        }

        fn start_worker(&mut self, work: impl FnOnce() -> Pending + Send + 'static) {
            let (sender, receiver) = mpsc::sync_channel(1);
            shrimply_rpc::spawn_blocking(move || {
                let _ = sender.send(work());
            });
            self.state = State::Working(receiver);
        }

        fn finish_native_load(
            &mut self,
            result: Result<Option<ProjectValidationOutcome>, OpenError>,
        ) -> LoadEvent {
            match result {
                Ok(Some(ProjectValidationOutcome::Valid(project))) => {
                    let review = match shrimply_trust_core::Review::new(
                        project
                            .executable_sources()
                            .into_iter()
                            .filter(|path| path.is_file()),
                    ) {
                        Ok(review) => review,
                        Err(body) => return self.fail("Could not check source trust", body),
                    };
                    if !review.files.is_empty() {
                        self.state = State::WaitingForTrust {
                            project,
                            review: review.clone(),
                        };
                        return LoadEvent::ConfirmTrust(review);
                    }
                    let path = self.path.clone();
                    attached::activate(&path, &project);
                    self.state = State::Finished;
                    LoadEvent::Ready {
                        project: Box::new(project),
                        forced: std::mem::take(&mut self.forced_versions),
                    }
                }
                Ok(Some(ProjectValidationOutcome::FrameGridRepair(project))) => {
                    self.state = State::WaitingForRepair(SaveRequest {
                        project,
                        error_heading: "Could not fix project",
                        save_kind: SaveKind::Repair,
                    });
                    LoadEvent::ConfirmFrameGridRepair
                }
                Ok(None) => {
                    self.state = State::Finished;
                    LoadEvent::HandedOff
                }
                Err(OpenError::Version(prompt)) => {
                    self.state = State::WaitingForVersion(prompt.clone());
                    LoadEvent::ConfirmVersion(prompt)
                }
                Err(OpenError::Failed(body)) => self.fail("Could not open project", body),
            }
        }

        fn finish_import(
            &mut self,
            kind: ImportKind,
            result: Result<(ProjectValidationOutcome, Vec<String>), String>,
        ) -> LoadEvent {
            let error_heading = kind.error_heading();
            let (outcome, warnings) = match result {
                Ok(result) => result,
                Err(body) => return self.fail(error_heading, body),
            };
            let request = |project| SaveRequest {
                project,
                error_heading,
                save_kind: SaveKind::Import(warnings),
            };
            match outcome {
                ProjectValidationOutcome::Valid(project) => {
                    self.prepare_destination(request(project))
                }
                ProjectValidationOutcome::FrameGridRepair(project) => {
                    self.state = State::WaitingForRepair(request(project));
                    LoadEvent::ConfirmFrameGridRepair
                }
            }
        }

        fn finish_save(
            &mut self,
            result: Result<PathBuf, String>,
            error_heading: &'static str,
            save_kind: SaveKind,
        ) -> LoadEvent {
            match result {
                Ok(path) => match save_kind {
                    SaveKind::Import(warnings) if !warnings.is_empty() => {
                        self.state = State::WaitingForWarnings(path);
                        LoadEvent::ImportWarnings(warnings)
                    }
                    SaveKind::Repair | SaveKind::Import(_) => {
                        self.path = path;
                        self.start_native_load(None)
                    }
                },
                Err(body) => self.fail(error_heading, body),
            }
        }
    }

    fn import_xml(path: &Path) -> Result<project::InterchangeDocument, String> {
        let xml = std::fs::read_to_string(path)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        let xml = roxmltree::Document::parse_with_options(
            &xml,
            roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
        .map_err(|error| format!("Could not parse {}: {error}", path.display()))?;
        match xml.root_element().tag_name().name() {
            "fcpxml" => shrimply_fcpxml_parser::from_document(path, &xml),
            "xmeml" => shrimply_premiere_parser::from_xmeml_document(path, &xml),
            _ => Err("Choose an FCPXML or Final Cut Pro 7 XML timeline.".into()),
        }
    }

    fn fixed_project_filename(source: &Path) -> String {
        let stem = source
            .file_stem()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| "project".into());
        format!(
            "{stem}_{}-fix.shrimp",
            crate::cross_ui::launcher::local_timestamp()
        )
    }
}
