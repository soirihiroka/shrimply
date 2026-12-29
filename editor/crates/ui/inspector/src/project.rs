use std::{borrow::Cow, path::Path};

#[cfg(not(target_arch = "wasm32"))]
use shrimply_editing_api::imports::{self, PreparedEdit};
use shrimply_editor_state::playback_state::ProjectChange;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::ProjectChanges;
use shrimply_project_document::project::{self, AssetOrigin, CanvasSize, Project};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_service::{
    SharedWorkspace, blob_digest,
    file_sync::{self, Binding, Resolution, Status, Store, same_extension},
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_resource_pipeline::process::ProcessTask;
#[cfg(not(target_arch = "wasm32"))]
use std::{collections::VecDeque, path::PathBuf, sync::Arc};

use crate::{
    ActionButtonStyle, ControlKind, InspectorControl, InspectorControlAction, InspectorSection,
};

pub fn media_bin(project: &Project) -> InspectorSection {
    use shrimply_media_import::{FileKind, VisualMediaKind, file_kind};
    let t = |s| shrimply_i18n::text(s).into_owned();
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
    #[cfg(not(target_arch = "wasm32"))]
    let allow_local_only = sync_store.is_none();
    #[cfg(target_arch = "wasm32")]
    let allow_local_only = false;
    let mut paths: Vec<_> = project
        .asset_files
        .keys()
        .map(String::as_str)
        .chain(project.text_files.iter().map(|(p, _)| p))
        .collect();
    paths.sort_unstable();
    let empty = paths.is_empty() && project.folded_sequences.is_empty();
    for sequence in &project.folded_sequences {
        let name = project.sequence_name(sequence.id).expect("bin sequence");
        let mut control = InspectorControl::new(
            ControlKind::ReadOnly,
            format!("sequence:{}", sequence.id),
            name,
        )
        .read_only();
        control.target_id = Some(sequence.id);
        control.prefix_icon = "layers-and-objects-symbolic".into();
        control.draggable =
            sequence.duration() > project::Time::ZERO && project.can_place_sequence(sequence.id);
        controls.push(control);
    }
    for path in paths {
        let asset = project.asset_files.get(path);
        let kind = file_kind(asset.map_or(Path::new(path), project::Asset::path));
        let insertable = match kind {
            Some(FileKind::Visual(VisualMediaKind::Ebi)) => true,
            Some(FileKind::Visual(VisualMediaKind::Manim | VisualMediaKind::Blender))
                if !allow_local_only =>
            {
                false
            }
            Some(FileKind::Audio | FileKind::Vtt | FileKind::Visual(_)) => asset.is_some(),
            _ => false,
        };
        let available = asset.is_none_or(project::Asset::is_available);
        let (icon, origin) = match project.asset_origin(path) {
            AssetOrigin::Recording => ("audio-input-microphone-symbolic", t("Recording")),
            AssetOrigin::Internet { url } => ("cloud-symbolic", url.clone()),
            AssetOrigin::Imported => (
                match kind {
                    Some(FileKind::Audio) => "sound-symbolic",
                    Some(FileKind::Visual(VisualMediaKind::Video)) => "clapper-symbolic",
                    Some(FileKind::Visual(VisualMediaKind::Ebi | VisualMediaKind::Manim)) => {
                        "code-symbolic"
                    }
                    Some(FileKind::Visual(_)) => "image-symbolic",
                    Some(FileKind::Vtt) => "media-view-subtitles-symbolic",
                    None => "text-x-generic-symbolic",
                },
                t(if asset.is_some() {
                    "Imported file"
                } else {
                    "Embedded text"
                }),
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
            if binding.status == Status::Synced {
                control.media_access =
                    Some(("arrows-circle-rotated-symbolic", binding.status.label()));
            } else {
                control.value = binding.status.label().into();
            }
        }
        control.draggable = insertable && available;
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

#[cfg(not(target_arch = "wasm32"))]
pub struct MediaFileSync {
    project: PathBuf,
    store: Store,
    original: project::Asset,
    id: uuid::Uuid,
    pub name: PathBuf,
    pub binding: Option<Binding>,
}

#[derive(Clone, Copy)]
pub enum MediaSyncAction {
    Enable,
    Download,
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
            Self::Enable => "Sync",
            Self::Download => "Download",
            Self::ChangeLocation => "Change Sync Location…",
            Self::Locate => "Locate File…",
            Self::Show => "Show in Folder",
            Self::Stop => "Unsync",
            Self::KeepLocal => "Use Local Version",
            Self::UseServer => "Use Server Version",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaFileSync {
    const REMOTE_ACTIONS: [MediaSyncAction; 2] =
        [MediaSyncAction::Enable, MediaSyncAction::Download];

    pub fn for_item(
        project: &Project,
        address: &project::ItemAddress,
    ) -> Option<Result<Arc<Self>, String>> {
        let path = project.item(address)?.asset()?.project_path()?;
        Self::for_file(project, path).transpose()
    }

    pub fn for_file(project: &Project, path: &str) -> Result<Option<Arc<Self>>, String> {
        let Some(original) = project
            .asset_originals
            .get(path)
            .or_else(|| project.asset_files.get(path))
            .filter(|a| blob_digest(a.path()).is_some())
        else {
            return Ok(None);
        };
        let Some((document, store)) = sync_store() else {
            return Ok(None);
        };
        let id = project.asset_id(path);
        let binding = store.read(id)?;
        let mut name = PathBuf::from(path.rsplit('/').next().unwrap_or(path));
        name.set_extension(original.path().extension().unwrap_or_default());
        Ok(Some(Arc::new(Self {
            project: document,
            store,
            original: original.clone(),
            id,
            name,
            binding,
        })))
    }

    fn local_path(&self) -> Option<&Path> {
        self.binding
            .as_ref()
            .map(|b| b.path.as_path())
            .filter(|p| p.is_file())
    }

    pub fn clip_actions(&self) -> (&Path, [MediaSyncAction; 2]) {
        match self.local_path() {
            Some(path) => (path, [MediaSyncAction::Show, MediaSyncAction::Stop]),
            None => (&self.name, Self::REMOTE_ACTIONS),
        }
    }

    pub fn actions(&self) -> &'static [MediaSyncAction] {
        use MediaSyncAction::*;
        let Some(binding) = &self.binding else {
            return &Self::REMOTE_ACTIONS;
        };
        if self.local_path().is_none() {
            return &[Enable, Download, Locate, Stop];
        }
        match &binding.status {
            Status::Conflict { .. } => &[KeepLocal, UseServer, ChangeLocation, Show, Stop],
            Status::Uploading | Status::Downloading => &[Show],
            _ => &[Show, ChangeLocation, Stop],
        }
    }

    fn check_location(&self, path: &Path) -> Result<(), String> {
        self.check_project()?;
        if !same_extension(path, &self.name) {
            return Err(format!(
                "Choose a file with the same extension as {}",
                self.name.display()
            ));
        }
        Ok(())
    }

    pub fn select_location(&self, path: &Path) -> Result<(), String> {
        self.check_location(path)?;
        self.store.select_location(self.id, path)
    }

    pub async fn download(&self, path: &Path) -> Result<(), String> {
        self.check_location(path)?;
        file_sync::download(&self.original, path).await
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
                let res = if matches!(action, MediaSyncAction::KeepLocal) {
                    Resolution::KeepLocal
                } else {
                    Resolution::UseServer
                };
                self.store.resolve(self.id, &binding.status, res)
            }
            _ => Err("Choose a sync location or open the local file's folder".into()),
        }
    }

    fn check_project(&self) -> Result<(), String> {
        if project::active_project_path() == self.project {
            Ok(())
        } else {
            Err("The project changed while choosing the file location".into())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_store() -> Option<(PathBuf, Store)> {
    let path = project::active_project_path();
    Some((
        path.clone(),
        Store::new(SharedWorkspace::open(&path).ok()??.link()),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct BinImports {
    project_path: Option<PathBuf>,
    queued: VecDeque<Vec<PathBuf>>,
    active: Option<ProcessTask<(PreparedEdit, ProjectChanges)>>,
}

impl crate::InspectorController {
    pub fn media_file_properties(
        &self,
        path: &str,
    ) -> Result<Vec<crate::InspectorCategory>, String> {
        use crate::{CategoryIcon, InspectorCategory};
        let field = |label: &str, value: String| {
            InspectorControl::new(ControlKind::ReadOnly, "", label)
                .value(value)
                .read_only()
        };
        let t = |s| shrimply_i18n::text(s).into_owned();
        let project = self.project.borrow();
        let project = project.indexed_assets()?;
        let asset = project.asset_files.get(path);
        if asset.is_none() && project.text_files.get(path).is_none() {
            return Err(format!("Project file {path:?} no longer exists"));
        }
        let kind = asset
            .map_or(Path::new(path), project::Asset::path)
            .extension()
            .and_then(|p| p.to_str())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| t("File"));
        let source = project.asset_origin(path);
        let mut general = vec![
            field("File name", path.to_owned()),
            field("File type", kind),
            field(
                "Source",
                t(match source {
                    AssetOrigin::Recording => "Recording",
                    AssetOrigin::Internet { .. } => "Internet",
                    AssetOrigin::Imported if asset.is_none() => "Embedded text",
                    AssetOrigin::Imported => "Imported file",
                }),
            ),
        ];
        if let AssetOrigin::Internet { url } = source {
            general.push(field("Source URL", url.clone()));
        }
        let storage = vec![
            field(
                "Storage",
                t(match asset {
                    Some(a) if a.has_bound_reader() => "Project server",
                    Some(_) => "Local file",
                    None => "Embedded text",
                }),
            ),
            field(
                "Access",
                t(if asset.is_some() {
                    "Read-only"
                } else {
                    "Read/write"
                }),
            ),
        ];
        #[cfg(not(target_arch = "wasm32"))]
        let storage = {
            let mut fields = storage;
            if let Some(sync) = MediaFileSync::for_file(&project, path)? {
                fields.push(field(
                    "Sync",
                    t(sync
                        .binding
                        .as_ref()
                        .map_or("Sync off on this device", |b| b.status.label())),
                ));
                if let Some(binding) = &sync.binding {
                    fields.push(field("Local path", binding.path.display().to_string()));
                    if let Status::Error(error) = &binding.status {
                        fields.push(field("Sync error", error.clone()));
                    }
                }
            }
            fields
        };
        Ok(vec![
            InspectorCategory::flat(
                "file",
                "File",
                CategoryIcon::File,
                InspectorSection { controls: general },
            ),
            InspectorCategory::flat(
                "storage",
                "Storage",
                CategoryIcon::MediaBin,
                InspectorSection { controls: storage },
            ),
        ])
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_bin_files(&self, files: Vec<PathBuf>) -> Result<(), String> {
        if self.target() != crate::InspectorTarget::MediaBin {
            return Err("Open the Media Bin before importing files".into());
        }
        let path = project::active_project_path();
        for file in &files {
            imports::validate_shared_source(file, &path)?;
        }
        let mut imports = self.bin_imports.borrow_mut();
        if imports.project_path.as_ref() != Some(&path) {
            *imports = BinImports {
                project_path: Some(path),
                ..BinImports::default()
            };
        }
        imports.queued.push_back(files);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_bin_import(&self) -> Option<Result<(), String>> {
        if self.control_edit_active() {
            return None;
        }
        let mut imports = self.bin_imports.borrow_mut();
        let origin = imports.project_path.as_ref()?;
        let path = project::active_project_path();
        if origin != &path {
            *imports = BinImports::default();
            return None;
        }
        if let Some(active) = &imports.active {
            let result = active.try_take()?;
            imports.active = None;
            if imports.queued.is_empty() {
                imports.project_path = None;
            }
            drop(imports);
            return Some(result.and_then(|(mut edit, changes)| {
                edit.rebase_import(&self.project.borrow(), changes)?;
                self.apply_bin_edit(edit.commit("Add to Media Bin")?);
                Ok(())
            }));
        }
        let files = imports.queued.pop_front()?;
        let mut project = self.project.borrow().clone();
        // Return only new source bindings so concurrent imports survive the merge.
        project.asset_import_sources.clear();
        let duration = self.app_settings.as_ref().map_or(
            shrimply_editor_state::app_settings::DEFAULT_VISUAL_DURATION,
            |v| shrimply_editor_state::app_settings::snapshot(v).default_visual_duration,
        );
        imports.active = Some(shrimply_dependency_queue::enqueue_setup(
            "Add to Media Bin",
            move |_| {
                let edit = imports::add_bin_files(project.clone(), &files, &path, duration)?;
                let changes =
                    ProjectChanges::between(&project, &edit.project).map_err(|e| e.to_string())?;
                Ok((edit, changes))
            },
        ));
        None
    }

    pub(crate) fn create_ebi_bin_file(&self) -> Result<(), String> {
        let mut project = self.project.borrow().clone();
        shrimply_editing_api::ebi_files::create(&mut project)?;
        project::commit_edit_checked(&project, "New Ebi File")?;
        self.apply_bin_edit(project);
        Ok(())
    }

    fn apply_bin_edit(&self, project: Project) {
        let video = project
            .video_items()
            .any(|clip| clip.project_text_path().is_some());
        let audio = project
            .audio_items()
            .any(|i| i.project_text_path().is_some());
        self.project.replace(project);
        self.refresh(ProjectChange {
            video,
            audio,
            inspector: true,
            ..Default::default()
        });
    }
}

pub use shrimply_project_document::project::{MAX_CANVAS_DIMENSION, MIN_CANVAS_DIMENSION};

pub(crate) fn details(project: &Project, path: &Path) -> Vec<crate::InspectorDetail> {
    #[cfg(target_arch = "wasm32")]
    let location = ("Project File", path.display().to_string());
    #[cfg(not(target_arch = "wasm32"))]
    let location = match SharedWorkspace::open(path) {
        Ok(Some(workspace)) => ("Host", workspace.link().server.clone()),
        _ => (
            "Project File",
            project::database_path(path)
                .unwrap_or(path)
                .display()
                .to_string(),
        ),
    };
    let tracks = [
        (
            project.video_tracks.len(),
            "1 video track",
            "%{count} video tracks",
        ),
        (
            project.audio_tracks.len(),
            "1 audio track",
            "%{count} audio tracks",
        ),
        (
            project.caption_tracks.len(),
            "1 caption track",
            "%{count} caption tracks",
        ),
    ]
    .map(|(n, s, p)| {
        if n == 1 {
            shrimply_i18n::text(s).into_owned()
        } else {
            shrimply_i18n::text_args(p, &[("count", n.to_string())])
        }
    })
    .join(", ");
    vec![
        crate::InspectorDetail {
            label: "Tracks",
            value: tracks,
        },
        crate::InspectorDetail {
            label: "Duration",
            value: shrimply_project_document::time_format::project_duration(project.duration()),
        },
        crate::InspectorDetail {
            label: location.0,
            value: location.1,
        },
    ]
}

pub use shrimply_nori_components::project_settings::{
    SETTINGS_APPLY, SETTINGS_CANCEL, SETTINGS_DISCARD, SETTINGS_TITLE, SETTINGS_WARNING,
};

pub const SETTINGS_PAGE: (&str, &str) = ("project", "Settings");
pub const INFO_PAGE: (&str, &str) = ("info", "Info");

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsPresentation {
    pub frame_rate: InspectorControl,
    pub resolution: InspectorControl,
    pub dirty: bool,
}

impl crate::InspectorController {
    fn with_settings_draft<T>(
        &self,
        update: impl FnOnce(&mut shrimply_nori_components::project_settings::ProjectSettings) -> T,
    ) -> T {
        use shrimply_nori_components::project_settings::ProjectSettings;
        let project = self.project.borrow();
        let original = (project.canvas_size, project.fps);
        let mut state = self.project_settings.borrow_mut();
        let draft =
            state.get_or_insert_with(|| ProjectSettings::from_values(original.0, original.1));
        if draft.original != Some(original) {
            *draft = ProjectSettings::from_values(original.0, original.1);
        }
        update(draft)
    }

    pub fn project_settings_presentation(&self) -> SettingsPresentation {
        self.with_settings_draft(|draft| {
            let (canvas, fps) = draft
                .settings()
                .expect("project settings include frame rate");
            let choices = shrimply_project_document::project::frame_rate_choices(fps);
            SettingsPresentation {
                frame_rate: InspectorControl::new(ControlKind::Selector, "frame_rate", "FPS")
                    .value(fps.to_string())
                    .choices(
                        choices.iter().map(|(r, _)| r.to_string()).collect(),
                        choices.into_iter().map(|(_, l)| l).collect(),
                    ),
                resolution: resolution_control(canvas),
                dirty: draft.changed(),
            }
        })
    }

    pub fn stage_project_frame_rate(&self, value: panko_core::Fraction) -> Result<bool, String> {
        self.with_settings_draft(|d| {
            d.stage_frame_rate(value)?;
            Ok(d.changed())
        })
    }

    pub fn stage_project_dimensions(&self, width: u32, height: u32) -> Result<bool, String> {
        self.with_settings_draft(|d| {
            d.stage_dimensions(width, height)?;
            Ok(d.changed())
        })
    }

    pub fn stage_project_resolution(&self, [width, height]: [f64; 2]) -> Result<bool, String> {
        self.stage_project_dimensions(width.round() as u32, height.round() as u32)
    }

    pub fn discard_project_settings(&self) {
        self.project_settings.borrow_mut().take();
    }

    pub fn apply_staged_project_settings(&self) -> Result<(), String> {
        let (canvas, fps) = self
            .with_settings_draft(|d| d.settings().expect("project settings include frame rate"));
        self.apply_project_settings(canvas, fps)?;
        self.discard_project_settings();
        Ok(())
    }
}

pub fn resolution_control(canvas: CanvasSize) -> InspectorControl {
    InspectorControl::new(ControlKind::Vector2, "resolution", "Resolution")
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
