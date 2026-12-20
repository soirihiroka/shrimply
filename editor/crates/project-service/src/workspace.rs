use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use shrimply_asset::{Asset, ProjectHttpAssets, remote};
use shrimply_dependency_queue::AsyncScheduler;
use shrimply_editing_api::protocol::MediaRewrites;
use shrimply_project_document::project::{self, Project, ProjectChanges};
use shrimply_project_protocol::PublishRequest;
use shrimply_resource_pipeline::fingerprint;
use shrimply_rpc::project::Blob;
use uuid::Uuid;

use crate::{
    MediaBlob, MediaCache, ProjectClient, ProjectLink, ProjectVersion, RequestError,
    client::run_async, text,
};

impl ProjectLink {
    pub fn new(server: &str, project_id: Uuid) -> Result<Self, String> {
        Ok(Self {
            server: shrimply_preferences_core::normalize_project_server_url(server)?,
            target: project_id.into(),
        })
    }

    fn parse(server: &str, target: &str) -> Result<Self, String> {
        Ok(Self {
            server: shrimply_preferences_core::normalize_project_server_url(server)?,
            target: target.parse().map_err(text)?,
        })
    }

    pub fn branch(&self, branch: &crate::Branch) -> Result<Self, String> {
        let mut link = self.clone();
        link.target.branch_id = Uuid::parse_str(&branch.id).map_err(text)?;
        link.target.fork = branch.fork;
        Ok(link)
    }

    pub fn checkout(&self, revision: u64) -> Self {
        let mut link = self.clone();
        link.target.branch_id = Uuid::new_v4();
        link.target.fork = Some(revision);
        link
    }

    pub fn default_branch(&self) -> Result<Self, String> {
        let list = match ProjectClient::new(&self.server)?.branches(self.target.project_id) {
            Ok(list) => list,
            // Let the existing version mismatch dialog offer the server upgrade.
            Err(RequestError::Rpc(status)) if status.code() == tonic::Code::Unimplemented => {
                return Ok(self.clone());
            }
            Err(error) => return Err(text(error)),
        };
        self.branch(
            list.branches
                .iter()
                .find(|b| b.is_default)
                .ok_or("Missing default branch")?,
        )
    }

    pub fn session_path(&self) -> PathBuf {
        shrimply_path_core::remote_sessions_directory()
            .join(URL_SAFE_NO_PAD.encode(&self.server))
            .join(if self.target.fork.is_some() {
                format!("{}.shrimp", self.target)
            } else {
                format!("{}.shrimp", self.target.project_id)
            })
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
        Self::parse(&server, id).map(Some)
    }
}

/// The path used by local IPC is an identity for a remote session. There is no document at it.
pub fn project_argument(argument: &OsStr) -> Result<PathBuf, String> {
    if let Some(url) = argument.to_str().filter(|value| remote::is_url(value)) {
        let (server, id) = url
            .rsplit_once('#')
            .ok_or("Shared projects need a server URL and a project UUID")?;
        let link = ProjectLink::parse(server, id)?;
        return Ok(if id.contains('@') {
            link
        } else {
            link.default_branch()?
        }
        .session_path());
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
    pub fn new(link: ProjectLink) -> Self {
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
        let initial = client
            .create(link.target.project_id, initial)
            .map_err(text)?;
        Ok((Self::new(link), initial))
    }

    pub fn link(&self) -> &ProjectLink {
        &self.link
    }

    pub fn get(&self, client: &ProjectClient) -> Result<ProjectVersion, String> {
        client.get(self.link.target).map_err(text)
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
        let project_id = self.link.target.project_id;
        let (http, client, cache) = (self.http.clone(), client.clone(), cache.clone());
        project.project_http_assets =
            Some(ProjectHttpAssets::new(self.link.argument(), move |url| {
                let (http, client, cache) = (http.clone(), client.clone(), cache.clone());
                let url = remote::canonical_url(url);
                async move {
                    let url = url?;
                    if let Some(asset) = http.lock().expect("HTTP media cache poisoned").get(&url) {
                        return Ok(asset.clone());
                    }
                    let asset = capture_http_asset(&client, project_id, &cache, &url).await?;
                    let mut http = http.lock().expect("HTTP media cache poisoned");
                    Ok(http.entry(url).or_insert(asset).clone())
                }
            }));
        Ok(())
    }

    pub fn checkout_revision(&self, revision: u64) -> Result<Project, String> {
        let client = ProjectClient::new(&self.link.server)?;
        let cache = self.media_cache()?;
        let mut project = Arc::unwrap_or_clone(
            client
                .revision(self.link.target.project_id, revision)
                .map_err(text)?
                .project,
        );
        self.bind_document_media(&mut project, &client, &cache)?;
        let assets = run_async(self.captured_assets(&client, &cache)).map_err(text)?;
        project.project_http_assets = Some(ProjectHttpAssets::new(
            format!("{}@{revision}", self.link.argument()),
            move |url| {
                std::future::ready(remote::canonical_url(url).and_then(|url| {
                    assets
                        .get(&url)
                        .cloned()
                        .ok_or_else(|| format!("No captured media for {url}"))
                }))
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
        let id = self.link.target.project_id;
        let mut missing = BTreeSet::new();
        {
            let media = self.media.lock().expect("shared media indexes poisoned");
            for asset in project.assets() {
                if asset.path().as_os_str().is_empty() {
                    continue;
                }
                let digest =
                    crate::blob_digest(asset.path()).ok_or("Invalid shared media reference")?;
                if !media.contains_key(digest) {
                    missing.insert(digest);
                }
            }
        }
        if !missing.is_empty() {
            // Bound the RPC fan-out when a large project is opened for the first time.
            const CONCURRENT_STATS: NonZeroUsize = NonZeroUsize::new(8).unwrap();
            let mut queue = AsyncScheduler::default();
            let mut stats = Vec::with_capacity(missing.len());
            for digest in missing {
                stats.push(queue.schedule("Read media size", [], async move {
                    client.media_blob(id, digest).await.map_err(text)
                }));
            }
            run_async(async {
                queue
                    .run(CONCURRENT_STATS, |_| {})
                    .await
                    .map_err(RequestError::InvalidProject)
            })
            .map_err(text)?;
            let mut media = self.media.lock().expect("shared media indexes poisoned");
            for stat in stats {
                let blob = stat.take();
                media.insert(blob.digest.clone(), blob);
            }
        }
        let media = self.media.lock().expect("shared media indexes poisoned");
        project.visit_assets_mut(|asset| {
            if let Some(digest) = crate::blob_digest(asset.path()) {
                let blob = media[digest].clone();
                client.bind_asset(asset, id, blob, cache);
            }
        });
        Ok(())
    }

    pub async fn captured_assets(
        &self,
        client: &ProjectClient,
        cache: &MediaCache,
    ) -> Result<BTreeMap<String, Asset>, RequestError> {
        client
            .http_assets(self.link.target.project_id)
            .await?
            .into_iter()
            .map(|entry| {
                let blob = entry.blob.ok_or_else(|| {
                    RequestError::InvalidProject("HTTP asset is missing its blob".into())
                })?;
                let asset =
                    http_asset(client, self.link.target.project_id, &entry.url, blob, cache)
                        .map_err(RequestError::InvalidProject)?;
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
        let id = self.link.target.project_id;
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
            .restore_revision(self.link.target, revision, expected_head, operation)
            .map_err(text)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &self,
        client: &ProjectClient,
        head: ProjectVersion,
        after: Project,
        label: &str,
        operation: Uuid,
        replay: bool,
        canceled: &AtomicBool,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        self.publish_candidate(
            client, head, after, label, operation, replay, canceled, true,
        )
    }

    pub fn publish_synced_asset(
        &self,
        client: &ProjectClient,
        head: ProjectVersion,
        after: Project,
        label: &str,
        canceled: &AtomicBool,
    ) -> Result<ProjectVersion, String> {
        self.publish_candidate(
            client,
            head,
            after,
            label,
            Uuid::new_v4(),
            false,
            canceled,
            false,
        )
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
        replay: bool,
        canceled: &AtomicBool,
        rebase: bool,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        let id = self.link.target.project_id;
        let import_sources = std::mem::take(&mut after.asset_import_sources);
        let register_sources = |before: &Project, after: &Project| {
            if import_sources.is_empty() {
                return;
            }
            let store = crate::file_sync::Store::new(&self.link);
            let existing: BTreeSet<_> = before
                .asset_files
                .keys()
                .map(|p| before.asset_id(p))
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
        if replay
            && let Some(receipt) = client.receipt(self.link.target, operation).map_err(text)?
        {
            return Ok((
                recover(&head.project, receipt.revision)?,
                MediaRewrites::new(),
            ));
        }
        let staged = prepare_uploads(&mut after)?;
        let rewrites = staged.rewrites;
        let mut durations = BTreeMap::new();
        if let Some(staging) = &staged.staging {
            for (source, blob) in staged.uploads {
                check_canceled(canceled)?;
                let name = source.file_name().map(|n| n.to_string_lossy().into_owned());
                let metadata = run_async(async {
                    client
                        .upload_blob(id, &staging.path().join(&blob.digest), &blob, name)
                        .await?;
                    client.blob_metadata(id, &blob.digest).await
                })
                .map_err(text)?;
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
        if changes.is_empty() {
            return Ok((head, rewrites));
        }
        let patch = serde_json::to_vec(&changes).map_err(text)?;
        let operation_digest = fingerprint::digest(&patch);
        for _ in 0..4 {
            check_canceled(canceled)?;
            let candidate = changes
                .apply(&head.project)
                .map_err(|e| format!("revision conflict: {e}"))?;
            let request = PublishRequest {
                operation_id: operation,
                operation_digest: operation_digest.clone(),
                base_revision: head.revision,
                project: &candidate,
                media: Vec::new(),
                label: label.into(),
            };
            match client.publish(self.link.target, &request, &patch) {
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
                    head = client
                        .sync(
                            self.link.target,
                            &crate::SyncRequest {
                                incremental: true,
                                revision: head.revision,
                                presence: None,
                                participants: Vec::new(),
                            },
                            &head.project,
                        )
                        .map_err(text)?
                        .version
                        .ok_or("revision conflict: shared branch changed")?;
                }
                Err(error) => {
                    if let Ok(Some(receipt)) = client.receipt(self.link.target, operation) {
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

async fn capture_http_asset(
    client: &ProjectClient,
    project: Uuid,
    cache: &MediaCache,
    url: &str,
) -> Result<Asset, String> {
    let deadline = Instant::now() + Duration::from_secs(25 * 60);
    let blob = loop {
        let response = client
            .resolve_http_asset(project, url, "")
            .await
            .map_err(text)?;
        if let Some(blob) = response.blob {
            break blob;
        }
        if let Some(lease) = response.lease {
            break fetch_http_asset(client, project, url, &lease).await?;
        }
        if Instant::now() >= deadline {
            return Err("The project server timed out waiting for the HTTP asset capture".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    http_asset(client, project, url, blob, cache)
}

async fn fetch_http_asset(
    client: &ProjectClient,
    project: Uuid,
    url: &str,
    lease: &str,
) -> Result<Blob, String> {
    let renew = async {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            if matches!(client.resolve_http_asset(project, url, lease).await, Ok(r) if r.lease.is_none())
            {
                return;
            }
        }
    };
    let capture = async {
        let dir = tokio::task::spawn_blocking(crate::staging_directory)
            .await
            .map_err(text)??;
        let path = dir.path().join("capture");
        let mut file = tokio::fs::File::create(&path).await.map_err(text)?;
        remote::copy_once(url, &mut file).await?;
        drop(file);
        let source = reqwest::Url::parse(url).map_err(text)?;
        let filename = Path::new(source.path())
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let blob = client
            .upload_named_file(project, &path, filename)
            .await
            .map_err(text)?;
        client
            .blob_metadata(project, &blob.digest)
            .await
            .map_err(text)?;
        client
            .finish_http_asset(project, url, lease, Some(blob.digest))
            .await
            .map_err(text)?
            .blob
            .ok_or_else(|| "The project server did not confirm the HTTP asset".to_string())
    };
    tokio::pin!(capture);
    let result = tokio::select! {
        result = &mut capture => result,
        () = renew => capture.await,
    };
    if result.is_err() {
        let _ = client.finish_http_asset(project, url, lease, None).await;
    }
    result
}

fn http_asset(
    client: &ProjectClient,
    project: Uuid,
    url: &str,
    blob: Blob,
    cache: &MediaCache,
) -> Result<Asset, String> {
    let url = reqwest::Url::parse(url).map_err(text)?;
    let blob = MediaBlob {
        digest: blob.digest,
        length: blob.length,
    };
    let mut asset = Asset::new(blob.reference_path(Path::new(url.path())));
    client.bind_asset(&mut asset, project, blob, cache);
    Ok(asset)
}

struct StagedUploads {
    staging: Option<tempfile::TempDir>,
    uploads: Vec<(PathBuf, MediaBlob)>,
    rewrites: MediaRewrites,
}

fn prepare_uploads(project: &mut Project) -> Result<StagedUploads, String> {
    project.validate_shared()?;
    let (mut staging, mut rewrites, mut sources, mut result) = (
        None::<tempfile::TempDir>,
        MediaRewrites::new(),
        BTreeMap::<PathBuf, MediaBlob>::new(),
        Ok(()),
    );
    project.visit_assets_mut(|asset| {
        if result.is_err()
            || asset.path().as_os_str().is_empty()
            || crate::blob_digest(asset.path()).is_some()
        {
            return;
        }
        let source = asset.path().to_path_buf();
        let blob = match sources.get(&source).cloned() {
            Some(blob) => Ok(blob),
            None => (|| {
                let directory = match &staging {
                    Some(dir) => dir.path(),
                    None => staging.insert(crate::staging_directory()?).path(),
                };
                stage_media(directory, asset)
            })(),
        };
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
    Ok(StagedUploads {
        staging,
        uploads: sources
            .into_iter()
            .filter(|(_, b)| seen.insert(b.digest.clone()))
            .collect(),
        rewrites,
    })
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
