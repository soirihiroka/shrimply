use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use shrimply_asset::{Asset, ProjectHttpAssets, remote};
use shrimply_editing_api::protocol::MediaRewrites;
use shrimply_project_document::project::{self, Project, ProjectChanges, VideoItemContent};
use shrimply_project_protocol::PublishRequest;
use shrimply_resource_pipeline::fingerprint;
use shrimply_rpc::project::Blob;
use uuid::Uuid;

use crate::{
    MediaBlob, MediaCache, ProjectClient, ProjectLink, ProjectVersion, RequestError, text,
};

impl ProjectLink {
    pub fn new(server: &str, project_id: Uuid) -> Result<Self, String> {
        let server =
            shrimply_preferences_core::normalize_project_server_url(server).map_err(text)?;
        Ok(Self { server, project_id })
    }

    pub fn session_path(&self) -> PathBuf {
        shrimply_path_core::remote_sessions_directory()
            .join(URL_SAFE_NO_PAD.encode(&self.server))
            .join(format!("{}.shrimp", self.project_id))
    }

    fn from_session_path(path: &Path) -> Result<Option<Self>, String> {
        let root = shrimply_path_core::remote_sessions_directory();
        let Ok(relative) = path
            .strip_prefix(&root)
            .or_else(|_| path.strip_prefix(project::normalized_project_path(&root)))
        else {
            return Ok(None);
        };
        let mut parts = relative.iter();
        let (Some(server), Some(filename), None) = (parts.next(), parts.next(), parts.next())
        else {
            return Err("Invalid shared project session address".into());
        };
        let server = String::from_utf8(
            URL_SAFE_NO_PAD
                .decode(server.as_encoded_bytes())
                .map_err(text)?,
        )
        .map_err(text)?;
        let id = Path::new(filename)
            .file_stem()
            .and_then(OsStr::to_str)
            .ok_or("Invalid shared project ID")?;
        Ok(Some(Self::new(
            &server,
            Uuid::parse_str(id).map_err(text)?,
        )?))
    }
}

/// The path used by local IPC is an identity for a remote session. There is no document at it.
pub fn project_argument(argument: &OsStr) -> Result<PathBuf, String> {
    if let Some(url) = argument.to_str().filter(|value| remote::is_url(value)) {
        let (server, id) = url
            .rsplit_once('#')
            .ok_or("Shared projects need a server URL and a project UUID")?;
        return Ok(ProjectLink::new(server, Uuid::parse_str(id).map_err(text)?)?.session_path());
    }
    std::path::absolute(argument).map_err(text)
}

#[derive(Clone)]
pub struct SharedWorkspace {
    link: ProjectLink,
    media: Arc<Mutex<BTreeMap<String, MediaBlob>>>,
    http: Arc<Mutex<BTreeMap<String, Asset>>>,
}

impl SharedWorkspace {
    fn new(link: ProjectLink) -> Self {
        Self {
            link,
            media: Default::default(),
            http: Default::default(),
        }
    }

    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        Ok(ProjectLink::from_session_path(path)?
            .or(ProjectLink::from_session_path(
                &project::normalized_project_path(path),
            )?)
            .map(Self::new))
    }

    pub fn create(server: &str, initial: &Project) -> Result<(Self, ProjectVersion), String> {
        let link = ProjectLink::new(server, Uuid::new_v4())?;
        let client = ProjectClient::configured(&link.server)?;
        let version = client.version().map_err(text)?;
        if !version.matches(env!("CARGO_PKG_VERSION")) {
            return Err(format!(
                "Upgrade Shrimply and the project server together (server protocol {})",
                version.protocol
            ));
        }
        let initial = client.create(link.project_id, initial).map_err(text)?;
        Ok((Self::new(link), initial))
    }

    pub fn link(&self) -> &ProjectLink {
        &self.link
    }

    pub fn get(&self, client: &ProjectClient) -> Result<ProjectVersion, String> {
        client.get(self.link.project_id).map_err(text)
    }

    pub fn media_cache(&self) -> Result<MediaCache, String> {
        MediaCache::shared()
    }

    pub fn bind_media(
        &self,
        project: &mut Project,
        client: &ProjectClient,
        cache: &MediaCache,
    ) -> Result<(), String> {
        self.bind_document_media(project, client, cache)?;
        let workspace = self.clone();
        let client = client.clone();
        let cache = cache.clone();
        project.project_http_assets =
            Some(ProjectHttpAssets::new(self.link.argument(), move |url| {
                if let Some(asset) = workspace
                    .http
                    .lock()
                    .expect("HTTP media cache poisoned")
                    .get(url)
                {
                    return Ok(asset.clone());
                }
                let asset = capture_http_asset(&client, workspace.link.project_id, &cache, url)?;
                workspace
                    .http
                    .lock()
                    .expect("HTTP media cache poisoned")
                    .insert(url.into(), asset.clone());
                Ok(asset)
            }));
        Ok(())
    }

    pub fn checkout_revision(&self, revision: u64) -> Result<Project, String> {
        let client = ProjectClient::new(&self.link.server)?;
        let cache = self.media_cache()?;
        let mut project = Arc::unwrap_or_clone(
            client
                .revision(self.link.project_id, revision)
                .map_err(text)?
                .project,
        );
        self.bind_document_media(&mut project, &client, &cache)?;
        let assets = self.captured_assets(&client, &cache)?;
        project.project_http_assets = Some(ProjectHttpAssets::new(
            format!("{}@{revision}", self.link.argument()),
            move |url| {
                let url = remote::canonical_url(url)?;
                assets
                    .get(&url)
                    .cloned()
                    .ok_or_else(|| format!("No captured media for {url}"))
            },
        ));
        Ok(project)
    }

    fn bind_document_media(
        &self,
        project: &mut Project,
        client: &ProjectClient,
        cache: &MediaCache,
    ) -> Result<(), String> {
        let mut result = Ok(());
        project.visit_assets_mut(|asset| {
            if result.is_ok() && !asset.path().as_os_str().is_empty() {
                result = self.bind_blob(client, cache, asset);
            }
        });
        result?;
        project.bind_project_files();
        Ok(())
    }

    fn bind_blob(
        &self,
        client: &ProjectClient,
        cache: &MediaCache,
        asset: &mut Asset,
    ) -> Result<(), String> {
        let digest = crate::blob_digest(asset.path()).ok_or("Invalid shared media reference")?;
        let mut media = self.media.lock().expect("shared media indexes poisoned");
        let blob = match media.get(digest) {
            Some(blob) => blob.clone(),
            None => {
                let blob = client
                    .media_blob(self.link.project_id, digest)
                    .map_err(text)?;
                media.insert(digest.to_owned(), blob.clone());
                blob
            }
        };
        bind_asset(asset, client, self.link.project_id, blob, cache);
        Ok(())
    }

    pub fn captured_assets(
        &self,
        client: &ProjectClient,
        cache: &MediaCache,
    ) -> Result<BTreeMap<String, Asset>, String> {
        client
            .http_assets(self.link.project_id)
            .map_err(text)?
            .into_iter()
            .map(|entry| {
                let blob = entry.blob.ok_or("HTTP asset is missing its blob")?;
                let asset = http_asset(
                    client,
                    self.link.project_id,
                    &entry.url,
                    MediaBlob {
                        digest: blob.digest,
                        length: blob.length,
                    },
                    cache,
                )?;
                Ok((entry.url, asset))
            })
            .collect()
    }

    pub fn restore_revision(
        &self,
        client: &ProjectClient,
        revision: u64,
        expected_head: u64,
        operation: Uuid,
        dry_run: bool,
    ) -> Result<u64, String> {
        let id = self.link.project_id;
        if dry_run {
            let head = self.get(client)?;
            if head.revision != expected_head {
                return Err(format!(
                    "revision conflict: expected shared revision {expected_head}, found {}",
                    head.revision
                ));
            }
            client.revision(id, revision).map_err(text)?;
            return Ok(head.revision);
        }
        client
            .restore_revision(id, revision, expected_head, operation)
            .map_err(text)
    }

    pub fn publish(
        &self,
        client: &ProjectClient,
        head: ProjectVersion,
        after: Project,
        label: &str,
        operation: Uuid,
        canceled: &AtomicBool,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        self.publish_candidate(client, head, after, label, operation, canceled, true)
    }

    pub fn publish_synced_asset(
        &self,
        client: &ProjectClient,
        head: ProjectVersion,
        after: Project,
        label: &str,
        canceled: &AtomicBool,
    ) -> Result<ProjectVersion, String> {
        self.publish_candidate(client, head, after, label, Uuid::new_v4(), canceled, false)
            .map(|(version, _)| version)
    }

    #[allow(clippy::too_many_arguments)]
    fn publish_candidate(
        &self,
        client: &ProjectClient,
        mut head: ProjectVersion,
        mut after: Project,
        label: &str,
        operation: Uuid,
        canceled: &AtomicBool,
        rebase: bool,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        let id = self.link.project_id;
        let import_sources = std::mem::take(&mut after.asset_import_sources);
        let register_sources = |before: &Project, after: &Project| {
            if import_sources.is_empty() {
                return;
            }
            let store = crate::file_sync::Store::new(&self.link);
            let existing: BTreeSet<_> = before
                .asset_files
                .keys()
                .map(|path| before.asset_id(path))
                .collect();
            for (path, asset) in after.asset_files.iter() {
                let id = after.asset_id(path);
                let original = after.asset_originals.get(path).unwrap_or(asset);
                if !existing.contains(&id)
                    && let Some(source) = import_sources.get(&id)
                    && let Some(digest) = crate::blob_digest(original.path())
                    && let Err(error) = store.start_import(id, source, digest.to_owned())
                {
                    tracing::warn!(%error, %path, "Could not enable file sync for the imported media");
                }
            }
        };
        let recover = |before: &Project, published_revision: u64| {
            let version = self.get(client)?;
            if !import_sources.is_empty() {
                if version.revision == published_revision {
                    register_sources(before, &version.project);
                } else if let Ok(published) = client.revision(id, published_revision) {
                    register_sources(before, &published.project);
                }
            }
            Ok::<_, String>(version)
        };
        if let Some(receipt) = client.receipt(id, operation).map_err(text)? {
            return Ok((
                recover(&head.project, receipt.revision)?,
                MediaRewrites::new(),
            ));
        }
        let staging = crate::staging_directory()?;
        let (uploads, rewrites) = prepare_uploads(staging.path(), &mut after)?;
        let mut durations = BTreeMap::new();
        for (source, blob) in uploads {
            check_canceled(canceled)?;
            client
                .upload_blob(
                    id,
                    &staging.path().join(&blob.digest),
                    &blob,
                    source.file_name().map(|n| n.to_string_lossy().into_owned()),
                )
                .map_err(text)?;
            let metadata = client.blob_metadata(id, &blob.digest).map_err(text)?;
            let info: shrimply_media_info::FileInfo =
                shrimply_rpc::decode(&metadata).map_err(text)?;
            if let Some(duration) = info.playback_duration() {
                durations.insert(blob.digest.clone(), duration);
            }
            self.media
                .lock()
                .expect("shared media indexes poisoned")
                .insert(blob.digest.clone(), blob);
        }
        if !durations.is_empty() {
            let duration = |asset: &Asset| {
                crate::blob_digest(asset.path())
                    .and_then(|d| durations.get(d))
                    .copied()
            };
            for item in after.video_items_mut().filter(|i| i.uses_file_asset()) {
                if let Some(d) = duration(&item.file) {
                    item.source_duration = d;
                }
            }
            for item in after.audio_items_mut().filter(|i| i.uses_file_asset()) {
                if let Some(d) = duration(&item.file) {
                    item.source_duration = d;
                }
            }
        }
        let changes = ProjectChanges::between(&head.project, &after).map_err(text)?;
        let operation_digest = fingerprint::digest(&serde_json::to_vec(&changes).map_err(text)?);
        for _ in 0..4 {
            check_canceled(canceled)?;
            let candidate = changes
                .apply(&head.project)
                .map_err(|error| format!("revision conflict: {error}"))?;
            let request = PublishRequest {
                operation_id: operation,
                operation_digest: operation_digest.clone(),
                base_revision: head.revision,
                project: &candidate,
                media: Vec::new(),
                label: label.into(),
            };
            match client.publish(id, &request) {
                Ok(receipt) => {
                    register_sources(&head.project, &candidate);
                    return Ok((
                        ProjectVersion {
                            revision: receipt.revision,
                            project: Arc::new(candidate),
                        },
                        rewrites,
                    ));
                }
                Err(RequestError::Rejected {
                    revision: Some(_), ..
                }) => {
                    if !rebase {
                        return Err("The project changed while syncing media. Retrying.".into());
                    }
                    head = self.get(client)?;
                }
                Err(error) => {
                    if let Ok(Some(receipt)) = client.receipt(id, operation) {
                        return Ok((recover(&head.project, receipt.revision)?, rewrites));
                    }
                    return Err(text(error));
                }
            }
        }
        Err("revision conflict: shared project kept changing while publishing the edit".into())
    }
}

fn check_canceled(canceled: &AtomicBool) -> Result<(), String> {
    if canceled.load(Ordering::Acquire) {
        return Err("Project edit was canceled before publication".into());
    }
    Ok(())
}

fn bind_asset(
    asset: &mut Asset,
    client: &ProjectClient,
    project: Uuid,
    blob: MediaBlob,
    cache: &MediaCache,
) {
    let (digest, meta_client) = (blob.digest.clone(), client.clone());
    asset.bind_metadata(move || meta_client.blob_metadata(project, &digest).map_err(text));
    let (client, cache) = (client.clone(), cache.clone());
    asset.bind_reader(blob.length, move || {
        let reader = client
            .open_media(project, blob.clone(), cache.clone())
            .map_err(io::Error::other)?;
        Ok(Box::new(reader))
    });
}

fn capture_http_asset(
    client: &ProjectClient,
    project: Uuid,
    cache: &MediaCache,
    url: &str,
) -> Result<Asset, String> {
    let url = remote::canonical_url(url)?;
    let deadline = Instant::now() + Duration::from_secs(25 * 60);
    let blob = loop {
        let response = client.resolve_http_asset(project, &url, "").map_err(text)?;
        if let Some(blob) = response.blob {
            break blob;
        }
        if let Some(lease) = response.lease {
            break fetch_http_asset(client, project, &url, &lease)?;
        }
        if Instant::now() >= deadline {
            return Err("The project server timed out waiting for the HTTP asset capture".into());
        }
        thread::sleep(Duration::from_millis(500));
    };
    http_asset(
        client,
        project,
        &url,
        MediaBlob {
            digest: blob.digest,
            length: blob.length,
        },
        cache,
    )
}

fn fetch_http_asset(
    client: &ProjectClient,
    project: Uuid,
    url: &str,
    lease: &str,
) -> Result<Blob, String> {
    let result = thread::scope(|scope| {
        let (stop, renew) = mpsc::channel::<()>();
        scope.spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                renew.recv_timeout(Duration::from_secs(20))
            {
                if matches!(client.resolve_http_asset(project, url, lease), Ok(r) if r.lease.is_none())
                {
                    break;
                }
            }
        });
        let result = (|| {
            let dir = crate::staging_directory()?;
            let mut file = tempfile::NamedTempFile::new_in(dir.path()).map_err(text)?;
            remote::copy_once(url, &mut file)?;
            let source = reqwest::Url::parse(url).map_err(text)?;
            let filename = Path::new(source.path())
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            let blob = client
                .upload_named_file(project, file.path(), filename)
                .map_err(text)?;
            client.blob_metadata(project, &blob.digest).map_err(text)?;
            client
                .finish_http_asset(project, url, lease, Some(blob.digest))
                .map_err(text)?
                .blob
                .ok_or_else(|| "The project server did not confirm the HTTP asset".to_string())
        })();
        drop(stop);
        result
    });
    if result.is_err() {
        let _ = client.finish_http_asset(project, url, lease, None);
    }
    result
}

fn http_asset(
    client: &ProjectClient,
    project: Uuid,
    url: &str,
    blob: MediaBlob,
    cache: &MediaCache,
) -> Result<Asset, String> {
    let url = reqwest::Url::parse(url).map_err(text)?;
    let mut asset = Asset::new(blob.reference_path(Path::new(url.path())));
    bind_asset(&mut asset, client, project, blob, cache);
    Ok(asset)
}

fn prepare_uploads(
    directory: &Path,
    project: &mut Project,
) -> Result<(Vec<(PathBuf, MediaBlob)>, MediaRewrites), String> {
    for clip in project.video_items() {
        match &clip.content {
            VideoItemContent::Ebi(_) if clip.project_text_path().is_none() => {
                return Err(format!(
                    "Shared source projects require project-owned Ebi files. Import {} into the project",
                    clip.file.path().display()
                ));
            }
            VideoItemContent::Manim(_) | VideoItemContent::Blender(_) => {
                return Err(format!(
                    "Shared source projects require a media export before importing {}",
                    clip.file.path().display()
                ));
            }
            _ => {}
        }
    }
    let mut rewrites = MediaRewrites::new();
    let mut sources = BTreeMap::<PathBuf, MediaBlob>::new();
    let mut result = Ok(());
    project.visit_assets_mut(|asset| {
        if result.is_err()
            || asset.path().as_os_str().is_empty()
            || crate::blob_digest(asset.path()).is_some()
        {
            return;
        }
        let source = asset.path().to_path_buf();
        let blob = sources
            .get(&source)
            .cloned()
            .map_or_else(|| stage_media(directory, asset), Ok);
        match blob {
            Ok(blob) => {
                let reference = blob.reference_path(&source);
                *asset = Asset::new(reference.clone());
                rewrites.insert(source.clone(), reference);
                sources.insert(source, blob);
            }
            Err(error) => result = Err(error),
        }
    });
    result?;
    project.bind_project_files();
    let mut seen = BTreeSet::new();
    Ok((
        sources
            .into_iter()
            .filter(|(_, blob)| seen.insert(blob.digest.clone()))
            .collect(),
        rewrites,
    ))
}

fn stage_media(directory: &Path, asset: &Asset) -> Result<MediaBlob, String> {
    let snapshot = asset.snapshot()?;
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(text)?;
    let (length, digest) = snapshot.copy_verified(&mut temp)?;
    let dest = directory.join(&digest);
    if !dest.is_file() {
        temp.as_file().sync_all().map_err(text)?;
        temp.persist_noclobber(dest).map_err(text)?;
    }
    Ok(MediaBlob { length, digest })
}
