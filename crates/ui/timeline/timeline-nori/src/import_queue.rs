use crate::{
    DragCollisionMode,
    external_content::OwnedFile,
    import,
    items::NewItemTarget,
    project::{self, Asset, AssetOrigin, AssetSnapshot, CanvasSize, Project, Time},
};
use shrimply_editing_api::imports::{self, ImportPreparation};
use shrimply_resource_pipeline::{CancelToken, Event, Subscription, TryNext};
use shrimply_timeline_edit::{TrackKey, TrackKind, selection_state};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

static NEXT_BATCH: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct BatchId(u64);

pub struct ImportStart {
    pub batch: BatchId,
    pub needs_remux: bool,
}

pub struct Completion {
    pub batch: BatchId,
    pub paths: Vec<PathBuf>,
    pub cancelled: bool,
    pub result: Result<(import::ImportResult, Time), String>,
}

/// Offered only after the remuxed file has been successfully imported.
/// Dropping the request keeps the original.
pub struct SourceDeletion {
    source: AssetSnapshot,
    output: AssetSnapshot,
}

impl SourceDeletion {
    pub fn source(&self) -> &std::path::Path {
        self.source.path()
    }

    pub fn delete(self) -> Result<(), String> {
        self.output.verify_current()?;
        self.source.verify_current()?;
        std::fs::remove_file(self.source.path())
            .map_err(|error| format!("Could not delete {}: {error}", self.source.path().display()))
    }
}

#[derive(Clone, Copy)]
pub struct Placement {
    pub start: Time,
    pub target: NewItemTarget,
    pub collision: DragCollisionMode,
}

/// Stable track address and exact snapped time captured when an external drop occurs.
pub struct Destination {
    target: Target,
    start: Time,
    collision: DragCollisionMode,
}

pub fn destination(project: &Project, placement: Placement) -> Result<Destination, String> {
    let track = match placement.target {
        NewItemTarget::Automatic => None,
        NewItemTarget::AtY(y) => {
            let rows = crate::items::track_rows(project);
            timeline_drop_row(&rows, y)?.map(|index| rows[index].address.clone())
        }
    };
    Ok(Destination {
        target: Target::Timeline(track),
        start: placement.start,
        collision: placement.collision,
    })
}

pub(crate) fn timeline_drop_row(
    rows: &[crate::items::TrackRow],
    y: f64,
) -> Result<Option<usize>, &'static str> {
    let index = crate::math::track_row_at_y(y).filter(|&index| index < rows.len());
    if index.is_some_and(|index| rows[index].root_key.is_none()) {
        return Err(
            "Import into an expanded nested track is not supported yet. Drop onto a top-level track.",
        );
    }
    Ok(index)
}

struct Inspection {
    path: PathBuf,
    subscription: Subscription<import::InspectionKey, (), import::MediaInfo>,
    info: Option<Arc<import::MediaInfo>>,
}

struct PendingBatch {
    batch: BatchId,
    origin: AssetOrigin,
    target: Target,
    start: Time,
    collision: DragCollisionMode,
    phase: Phase,
}

enum Phase {
    Pending {
        sources: Vec<PathBuf>,
        canvas_size: CanvasSize,
        default_duration: Time,
    },
    Remuxing {
        sources: Vec<PathBuf>,
        job: RemuxJob,
        canvas_size: CanvasSize,
        default_duration: Time,
    },
    Inspecting {
        inspections: Vec<Inspection>,
        owned_files: Vec<OwnedFile>,
        source_deletions: Vec<SourceDeletion>,
    },
    ProjectFile {
        project_path: PathBuf,
        paths: Vec<String>,
        default_duration: Time,
        preparation: Option<ProjectFileInspection>,
    },
    Failed {
        sources: Vec<PathBuf>,
        error: String,
    },
}

pub(crate) struct InspectedProjectFile {
    stamp: imports::BinFileStamp,
    info: import::MediaInfo,
}

pub(crate) enum ProjectFileInspection {
    Pending(ImportPreparation<Vec<InspectedProjectFile>>),
    Ready(Result<Vec<InspectedProjectFile>, String>),
}

impl ProjectFileInspection {
    pub(crate) fn start(
        project: &Project,
        paths: &[String],
        duration: Time,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let project = project.clone();
        let paths = paths.to_vec();
        let prepare = move || {
            let project = project.indexed_assets()?;
            paths
                .into_iter()
                .map(|path| {
                    imports::approve_bin_inspection(&project, &path)?;
                    let info = imports::inspect_bin_file(&project, &path, duration)
                        .map_err(|error| format!("{path}: {error}"))?;
                    let stamp = imports::BinFileStamp::new(&project, path);
                    Ok(InspectedProjectFile { stamp, info })
                })
                .collect()
        };
        match ImportPreparation::start_notifying(prepare, move || {
            if let Some(wake) = wake {
                wake();
            }
        }) {
            Ok(job) => Self::Pending(job),
            Err(error) => Self::Ready(Err(error)),
        }
    }

    pub(crate) fn poll(&mut self) -> bool {
        if let Self::Pending(job) = self
            && let Some(result) = job.poll()
        {
            *self = Self::Ready(result);
            return true;
        }
        false
    }

    pub(crate) fn info(&self) -> Option<&import::MediaInfo> {
        match self {
            Self::Ready(Ok(files)) => files.first().map(|file| &file.info),
            _ => None,
        }
    }
}

struct RemuxJob {
    receiver: mpsc::Receiver<Result<PreparedFiles, String>>,
    cancellation: CancelToken,
}

impl Drop for RemuxJob {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

struct PreparedFiles {
    paths: Vec<PathBuf>,
    owned_files: Vec<OwnedFile>,
    source_deletions: Vec<SourceDeletion>,
}

#[derive(Clone)]
enum Target {
    Timeline(Option<project::TrackAddress>),
    Tracks(Vec<project::TrackAddress>),
}

/// Owns imports from confirmation through preparation and commit, in submission order.
#[derive(Default)]
pub struct ImportQueue {
    pending: VecDeque<PendingBatch>,
    completed: VecDeque<Completion>,
    source_deletions: VecDeque<SourceDeletion>,
}

impl Phase {
    fn new(paths: Vec<PathBuf>, canvas_size: CanvasSize, default_duration: Time) -> Self {
        if paths
            .iter()
            .any(|path| import::file_kind(path) == Some(import::FileKind::RemuxToMp4))
        {
            Self::Pending {
                sources: paths,
                canvas_size,
                default_duration,
            }
        } else {
            Self::inspect(
                PreparedFiles {
                    paths,
                    owned_files: Vec::new(),
                    source_deletions: Vec::new(),
                },
                canvas_size,
                default_duration,
            )
        }
    }

    fn inspect(prepared: PreparedFiles, canvas_size: CanvasSize, default_duration: Time) -> Self {
        Self::Inspecting {
            inspections: prepared
                .paths
                .into_iter()
                .map(|path| Inspection {
                    subscription: import::request_inspection(
                        path.clone(),
                        canvas_size,
                        default_duration,
                    ),
                    path,
                    info: None,
                })
                .collect(),
            owned_files: prepared.owned_files,
            source_deletions: prepared.source_deletions,
        }
    }

    fn poll(&mut self) -> Option<Result<(), String>> {
        match self {
            Self::Pending { .. } => return None,
            Self::ProjectFile { .. } => {
                unreachable!("project file inspections have their own result")
            }
            Self::Failed { error, .. } => return Some(Err(error.clone())),
            Self::Remuxing {
                job,
                canvas_size,
                default_duration,
                ..
            } => match job.receiver.try_recv() {
                Ok(Ok(prepared)) => {
                    *self = Self::inspect(prepared, *canvas_size, *default_duration);
                }
                Ok(Err(error)) => return Some(Err(error)),
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Some(Err("Media remux worker stopped unexpectedly".into()));
                }
            },
            Self::Inspecting { .. } => {}
        }
        let Self::Inspecting { inspections, .. } = self else {
            unreachable!("prepared import must be inspecting");
        };
        for inspection in inspections {
            if inspection.info.is_some() {
                continue;
            }
            loop {
                let error = match inspection.subscription.try_next() {
                    TryNext::Empty => return None,
                    TryNext::Event(Event::Progress(_)) => continue,
                    TryNext::Event(Event::Finished(info)) => {
                        if info.source.path() != inspection.path {
                            return Some(
                                Err("Media inspection returned a different source".into()),
                            );
                        }
                        inspection.info = Some(info);
                        break;
                    }
                    TryNext::Event(Event::Failed(error)) => error.to_string(),
                    TryNext::Event(Event::Cancelled) => "media inspection was cancelled".into(),
                    TryNext::Closed => "media inspection worker stopped unexpectedly".into(),
                };
                return Some(Err(format!("{}: {error}", inspection.path.display())));
            }
        }
        Some(Ok(()))
    }
}

impl ImportQueue {
    pub(crate) fn enqueue_project_files(
        &mut self,
        project_path: PathBuf,
        paths: Vec<String>,
        destination: Destination,
        default_duration: Time,
        preparation: Option<ProjectFileInspection>,
    ) -> BatchId {
        let batch = self.reserve_batch();
        self.push(PendingBatch {
            batch,
            target: destination.target,
            start: destination.start,
            collision: destination.collision,
            origin: AssetOrigin::Imported,
            phase: Phase::ProjectFile {
                project_path,
                paths,
                default_duration,
                preparation,
            },
        });
        batch
    }

    pub fn enqueue(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        project: &Project,
        placement: Placement,
        default_duration: Time,
    ) -> Result<ImportStart, String> {
        let batch = self.reserve_batch();
        self.enqueue_reserved(
            batch,
            paths.into_iter().collect(),
            project,
            placement,
            default_duration,
            AssetOrigin::Imported,
        )
    }

    pub(crate) fn reserve_batch(&mut self) -> BatchId {
        BatchId(
            NEXT_BATCH
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |batch| {
                    batch.checked_add(1)
                })
                .expect("import batch counter overflow"),
        )
    }

    pub(crate) fn enqueue_reserved(
        &mut self,
        batch: BatchId,
        paths: Vec<PathBuf>,
        project: &Project,
        placement: Placement,
        default_duration: Time,
        origin: AssetOrigin,
    ) -> Result<ImportStart, String> {
        let destination = destination(project, placement)?;
        self.enqueue_captured(batch, paths, project, destination, default_duration, origin)
    }

    pub fn enqueue_destination(
        &mut self,
        paths: Vec<PathBuf>,
        project: &Project,
        destination: Destination,
        default_duration: Time,
    ) -> Result<ImportStart, String> {
        let batch = self.reserve_batch();
        self.enqueue_captured(
            batch,
            paths,
            project,
            destination,
            default_duration,
            AssetOrigin::Imported,
        )
    }

    fn enqueue_captured(
        &mut self,
        batch: BatchId,
        paths: Vec<PathBuf>,
        project: &Project,
        destination: Destination,
        default_duration: Time,
        origin: AssetOrigin,
    ) -> Result<ImportStart, String> {
        crate::external_content::validate_dropped_files(&paths)?;
        let pending = PendingBatch {
            batch,
            origin,
            target: destination.target,
            start: destination.start,
            collision: destination.collision,
            phase: Phase::new(paths, project.canvas_size, default_duration),
        };
        Ok(self.push(pending))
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
        for path in &paths {
            let file_kind = import::file_kind(path).ok_or("unsupported file type")?;
            if kind == TrackKind::Caption && file_kind != import::FileKind::Vtt {
                return Err("only VTT files can be imported to caption tracks".into());
            }
            if kind != TrackKind::Caption && file_kind == import::FileKind::Vtt {
                return Err("VTT files can only be imported to caption tracks".into());
            }
        }
        let batch = self.reserve_batch();
        let pending = PendingBatch {
            batch,
            origin: AssetOrigin::Imported,
            target: Target::Tracks(tracks),
            start,
            collision: DragCollisionMode::NewTrack,
            phase: Phase::new(paths, project.canvas_size, default_duration),
        };
        Ok(self.push(pending))
    }

    fn push(&mut self, pending: PendingBatch) -> ImportStart {
        let needs_remux = matches!(pending.phase, Phase::Pending { .. });
        let batch = pending.batch;
        self.pending.push_back(pending);
        ImportStart { batch, needs_remux }
    }

    pub fn confirm_remux(&mut self, batch: BatchId, accepted: bool) -> Result<(), String> {
        let index = self
            .pending
            .iter()
            .position(|pending| pending.batch == batch)
            .ok_or("Remux request is no longer active")?;
        if !matches!(self.pending[index].phase, Phase::Pending { .. }) {
            return Err("Remux request has already been answered".into());
        }
        let mut pending = self.pending.remove(index).expect("pending remux exists");
        let Phase::Pending {
            sources,
            canvas_size,
            default_duration,
        } = pending.phase
        else {
            unreachable!("validated pending remux");
        };
        if !accepted {
            self.completed.push_back(Completion {
                batch,
                paths: sources,
                cancelled: true,
                result: Err("Media import was cancelled".into()),
            });
            return Ok(());
        }
        let paths = sources.clone();
        let cancellation = CancelToken::default();
        let worker_cancellation = cancellation.clone();
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("media-remux".into())
            .spawn(move || {
                let result = (|| {
                    let mut prepared = PreparedFiles {
                        paths: Vec::new(),
                        owned_files: Vec::new(),
                        source_deletions: Vec::new(),
                    };
                    for path in paths {
                        if worker_cancellation.is_cancelled() {
                            return Err("Media import was cancelled".into());
                        }
                        if import::file_kind(&path) == Some(import::FileKind::RemuxToMp4) {
                            let source = Asset::new(path.clone()).snapshot()?;
                            let output = import::remux_to_mp4(&path, worker_cancellation.clone())?;
                            source.verify_current()?;
                            prepared.source_deletions.push(SourceDeletion {
                                source,
                                output: Asset::new(output.path()).snapshot()?,
                            });
                            prepared.paths.push(output.path().to_path_buf());
                            prepared.owned_files.push(output);
                        } else {
                            prepared.paths.push(path);
                        }
                    }
                    Ok(prepared)
                })();
                let _ = sender.send(result);
            });
        pending.phase = match spawned {
            Ok(_) => Phase::Remuxing {
                sources,
                job: RemuxJob {
                    receiver,
                    cancellation,
                },
                canvas_size,
                default_duration,
            },
            Err(error) => Phase::Failed {
                sources,
                error: format!("Could not start media remux worker: {error}"),
            },
        };
        self.pending.insert(index, pending);
        Ok(())
    }

    pub fn poll(
        &mut self,
        project: &mut Project,
        wake: Option<&Arc<dyn Fn() + Send + Sync>>,
    ) -> Option<Completion> {
        if let Some(completion) = self.completed.pop_front() {
            return Some(completion);
        }
        if project::provisional_gesture_active() {
            return None;
        }
        let pending = self.pending.front_mut()?;
        if let Phase::ProjectFile {
            project_path,
            paths,
            default_duration,
            preparation,
        } = &mut pending.phase
        {
            let result = if *project_path != project::active_project_path() {
                Err("The project changed while the file drop was pending".into())
            } else {
                let inspection = preparation.get_or_insert_with(|| {
                    ProjectFileInspection::start(project, paths, *default_duration, wake.cloned())
                });
                inspection.poll();
                match preparation.take()? {
                    ProjectFileInspection::Ready(result) => result,
                    pending => {
                        *preparation = Some(pending);
                        return None;
                    }
                }
            };
            let PendingBatch {
                batch,
                target,
                start,
                collision,
                ..
            } = self
                .pending
                .pop_front()
                .expect("finished project file inspection");
            let result = result.and_then(|files| {
                let (candidate, imported) =
                    apply_project_files(project, &target, start, collision, &files)?;
                project::commit_edit_checked(&candidate, "Insert project files")?;
                let duration = candidate.duration();
                *project = candidate;
                Ok((imported, duration))
            });
            return Some(Completion {
                batch,
                paths: Vec::new(),
                cancelled: false,
                result,
            });
        }
        let prepared = pending.phase.poll()?;
        let PendingBatch {
            batch,
            origin,
            target,
            mut start,
            collision,
            phase,
        } = self.pending.pop_front().expect("completed import exists");
        let (inspections, owned_files, source_deletions) = match phase {
            Phase::Inspecting {
                inspections,
                owned_files,
                source_deletions,
            } => (inspections, owned_files, source_deletions),
            Phase::Remuxing { sources, .. } | Phase::Failed { sources, .. } => {
                return Some(Completion {
                    batch,
                    paths: sources,
                    cancelled: false,
                    result: Err(prepared.expect_err("remux cannot complete before inspection")),
                });
            }
            Phase::Pending { .. } | Phase::ProjectFile { .. } => {
                unreachable!("invalid completed import phase")
            }
        };
        let paths = inspections
            .iter()
            .map(|inspection| inspection.path.clone())
            .collect();
        let mut ebi_imports = Vec::new();
        let result = prepared.and_then(|()| {
            let mut candidate = project.clone();
            let mut imported = import::ImportResult::default();
            for inspection in inspections {
                let info = inspection
                    .info
                    .expect("completed inspection has media info");
                let info = if info.visual_kind == Some(import::VisualMediaKind::Ebi) {
                    let (mut assets, registered) =
                        shrimply_editing_api::imports::prepare_ebi_asset(
                            candidate,
                            info.source.path(),
                            &project::active_project_path(),
                            info.duration,
                        )?;
                    assets.promote()?;
                    candidate = assets.project.clone();
                    ebi_imports.push(assets);
                    Arc::new(registered)
                } else {
                    if origin != AssetOrigin::Imported {
                        candidate
                            .register_asset_with_origin(info.source.clone(), origin.clone())?;
                    }
                    info
                };
                let (next, end) = apply_pending(&mut candidate, &target, start, collision, &info)
                    .map_err(|error| format!("{}: {error}", info.source.display()))?;
                imported.append(next);
                start = end;
            }
            candidate.index_assets()?;
            project::commit_edit_checked(&candidate, "import-media")?;
            let duration = candidate.duration();
            *project = candidate;
            for file in owned_files {
                file.keep();
            }
            self.source_deletions.extend(source_deletions);
            Ok((imported, duration))
        });
        if result.is_err() {
            for stage in ebi_imports.iter_mut().rev() {
                stage.discard_promoted();
            }
        }
        Some(Completion {
            batch,
            paths,
            cancelled: false,
            result,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.completed.is_empty()
    }

    /// Temporary provider/download copies keep only sources referenced by the commit.
    /// External originals retain their separate, user-confirmed deletion request.
    pub(crate) fn finish_owned_sources(&mut self, files: Vec<OwnedFile>, paths: &[PathBuf]) {
        self.source_deletions
            .retain(|request| !files.iter().any(|file| file.path() == request.source()));
        for file in files {
            if paths.iter().any(|path| path == file.path()) {
                file.keep();
            }
        }
    }

    pub fn take_source_deletion(&mut self) -> Option<SourceDeletion> {
        self.source_deletions.pop_front()
    }
}

fn apply_project_files(
    project: &Project,
    target: &Target,
    mut start: Time,
    collision: DragCollisionMode,
    files: &[InspectedProjectFile],
) -> Result<(Project, import::ImportResult), String> {
    for file in files {
        file.stamp.verify(project)?;
    }
    let mut candidate = project.clone();
    candidate.index_assets()?;
    let mut imported = import::ImportResult::default();
    for file in files {
        let (next, end) = apply_project_file(&mut candidate, target, start, collision, &file.info)?;
        imported.append(next);
        start = end;
    }
    Ok((candidate, imported))
}

fn apply_project_file(
    project: &mut Project,
    target: &Target,
    start: Time,
    collision: DragCollisionMode,
    info: &import::MediaInfo,
) -> Result<(import::ImportResult, Time), String> {
    if info.caption_cues.is_empty() {
        let (result, end) = apply_pending(project, target, start, collision, info)?;
        if !result.video && !result.audio {
            return Err("The file cannot be inserted at this timeline position".into());
        }
        return Ok((result, end));
    }
    use shrimply_editing_api::protocol::CollisionBehavior;
    let Target::Timeline(target) = target else {
        unreachable!("project-file imports use a timeline drop destination");
    };
    let target = target
        .as_ref()
        .filter(|track| track.kind() == project::ItemKind::Caption)
        .cloned();
    let collision = match collision {
        DragCollisionMode::Overwrite if target.is_some() => CollisionBehavior::Overwrite,
        DragCollisionMode::Block => CollisionBehavior::Reject,
        _ => CollisionBehavior::NewTrack,
    };
    info.snapshot.ensure_current()?;
    imports::insert_bin_captions(project, info, start, target, collision)?;
    let (_, end) = crate::import_placement::import_range(project, start, info.duration);
    Ok((
        import::ImportResult {
            captions: true,
            ..Default::default()
        },
        end,
    ))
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
            let target = if let Some(track) = track {
                let row = crate::items::row_for_address(project, track)
                    .ok_or("drop destination track was removed while inspecting media")?;
                NewItemTarget::AtY(crate::drawing::row_y(row))
            } else {
                NewItemTarget::Automatic
            };
            let preview = import::preview(
                project,
                info.duration,
                info.video_streams,
                info.audio_streams,
                start,
                target,
                collision,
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
            let indices = keys.iter().map(|key| key.track_index).collect::<Vec<_>>();
            let imported = if kind == TrackKind::Caption {
                import::apply_vtt_cues_to_tracks(project, &info.caption_cues, &indices, start)?
            } else {
                import::apply_media_to_tracks(project, info, kind, &indices, start)?
            };
            let (_, end) = crate::import_placement::import_range(project, start, info.duration);
            Ok((imported, end))
        }
    }
}

#[cfg(test)]
mod media_bin_preview_fixture {
    use super::*;

    #[test]
    fn blob_prores_preview_and_drop_use_the_same_exact_duration() {
        let bytes: Arc<[u8]> = std::fs::read(std::env::var_os("SHRIMPLY_TEST_PRORES").unwrap())
            .unwrap()
            .into();
        let mut asset = Asset::new("blobs/remote-fixture.mov");
        asset.bind_reader(bytes.len() as u64, move || {
            Ok(Box::new(std::io::Cursor::new(bytes.clone())))
        });
        let mut project = Project {
            fps: panko_core::Fraction::from(24_u64),
            ..Project::default()
        };
        let paths = [
            "media/first-clip".to_string(),
            "media/next-clip".to_string(),
        ];
        for path in &paths {
            project.insert_asset(path.clone(), asset.clone()).unwrap();
        }

        let payloads = paths.each_ref().map(|path| imports::bin_drag_payload(path));
        assert_eq!(
            imports::dragged_bin_files(&payloads[0]).unwrap().1,
            paths[..1],
        );
        let batch = serde_json::to_string(&payloads).unwrap();
        let (_, decoded) = imports::dragged_bin_files(&batch).unwrap();
        assert_eq!(decoded, paths);

        let (send, receive) = mpsc::channel();
        let mut inspection = ProjectFileInspection::start(
            &project,
            &decoded,
            Time::from_seconds(8),
            Some(Arc::new(move || send.send(()).unwrap())),
        );
        receive
            .recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        assert!(inspection.poll());
        let expected = Time::from_fraction(15, 4);
        let info = inspection.info().expect("inspected remote ProRes");
        assert_eq!(info.source.project_path(), Some(paths[0].as_str()));
        assert_eq!(info.duration, expected);
        let start = Time::from_seconds(1);
        let preview = import::preview(
            &project,
            info.duration,
            info.video_streams,
            info.audio_streams,
            start,
            NewItemTarget::Automatic,
            DragCollisionMode::NewTrack,
        );
        assert_eq!(preview.end.saturating_sub(preview.start), expected);
        let ProjectFileInspection::Ready(result) = inspection else {
            unreachable!("preview inspection is ready for drop");
        };
        let files = result.unwrap();
        let (candidate, imported) = apply_project_files(
            &project,
            &Target::Timeline(None),
            start,
            DragCollisionMode::NewTrack,
            &files,
        )
        .unwrap();
        assert_eq!(imported.selection.len(), 2);
        assert_eq!(project.video_items().count(), 0);
        let clips: Vec<_> = candidate.video_items().collect();
        assert_eq!(clips.len(), 2);
        for (clip, path) in clips.iter().zip(&paths) {
            assert_eq!(clip.file.project_path(), Some(path.as_str()));
        }
        assert_eq!(clips[0].start, preview.start);
        assert_eq!(clips[0].end, preview.end);
        assert_eq!(clips[1].start, preview.end);
        assert_eq!(clips[1].end.saturating_sub(clips[1].start), expected);
    }
}
