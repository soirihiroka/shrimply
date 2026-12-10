use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use shrimply_asset::{Asset, ProjectHttpAssets};
use shrimply_editing_api::protocol::MediaRewrites;
use shrimply_project_document::project::{self, Project, ProjectChanges};
use shrimply_project_protocol::PublishRequest;
use shrimply_resource_pipeline::fingerprint;
use uuid::Uuid;

use crate::{MediaBlob, MediaCache, ProjectClient, ProjectVersion, RequestError};

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProjectLink {
    pub server: String,
    pub project_id: Uuid,
}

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

    pub fn argument(&self) -> String {
        format!("{}#{}", self.server, self.project_id)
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
        let server = URL_SAFE_NO_PAD
            .decode(server.as_encoded_bytes())
            .map_err(text)?;
        let server = String::from_utf8(server).map_err(text)?;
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
    if let Some(url) = argument
        .to_str()
        .filter(|value| shrimply_asset::remote::is_url(value))
    {
        let (server, id) = url
            .rsplit_once('#')
            .ok_or("Shared projects need a server URL and a project UUID")?;
        return Ok(ProjectLink::new(server, Uuid::parse_str(id).map_err(text)?)?.session_path());
    }
    std::path::absolute(argument).map_err(text)
}

type KnownBlobs = Arc<Mutex<BTreeMap<String, MediaBlob>>>;
type HttpBlobs = Arc<Mutex<BTreeMap<String, Asset>>>;

struct Publication<'a> {
    label: &'a str,
    operation: Uuid,
    canceled: &'a std::sync::atomic::AtomicBool,
    rebase: bool,
}

#[derive(Clone)]
pub struct SharedWorkspace {
    link: ProjectLink,
    media: KnownBlobs,
    http: HttpBlobs,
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
        let link = ProjectLink::from_session_path(path)?;
        if link.is_some() {
            return Ok(link.map(Self::new));
        }
        Ok(ProjectLink::from_session_path(&project::normalized_project_path(path))?.map(Self::new))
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
                let asset = crate::http::capture(&client, workspace.link.project_id, &cache, url)?;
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
        let version = client
            .revision(self.link.project_id, revision)
            .map_err(text)?;
        let mut project = Arc::unwrap_or_clone(version.project);
        self.bind_document_media(&mut project, &client, &cache)?;
        let assets = self.captured_assets(&client, &cache)?;
        project.project_http_assets = Some(ProjectHttpAssets::new(
            format!("{}@{revision}", self.link.argument()),
            move |url| {
                let url = shrimply_asset::remote::canonical_url(url)?;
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
        let blob = if let Some(blob) = media.get(digest) {
            blob.clone()
        } else {
            let blob = client
                .media_blob(self.link.project_id, digest)
                .map_err(text)?;
            media.insert(digest.to_owned(), blob.clone());
            blob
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
                let blob = MediaBlob {
                    digest: blob.digest,
                    length: blob.length,
                };
                let asset =
                    crate::http::asset(client, self.link.project_id, &entry.url, blob, cache)?;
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
        canceled: &std::sync::atomic::AtomicBool,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        self.publish_candidate(
            client,
            head,
            after,
            Publication {
                label,
                operation,
                canceled,
                rebase: true,
            },
        )
    }

    pub fn publish_synced_asset(
        &self,
        client: &ProjectClient,
        head: ProjectVersion,
        after: Project,
        label: &str,
        canceled: &std::sync::atomic::AtomicBool,
    ) -> Result<ProjectVersion, String> {
        // Clip metadata was refreshed against this head. Another client may
        // insert a clip using this asset while its upload is in flight.
        self.publish_candidate(
            client,
            head,
            after,
            Publication {
                label,
                operation: Uuid::new_v4(),
                canceled,
                rebase: false,
            },
        )
        .map(|(version, _)| version)
    }

    fn publish_candidate(
        &self,
        client: &ProjectClient,
        mut head: ProjectVersion,
        mut after: Project,
        publication: Publication<'_>,
    ) -> Result<(ProjectVersion, MediaRewrites), String> {
        let Publication {
            label,
            operation,
            canceled,
            rebase,
        } = publication;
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
                    source
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned()),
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
                    .and_then(|digest| durations.get(digest))
                    .copied()
            };
            for item in after
                .video_items_mut()
                .filter(|item| item.uses_file_asset())
            {
                if let Some(duration) = duration(&item.file) {
                    item.source_duration = duration;
                }
            }
            for item in after
                .audio_items_mut()
                .filter(|item| item.uses_file_asset())
            {
                if let Some(duration) = duration(&item.file) {
                    item.source_duration = duration;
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

fn check_canceled(canceled: &std::sync::atomic::AtomicBool) -> Result<(), String> {
    if canceled.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Project edit was canceled before publication".into());
    }
    Ok(())
}

pub(super) fn bind_asset(
    asset: &mut Asset,
    client: &ProjectClient,
    project: Uuid,
    blob: MediaBlob,
    cache: &MediaCache,
) {
    let digest = blob.digest.clone();
    let metadata = client.clone();
    asset.bind_metadata(move || metadata.blob_metadata(project, &digest).map_err(text));
    let client = client.clone();
    let cache = cache.clone();
    asset.bind_reader(blob.length, move || {
        let reader = client
            .open_media(project, blob.clone(), cache.clone())
            .map_err(io::Error::other)?;
        Ok(Box::new(reader))
    });
}

fn prepare_uploads(
    directory: &Path,
    project: &mut Project,
) -> Result<(Vec<(PathBuf, MediaBlob)>, MediaRewrites), String> {
    for clip in project.video_items() {
        use shrimply_project_document::project::VideoItemContent;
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
    let mut temporary = tempfile::NamedTempFile::new_in(directory).map_err(text)?;
    let (length, digest) = snapshot.copy_verified(&mut temporary)?;
    let destination = directory.join(&digest);
    if !destination.is_file() {
        temporary.as_file().sync_all().map_err(text)?;
        temporary.persist_noclobber(destination).map_err(text)?;
    }
    Ok(MediaBlob { length, digest })
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}
