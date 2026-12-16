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
    target: Target,
    start: Time,
    collision: DragCollisionMode,
    #[cfg(not(target_arch = "wasm32"))]
    sync_sources: bool,
}

impl Destination {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn staged_sources(mut self) -> Self {
        self.sync_sources = false;
        self
    }
}

pub fn destination(project: &Project, placement: Placement) -> Result<Destination, String> {
    let track = match placement.target {
        NewItemTarget::Automatic => None,
        NewItemTarget::AtY(y) => {
            let layout = crate::rows::TrackLayout::build(project, &[]);
            timeline_drop_row(&layout, y)?.map(|(_, row)| row.address.clone())
        }
    };
    Ok(Destination {
        target: Target::Timeline(track),
        start: placement.start,
        collision: placement.collision,
        #[cfg(not(target_arch = "wasm32"))]
        sync_sources: true,
    })
}

pub(crate) fn timeline_drop_row(
    layout: &crate::rows::TrackLayout,
    y: f64,
) -> Result<Option<(usize, &crate::items::TrackRow)>, &'static str> {
    use crate::rows::LayoutRow;
    let Some(index) = crate::math::track_row_at_y(y) else {
        return Ok(None);
    };
    // Provisional rows belong to the last preview, not the project being edited.
    let row = layout
        .entries
        .iter()
        .filter_map(|entry| match entry {
            LayoutRow::Real(row) => Some(row),
            LayoutRow::Virtual(_) => None,
        })
        .nth(index);
    if row.is_some_and(|row| row.root_key.is_none()) {
        return Err(
            "Import into an expanded nested track is not supported yet. Drop onto a top-level track.",
        );
    }
    Ok(row.map(|row| (index, row)))
}

#[derive(Clone)]
enum Target {
    Timeline(Option<project::TrackAddress>),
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
            && track.kind() == project::ItemKind::Caption
        {
            apply_pending(
                &mut candidate,
                &Target::Tracks(vec![track.clone()]),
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
                NewItemTarget::AtY(crate::math::row_y(row))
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
            let indices: Vec<_> = keys.iter().map(|key| key.track_index).collect();
            let imported = if kind == TrackKind::Caption {
                import::apply_vtt_cues_to_tracks(project, &info.caption_cues, &indices, start)?
            } else {
                import::apply_media_to_tracks(project, info, kind, &indices, start)?
            };
            let end = if imported.captions {
                caption_import_end(project, &imported, start)
            } else {
                crate::import_placement::import_range(project, start, info.duration).1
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
            destination(&project, placement.ok_or("Missing import placement")?)?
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
        external_content::OwnedFile,
        project::{Asset, AssetOrigin, AssetSnapshot},
    };
    use shrimply_editing_api::{bin_drag::BinFiles, imports};
    use shrimply_project_document::project::ProjectChanges;
    use shrimply_resource_pipeline::{CancelToken, process::ProcessTask};
    use shrimply_timeline_edit::{TrackKey, TrackKind};
    use std::{
        collections::VecDeque,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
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
        sync_original: Option<PathBuf>,
    }

    impl SourceDeletion {
        pub fn source(&self) -> &std::path::Path {
            self.source.path()
        }

        pub fn delete(self) -> Result<(), String> {
            self.output.verify_current()?;
            self.source.verify_current()?;
            std::fs::remove_file(self.source.path()).map_err(|error| {
                format!("Could not delete {}: {error}", self.source.path().display())
            })
        }
    }

    type Inspection = Arc<ProcessTask<Arc<import::MediaInfo>>>;
    type EbiBundle = (
        imports::PreparedEdit,
        ProjectChanges,
        Vec<import::MediaInfo>,
    );

    struct PendingBatch {
        batch: BatchId,
        origin: AssetOrigin,
        destination: Destination,
        default_duration: Time,
        phase: Phase,
    }

    enum Phase {
        Pending {
            sources: Vec<PathBuf>,
        },
        Preparing {
            sources: Vec<PathBuf>,
            job: ProcessTask<PreparedFiles>,
        },
        Inspecting {
            prepared: PreparedFiles,
            inspections: Vec<Option<Inspection>>,
            bundle: Option<(PathBuf, ProcessTask<EbiBundle>)>,
        },
        ProjectFile {
            files: BinFiles,
            preparation: Option<ProjectFileInspection>,
        },
    }

    pub(crate) struct InspectedFile {
        info: Arc<import::MediaInfo>,
        project_stamp: Option<imports::BinFileStamp>,
        sync_source: Option<(PathBuf, Option<PathBuf>)>,
    }

    #[derive(Default)]
    struct InspectedBatch {
        bundle: Option<(imports::PreparedEdit, ProjectChanges)>,
        files: Vec<InspectedFile>,
        owned_files: Vec<OwnedFile>,
        source_deletions: Vec<SourceDeletion>,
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
            let job =
                shrimply_dependency_queue::enqueue_setup("Inspect project media", move |_| {
                    let project = project.indexed_assets()?;
                    files
                        .paths()
                        .map(|path| {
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

        pub(crate) fn info(&self) -> Option<&import::MediaInfo> {
            match self {
                Self::Ready(Ok(files)) => files.first().map(|file| file.info.as_ref()),
                _ => None,
            }
        }
    }

    #[derive(Default)]
    struct PreparedFiles {
        paths: Vec<PathBuf>,
        owned_files: Vec<OwnedFile>,
        source_deletions: Vec<SourceDeletion>,
    }

    /// Owns imports from confirmation through preparation and commit, in submission order.
    #[derive(Default)]
    pub struct ImportQueue {
        pending: VecDeque<PendingBatch>,
        completed: VecDeque<Completion>,
        source_deletions: VecDeque<SourceDeletion>,
    }

    impl Phase {
        fn new(paths: Vec<PathBuf>, project: &Project, default_duration: Time) -> Self {
            if paths
                .iter()
                .any(|path| import::file_kind(path) == Some(import::FileKind::RemuxToMp4))
            {
                Self::Pending { sources: paths }
            } else {
                Self::inspect(
                    PreparedFiles {
                        paths,
                        ..Default::default()
                    },
                    project,
                    default_duration,
                )
            }
        }

        fn inspect(prepared: PreparedFiles, project: &Project, default_duration: Time) -> Self {
            // Resolve each Ebi bundle once, including drawing-only dependencies.
            // All Ebi entries share one draft so their project prefixes cannot collide.
            let mut ebi = Vec::new();
            let inspections = prepared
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
            let bundle = (!ebi.is_empty()).then(|| {
                let draft = project.clone();
                let path = project::active_project_path();
                let target = path.clone();
                let job = shrimply_dependency_queue::enqueue_setup("Import Ebi files", move |_| {
                    imports::prepare_ebi_assets(&draft, &ebi, &target, default_duration)
                });
                (path, job)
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
        ) -> Option<Result<(), String>> {
            match self {
                Self::Pending { .. } => return None,
                Self::ProjectFile { files, preparation } => {
                    if !files.is_current() {
                        return Some(Err(
                            "The project changed while the file drop was pending".into()
                        ));
                    }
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
                Self::Preparing { job, .. } => {
                    let std::task::Poll::Ready(result) = job.poll_with_wake(wake) else {
                        return None;
                    };
                    let prepared = match result {
                        Ok(files) => files,
                        Err(error) => return Some(Err(error)),
                    };
                    *self = Self::inspect(prepared, project, default_duration);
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
            if let Some((path, job)) = bundle {
                if *path != project::active_project_path() {
                    return Some(Err(
                        "The project changed while the file drop was pending".into()
                    ));
                }
                if !job.has_result() {
                    return None;
                }
            }
            inspections
                .iter()
                .flatten()
                .all(|job| job.has_result())
                .then_some(Ok(()))
        }

        fn into_inspected(
            self,
            status: Result<(), String>,
        ) -> (Vec<PathBuf>, Result<InspectedBatch, String>) {
            match self {
                Self::Inspecting {
                    prepared,
                    inspections,
                    bundle,
                } => {
                    let batch = status.and_then(|()| {
                        let (bundle, mut ebi) = if let Some((_, job)) = bundle {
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
                                    return Err(
                                        "Media inspection returned a different source".into()
                                    );
                                }
                                info
                            } else {
                                Arc::new(ebi.next().expect("inspected Ebi file"))
                            };
                            files.push(InspectedFile {
                                info,
                                project_stamp: None,
                                sync_source: None,
                            });
                        }
                        Ok(InspectedBatch {
                            files,
                            bundle,
                            owned_files: prepared.owned_files,
                            source_deletions: prepared.source_deletions,
                        })
                    });
                    (prepared.paths, batch)
                }
                Self::ProjectFile { preparation, .. } => {
                    let batch = status.map(|()| {
                        let Some(ProjectFileInspection::Ready(Ok(files))) = preparation else {
                            unreachable!("completed project file inspection has media info")
                        };
                        InspectedBatch {
                            files,
                            ..Default::default()
                        }
                    });
                    (Vec::new(), batch)
                }
                Self::Preparing { sources, .. } => (
                    sources,
                    Err(status.expect_err("preparation cannot complete before inspection")),
                ),
                Self::Pending { .. } => unreachable!("unstarted import cannot complete"),
            }
        }
    }

    impl ImportQueue {
        pub(crate) fn enqueue_project_files(
            &mut self,
            files: BinFiles,
            destination: Destination,
            default_duration: Time,
            preparation: Option<ProjectFileInspection>,
        ) -> BatchId {
            self.push(
                AssetOrigin::Imported,
                destination.staged_sources(),
                default_duration,
                Phase::ProjectFile { files, preparation },
            )
            .batch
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
                let file = store_clipboard_image(&directory, &image.bytes)?;
                Ok(PreparedFiles {
                    paths: vec![file.path().to_owned()],
                    owned_files: vec![file],
                    ..Default::default()
                })
            });
            self.push(
                origin,
                destination.staged_sources(),
                default_duration,
                Phase::Preparing {
                    sources: Vec::new(),
                    job: graph.submit(image),
                },
            );
            Ok(())
        }

        pub fn enqueue_destination(
            &mut self,
            paths: Vec<PathBuf>,
            project: &Project,
            mut destination: Destination,
            default_duration: Time,
        ) -> Result<ImportStart, String> {
            crate::external_content::validate_dropped_files(&paths)?;
            destination.sync_sources = destination.sync_sources && shared_project();
            Ok(self.push(
                AssetOrigin::Imported,
                destination,
                default_duration,
                Phase::new(paths, project, default_duration),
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
            for path in &paths {
                let is_vtt = import::file_kind(path).ok_or("unsupported file type")?
                    == import::FileKind::Vtt;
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
                target: Target::Tracks(tracks),
                start,
                collision: DragCollisionMode::NewTrack,
                sync_sources: shared_project(),
            };
            Ok(self.push(
                AssetOrigin::Imported,
                dest,
                default_duration,
                Phase::new(paths, project, default_duration),
            ))
        }

        fn push(
            &mut self,
            origin: AssetOrigin,
            destination: Destination,
            default_duration: Time,
            phase: Phase,
        ) -> ImportStart {
            let batch = BatchId(
                NEXT_BATCH
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |batch| {
                        batch.checked_add(1)
                    })
                    .expect("import batch counter overflow"),
            );
            let needs_remux = matches!(phase, Phase::Pending { .. });
            self.pending.push_back(PendingBatch {
                batch,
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
            if !matches!(self.pending[index].phase, Phase::Pending { .. }) {
                return Err("Remux request has already been answered".into());
            }
            let mut pending = self.pending.remove(index).expect("pending remux exists");
            let Phase::Pending { sources } = pending.phase else {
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
            let sync_directory = pending
                .destination
                .sync_sources
                .then(|| project::project_directory().join("media/sync-imports"));
            pending.phase = Phase::Preparing {
                sources,
                job: shrimply_dependency_queue::enqueue_cpu("Remux media", move |ctx| {
                    remux_paths(paths, sync_directory, ctx.cancellation().clone())
                }),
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
            let status = pending
                .phase
                .poll(project, pending.default_duration, wake)?;
            let PendingBatch {
                batch,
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
            let (paths, prepared) = phase.into_inspected(status);
            let result = prepared.and_then(|mut prepared| {
                if destination.sync_sources {
                    for file in &mut prepared.files {
                        if file.info.project_file.is_some() {
                            continue;
                        }
                        let backing = file.info.source.path();
                        let (source, original) = match prepared
                            .source_deletions
                            .iter()
                            .find(|entry| entry.output.path() == backing)
                        {
                            Some(entry) => (entry.source.path(), entry.sync_original.clone()),
                            None => (backing, None),
                        };
                        file.sync_source = Some((
                            source.canonicalize().map_err(|error| error.to_string())?,
                            original,
                        ));
                    }
                }
                let staged = if let Some((mut edit, changes)) = prepared.bundle {
                    edit.rebase_import(project, changes)?;
                    Some(edit)
                } else {
                    None
                };
                let base = staged.as_ref().map_or(&*project, |edit| &edit.project);
                let (candidate, imported) =
                    apply_inspected_files(base, destination, &origin, prepared.files)?;
                let candidate = if let Some(mut edit) = staged {
                    edit.project = candidate;
                    edit.commit(label)?
                } else {
                    project::commit_edit_checked(&candidate, label)?;
                    candidate
                };
                let duration = candidate.duration();
                *project = candidate;
                for file in prepared.owned_files {
                    file.keep();
                }
                self.source_deletions.extend(
                    prepared
                        .source_deletions
                        .into_iter()
                        .filter(|entry| entry.sync_original.is_none()),
                );
                Ok((imported, duration))
            });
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

    fn remux_paths(
        paths: Vec<PathBuf>,
        sync_directory: Option<PathBuf>,
        cancellation: CancelToken,
    ) -> Result<PreparedFiles, String> {
        let mut prepared = PreparedFiles::default();
        for path in paths {
            if cancellation.is_cancelled() {
                return Err("Media import was cancelled".into());
            }
            if import::file_kind(&path) == Some(import::FileKind::RemuxToMp4) {
                let source = Asset::new(path.clone()).snapshot()?;
                let sync_original = if let Some(directory) = &sync_directory {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or("Media filename must be valid UTF-8")?;
                    let staged = import::stage_source_in(&path, None, name, directory)?;
                    if staged.created {
                        prepared
                            .owned_files
                            .push(OwnedFile::new(staged.path.clone()));
                    }
                    Some(staged.path)
                } else {
                    None
                };
                let input = sync_original.as_deref().unwrap_or(&path);
                let output = import::remux_to_mp4(input, cancellation.clone())?;
                source.verify_current()?;
                prepared.source_deletions.push(SourceDeletion {
                    source,
                    output: Asset::new(output.path()).snapshot()?,
                    sync_original,
                });
                prepared.paths.push(output.path().to_path_buf());
                prepared.owned_files.push(output);
            } else {
                prepared.paths.push(path);
            }
        }
        Ok(prepared)
    }

    fn shared_project() -> bool {
        shrimply_project_service::SharedWorkspace::open(&project::active_project_path())
            .is_ok_and(|workspace| workspace.is_some())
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
            .filter(|track| track.kind() == project::ItemKind::Caption)
            .cloned();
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
