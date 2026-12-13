use std::{
    borrow::Cow,
    collections::VecDeque,
    ops::Range,
    path::{Path, PathBuf},
};

#[cfg(not(target_arch = "wasm32"))]
use shrimply_editing_api::imports::{self, ImportPreparation, PreparedEdit};

use shrimply_project_document::project::{
    self, AssetOrigin, CanvasSize, Project, ProjectChanges, Time,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_service::{
    SharedWorkspace, blob_digest,
    file_sync::{Binding, Resolution, Status, Store, same_extension},
};

use crate::{
    ActionButtonStyle, ControlKind, InspectorControl, InspectorControlAction, InspectorSection,
};

pub fn media_bin(project: &Project) -> InspectorSection {
    use shrimply_media_import::{FileKind, VisualMediaKind, file_kind};

    let mut controls = vec![
        InspectorControl::new(ControlKind::Action, "", "Import File…")
            .action(InspectorControlAction::AddBinFile)
            .action_style(ActionButtonStyle::Flat),
        InspectorControl::new(ControlKind::Action, "", "New Ebi File")
            .action(InspectorControlAction::CreateEbiBinFile)
            .action_style(ActionButtonStyle::Flat),
    ];
    let project = project.indexed_assets().unwrap_or(Cow::Borrowed(project));
    #[cfg(not(target_arch = "wasm32"))]
    let sync_store = sync_store();
    let mut paths = project
        .asset_files
        .keys()
        .map(String::as_str)
        .chain(project.text_files.iter().map(|(path, _)| path))
        .collect::<Vec<_>>();
    paths.sort_unstable();
    let empty = paths.is_empty();
    for path in paths {
        let asset = project.asset_files.get(path);
        let kind = file_kind(asset.map_or(Path::new(path), project::Asset::path));
        let insertable = match kind {
            Some(FileKind::Visual(VisualMediaKind::Ebi)) => true,
            Some(FileKind::Audio | FileKind::Vtt | FileKind::Visual(_)) => {
                project.asset_files.contains_key(path)
            }
            _ => false,
        };
        let available = asset.is_none_or(|asset| asset.is_bound() || asset.path().is_file());
        let insertable = insertable && available;
        let (icon, origin) = match project.asset_origin(path) {
            AssetOrigin::Recording => (
                "audio-input-microphone-symbolic",
                shrimply_i18n::text("Recording").into_owned(),
            ),
            AssetOrigin::Internet { url } => ("cloud-symbolic", url.clone()),
            AssetOrigin::Imported => (
                match kind {
                    Some(FileKind::Audio) => "sound-symbolic",
                    Some(FileKind::RemuxToMp4 | FileKind::Visual(VisualMediaKind::Video)) => {
                        "clapper-symbolic"
                    }
                    Some(FileKind::Visual(VisualMediaKind::Ebi | VisualMediaKind::Manim)) => {
                        "code-symbolic"
                    }
                    Some(FileKind::Visual(_)) => "image-symbolic",
                    Some(FileKind::Vtt) => "media-view-subtitles-symbolic",
                    None => "text-x-generic-symbolic",
                },
                shrimply_i18n::text(if asset.is_some() {
                    "Imported file"
                } else {
                    "Embedded text"
                })
                .into_owned(),
            ),
        };
        let mut control = InspectorControl::new(ControlKind::ReadOnly, path, path)
            .value(if available { "" } else { "Unavailable" })
            .read_only();
        #[cfg(not(target_arch = "wasm32"))]
        if available
            && asset.is_some()
            && let Some(binding) = sync_store
                .as_ref()
                .and_then(|(_, store)| store.read(project.asset_id(path)).ok().flatten())
        {
            control.value = binding.status.label().into();
        }
        if insertable {
            control = control.drag_payload(shrimply_editing_api::bin_drag::bin_drag_payload(path));
        }
        control.prefix_icon = icon.into();
        if project.text_files.get(path).is_some() {
            control.media_access = Some(("changes-allow-symbolic", "Read/write"));
        }
        control.tooltip = origin;
        controls.push(control);
    }
    if empty {
        controls
            .push(InspectorControl::new(ControlKind::ReadOnly, "", "No project files").read_only());
    }
    InspectorSection { controls }
}

#[derive(Clone)]
pub struct MediaFileProperties {
    pub path: String,
    pub selection: Range<usize>,
    pub fields: Vec<(&'static str, String)>,
    pub rename_token: String,
    pub replacement_files: Option<Vec<String>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub sync: Option<MediaFileSync>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct MediaFileSync {
    project: PathBuf,
    store: Store,
    id: uuid::Uuid,
    pub name: PathBuf,
    pub binding: Option<Binding>,
}

#[derive(Clone, Copy)]
pub enum MediaSyncAction {
    Enable,
    ChangeLocation,
    Locate,
    Show,
    Stop,
    KeepLocal,
    UseServer,
}

impl MediaSyncAction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enable => "Sync on This Device…",
            Self::ChangeLocation => "Change Sync Location…",
            Self::Locate => "Locate File…",
            Self::Show => "Show in Folder",
            Self::Stop => "Stop Syncing on This Device",
            Self::KeepLocal => "Use Local Version",
            Self::UseServer => "Use Server Version",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaFileSync {
    pub fn actions(&self) -> Vec<MediaSyncAction> {
        use MediaSyncAction::*;
        let Some(binding) = &self.binding else {
            return vec![Enable];
        };
        match &binding.status {
            Status::Conflict { .. } => vec![KeepLocal, UseServer, ChangeLocation, Show, Stop],
            Status::Missing => vec![Locate, ChangeLocation, Stop],
            Status::Uploading | Status::Downloading => vec![Show],
            _ => vec![Show, ChangeLocation, Stop],
        }
    }

    pub fn select_location(&self, path: &Path) -> Result<(), String> {
        self.check_project()?;
        if !same_extension(path, &self.name) {
            return Err(format!(
                "Choose a file with the same extension as {}",
                self.name.display()
            ));
        }
        self.store.select_location(self.id, path)
    }

    pub fn update(&self, action: MediaSyncAction) -> Result<(), String> {
        self.check_project()?;
        match action {
            MediaSyncAction::Stop => self.store.stop(self.id),
            MediaSyncAction::KeepLocal | MediaSyncAction::UseServer => {
                let binding = self
                    .binding
                    .as_ref()
                    .ok_or("File sync is disabled on this device")?;
                let resolution = if matches!(action, MediaSyncAction::KeepLocal) {
                    Resolution::KeepLocal
                } else {
                    Resolution::UseServer
                };
                self.store.resolve(self.id, &binding.status, resolution)
            }
            _ => Err("Choose a sync location or open the local file's folder".into()),
        }
    }

    fn check_project(&self) -> Result<(), String> {
        if project::active_project_path() == self.project {
            Ok(())
        } else {
            Err("The project changed while choosing the sync location".into())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_store() -> Option<(PathBuf, Store)> {
    let path = project::active_project_path();
    let workspace = SharedWorkspace::open(&path).ok()??;
    Some((path, Store::new(workspace.link())))
}

type MediaFileIdentity = (Option<PathBuf>, Option<String>);
type MediaFileToken = (PathBuf, String, MediaFileIdentity);

fn media_file_identity(project: &Project, path: &str) -> Result<MediaFileIdentity, String> {
    let backing = project
        .asset_files
        .get(path)
        .map(|asset| asset.path().to_owned());
    let digest = project.text_files.get(path).map(project::text_digest);
    if backing.is_none() && digest.is_none() {
        return Err(format!("Project file {path:?} no longer exists"));
    }
    Ok((backing, digest))
}

fn media_file_target(token: &str) -> Result<(String, MediaFileIdentity), String> {
    let (document_path, path, identity): MediaFileToken =
        serde_json::from_str(token).map_err(|_| "Invalid project file selection")?;
    if document_path != project::active_project_path() {
        return Err("The active project changed".into());
    }
    Ok((path, identity))
}

fn verify_media_file(
    project: &Project,
    path: &str,
    identity: &MediaFileIdentity,
) -> Result<(), String> {
    if &media_file_identity(project, path)? != identity {
        return Err("The project file changed. Reopen its properties to edit it.".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum BinAction {
    Add,
    Replace,
}

#[cfg(not(target_arch = "wasm32"))]
type BinPreparation = (PreparedEdit, Vec<imports::BinFileStamp>);
#[cfg(not(target_arch = "wasm32"))]
type BinEdit = Box<dyn FnOnce(Project, &Path, Time) -> Result<BinPreparation, String> + Send>;
#[cfg(not(target_arch = "wasm32"))]
type PreparedBinEdit =
    ImportPreparation<(PreparedEdit, ProjectChanges, Vec<imports::BinFileStamp>)>;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct BinImports {
    project_path: Option<PathBuf>,
    queued: VecDeque<(BinAction, BinEdit)>,
    active: Option<(BinAction, PreparedBinEdit)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl BinImports {
    fn queue(&mut self, action: BinAction, prepare: BinEdit) {
        let path = shrimply_project_document::project::active_project_path();
        if self.project_path.as_ref() != Some(&path) {
            *self = Self {
                project_path: Some(path),
                ..Self::default()
            };
        }
        self.queued.push_back((action, prepare));
    }
}

impl crate::InspectorController {
    pub fn media_file_properties(&self, path: &str) -> Result<MediaFileProperties, String> {
        let project = self.project.borrow();
        let project = project.indexed_assets()?;
        let identity = media_file_identity(&project, path)?;
        let rename_token =
            serde_json::to_string(&(project::active_project_path(), path, &identity))
                .map_err(|error| error.to_string())?;
        let name_start = path.rfind('/').map_or(0, |index| index + 1);
        let name = &path[name_start..];
        let stem = Path::new(name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(name);
        let asset = project.asset_files.get(path);
        let kind = asset
            .map_or(Path::new(path), project::Asset::path)
            .extension()
            .and_then(|part| part.to_str())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| shrimply_i18n::text("File").into_owned());
        let source = project.asset_origin(path);
        let mut fields = vec![
            ("File type", kind),
            (
                "Source",
                shrimply_i18n::text(match source {
                    AssetOrigin::Recording => "Recording",
                    AssetOrigin::Internet { .. } => "Internet",
                    AssetOrigin::Imported if asset.is_none() => "Embedded text",
                    AssetOrigin::Imported => "Imported file",
                })
                .into_owned(),
            ),
            (
                "Storage",
                shrimply_i18n::text(match asset {
                    Some(asset) if asset.has_bound_reader() => "Project server",
                    Some(_) => "Local file",
                    None => "Embedded text",
                })
                .into_owned(),
            ),
            (
                "Access",
                shrimply_i18n::text(if asset.is_some() {
                    "Read-only"
                } else {
                    "Read/write"
                })
                .into_owned(),
            ),
        ];
        if let AssetOrigin::Internet { url } = source {
            fields.push(("Source URL", url.clone()));
        }
        #[cfg(target_arch = "wasm32")]
        let replacement_files = None;
        #[cfg(not(target_arch = "wasm32"))]
        let replacement_files = asset
            .filter(|asset| asset.has_bound_reader() || project::session_is_attached())
            .map(|asset| {
                project
                    .asset_files
                    .iter()
                    .filter(|(_, other)| {
                        other.has_bound_reader()
                            && other.path() != asset.path()
                            && imports::bin_file_accepts_source(asset.path(), other.path())
                    })
                    .map(|(key, _)| key.clone())
                    .collect()
            });
        #[cfg(not(target_arch = "wasm32"))]
        let original = project.asset_originals.get(path).or(asset);
        #[cfg(not(target_arch = "wasm32"))]
        let sync = if let Some(original) =
            original.filter(|asset| blob_digest(asset.path()).is_some())
            && let Some((document, store)) = sync_store()
        {
            let id = project.asset_id(path);
            let binding = store.read(id)?;
            let mut name = PathBuf::from(name);
            name.set_extension(original.path().extension().unwrap_or_default());
            fields.push((
                "Sync",
                binding.as_ref().map_or_else(
                    || shrimply_i18n::text("Sync off on this device").into_owned(),
                    |binding| shrimply_i18n::text(binding.status.label()).into_owned(),
                ),
            ));
            if let Some(binding) = &binding {
                fields.push(("Local path", binding.path.display().to_string()));
                if let Status::Error(error) = &binding.status {
                    fields.push(("Sync error", error.clone()));
                }
            }
            Some(MediaFileSync {
                project: document,
                store,
                id,
                name,
                binding,
            })
        } else {
            None
        };
        Ok(MediaFileProperties {
            path: path.to_owned(),
            selection: name_start..name_start + stem.len(),
            fields,
            rename_token,
            replacement_files,
            #[cfg(not(target_arch = "wasm32"))]
            sync,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn rename_media_file(&self, rename_token: &str, new_path: &str) -> Result<(), String> {
        let (path, identity) = media_file_target(rename_token)?;
        if self.control_edit_active() {
            return Err("Finish the current control gesture before renaming a project file".into());
        }
        let project = {
            let project = self.project.borrow();
            project.indexed_assets()?.into_owned()
        };
        verify_media_file(&project, &path, &identity)?;
        if path == new_path {
            return Ok(());
        }
        let edit = imports::rename_bin_file(project, &path, new_path)?;
        self.commit_bin_edit(edit, "Rename project file", false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn replace_media_file_from<S: AsRef<Path> + Send + 'static>(
        &self,
        rename_token: &str,
        source: impl FnOnce() -> Result<S, String> + Send + 'static,
    ) -> Result<(), String> {
        self.queue_bin_replacement(rename_token, move |project, path, document, duration| {
            let source = source()?;
            let edit = imports::replace_bin_local_file(
                project,
                path,
                source.as_ref(),
                document,
                duration,
            )?;
            Ok((edit, Vec::new()))
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn replace_media_file_with_blob(
        &self,
        rename_token: &str,
        source_key: &str,
    ) -> Result<(), String> {
        let source_key = source_key.to_owned();
        self.queue_bin_replacement(rename_token, move |project, path, _, duration| {
            let source = imports::BinFileStamp::new(&project, source_key.clone());
            let edit = imports::replace_bin_with_blob(project, path, &source_key, duration)?;
            Ok((edit, vec![source]))
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn queue_bin_replacement(
        &self,
        rename_token: &str,
        prepare: impl FnOnce(Project, &str, &Path, Time) -> Result<BinPreparation, String>
        + Send
        + 'static,
    ) -> Result<(), String> {
        let (path, identity) = media_file_target(rename_token)?;
        self.bin_imports.borrow_mut().queue(
            BinAction::Replace,
            Box::new(move |mut project, document, duration| {
                project.index_assets()?;
                verify_media_file(&project, &path, &identity)?;
                let target = imports::BinFileStamp::for_replacement(&project, path.clone());
                let (edit, mut sources) = prepare(project, &path, document, duration)?;
                sources.push(target);
                Ok((edit, sources))
            }),
        );
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_bin_files<S: AsRef<Path> + Send + 'static>(
        &self,
        files: Vec<S>,
    ) -> Result<(), String> {
        self.add_bin_files_from(move || Ok(files))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_bin_files_from<S: AsRef<Path> + Send + 'static>(
        &self,
        files: impl FnOnce() -> Result<Vec<S>, String> + Send + 'static,
    ) -> Result<(), String> {
        if self.target() != crate::InspectorTarget::MediaBin {
            return Err("Open the Media Bin before importing files".into());
        }
        self.bin_imports.borrow_mut().queue(
            BinAction::Add,
            Box::new(move |project, path, duration| {
                imports::add_bin_files(project, &files()?, path, duration)
                    .map(|edit| (edit, Vec::new()))
            }),
        );
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_bin_import(&self) -> Option<Result<(), String>> {
        if self.control_edit_active() {
            return None;
        }
        let mut imports = self.bin_imports.borrow_mut();
        let path = imports.project_path.clone()?;
        if path != shrimply_project_document::project::active_project_path() {
            *imports = BinImports::default();
            return None;
        }
        if let Some((action, active)) = &imports.active {
            let result = active.poll()?;
            let action = *action;
            imports.active = None;
            drop(imports);
            let result = result.and_then(|(mut edit, changes, sources)| {
                {
                    let project = self.project.borrow();
                    for source in sources {
                        source.verify(&project)?;
                    }
                    let mut candidate =
                        changes.apply(&project).map_err(|error| error.to_string())?;
                    candidate.asset_import_sources =
                        std::mem::take(&mut edit.project.asset_import_sources);
                    edit.project = candidate;
                    edit.project.asset_source_revision = project.asset_source_revision;
                }
                self.commit_bin_edit(
                    edit,
                    match action {
                        BinAction::Add => "Add to Media Bin",
                        BinAction::Replace => "Replace project file source",
                    },
                    action != BinAction::Add,
                )
            });
            return Some(result);
        }
        let (action, prepare) = imports.queued.pop_front()?;
        let project = self.project.borrow().clone();
        let duration = self.bin_default_duration();
        match ImportPreparation::start(move || {
            let (edit, sources) = prepare(project.clone(), &path, duration)?;
            let changes = ProjectChanges::between(&project, &edit.project)
                .map_err(|error| error.to_string())?;
            Ok((edit, changes, sources))
        }) {
            Ok(active) => {
                imports.active = Some((action, active));
                None
            }
            Err(error) => Some(Err(error)),
        }
    }

    pub(crate) fn create_ebi_bin_file(&self) -> Result<(), String> {
        let mut project = self.project.borrow().clone();
        shrimply_editing_api::ebi_files::create(&mut project)?;
        project::commit_edit_checked(&project, "New Ebi File")?;
        self.apply_bin_edit(project, false);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn bin_default_duration(&self) -> Time {
        use shrimply_editor_state::preferences;
        self.preferences
            .as_ref()
            .map_or(preferences::DEFAULT_VISUAL_DURATION, |value| {
                preferences::snapshot(value).default_visual_duration
            })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn commit_bin_edit(
        &self,
        edit: shrimply_editing_api::imports::PreparedEdit,
        label: &str,
        timeline: bool,
    ) -> Result<(), String> {
        self.apply_bin_edit(edit.commit(label)?, timeline);
        Ok(())
    }

    fn apply_bin_edit(&self, project: Project, timeline: bool) {
        let duration = timeline.then(|| project.duration());
        let video = timeline
            || project
                .video_items()
                .any(|clip| clip.project_text_path().is_some());
        self.project.replace(project);
        shrimply_editor_state::player_state::refresh_project(
            &self.player_state,
            shrimply_editor_state::player_state::ProjectChange {
                duration,
                audio: timeline,
                audio_beats: timeline,
                audio_waveforms: timeline,
                video,
                captions: timeline,
                inspector: true,
                ..Default::default()
            },
        );
    }
}

pub use shrimply_project_document::project::{MAX_CANVAS_DIMENSION, MIN_CANVAS_DIMENSION};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectPresentation {
    pub name: String,
    pub tags: Vec<String>,
    pub canvas_size: CanvasSize,
    pub frame_rate: panko_core::Fraction,
    pub video_track_count: usize,
    pub audio_track_count: usize,
    pub caption_track_count: usize,
    pub duration: Time,
    pub location: ProjectLocation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectLocation {
    File(PathBuf),
    Host(String),
}

impl ProjectPresentation {
    pub fn stats(&self) -> [crate::InspectorDetail; 2] {
        [
            crate::InspectorDetail {
                label: "Tracks",
                value: [
                    (
                        self.video_track_count,
                        "1 video track",
                        "%{count} video tracks",
                    ),
                    (
                        self.audio_track_count,
                        "1 audio track",
                        "%{count} audio tracks",
                    ),
                    (
                        self.caption_track_count,
                        "1 caption track",
                        "%{count} caption tracks",
                    ),
                ]
                .map(|(count, singular, plural)| {
                    if count == 1 {
                        shrimply_i18n::text(singular).into_owned()
                    } else {
                        shrimply_i18n::text_args(plural, &[("count", count.to_string())])
                    }
                })
                .join(", "),
            },
            crate::InspectorDetail {
                label: "Duration",
                value: shrimply_project_document::time_format::project_duration(self.duration),
            },
        ]
    }

    pub fn details(&self) -> Vec<crate::InspectorDetail> {
        let (label, value) = match &self.location {
            ProjectLocation::File(path) => ("Project File", path.to_string_lossy().into_owned()),
            ProjectLocation::Host(host) => ("Host", host.clone()),
        };
        let [tracks, duration] = self.stats();
        vec![tracks, duration, crate::InspectorDetail { label, value }]
    }
}

pub fn presentation(project: &Project) -> ProjectPresentation {
    let path = project::active_project_path();
    #[cfg(target_arch = "wasm32")]
    let location = ProjectLocation::File(path.clone());
    #[cfg(not(target_arch = "wasm32"))]
    let location = match shrimply_project_service::SharedWorkspace::open(&path) {
        Ok(Some(workspace)) => ProjectLocation::Host(workspace.link().server.clone()),
        _ => ProjectLocation::File(path),
    };
    ProjectPresentation {
        name: project.name.clone(),
        tags: project.tags.clone(),
        canvas_size: project.canvas_size,
        frame_rate: project.fps,
        video_track_count: project.video_tracks.len(),
        audio_track_count: project.audio_tracks.len(),
        caption_track_count: project.caption_tracks.len(),
        duration: project.duration(),
        location,
    }
}

pub use shrimply_components_core::project_settings::{
    SETTINGS_APPLY, SETTINGS_CANCEL, SETTINGS_DISCARD, SETTINGS_TITLE, SETTINGS_WARNING,
};

pub const SETTINGS_PAGE: (&str, &str) = ("project", "Settings");
pub const INFO_PAGE: (&str, &str) = ("info", "Info");

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsPresentation {
    pub frame_rate: crate::InspectorControl,
    pub resolution: crate::InspectorControl,
    pub dirty: bool,
}

impl crate::InspectorController {
    fn with_settings_draft<T>(
        &self,
        update: impl FnOnce(&mut shrimply_components_core::project_settings::ProjectSettings) -> T,
    ) -> T {
        let project = self.project.borrow();
        let original = (project.canvas_size, project.fps);
        let mut state = self.project_settings.borrow_mut();
        let draft = state.get_or_insert_with(|| {
            shrimply_components_core::project_settings::ProjectSettings::from_values(
                original.0, original.1,
            )
        });
        if draft.original != Some(original) {
            *draft = shrimply_components_core::project_settings::ProjectSettings::from_values(
                original.0, original.1,
            );
        }
        update(draft)
    }

    pub fn project_settings_presentation(&self) -> SettingsPresentation {
        self.with_settings_draft(|draft| {
            let (canvas, fps) = draft
                .settings()
                .expect("project settings include frame rate");
            settings_presentation(canvas, fps, draft.changed())
        })
    }

    pub fn stage_project_frame_rate(&self, value: panko_core::Fraction) -> Result<bool, String> {
        self.with_settings_draft(|draft| {
            draft.stage_frame_rate(value)?;
            Ok(draft.changed())
        })
    }

    pub fn stage_project_dimensions(&self, width: u32, height: u32) -> Result<bool, String> {
        self.with_settings_draft(|draft| {
            draft.stage_dimensions(width, height)?;
            Ok(draft.changed())
        })
    }

    pub fn stage_project_resolution(&self, [width, height]: [f64; 2]) -> Result<bool, String> {
        self.stage_project_dimensions(width.round() as u32, height.round() as u32)
    }

    pub fn discard_project_settings(&self) {
        self.project_settings.borrow_mut().take();
    }

    pub fn apply_staged_project_settings(&self) -> Result<(), String> {
        let (canvas, fps) = self.with_settings_draft(|draft| {
            draft
                .settings()
                .expect("project settings include frame rate")
        });
        self.apply_project_settings(canvas, fps)?;
        self.discard_project_settings();
        Ok(())
    }
}

fn settings_presentation(
    canvas: CanvasSize,
    fps: panko_core::Fraction,
    dirty: bool,
) -> SettingsPresentation {
    let choices = shrimply_project_document::project::frame_rate_choices(fps);
    SettingsPresentation {
        frame_rate: crate::InspectorControl::new(crate::ControlKind::Selector, "frame_rate", "FPS")
            .value(fps.to_string())
            .choices(
                choices.iter().map(|(rate, _)| rate.to_string()).collect(),
                choices.into_iter().map(|(_, label)| label).collect(),
            ),
        resolution: resolution_control(canvas),
        dirty,
    }
}

pub fn resolution_control(canvas: CanvasSize) -> crate::InspectorControl {
    crate::InspectorControl::new(crate::ControlKind::Vector2, "resolution", "Resolution")
        .components(vec![canvas.width.to_string(), canvas.height.to_string()])
        .prefixes(["W", "H"])
        .width_characters(7)
        .number(crate::NumberSpec {
            minimum: f64::from(MIN_CANVAS_DIMENSION),
            maximum: f64::from(MAX_CANVAS_DIMENSION),
            unit: "px",
            drag_step: 1.0,
            digits: 0,
        })
        .lock()
}
