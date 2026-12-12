pub mod catalog;
use uuid::Uuid;
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProjectLink {
    pub server: String,
    pub project_id: Uuid,
}

impl ProjectLink {
    pub fn argument(&self) -> String {
        format!("{}#{}", self.server, self.project_id)
    }
}
#[cfg(not(target_arch = "wasm32"))]
mod cache;
#[cfg(not(target_arch = "wasm32"))]
mod client;
#[cfg(not(target_arch = "wasm32"))]
pub mod discovery;
#[cfg(not(target_arch = "wasm32"))]
pub mod file_sync;
#[cfg(not(target_arch = "wasm32"))]
mod http;
#[cfg(not(target_arch = "wasm32"))]
pub mod live;
#[cfg(not(target_arch = "wasm32"))]
mod workspace;

#[cfg(not(target_arch = "wasm32"))]
pub use cache::{MediaCache, MediaReader};
#[cfg(not(target_arch = "wasm32"))]
pub use client::{ProjectClient, RequestError};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_editing_api::protocol::Presence;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_protocol as protocol;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_project_protocol::{
    LiveControlState, LiveFrame, LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind,
    MediaBlob, MeshHostDevices, SERVER_PROTOCOL, ServerVersion, blob_digest, version_name,
};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_rpc::project::{RevisionInfo, RevisionList, StorageInfoReply};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_rpc::project_maintenance::{Action as MaintenanceAction, Plan as MaintenancePlan};
#[cfg(not(target_arch = "wasm32"))]
pub use workspace::{SharedWorkspace, project_argument};

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use shrimply_project_document::project::Project;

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
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        tempfile::tempdir_in(root).map_err(|error| error.to_string())
    }
}
