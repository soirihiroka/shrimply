#[cfg(not(target_arch = "wasm32"))]
mod cache;
pub mod catalog;
#[cfg(not(target_arch = "wasm32"))]
mod client;
#[cfg(not(target_arch = "wasm32"))]
pub mod discovery;
#[cfg(not(target_arch = "wasm32"))]
pub mod file_sync;
#[cfg(not(target_arch = "wasm32"))]
mod history;
pub mod live;
#[cfg(not(target_arch = "wasm32"))]
pub mod local;
#[cfg(not(target_arch = "wasm32"))]
mod workspace;
#[cfg(not(target_arch = "wasm32"))]
pub use history::HistoryWorkspace;

pub use shrimply_project_protocol::ProjectTarget;

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProjectLink {
    pub server: String,
    #[serde(flatten)]
    pub target: ProjectTarget,
}

impl ProjectLink {
    pub fn argument(&self) -> String {
        format!("{}#{}", self.server, self.target)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use {
    cache::MediaCache,
    client::{ProjectClient, RequestError},
    desktop::*,
    shrimply_editing_api::protocol::Presence,
    shrimply_project_protocol::{
        LiveControlState, LiveFrame, LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind,
        MediaBlob, MeshHostDevices, SERVER_PROTOCOL, ServerVersion, blob_digest, version_name,
    },
    shrimply_rpc::project::{Branch, BranchList, RevisionInfo, RevisionList, StorageInfoReply},
    shrimply_rpc::project_maintenance::{Action as MaintenanceAction, Plan as MaintenancePlan},
    workspace::{SharedWorkspace, project_argument},
};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_atomic(
    path: &std::path::Path,
    sync: bool,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    write(temp.as_file_mut())?;
    if sync {
        temp.as_file().sync_all()?;
    }
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn remove_if_exists(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use shrimply_project_document::project::Project;
    use shrimply_project_protocol as protocol;

    pub type ProjectVersion = protocol::ProjectVersion<Project>;
    pub type SyncRequest = protocol::SyncRequest<Presence>;
    pub type SyncResponse = protocol::SyncResponse<Project, Presence>;

    pub fn update_server(
        preferences: &shrimply_preferences_core::SharedPreferences,
        previous: Option<&str>,
        endpoint: Option<&str>,
    ) -> Result<(), String> {
        let endpoint = endpoint
            .map(shrimply_preferences_core::normalize_project_server_url)
            .transpose()?;
        if let Some(server) = &endpoint {
            ProjectClient::configured(server)?;
        }
        shrimply_preferences_core::update_project_server(
            preferences,
            previous,
            endpoint.as_deref(),
        )?;
        if let Some(previous) = previous
            && endpoint.is_none()
        {
            ProjectClient::forget(previous)?;
        }
        Ok(())
    }

    pub fn staging_directory() -> Result<tempfile::TempDir, String> {
        let root = shrimply_path_core::cache_directory()?.join("shared-media-staging");
        std::fs::create_dir_all(&root).map_err(text)?;
        tempfile::tempdir_in(root).map_err(text)
    }
}
