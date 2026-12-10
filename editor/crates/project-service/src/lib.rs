mod cache;
pub mod catalog;
mod client;
pub mod discovery;
pub mod file_sync;
mod http;
pub mod live;
mod workspace;

pub use cache::{MediaCache, MediaReader};
pub use client::{ProjectClient, RequestError};
pub use shrimply_editing_api::protocol::Presence;
use shrimply_project_protocol as protocol;
pub use shrimply_project_protocol::{
    LiveControlState, LiveFrame, LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind,
    MediaBlob, MeshHostDevices, SERVER_PROTOCOL, ServerVersion, blob_digest, version_name,
};
pub use shrimply_rpc::project::{RevisionInfo, RevisionList, StorageInfoReply};
pub use shrimply_rpc::project_maintenance::{Action as MaintenanceAction, Plan as MaintenancePlan};
pub use workspace::{ProjectLink, SharedWorkspace, project_argument};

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
    shrimply_preferences_core::update_project_server(preferences, previous, endpoint.as_deref())?;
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
