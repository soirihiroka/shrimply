use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_editing_api::imports;
use shrimply_project_service::{
    MediaCache, ProjectClient, ProjectVersion, SharedWorkspace, blob_digest,
    file_sync::{
        Binding, LockedBinding, Resolution, Status, Store, local_snapshot, same_extension,
        write_local_copy,
    },
};
use uuid::Uuid;

const CHECK_INTERVAL: Duration = Duration::from_millis(500);
const SAVE_QUIET_PERIOD: Duration = Duration::from_millis(750);
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

pub(super) struct Worker {
    wake: mpsc::SyncSender<u64>,
    canceled: Arc<AtomicBool>,
    next_check: Instant,
}

impl Worker {
    pub(super) fn start(
        workspace: SharedWorkspace,
        client: ProjectClient,
        cache: MediaCache,
    ) -> Self {
        let (wake, incoming) = mpsc::sync_channel(1);
        let canceled = Arc::new(AtomicBool::new(false));
        let stop = canceled.clone();
        std::thread::spawn(move || {
            let mut sync = Sync {
                store: Store::new(workspace.link()),
                workspace,
                client,
                cache,
                canceled: stop,
                head: None,
                observed: Default::default(),
            };
            while let Ok(revision) = incoming.recv() {
                if sync.canceled.load(Ordering::Acquire) {
                    break;
                }
                if let Err(error) = sync.reconcile(revision) {
                    tracing::debug!(%error, "Could not check synced files");
                }
            }
        });
        Self {
            wake,
            canceled,
            next_check: Instant::now(),
        }
    }

    pub(super) fn poll(&mut self, revision: u64) {
        let now = Instant::now();
        if now >= self.next_check {
            self.next_check = now + CHECK_INTERVAL;
            let _ = self.wake.try_send(revision);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Release);
    }
}

struct Sync {
    store: Store,
    workspace: SharedWorkspace,
    client: ProjectClient,
    cache: MediaCache,
    canceled: Arc<AtomicBool>,
    head: Option<ProjectVersion>,
    observed: HashMap<Uuid, Observed>,
}

struct Observed {
    snapshot: AssetSnapshot,
    changed: Instant,
    digest: Option<String>,
    retry_at: Instant,
}

struct Target<'a> {
    id: Uuid,
    path: &'a str,
    source: &'a Asset,
}

impl Sync {
    fn reconcile(&mut self, revision: u64) -> Result<(), String> {
        let ids: HashSet<_> = self.store.ids()?.into_iter().collect();
        self.observed.retain(|id, _| ids.contains(id));
        if ids.is_empty() {
            self.head = None;
            return Ok(());
        }
        if self
            .head
            .as_ref()
            .is_none_or(|head| revision > head.revision)
        {
            self.refresh_head()?;
        }
        let mut head = self.head.take().expect("sync head was fetched");
        let paths: HashMap<_, _> = head
            .project
            .asset_files
            .keys()
            .filter_map(|path| {
                let id = head.project.asset_id(path);
                ids.contains(&id).then(|| (id, path.clone()))
            })
            .collect();
        let mut refresh_head = false;
        for (id, path) in paths {
            if self.canceled.load(Ordering::Acquire) {
                break;
            }
            let Ok(slot) = self.store.lock(id) else {
                continue;
            };
            let mut binding = match slot.read() {
                Ok(Some(binding)) => binding,
                Ok(None) => continue,
                Err(error) => {
                    tracing::debug!(%id, %error, "Could not read file sync binding");
                    continue;
                }
            };
            let previous = binding.clone();
            let project = &head.project;
            let Some(backing) = project.asset_files.get(&path) else {
                continue;
            };
            let original = project.asset_originals.get(&path).unwrap_or(backing);
            match self.reconcile_file(
                Target {
                    id,
                    path: &path,
                    source: original,
                },
                &slot,
                &mut binding,
                &head,
            ) {
                Ok(Some(version)) => head = version,
                Ok(None) => {}
                Err(error) => {
                    refresh_head |= binding.status == Status::Uploading;
                    if let Some(observed) = self.observed.get_mut(&id) {
                        observed.retry_at = Instant::now() + RETRY_INTERVAL;
                    }
                    binding.status = Status::Error(error);
                }
            }
            if binding != previous
                && let Err(error) = slot.write(&binding)
            {
                tracing::warn!(%id, %error, "Could not save file sync state");
            }
        }
        self.head = (!refresh_head).then_some(head);
        Ok(())
    }

    fn refresh_head(&mut self) -> Result<(), String> {
        let mut head = self.workspace.get(&self.client)?;
        self.workspace
            .bind_media(Arc::make_mut(&mut head.project), &self.client, &self.cache)?;
        self.head = Some(head);
        Ok(())
    }

    fn reconcile_file(
        &mut self,
        target: Target<'_>,
        slot: &LockedBinding,
        binding: &mut Binding,
        head: &ProjectVersion,
    ) -> Result<Option<ProjectVersion>, String> {
        let Target { id, path, source } = target;
        let server = blob_digest(source.path()).ok_or("The project file has no uploaded source")?;
        if !same_extension(&binding.path, source.path()) {
            return Err("The server file type changed. Choose a new sync location.".into());
        }
        let snapshot = local_snapshot(&binding.path)?;
        let mut local = None;
        let now = Instant::now();
        if let Some(snapshot) = &snapshot {
            let observed = self.observed.entry(id).or_insert_with(|| Observed {
                snapshot: snapshot.clone(),
                changed: now,
                digest: None,
                retry_at: now,
            });
            if observed.snapshot != *snapshot {
                observed.snapshot = snapshot.clone();
                observed.changed = now;
                observed.digest = None;
                observed.retry_at = now;
            }
            if now < observed.retry_at || now.duration_since(observed.changed) < SAVE_QUIET_PERIOD {
                return Ok(None);
            }
            let digest = match &observed.digest {
                Some(digest) => digest,
                None => {
                    let (_, digest) = snapshot.copy_verified(io::sink())?;
                    observed.digest.insert(digest)
                }
            };
            local = Some(digest.clone());
        } else {
            self.observed.remove(&id);
        }
        let local = local.as_deref();
        if binding
            .downloading
            .as_deref()
            .is_some_and(|pending| Some(pending) == local)
        {
            binding.digest = binding.downloading.take();
        }
        if binding.uploading.as_deref() == Some(server) {
            binding.digest = binding.uploading.take();
        }
        if local == Some(server) {
            mark_synced(binding, server);
            return Ok(None);
        }
        let base = binding.digest.as_deref();
        let resolution = match (&binding.status, local) {
            (
                Status::Conflict {
                    local: edit,
                    server: remote,
                },
                Some(local),
            ) if edit == local && remote == server => binding.resolution.take(),
            _ => {
                binding.resolution = None;
                None
            }
        };
        if local == base || resolution == Some(Resolution::UseServer) {
            if resolution == Some(Resolution::UseServer)
                && let Some(snapshot) = &snapshot
                && let Some(local) = local
            {
                let name = binding
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy();
                let mut backup = binding
                    .path
                    .with_file_name(format!("{name} (local {}).copy", Uuid::new_v4()));
                if let Some(extension) = binding.path.extension() {
                    backup.set_extension(extension);
                }
                write_local_copy(snapshot.asset(), local, &backup, None)?;
            }
            binding.status = Status::Downloading;
            binding.downloading = Some(server.to_owned());
            slot.write(binding)?;
            write_local_copy(source, server, &binding.path, snapshot.as_ref())?;
            self.observed.remove(&id);
            mark_synced(binding, server);
        } else if let (Some(local), Some(snapshot)) = (local, snapshot) {
            if base != Some(server) && resolution != Some(Resolution::KeepLocal) {
                binding.status = Status::Conflict {
                    local: local.to_owned(),
                    server: server.to_owned(),
                };
                return Ok(None);
            }
            binding.status = Status::Uploading;
            binding.uploading = Some(local.to_owned());
            slot.write(binding)?;
            let published = self.upload(head, path, &snapshot, local)?;
            mark_synced(binding, local);
            return Ok(Some(published));
        } else {
            binding.status = Status::Missing;
        }
        Ok(None)
    }

    fn upload(
        &self,
        head: &ProjectVersion,
        path: &str,
        snapshot: &AssetSnapshot,
        digest: &str,
    ) -> Result<ProjectVersion, String> {
        let staging = shrimply_project_service::staging_directory()?;
        let filename = snapshot
            .path()
            .file_name()
            .ok_or("The sync source has no file name")?;
        let source = staging.path().join(filename);
        let (_, copied) = snapshot
            .copy_verified(File::create_new(&source).map_err(|error| error.to_string())?)?;
        if digest != copied {
            return Err("Local media changed while preparing to upload".into());
        }
        let original = Asset::new(source);
        let derivative = head
            .project
            .asset_originals
            .contains_key(path)
            .then(|| imports::remux_to_mp4(original.path(), Default::default()))
            .transpose()?;
        let mut draft = head.project.as_ref().clone();
        let duration = draft
            .video_items()
            .find(|clip| clip.file.project_path() == Some(path))
            .map(|clip| clip.source_duration)
            .unwrap_or(super::preferences::DEFAULT_VISUAL_DURATION);
        let (backing, original) = match &derivative {
            Some(derivative) => (Asset::new(derivative.path()), Some(original)),
            None => (original, None),
        };
        imports::replace_synced_asset(&mut draft, path, backing, original, duration)?;
        let mut version = self.workspace.publish_synced_asset(
            &self.client,
            head.clone(),
            draft,
            &format!("Sync {path}"),
            &self.canceled,
        )?;
        self.workspace.bind_media(
            Arc::make_mut(&mut version.project),
            &self.client,
            &self.cache,
        )?;
        Ok(version)
    }
}

fn mark_synced(binding: &mut Binding, digest: &str) {
    binding.digest = Some(digest.to_owned());
    binding.status = Status::Synced;
    binding.downloading = None;
    binding.uploading = None;
    binding.resolution = None;
}
