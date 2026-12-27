use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_editing_api::imports;
use shrimply_project_service::{
    ProjectVersion, blob_digest,
    file_sync::{
        Binding, LockedBinding, Resolution, Status, Store, local_snapshot, same_extension,
        write_local_copy,
    },
};
use shrimply_resource_pipeline::CancelToken;
use uuid::Uuid;

use super::{CancelOnDrop, remote::RemoteMedia};

const CHECK_INTERVAL: Duration = Duration::from_millis(500);
const SAVE_QUIET_PERIOD: Duration = Duration::from_millis(750);
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

pub(super) struct Worker {
    wake: mpsc::SyncSender<u64>,
    _cancel: CancelOnDrop,
    next_check: Instant,
}

impl Worker {
    pub(super) fn start(media: RemoteMedia) -> Self {
        let (wake, incoming) = mpsc::sync_channel(1);
        let canceled = CancelToken::default();
        let stop = canceled.clone();
        shrimply_rpc::spawn_blocking(move || {
            let mut sync = Sync {
                store: Store::new(media.workspace.link()),
                media,
                canceled: stop,
                head: None,
                observed: Default::default(),
            };
            while let Ok(revision) = incoming.recv() {
                if sync.canceled.is_cancelled() {
                    break;
                }
                if let Err(error) = sync.reconcile(revision) {
                    tracing::debug!(%error, "Could not check synced files");
                }
            }
        });
        Self {
            wake,
            _cancel: CancelOnDrop(canceled),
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

struct Sync {
    store: Store,
    media: RemoteMedia,
    canceled: CancelToken,
    head: Option<ProjectVersion>,
    observed: HashMap<Uuid, Observed>,
}

struct Observed {
    snapshot: AssetSnapshot,
    changed: Instant,
    digest: Option<String>,
    retry_at: Instant,
}

impl Observed {
    fn new(snapshot: AssetSnapshot, now: Instant) -> Self {
        Self {
            snapshot,
            changed: now,
            digest: None,
            retry_at: now,
        }
    }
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
            self.head = Some(self.media.load_version()?);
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
            if self.canceled.is_cancelled() {
                break;
            }
            let Ok(slot) = self.store.lock(id) else {
                continue;
            };
            let slot = Arc::new(slot);
            let mut binding = match slot.read() {
                Ok(Some(binding)) => binding,
                Ok(None) => continue,
                Err(error) => {
                    tracing::debug!(%id, %error, "Could not read file sync binding");
                    continue;
                }
            };
            let previous = binding.clone();
            let Some(backing) = head.project.asset_files.get(&path) else {
                continue;
            };
            let original = head.project.asset_originals.get(&path).unwrap_or(backing);
            match self.reconcile_file(id, &path, original, &slot, &mut binding, &head) {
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
            if binding.status != Status::Downloading
                && binding != previous
                && let Err(error) = slot.write(&binding)
            {
                tracing::warn!(%id, %error, "Could not save file sync state");
            }
        }
        self.head = (!refresh_head).then_some(head);
        Ok(())
    }

    fn reconcile_file(
        &mut self,
        id: Uuid,
        path: &str,
        source: &Asset,
        slot: &Arc<LockedBinding>,
        binding: &mut Binding,
        head: &ProjectVersion,
    ) -> Result<Option<ProjectVersion>, String> {
        let server = blob_digest(source.path()).ok_or("The project file has no uploaded source")?;
        if !same_extension(&binding.path, source.path()) {
            return Err("The server file type changed. Choose a new sync location.".into());
        }
        let snapshot = local_snapshot(&binding.path)?;
        let mut local = None;
        let now = Instant::now();
        if let Some(snapshot) = &snapshot {
            let observed = self
                .observed
                .entry(id)
                .or_insert_with(|| Observed::new(snapshot.clone(), now));
            if observed.snapshot != *snapshot {
                *observed = Observed::new(snapshot.clone(), now);
            }
            if now < observed.retry_at || now.duration_since(observed.changed) < SAVE_QUIET_PERIOD {
                return Ok(None);
            }
            let digest = match &observed.digest {
                Some(digest) => digest,
                None => observed
                    .digest
                    .insert(snapshot.copy_verified(io::sink())?.1),
            };
            local = Some(digest.clone());
        } else {
            self.observed.remove(&id);
        }
        let local = local.as_deref();
        if binding
            .downloading
            .as_deref()
            .is_some_and(|p| Some(p) == local)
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
            let backup = if resolution == Some(Resolution::UseServer)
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
                if let Some(ext) = binding.path.extension() {
                    backup.set_extension(ext);
                }
                Some((local.to_owned(), backup))
            } else {
                None
            };
            binding.status = Status::Downloading;
            binding.downloading = Some(server.to_owned());
            slot.write(binding)?;
            if let Some(observed) = self.observed.get_mut(&id) {
                observed.retry_at = now + RETRY_INTERVAL;
            }
            // Keep the binding locked through the verified rename while other files reconcile.
            let (source, slot, mut binding, server) = (
                source.clone(),
                slot.clone(),
                binding.clone(),
                server.to_owned(),
            );
            shrimply_rpc::spawn(async move {
                let result = async {
                    if let (Some((local, path)), Some(snapshot)) = (backup, &snapshot) {
                        write_local_copy(snapshot.asset(), &local, &path, None).await?;
                    }
                    write_local_copy(&source, &server, &binding.path, snapshot.as_ref()).await
                }
                .await;
                match result {
                    Ok(()) => mark_synced(&mut binding, &server),
                    Err(error) => binding.status = Status::Error(error),
                }
                shrimply_rpc::spawn_blocking(move || {
                    if let Err(error) = slot.write(&binding) {
                        tracing::warn!(%id, %error, "Could not save file sync state");
                    }
                });
            })
            .map_err(super::text)?;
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
        let (_, copied) =
            snapshot.copy_verified(File::create_new(&source).map_err(super::text)?)?;
        if digest != copied {
            return Err("Local media changed while preparing to upload".into());
        }
        let original = Asset::new(source);
        let derivative = head
            .project
            .asset_originals
            .contains_key(path)
            .then(|| imports::remux(original.path(), staging.path(), &self.canceled))
            .transpose()?;
        let mut draft = head.project.as_ref().clone();
        let duration = draft
            .video_items()
            .find(|clip| clip.file.project_path() == Some(path))
            .map(|clip| clip.source_duration)
            .unwrap_or(super::app_settings::DEFAULT_VISUAL_DURATION);
        let (backing, original) = match &derivative {
            Some(derivative) => (Asset::new(derivative.path()), Some(original)),
            None => (original, None),
        };
        imports::replace_synced_asset(&mut draft, path, backing, original, duration)?;
        let mut version = self.media.workspace.publish_synced_asset(
            &self.media.client,
            head.clone(),
            draft,
            &format!("Sync {path}"),
            self.canceled.flag(),
        )?;
        self.media.bind(Arc::make_mut(&mut version.project))?;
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
