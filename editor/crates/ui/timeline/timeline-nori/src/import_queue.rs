use crate::{
    DragCollisionMode, import,
    items::NewItemTarget,
    project::{self, Project, Time},
};
use shrimply_timeline_edit::{TrackKind, selection_state};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Placement {
    pub start: Time,
    pub target: NewItemTarget,
    pub collision: DragCollisionMode,
}

/// Stable track address and exact snapped time captured when an external drop occurs.
pub struct Destination {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) preview: Box<[crate::scene::FilePreview]>,
    target: Target,
    start: Time,
    collision: DragCollisionMode,
}

pub fn destination(project: &Project, placement: Placement) -> Destination {
    let track = match placement.target {
        NewItemTarget::Automatic => None,
        NewItemTarget::AtY(y) => crate::rows::TrackRow::at_y(project, y),
    };
    Destination {
        #[cfg(not(target_arch = "wasm32"))]
        preview: Box::default(),
        target: Target::Timeline(track),
        start: placement.start,
        collision: placement.collision,
    }
}

#[derive(Clone)]
enum Target {
    Timeline(Option<crate::rows::TrackRow>),
    Tracks(Vec<project::TrackAddress>),
}

fn apply_ready<T>(
    mut candidate: Project,
    destination: Destination,
    files: Vec<T>,
    mut prepare: impl FnMut(&mut Project, T) -> Result<(bool, Arc<import::MediaInfo>), String>,
) -> Result<(Project, import::ImportResult), String> {
    let Destination {
        target,
        mut start,
        collision,
        ..
    } = destination;
    let mut imported = import::ImportResult::default();
    let mut inserted = Vec::new();
    let mut files = files.into_iter().peekable();
    while let Some(file) = files.next() {
        let (registered, info) = prepare(&mut candidate, file)?;
        #[cfg(not(target_arch = "wasm32"))]
        let next_result = if registered && !info.caption_cues.is_empty() {
            desktop::apply_project_captions(&mut candidate, &target, start, collision, &info)
        } else {
            apply_pending(&mut candidate, &target, start, collision, &info)
        };
        #[cfg(target_arch = "wasm32")]
        let next_result = if !info.caption_cues.is_empty()
            && let Target::Timeline(Some(track)) = &target
            && track.key.kind == TrackKind::Caption
        {
            apply_pending(
                &mut candidate,
                &Target::Tracks(vec![track.address.clone()]),
                start,
                collision,
                &info,
            )
        } else {
            apply_pending(&mut candidate, &target, start, collision, &info)
        };
        let (mut next, end) =
            next_result.map_err(|error| format!("{}: {error}", info.source.display()))?;
        if registered && !next.video && !next.audio && !next.captions {
            return Err(format!(
                "{} cannot be inserted at this timeline position",
                info.source.display()
            ));
        }
        if files.peek().is_some() {
            inserted.extend(
                next.selection
                    .drain(..)
                    .filter_map(|key| selection_state::item_address(&candidate, key)),
            );
        }
        imported.append(next);
        start = end;
    }

    let last = std::mem::take(&mut imported.selection);
    imported.selection = inserted
        .into_iter()
        .filter_map(|address| selection_state::item_key(&candidate, &address))
        .chain(last)
        .collect();
    Ok((candidate, imported))
}

fn caption_import_end(project: &Project, imported: &import::ImportResult, start: Time) -> Time {
    imported
        .selection
        .iter()
        .filter_map(|key| {
            Some(
                project
                    .caption_tracks
                    .get(key.track_index)?
                    .items
                    .get(key.item_index)?
                    .end,
            )
        })
        .max()
        .unwrap_or(start)
}

fn timeline_placement(
    project: &Project,
    track: Option<&crate::rows::TrackRow>,
    start: Time,
    collision: DragCollisionMode,
) -> Result<Placement, String> {
    let target = if let Some(track) = track {
        let row = track
            .current_row(project)
            .ok_or("drop destination track was removed while inspecting media")?;
        NewItemTarget::AtY(crate::math::row_y(row))
    } else {
        NewItemTarget::Automatic
    };
    Ok(Placement {
        start,
        target,
        collision,
    })
}

fn apply_pending(
    project: &mut Project,
    target: &Target,
    start: Time,
    collision: DragCollisionMode,
    info: &import::MediaInfo,
) -> Result<(import::ImportResult, Time), String> {
    info.snapshot.ensure_current()?;
    if info.video_streams == 0 && info.audio_streams == 0 && info.caption_cues.is_empty() {
        return Err("file contains no importable audio or video stream".into());
    }
    match target {
        Target::Timeline(track) => {
            if !info.caption_cues.is_empty() {
                return Err("Use a caption track's import button to import VTT files".into());
            }
            let placement = timeline_placement(project, track.as_ref(), start, collision)?;
            let preview = import::preview(
                project,
                placement,
                info.duration,
                info.video_streams,
                info.audio_streams,
            );
            Ok((import::apply(project, info, &preview), preview.end))
        }
        Target::Tracks(tracks) => {
            let keys = tracks
                .iter()
                .map(|address| {
                    selection_state::track_key(project, address)
                        .ok_or("import destination track was removed while inspecting media")
                })
                .collect::<Result<Vec<_>, _>>()?;
            let kind = keys.first().expect("validated import tracks").kind;
            let indices: Vec<_> = keys.iter().map(|key| key.track_index).collect();
            let imported = if kind == TrackKind::Caption {
                import::apply_vtt_cues_to_tracks(project, &info.caption_cues, &indices, start)?
            } else {
                import::apply_media_to_tracks(project, info, kind, &indices, start)?
            };
            let end = if imported.captions {
                caption_import_end(project, &imported, start)
            } else {
                shrimply_media_import::import_range(project, start, info.duration).1
            };
            Ok((imported, end))
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl crate::scene::Scene {
    pub fn import_media(
        &mut self,
        project: Project,
        files: Vec<Arc<import::MediaInfo>>,
        placement: Option<Placement>,
        tracks: Option<(&[crate::TrackKey], Time)>,
    ) -> Result<(), String> {
        let destination = if let Some((keys, start)) = tracks {
            if keys.is_empty() {
                return Err("No destination track".into());
            }
            let tracks = keys
                .iter()
                .map(|key| {
                    selection_state::track_address(&project, *key).ok_or("Missing import track")
                })
                .collect::<Result<_, _>>()?;
            Destination {
                start,
                target: Target::Tracks(tracks),
                collision: DragCollisionMode::NewTrack,
            }
        } else {
            destination(&project, placement.ok_or("Missing import placement")?)
        };
        let (candidate, imported) =
            apply_ready(project, destination, files, |_, info| Ok((true, info)))?;
        project::commit_edit_checked(&candidate, "Import media")?;
        let duration = candidate.duration();
        *self.project.borrow_mut() = candidate;
        import::finish_track_import(&self.player, &self.selection, Ok((imported, duration)))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use crate::{
        external_content::{OfferedFiles, OwnedFile},
        project::{Asset, AssetOrigin},
    };
    use shrimply_editing_api::{bin_drag::BinFiles, imports};
    use shrimply_project_document::project::ProjectChanges;
    use shrimply_resource_pipeline::{CancelToken, process::ProcessTask};
    use shrimply_timeline_edit::{TrackKey, TrackKind};
    use std::{
        collections::{HashMap, VecDeque},
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    };

    static NEXT_BATCH: AtomicU64 = AtomicU64::new(0);

    #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
    pub struct BatchId(u64);

    pub struct ImportStart {
        pub batch: BatchId,
        pub needs_remux: bool,
    }

    pub(crate) type Inspection = Arc<ProcessTask<Arc<import::MediaInfo>>>;
    type EbiBundle = (
        imports::PreparedEdit,
        ProjectChanges,
        Vec<import::MediaInfo>,
    );

    struct PendingBatch {
        batch: BatchId,
        project_path: PathBuf,
        origin: AssetOrigin,
        destination: Destination,
        default_duration: Time,
        phase: Phase,
    }

    enum Phase {
        Pending(PreparedFiles),
        Preparing(ProcessTask<PreparedFiles>),
        Inspecting {
            prepared: PreparedFiles,
            inspections: Vec<Option<Inspection>>,
            bundle: Option<ProcessTask<EbiBundle>>,
        },
        ProjectFile {
            files: BinFiles,
            preparation: Option<ProjectFileInspection>,
        },
    }

    pub(crate) struct InspectedFile {
        pub(crate) info: Arc<import::MediaInfo>,
        project_stamp: Option<imports::BinFileStamp>,
        sync_source: Option<(PathBuf, Option<PathBuf>)>,
    }

    #[derive(Default)]
    struct InspectedBatch {
        bundle: Option<(imports::PreparedEdit, ProjectChanges)>,
        files: Vec<InspectedFile>,
        owned_files: Vec<OwnedFile>,
    }

    pub(crate) enum ProjectFileInspection {
        Pending(ProcessTask<Vec<InspectedFile>>),
        Ready(Result<Vec<InspectedFile>, String>),
    }

    impl ProjectFileInspection {
        pub(crate) fn start(
            project: &Project,
            files: &BinFiles,
            duration: Time,
            wake: Option<Arc<dyn Fn() + Send + Sync>>,
        ) -> Self {
            let project = project.clone();
            let files = files.clone();
            let active_project = project::active_project_path();
            let job =
                shrimply_dependency_queue::enqueue_setup("Inspect project media", move |_| {
                    let project = project.indexed_assets()?;
                    files
                        .paths()
                        .map(|path| {
                            if let Some(asset) = project.asset_files.get(path) {
                                imports::validate_shared_source_as(
                                    asset.path(),
                                    std::path::Path::new(path),
                                    &active_project,
                                )?;
                            }
                            imports::approve_bin_inspection(&project, path)?;
                            let info = imports::inspect_bin_file(&project, path, duration)
                                .map_err(|error| format!("{path}: {error}"))?;
                            let stamp = imports::BinFileStamp::new(&project, path.to_owned());
                            Ok(InspectedFile {
                                info: Arc::new(info),
                                project_stamp: Some(stamp),
                                sync_source: None,
                            })
                        })
                        .collect()
                });
            match job.poll_with_wake(wake.as_ref()) {
                std::task::Poll::Ready(result) => Self::Ready(result),
                std::task::Poll::Pending => Self::Pending(job),
            }
        }

        pub(crate) fn poll(&mut self) -> bool {
            if let Self::Pending(job) = self
                && let Some(result) = job.try_take()
            {
                *self = Self::Ready(result);
                return true;
            }
            false
        }
    }

    #[derive(Default)]
    struct PreparedFiles {
        paths: Vec<PathBuf>,
        owned_files: Vec<OwnedFile>,
        // Shared projects retain the external source and its staged original alongside the MP4.
        sync_sources: HashMap<PathBuf, (PathBuf, Option<PathBuf>)>,
    }

    impl From<OwnedFile> for PreparedFiles {
        fn from(file: OwnedFile) -> Self {
            Self {
                paths: vec![file.path().to_owned()],
                owned_files: vec![file],
                ..Default::default()
            }
        }
    }

    /// Owns imports from confirmation through preparation and commit, in submission order.
    #[derive(Default)]
    pub struct ImportQueue {
        pending: VecDeque<PendingBatch>,
        redo: DropRedo,
        preview_dirty: bool,
    }

    /// Cancelled drops can be replayed only after any older document edits
    /// are redone, and only on the same branch.
    #[derive(Default)]
    struct DropRedo {
        batches: Vec<PendingBatch>,
        revision: u64,
        document_undos: usize,
    }

    impl Phase {
        fn new(paths: Vec<PathBuf>, owned_files: Vec<OwnedFile>, needs_remux: bool) -> Self {
            let files = PreparedFiles {
                paths,
                owned_files,
                ..Default::default()
            };
            if needs_remux {
                Self::Pending(files)
            } else {
                Self::prepare(files, project::active_project_path())
            }
        }

        fn prepare(files: PreparedFiles, project_path: PathBuf) -> Self {
            Self::Preparing(shrimply_dependency_queue::enqueue_cpu(
                "Prepare imported media",
                move |ctx| prepare_paths(files, project_path, ctx.cancellation().clone()),
            ))
        }

        fn inspect(
            prepared: PreparedFiles,
            project: &Project,
            default_duration: Time,
            preview: &mut [crate::scene::FilePreview],
        ) -> Self {
            // Resolve each Ebi bundle once, including drawing-only dependencies.
            // All Ebi entries share one draft so their project prefixes cannot collide.
            let mut ebi = Vec::new();
            let inspections: Vec<_> = prepared
                .paths
                .iter()
                .map(|path| {
                    if imports::is_ebi(path) {
                        ebi.push(path.clone());
                        None
                    } else {
                        Some(import::request_inspection(
                            path.clone(),
                            project.canvas_size,
                            default_duration,
                        ))
                    }
                })
                .collect();
            // Fast releases can arrive before hover inspection starts.
            for (file, job) in preview.iter_mut().zip(&inspections) {
                file.inspection = job.clone();
            }
            let bundle = (!ebi.is_empty()).then(|| {
                let draft = project.clone();
                let target = project::active_project_path();
                shrimply_dependency_queue::enqueue_setup("Import Ebi files", move |_| {
                    imports::prepare_ebi_assets(&draft, &ebi, &target, default_duration)
                })
            });
            Self::Inspecting {
                prepared,
                inspections,
                bundle,
            }
        }

        fn poll(
            &mut self,
            project: &Project,
            default_duration: Time,
            wake: Option<&Arc<dyn Fn() + Send + Sync>>,
            preview: &mut [crate::scene::FilePreview],
        ) -> Option<Result<(), String>> {
            match self {
                Self::Pending(_) => return None,
                Self::ProjectFile { files, preparation } => {
                    let inspection = preparation.get_or_insert_with(|| {
                        ProjectFileInspection::start(
                            project,
                            files,
                            default_duration,
                            wake.cloned(),
                        )
                    });
                    inspection.poll();
                    return match inspection {
                        ProjectFileInspection::Pending(_) => None,
                        ProjectFileInspection::Ready(result) => {
                            Some(result.as_ref().map(|_| ()).map_err(Clone::clone))
                        }
                    };
                }
                Self::Preparing(job) => {
                    let std::task::Poll::Ready(result) = job.poll_with_wake(wake) else {
                        return None;
                    };
                    let prepared = match result {
                        Ok(files) => files,
                        Err(error) => return Some(Err(error)),
                    };
                    *self = Self::inspect(prepared, project, default_duration, preview);
                }
                Self::Inspecting { .. } => {}
            }
            let Self::Inspecting {
                inspections,
                bundle,
                ..
            } = self
            else {
                unreachable!("prepared import must be inspecting");
            };
            if bundle.as_ref().is_some_and(|job| !job.has_result()) {
                return None;
            }
            inspections
                .iter()
                .flatten()
                .all(|job| job.has_result())
                .then_some(Ok(()))
        }

        fn into_inspected(self) -> Result<InspectedBatch, String> {
            match self {
                Self::Inspecting {
                    prepared,
                    inspections,
                    bundle,
                } => {
                    let (bundle, mut ebi) = if let Some(job) = bundle {
                        let (edit, changes, files) =
                            job.try_take().expect("completed Ebi inspection")?;
                        (Some((edit, changes)), files.into_iter())
                    } else {
                        (None, Vec::new().into_iter())
                    };
                    let mut files = Vec::with_capacity(inspections.len());
                    for (path, job) in prepared.paths.iter().zip(inspections) {
                        let info = if let Some(job) = job {
                            let info = job
                                .result()
                                .expect("completed inspection")
                                .map_err(|error| format!("{}: {error}", path.display()))?;
                            if info.source.path() != path {
                                return Err("Media inspection returned a different source".into());
                            }
                            info
                        } else {
                            Arc::new(ebi.next().expect("inspected Ebi file"))
                        };
                        let sync_source = prepared.sync_sources.get(path).cloned();
                        files.push(InspectedFile {
                            info,
                            project_stamp: None,
                            sync_source,
                        });
                    }
                    Ok(InspectedBatch {
                        files,
                        bundle,
                        owned_files: prepared.owned_files,
                    })
                }
                Self::ProjectFile {
                    preparation: Some(ProjectFileInspection::Ready(Ok(files))),
                    ..
                } => Ok(InspectedBatch {
                    files,
                    ..Default::default()
                }),
                _ => unreachable!("completed inspection must contain media info"),
            }
        }
    }

    impl ImportQueue {
        pub(crate) fn clear_drop_redo(&mut self) {
            self.redo = DropRedo::default();
        }

        pub(crate) fn pending_drop(&self) -> Option<usize> {
            self.pending
                .iter()
                .rposition(|batch| matches!(batch.phase, Phase::ProjectFile { .. }))
        }

        pub(crate) fn can_redo_drop(&self) -> bool {
            !self.redo.batches.is_empty()
                && self.redo.document_undos == 0
                && self.redo.revision == project::history_revision()
        }

        pub(crate) fn change_history(&mut self, redo: bool, document: impl FnOnce()) {
            let before = project::history_revision();
            if self.redo.revision != before {
                self.clear_drop_redo();
            }
            // A pending drop would commit on top of any intervening edits.
            // Cancel it first, even if the document changed during inspection.
            match (redo, self.pending_drop()) {
                (false, Some(index)) => {
                    let mut batch = self.pending.remove(index).expect("pending bin drop");
                    if let Phase::ProjectFile { preparation, .. } = &mut batch.phase {
                        // Release the worker. Redo inspects the source again.
                        *preparation = None;
                    }
                    self.redo.batches.push(batch);
                    self.redo.revision = before;
                    self.preview_dirty = true;
                }
                (true, _) if self.can_redo_drop() => {
                    let batch = self.redo.batches.pop().expect("cancelled bin drop");
                    let index = self
                        .pending
                        .partition_point(|other| other.batch < batch.batch);
                    self.pending.insert(index, batch);
                    self.preview_dirty = true;
                }
                (true, Some(_)) => {}
                _ => {
                    document();
                    let after = project::history_revision();
                    if before != after && !self.redo.batches.is_empty() {
                        self.redo.revision = after;
                        if redo {
                            self.redo.document_undos -= 1;
                        } else {
                            self.redo.document_undos += 1;
                        }
                    }
                }
            }
        }

        pub(crate) fn enqueue_project_files(
            &mut self,
            files: BinFiles,
            destination: Destination,
            default_duration: Time,
            preparation: Option<ProjectFileInspection>,
        ) -> BatchId {
            self.push(
                AssetOrigin::Imported,
                destination,
                default_duration,
                Phase::ProjectFile { files, preparation },
            )
            .batch
        }

        #[cfg(not(target_os = "android"))]
        pub(crate) fn enqueue_media(
            &mut self,
            link: &crate::external_content::MediaLink,
            binary: String,
            destination: Destination,
            default_duration: Time,
        ) {
            let source = link.source().to_owned();
            let directory = crate::external_content::clipboard_directory();
            let link = link.clone();
            let task =
                shrimply_dependency_queue::enqueue("Download media", move |ctx| async move {
                    link.download(directory, binary, ctx)
                        .await
                        .map(PreparedFiles::from)
                });
            self.push(
                AssetOrigin::Internet { url: source },
                destination,
                default_duration,
                Phase::Preparing(task),
            );
        }

        pub(crate) fn enqueue_image(
            &mut self,
            url: String,
            destination: Destination,
            default_duration: Time,
        ) -> Result<(), String> {
            let origin = AssetOrigin::Internet {
                url: shrimply_asset::remote::public_source_url(&url)?,
            };
            use crate::external_content::{
                MAX_CLIPBOARD_IMAGE_BYTES, clipboard_directory, store_clipboard_image,
            };
            let directory = clipboard_directory();
            let mut graph = shrimply_dependency_queue::AsyncScheduler::default();
            let download = graph.schedule("Download image", [], async move {
                shrimply_asset::remote::load(&url, MAX_CLIPBOARD_IMAGE_BYTES).await
            });
            let image = graph.then_cpu("Import clipboard image", download, move |image| {
                store_clipboard_image(&directory, &image.bytes).map(PreparedFiles::from)
            });
            self.push(
                origin,
                destination,
                default_duration,
                Phase::Preparing(graph.submit(image)),
            );
            Ok(())
        }

        pub(crate) fn enqueue_destination(
            &mut self,
            files: OfferedFiles,
            owned_files: Vec<OwnedFile>,
            mut destination: Destination,
            default_duration: Time,
        ) -> Result<ImportStart, String> {
            let OfferedFiles { paths, kinds } = files;
            let kinds = kinds?;
            if destination.preview.len() != paths.len() {
                destination.preview =
                    crate::scene::FilePreview::estimates(&kinds, default_duration);
            }
            Ok(self.push(
                AssetOrigin::Imported,
                destination,
                default_duration,
                Phase::new(
                    paths,
                    owned_files,
                    kinds.contains(&import::FileKind::RemuxToMp4),
                ),
            ))
        }

        pub fn enqueue_tracks(
            &mut self,
            paths: impl IntoIterator<Item = PathBuf>,
            project: &Project,
            keys: &[TrackKey],
            start: Time,
            default_duration: Time,
        ) -> Result<ImportStart, String> {
            let kind = keys.first().ok_or("no import tracks were selected")?.kind;
            if keys.iter().any(|key| key.kind != kind) {
                return Err("import tracks must have the same kind".into());
            }
            let mut tracks = Vec::new();
            for key in keys {
                let address = selection_state::track_address(project, *key)
                    .ok_or("import destination track no longer exists")?;
                if !tracks.contains(&address) {
                    tracks.push(address);
                }
            }
            let paths: Vec<_> = paths.into_iter().collect();
            if paths.is_empty() {
                return Err("no import files were selected".into());
            }
            let mut needs_remux = false;
            for path in &paths {
                let file_kind = import::file_kind(path).ok_or("unsupported file type")?;
                needs_remux |= file_kind == import::FileKind::RemuxToMp4;
                let is_vtt = file_kind == import::FileKind::Vtt;
                if (kind == TrackKind::Caption) != is_vtt {
                    return Err(if is_vtt {
                        "VTT files can only be imported to caption tracks"
                    } else {
                        "only VTT files can be imported to caption tracks"
                    }
                    .into());
                }
            }
            let dest = Destination {
                preview: Box::default(),
                target: Target::Tracks(tracks),
                start,
                collision: DragCollisionMode::NewTrack,
            };
            Ok(self.push(
                AssetOrigin::Imported,
                dest,
                default_duration,
                Phase::new(paths, Vec::new(), needs_remux),
            ))
        }

        fn push(
            &mut self,
            origin: AssetOrigin,
            destination: Destination,
            default_duration: Time,
            phase: Phase,
        ) -> ImportStart {
            self.clear_drop_redo();
            let batch = BatchId(
                NEXT_BATCH
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |batch| {
                        batch.checked_add(1)
                    })
                    .expect("import batch counter overflow"),
            );
            let needs_remux = matches!(phase, Phase::Pending(_));
            self.preview_dirty |= !destination.preview.is_empty();
            self.pending.push_back(PendingBatch {
                batch,
                project_path: project::active_project_path(),
                origin,
                destination,
                default_duration,
                phase,
            });
            ImportStart { batch, needs_remux }
        }

        pub fn confirm_remux(&mut self, batch: BatchId, accepted: bool) -> Result<(), String> {
            let index = self
                .pending
                .iter()
                .position(|pending| pending.batch == batch)
                .ok_or("Remux request is no longer active")?;
            if !matches!(self.pending[index].phase, Phase::Pending(_)) {
                return Err("Remux request has already been answered".into());
            }
            let mut pending = self.pending.remove(index).expect("pending remux exists");
            let Phase::Pending(files) = pending.phase else {
                unreachable!("validated pending remux");
            };
            self.preview_dirty |= !pending.destination.preview.is_empty();
            if !accepted {
                return Ok(());
            }
            if pending.project_path != project::active_project_path() {
                return Err("Remux request is no longer active".into());
            }
            pending.phase = Phase::prepare(files, pending.project_path.clone());
            self.pending.insert(index, pending);
            Ok(())
        }

        pub(crate) fn poll(
            &mut self,
            project: &mut Project,
            wake: Option<&Arc<dyn Fn() + Send + Sync>>,
        ) -> Option<Result<(import::ImportResult, Time), String>> {
            if project::provisional_gesture_active() {
                return None;
            }
            let pending = self.pending.front_mut()?;
            if pending.project_path != project::active_project_path() {
                self.pending.pop_front();
                return Some(Err(
                    "The project changed while the file drop was pending".into()
                ));
            }
            let status = pending.phase.poll(
                project,
                pending.default_duration,
                wake,
                &mut pending.destination.preview,
            )?;
            let PendingBatch {
                origin,
                destination,
                phase,
                ..
            } = self.pending.pop_front().expect("completed import exists");
            let label = if matches!(phase, Phase::ProjectFile { .. }) {
                "Insert project files"
            } else {
                "import-media"
            };
            Some(status.and_then(|()| {
                let prepared = phase.into_inspected()?;
                let staged = if let Some((mut edit, changes)) = prepared.bundle {
                    edit.rebase_import(project, changes)?;
                    Some(edit)
                } else {
                    None
                };
                let base = staged.as_ref().map_or(&*project, |edit| &edit.project);
                let (candidate, imported) =
                    apply_inspected_files(base, destination, &origin, prepared.files)?;
                let preserve_redo = self.can_redo_drop();
                let candidate = if let Some(mut edit) = staged {
                    edit.project = candidate;
                    edit.commit(label)?
                } else {
                    project::commit_edit_checked(&candidate, label)?;
                    candidate
                };
                // Earlier queued drops precede cancelled drops on the same branch.
                if preserve_redo {
                    self.redo.revision = project::history_revision();
                } else {
                    self.clear_drop_redo();
                }
                let duration = candidate.duration();
                *project = candidate;
                for file in prepared.owned_files {
                    file.keep();
                }
                Ok((imported, duration))
            }))
        }

        pub(crate) fn preview_changed(&mut self) -> bool {
            let mut changed = std::mem::take(&mut self.preview_dirty);
            for batch in &mut self.pending {
                changed |= crate::scene::FilePreview::poll(&mut batch.destination.preview);
            }
            changed
        }

        pub(crate) fn preview(&self, project: &Project) -> Option<crate::scene::ImportDrag> {
            let mut drag = crate::scene::ImportDrag::default();
            for batch in &self.pending {
                let dest = &batch.destination;
                if !dest.preview.is_empty()
                    && let Target::Timeline(track) = &dest.target
                    && let Ok(placement) =
                        timeline_placement(project, track.as_ref(), dest.start, dest.collision)
                {
                    drag.append_files(project, placement, &dest.preview);
                }
            }
            (!drag.clips.is_empty()).then_some(drag)
        }

        pub fn is_empty(&self) -> bool {
            self.pending.is_empty()
        }
    }

    fn prepare_paths(
        mut prepared: PreparedFiles,
        project_path: PathBuf,
        cancellation: CancelToken,
    ) -> Result<PreparedFiles, String> {
        for path in &prepared.paths {
            imports::validate_shared_source(path, &project_path)?;
        }
        let sync = prepared.paths.len() != prepared.owned_files.len()
            && shrimply_project_service::SharedWorkspace::open(&project_path)?.is_some();
        for path in &mut prepared.paths {
            if cancellation.is_cancelled() {
                return Err("Media import was cancelled".into());
            }
            let local = sync
                .then(|| path.canonicalize().map_err(|error| error.to_string()))
                .transpose()?;
            let mut original = None;
            if import::file_kind(path) == Some(import::FileKind::RemuxToMp4) {
                let source = Asset::new(path.clone()).snapshot()?;
                if sync {
                    let directory =
                        project::project_directory_for(&project_path).join("media/sync-imports");
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or("Media filename must be valid UTF-8")?;
                    let staged = import::stage_source_in(path, None, name, &directory)?;
                    if staged.created {
                        prepared
                            .owned_files
                            .push(OwnedFile::new(staged.path.clone()));
                    }
                    original = Some(staged.path);
                }
                let input = original.as_deref().unwrap_or(path);
                let output = import::remux_to_mp4(input, cancellation.clone())?;
                source.verify_current()?;
                *path = output.path().to_owned();
                prepared.owned_files.push(output);
            }
            if let Some(local) = local {
                prepared
                    .sync_sources
                    .insert(path.clone(), (local, original));
            }
        }
        Ok(prepared)
    }

    pub(super) fn apply_project_captions(
        project: &mut Project,
        target: &Target,
        start: Time,
        collision: DragCollisionMode,
        info: &import::MediaInfo,
    ) -> Result<(import::ImportResult, Time), String> {
        use shrimply_editing_api::protocol::CollisionBehavior;
        let Target::Timeline(target) = target else {
            unreachable!("project-file imports use a timeline drop destination");
        };
        let target = target
            .as_ref()
            .filter(|track| track.key.kind == TrackKind::Caption)
            .map(|track| track.address.clone());
        let collision = match collision {
            DragCollisionMode::Overwrite if target.is_some() => CollisionBehavior::Overwrite,
            DragCollisionMode::Block => CollisionBehavior::Reject,
            _ => CollisionBehavior::NewTrack,
        };
        info.snapshot.ensure_current()?;
        let imported = imports::insert_bin_captions(project, info, start, target, collision)?;
        let end = caption_import_end(project, &imported, start);
        Ok((imported, end))
    }

    fn apply_inspected_files(
        project: &Project,
        destination: Destination,
        origin: &AssetOrigin,
        files: Vec<InspectedFile>,
    ) -> Result<(Project, import::ImportResult), String> {
        let registered_batch = files.iter().any(|file| file.project_stamp.is_some());
        let mut candidate = project.clone();
        if registered_batch {
            candidate.index_assets()?;
            for stamp in files.iter().filter_map(|file| file.project_stamp.as_ref()) {
                stamp.verify(&candidate)?;
            }
        }
        let (mut candidate, imported) = apply_ready(
            candidate,
            destination,
            files,
            |candidate,
             InspectedFile {
                 info,
                 project_stamp,
                 sync_source,
             }| {
                let registered = project_stamp.is_some();
                let info = if !registered
                    && info.project_file.is_none()
                    && info.caption_cues.is_empty()
                    && (sync_source.is_some() || *origin != AssetOrigin::Imported)
                {
                    let source = candidate
                        .register_asset_with_origin(info.source.clone(), origin.clone())?;
                    if let Some((local, original)) = sync_source {
                        let path = source
                            .project_path()
                            .expect("registered source has a project path");
                        candidate.set_asset_import_source(path, local, original.map(Asset::new));
                    }
                    let mut info = info;
                    Arc::make_mut(&mut info).source = source;
                    info
                } else {
                    info
                };
                Ok((registered, info))
            },
        )?;
        if !registered_batch {
            candidate.index_assets()?;
        }
        Ok((candidate, imported))
    }
}
