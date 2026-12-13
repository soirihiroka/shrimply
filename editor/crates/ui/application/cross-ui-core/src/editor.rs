use panko_core::Fraction;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editing_runtime::attached;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_editing_runtime::attached::{
    MatchVersion, OpenError, VersionMismatch, VersionPrompt, activate as activate_project_session,
    open as load_project_session,
};
use shrimply_editor_state::{player_state, preferences, preview_focus};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{self, CanvasSize, Project, ProjectValidationOutcome};
#[cfg(target_arch = "wasm32")]
use shrimply_project_document::project::{self, Project};
use shrimply_resource_pipeline::CancelToken;
pub use shrimply_timeline_edit::project_menu;
use shrimply_timeline_edit::selection_state;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

#[cfg(not(target_arch = "wasm32"))]
pub use load::*;
#[cfg(not(target_arch = "wasm32"))]
mod load {
    use super::*;
    pub(super) const PROJECT_READING: &str = "Loading project…";
    pub(super) const PROJECT_WRITING: &str = "Writing Shrimply project…";
    pub(super) const IMPORT_READING: &str = "Reading and converting timeline…";
    pub(super) const IMPORT_SAVING: &str = "Import Timeline as Shrimply Project";

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(super) enum ImportKind {
        Kdenlive,
        Otio,
        Premiere,
        FinalCut,
        Xml,
        Resolve,
    }

    pub(super) const IMPORT_EXTENSIONS: &[(&str, ImportKind)] = &[
        ("kdenlive", ImportKind::Kdenlive),
        ("otio", ImportKind::Otio),
        ("prproj", ImportKind::Premiere),
        ("fcpxml", ImportKind::FinalCut),
        ("fcpxmld", ImportKind::FinalCut),
        ("xml", ImportKind::Xml),
        ("drp", ImportKind::Resolve),
        ("drt", ImportKind::Resolve),
    ];

    pub(crate) fn import_extensions() -> impl Iterator<Item = &'static str> {
        IMPORT_EXTENSIONS.iter().map(|(extension, _)| *extension)
    }

    impl ImportKind {
        pub(super) fn for_path(path: &Path) -> Option<Self> {
            let extension = path.extension()?;
            IMPORT_EXTENSIONS.iter().find_map(|(candidate, kind)| {
                extension.eq_ignore_ascii_case(candidate).then_some(*kind)
            })
        }

        pub(super) fn error_heading(self) -> &'static str {
            match self {
                Self::Kdenlive => "Could not import Kdenlive project",
                Self::Otio => "Could not import OTIO",
                Self::Premiere => "Could not import Premiere Pro project",
                Self::FinalCut => "Could not import FCPXML",
                Self::Xml => "Could not import timeline XML",
                Self::Resolve => "Could not import DaVinci Resolve project",
            }
        }
    }

    #[derive(Debug)]
    pub enum LoadEvent {
        ConfirmTrust(shrimply_trust_core::Review),
        ConfirmVersion(Box<VersionPrompt>),
        ConfirmKdenlive,
        ChooseOtioSettings,
        Progress(&'static str),
        ConfirmFrameGridRepair,
        ChooseDestination {
            title: &'static str,
            suggested_name: String,
        },
        ImportWarnings(Vec<String>),
        Ready {
            path: PathBuf,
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
        Close,
        Force,
        Match,
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditorTitle {
    pub name: String,
    pub text: String,
    pub saving: bool,
    pub save_error: Option<String>,
}

#[derive(Default)]
pub struct SessionUpdate {
    pub audio_playback_stopped: Option<String>,
    pub recording_error: Option<String>,
    pub version_notice: Option<String>,
    pub title: Option<EditorTitle>,
    pub streaming_video: bool,
}

pub struct EditorSession {
    #[cfg(not(target_arch = "wasm32"))]
    history_supported: bool,
    #[cfg(not(target_arch = "wasm32"))]
    editing: RefCell<Option<attached::Editor>>,
    #[cfg(target_os = "android")]
    _owner: shrimply_editing_runtime::embedded::Lease,
    pub project: Rc<RefCell<Project>>,
    pub player_state: player_state::SharedPlayerState,
    #[cfg(not(target_arch = "wasm32"))]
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
    pub fn project_location(&self) -> (&'static str, Option<crate::history::SharedWorkspace>) {
        match crate::history::SharedWorkspace::open(&project::active_project_path()) {
            Ok(Some(workspace)) => ("Host", self.history_supported.then_some(workspace)),
            _ => ("Project File", None),
        }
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

    /// Execute shared menu commands and return window-level requests to the host.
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
            change_history(
                &self.project,
                &self.player_state,
                &self.selection_state,
                redo,
            );
        } else if action == project_menu::Action::Save && cfg!(not(target_arch = "wasm32")) {
            #[cfg(not(target_arch = "wasm32"))]
            self.save()?;
        } else {
            return Ok(Some(action));
        }
        Ok(None)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(project: Project, forced: &[VersionMismatch]) -> Result<Self, String> {
        Self::with_preferences(project, forced, preferences::open_with_defaults())
    }

    pub fn with_preferences(
        project: Project,
        #[cfg(not(target_arch = "wasm32"))] forced: &[VersionMismatch],
        preferences: preferences::SharedPreferences,
    ) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        let playback_performance = shrimply_playback_performance::open(Arc::new(project.clone()));
        let project = Rc::new(RefCell::new(project));
        #[cfg(not(target_arch = "wasm32"))]
        project.borrow().watch_assets()?;
        let player_state = Self::player(&project);
        let pending_cursor = Rc::new(Cell::new(None));
        let cursor_target = pending_cursor.clone();
        let cursor_player = player_state.clone();
        player_state::connect_named(&player_state, "persist project cursor", move |event| {
            if matches!(event, player_state::PlayerEvent::State(_)) {
                cursor_target.set(Some(
                    player_state::snapshot(&cursor_player)
                        .position
                        .max(project::Time::ZERO),
                ));
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        let watched_project = project.clone();
        #[cfg(not(target_arch = "wasm32"))]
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
        #[cfg(not(target_arch = "wasm32"))]
        let preference = preferences::snapshot(&preferences);
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_blender_core::set_binary(preference.blender_binary);
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_audio_engine::pneuma::set_server_url(&preference.compute_server_url);
        #[cfg(not(target_arch = "wasm32"))]
        let audio_levels = Arc::new(shrimply_audio_engine::AudioLevels::default());
        #[cfg(not(target_arch = "wasm32"))]
        let audio_player = connect_audio(&project, &player_state, audio_levels.clone())?;
        let commit_status = Rc::new(RefCell::new(project::CommitStatus::Idle));
        let current_commit_status = commit_status.clone();
        let title_dirty = Rc::new(Cell::new(true));
        let changed_title = title_dirty.clone();
        project::connect_commit_status(move |status| {
            *current_commit_status.borrow_mut() = status;
            changed_title.set(true);
        });
        let project_metadata = {
            let project = project.borrow();
            RefCell::new((project.name.clone(), project.tags.clone()))
        };
        let selection_state = selection_state::new();
        #[cfg(not(target_arch = "wasm32"))]
        let editing = attached::Editor::new(
            &project::active_project_path(),
            project.clone(),
            player_state.clone(),
            selection_state.clone(),
            forced,
        )?;
        Ok(Self {
    #[cfg(not(target_arch = "wasm32"))]
    history_supported: !forced.iter().any(|mismatch| {
        matches!(mismatch, VersionMismatch::Remote { service, .. } if !service.supports_history())
    }),
            #[cfg(not(target_arch = "wasm32"))]
            editing: RefCell::new(Some(editing)),
            #[cfg(target_os = "android")]
            _owner: shrimply_editing_runtime::embedded::Lease::open(&project::active_project_path())?,
            project,
            player_state,
            #[cfg(not(target_arch = "wasm32"))]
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
            project_metadata,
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
        let streaming_video = {
            let mut coordinator = self.live_coordinator.borrow_mut();
            let coordinator = coordinator
                .as_mut()
                .expect("active editor has a live coordinator");
            coordinator.poll(&self.project, &self.player_state, &self.selection_state);
            coordinator.is_streaming_video()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let audio_playback_stopped = self.audio_player.take_failure();
        #[cfg(not(target_arch = "wasm32"))]
        if audio_playback_stopped.is_some() {
            player_state::set_playing(&self.player_state, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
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
        {
            let project = self.project.borrow();
            let mut metadata = self.project_metadata.borrow_mut();
            if metadata.0 != project.name || metadata.1 != project.tags {
                #[cfg(not(target_arch = "wasm32"))]
                if let Err(error) = shrimply_project_service::catalog::register(
                    &project::active_project_path(),
                    &project,
                ) {
                    tracing::warn!(%error, "could not register project");
                }
                if metadata.0 != project.name {
                    self.title_dirty.set(true);
                }
                *metadata = (project.name.clone(), project.tags.clone());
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
            recording_error: shrimply_editor_state::live_state::take_recording_error(),
            #[cfg(not(target_arch = "wasm32"))]
            version_notice,
            title: self.title_dirty.replace(false).then(|| self.title()),
            #[cfg(not(target_arch = "wasm32"))]
            streaming_video,
            #[cfg(target_arch = "wasm32")]
            audio_playback_stopped: None,
            #[cfg(target_arch = "wasm32")]
            version_notice: None,
            #[cfg(target_arch = "wasm32")]
            streaming_video: false,
        }
    }

    pub fn title(&self) -> EditorTitle {
        let project = self.project.borrow();
        let status = self.commit_status.borrow();
        #[cfg(not(target_arch = "wasm32"))]
        if !matches!(*status, project::CommitStatus::SaveFailed(_))
            && let Some(error) = self.sync_error.borrow().as_ref()
        {
            return editor_title(
                &project.name,
                &project::CommitStatus::SaveFailed(error.clone()),
            );
        }
        editor_title(&project.name, &status)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) -> Result<(), String> {
        project::save()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn close(&self) -> Result<(), String> {
        project::shutdown_history()?;
        self.live_coordinator.borrow_mut().take();
        self.editing.borrow_mut().take();
        self.audio_player.stop();
        project::clear_project_file_locks();
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_as(&self, path: PathBuf) -> Result<PathBuf, String> {
        let path = project::with_project_extension(path);
        let current = project::active_project_path();
        if project::normalized_project_path(&path) == project::normalized_project_path(&current) {
            self.save()?;
            return Ok(current);
        }
        project::flush_history()?;
        let source = self.project.borrow().clone();
        attached::save_copy(&path, &source)?;
        // Android's embedded owner serves one project until the editor closes.
        #[cfg(target_os = "android")]
        shrimply_project_service::catalog::register(&path, &source)?;
        #[cfg(not(target_os = "android"))]
        {
            let mut candidate = load_project_session(&path, &[], None)
                .map_err(|error| error.to_string())?
                .expect("opening a new copy cannot relaunch the editor");
            candidate.copy_view_state_from(&source);
            let editing = attached::Editor::new(
                &path,
                self.project.clone(),
                self.player_state.clone(),
                self.selection_state.clone(),
                &[],
            )?;
            project::shutdown_history()?;
            activate_project_session(&path, &candidate);
            *self.project.borrow_mut() = candidate;
            self.editing.replace(Some(editing));
            player_state::set_collaborators(&self.player_state, Vec::new());
            let project = self.project.borrow();
            if let Err(error) = shrimply_project_service::catalog::register(&path, &project) {
                tracing::warn!(%error, "could not register project");
            }
            drop(project);
            player_state::refresh_project(
                &self.player_state,
                player_state::ProjectChange {
                    inspector: true,
                    audio_waveforms: true,
                    ..Default::default()
                },
            );
        }
        Ok(path)
    }
}

pub use shrimply_editor_state::change_history;

#[cfg(not(target_arch = "wasm32"))]
pub use storage::*;
#[cfg(not(target_arch = "wasm32"))]
mod storage {
    use super::*;
    pub fn suggested_save_as_path() -> PathBuf {
        let current = project::active_project_path();
        if shrimply_project_service::SharedWorkspace::open(&current)
            .is_ok_and(|workspace| workspace.is_some())
        {
            let name = project::committed_project().map_or_else(
                || "project".into(),
                |project| project::creation::filename_stem(&project.name),
            );
            let directory = glib::user_special_dir(glib::UserDirectory::Documents)
                .unwrap_or_else(glib::home_dir);
            return directory.join(format!("{name} copy.shrimp"));
        }
        let name = current
            .file_stem()
            .and_then(|name| name.to_str())
            .map(|name| format!("{name} copy.shrimp"))
            .unwrap_or_else(|| "project copy.shrimp".into());
        current.with_file_name(name)
    }
}
fn editor_title(project_name: &str, status: &project::CommitStatus) -> EditorTitle {
    let text = match status {
        project::CommitStatus::InProgress(action) => shrimply_i18n::text_args(
            "%{project} — %{action}",
            &[
                ("project", project_name.to_owned()),
                ("action", shrimply_i18n::text(action).into_owned()),
            ],
        ),
        project::CommitStatus::SavePending => shrimply_i18n::text_args(
            "%{project} — Unsaved",
            &[("project", project_name.to_owned())],
        ),
        project::CommitStatus::Saving => shrimply_i18n::text_args(
            "%{project} — Saving",
            &[("project", project_name.to_owned())],
        ),
        project::CommitStatus::SaveFailed(_) => shrimply_i18n::text_args(
            "%{project} — Unsaved — Save failed",
            &[("project", project_name.to_owned())],
        ),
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
pub use files::*;
#[cfg(not(target_arch = "wasm32"))]
mod files {
    use super::*;
    impl Drop for EditorSession {
        fn drop(&mut self) {
            self.audio_player.stop();
        }
    }

    enum SaveKind {
        Repair,
        Import(Vec<String>),
    }

    enum Pending {
        Load(Result<Option<ProjectValidationOutcome>, OpenError>),
        Import {
            kind: ImportKind,
            source: PathBuf,
            result: Result<(project::ProjectValidationOutcome, Vec<String>), String>,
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
        WaitingForKdenlive,
        WaitingForOtioSettings,
        WaitingForVersion(Box<VersionPrompt>),
        Working(Receiver<Pending>),
        WaitingForRepair {
            source: PathBuf,
            project: Project,
            error_heading: &'static str,
            save_kind: SaveKind,
        },
        WaitingForDestination {
            project: Project,
            error_heading: &'static str,
            save_kind: SaveKind,
        },
        WaitingForWarnings {
            path: PathBuf,
        },
        Finished,
    }

    pub struct ProjectLoader {
        #[cfg(target_os = "android")]
        owner: Arc<std::sync::OnceLock<shrimply_editing_runtime::embedded::Lease>>,
        path: PathBuf,
        state: State,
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
                Some(ImportKind::Kdenlive) => {
                    self.state = State::WaitingForKdenlive;
                    LoadEvent::ConfirmKdenlive
                }
                Some(ImportKind::Otio) => {
                    self.state = State::WaitingForOtioSettings;
                    LoadEvent::ChooseOtioSettings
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
                None => {
                    self.start_native_load(None);
                    LoadEvent::Progress(PROJECT_READING)
                }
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
                return LoadEvent::Error {
                    heading: "Could not save trust",
                    body,
                };
            }
            self.finish_native_load(Ok(Some(ProjectValidationOutcome::Valid(project))))
        }

        pub fn confirm_kdenlive(&mut self, convert: bool) -> LoadEvent {
            assert!(
                matches!(self.state, State::WaitingForKdenlive),
                "Kdenlive response without a pending confirmation"
            );
            if !convert {
                self.state = State::Finished;
                return LoadEvent::Canceled;
            }
            self.start_import(ImportKind::Kdenlive, |source| {
                shrimply_kdenlive_parser::from_file(source).map_err(|error| error.to_string())
            })
        }

        pub fn choose_otio_settings(
            &mut self,
            settings: Option<(CanvasSize, Fraction)>,
        ) -> LoadEvent {
            assert!(
                matches!(self.state, State::WaitingForOtioSettings),
                "OTIO settings without a pending request"
            );
            let Some((canvas_size, fps)) = settings else {
                self.state = State::Finished;
                return LoadEvent::Canceled;
            };
            self.start_import(ImportKind::Otio, move |source| {
                shrimply_otio_parser::from_file(source, canvas_size, fps)
            })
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
                Pending::Import {
                    kind,
                    source,
                    result,
                }
            });
            LoadEvent::Progress(IMPORT_READING)
        }

        pub fn confirm_frame_grid_repair(&mut self, repair: bool) -> LoadEvent {
            let state = std::mem::replace(&mut self.state, State::Finished);
            let State::WaitingForRepair {
                source,
                project,
                error_heading,
                save_kind,
            } = state
            else {
                panic!("repair response without a pending confirmation");
            };
            if !repair {
                return LoadEvent::Canceled;
            }
            let (title, suggested_name) = match &save_kind {
                SaveKind::Repair => ("Save Fixed Project", fixed_project_filename(&source)),
                SaveKind::Import(_) => (IMPORT_SAVING, imported_project_filename(&source)),
            };
            self.state = State::WaitingForDestination {
                project,
                error_heading,
                save_kind,
            };
            LoadEvent::ChooseDestination {
                title,
                suggested_name,
            }
        }

        pub fn choose_destination(&mut self, destination: Option<PathBuf>) -> LoadEvent {
            let state = std::mem::replace(&mut self.state, State::Finished);
            let State::WaitingForDestination {
                project,
                error_heading,
                save_kind,
            } = state
            else {
                panic!("destination response without a pending request");
            };
            let Some(destination) = destination else {
                return LoadEvent::Canceled;
            };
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
            let state = std::mem::replace(&mut self.state, State::Finished);
            let State::WaitingForWarnings { path } = state else {
                panic!("warning acknowledgement without pending warnings");
            };
            self.path = path;
            self.start_native_load(None);
            LoadEvent::Progress(PROJECT_READING)
        }

        pub fn poll(&mut self) -> Option<LoadEvent> {
            let result = match &self.state {
                State::Working(receiver) => match receiver.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => return None,
                    Err(TryRecvError::Disconnected) => {
                        self.state = State::Finished;
                        return Some(LoadEvent::Error {
                            heading: "Could not open project",
                            body: "The project worker stopped unexpectedly.".to_string(),
                        });
                    }
                },
                _ => return None,
            };
            Some(match result {
                Pending::Load(result) => self.finish_native_load(result),
                Pending::Import {
                    kind,
                    source,
                    result,
                } => self.finish_import(kind, source, result),
                Pending::Save {
                    result,
                    error_heading,
                    save_kind,
                } => self.finish_save(result, error_heading, save_kind),
            })
        }

        pub fn confirm_version(&mut self, choice: VersionChoice) -> LoadEvent {
            let State::WaitingForVersion(prompt) =
                std::mem::replace(&mut self.state, State::Finished)
            else {
                panic!("project loader is not waiting for a version choice");
            };
            let action = match choice {
                VersionChoice::Close => return LoadEvent::Canceled,
                VersionChoice::Force if prompt.can_open_anyway() => {
                    self.forced_versions.push(prompt.mismatch);
                    None
                }
                VersionChoice::Force => return LoadEvent::Canceled,
                VersionChoice::Match => {
                    Some(prompt.action.expect("version match action is available"))
                }
            };
            self.start_native_load(action);
            LoadEvent::Progress(PROJECT_READING)
        }

        fn start_native_load(&mut self, action: Option<MatchVersion>) {
            let path = self.path.clone();
            let forced = self.forced_versions.clone();
            #[cfg(target_os = "android")]
            let owner = self.owner.clone();
            self.start_worker(move || {
                let result = match load_project_session(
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
        }

        fn start_worker(&mut self, work: impl FnOnce() -> Pending + Send + 'static) {
            let (sender, receiver) = mpsc::sync_channel(1);
            thread::spawn(move || {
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
                    let review =
                        match shrimply_trust_core::Review::new(project.executable_sources()) {
                            Ok(review) => review,
                            Err(body) => {
                                self.state = State::Finished;
                                return LoadEvent::Error {
                                    heading: "Could not check source trust",
                                    body,
                                };
                            }
                        };
                    if !review.files.is_empty() {
                        self.state = State::WaitingForTrust {
                            project,
                            review: review.clone(),
                        };
                        return LoadEvent::ConfirmTrust(review);
                    }
                    let path = self.path.clone();
                    activate_project_session(&path, &project);
                    self.state = State::Finished;
                    LoadEvent::Ready {
                        path,
                        project: Box::new(project),
                        forced: std::mem::take(&mut self.forced_versions),
                    }
                }
                Ok(Some(ProjectValidationOutcome::FrameGridRepair(project))) => {
                    self.state = State::WaitingForRepair {
                        source: self.path.clone(),
                        project,
                        error_heading: "Could not fix project",
                        save_kind: SaveKind::Repair,
                    };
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
                Err(OpenError::Failed(body)) => {
                    self.state = State::Finished;
                    LoadEvent::Error {
                        heading: "Could not open project",
                        body,
                    }
                }
            }
        }

        fn finish_import(
            &mut self,
            kind: ImportKind,
            source: PathBuf,
            result: Result<(project::ProjectValidationOutcome, Vec<String>), String>,
        ) -> LoadEvent {
            let error_heading = kind.error_heading();
            let (outcome, warnings) = match result {
                Ok(result) => result,
                Err(body) => {
                    self.state = State::Finished;
                    return LoadEvent::Error {
                        heading: error_heading,
                        body,
                    };
                }
            };
            let save_kind = SaveKind::Import(warnings);
            match outcome {
                project::ProjectValidationOutcome::Valid(project) => {
                    self.state = State::WaitingForDestination {
                        project,
                        error_heading,
                        save_kind,
                    };
                    LoadEvent::ChooseDestination {
                        title: IMPORT_SAVING,
                        suggested_name: imported_project_filename(&source),
                    }
                }
                project::ProjectValidationOutcome::FrameGridRepair(project) => {
                    self.state = State::WaitingForRepair {
                        source,
                        project,
                        error_heading,
                        save_kind,
                    };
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
                        self.state = State::WaitingForWarnings { path };
                        LoadEvent::ImportWarnings(warnings)
                    }
                    SaveKind::Repair | SaveKind::Import(_) => {
                        self.path = path;
                        self.start_native_load(None);
                        LoadEvent::Progress(PROJECT_READING)
                    }
                },
                Err(body) => {
                    self.state = State::Finished;
                    LoadEvent::Error {
                        heading: error_heading,
                        body,
                    }
                }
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

    fn imported_project_filename(source: &Path) -> String {
        source
            .file_stem()
            .map(|name| format!("{}.shrimp", name.to_string_lossy()))
            .unwrap_or_else(|| "imported.shrimp".to_string())
    }

    fn fixed_project_filename(source: &Path) -> String {
        let stem = source
            .file_stem()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| "project".into());
        let timestamp = glib::DateTime::now_local()
            .and_then(|time| time.format("%Y-%m-%d_%H-%M-%S"))
            .map(|value| value.to_string())
            .unwrap_or_else(|_| "unknown-time".to_string());
        format!("{stem}_{timestamp}-fix.shrimp")
    }
}

impl EditorSession {
    fn player(project: &Rc<RefCell<Project>>) -> player_state::SharedPlayerState {
        let (duration, frame_rate, cursor_position) = {
            let project = project.borrow();
            (project.duration(), project.fps, project.cursor_position)
        };
        let player_state = player_state::new(duration, frame_rate);
        if let Some(position) = cursor_position {
            player_state::seek_time(&player_state, position.max(project::Time::ZERO));
        }
        player_state
    }
}
