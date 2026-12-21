#[cfg(not(target_arch = "wasm32"))]
pub mod grpc;
#[cfg(all(feature = "history", not(target_arch = "wasm32")))]
pub mod history;
#[cfg(all(feature = "history", not(target_arch = "wasm32")))]
mod lineage;
pub mod live;
pub use live::{
    LivePlaybackClaim, LivePlaybackOwner, LiveRecordingClip, LiveRecordingRequest,
    LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind, MAX_LIVE_FRAME_BYTES,
    MeshHostDevices,
};

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_rpc::project::{
    Control as LiveControlState, LiveFrame, Revision as ProjectVersionReceipt, UploadReceipt,
};
use uuid::Uuid;

/// A session keeps its identity when a pending checkout becomes a branch.
/// Main uses the original project UUID so existing local session files survive.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ProjectTarget {
    pub project_id: Uuid,
    pub branch_id: Uuid,
    pub fork: Option<u64>,
}

impl From<Uuid> for ProjectTarget {
    fn from(project_id: Uuid) -> Self {
        Self {
            project_id,
            branch_id: project_id,
            fork: None,
        }
    }
}

impl fmt::Display for ProjectTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.project_id, self.branch_id)?;
        if let Some(revision) = self.fork {
            write!(f, "~{revision}")?;
        }
        Ok(())
    }
}

impl std::str::FromStr for ProjectTarget {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (project, branch) = value.split_once('@').unwrap_or((value, value));
        let (branch, fork) = match branch.split_once('~') {
            Some((id, revision)) => (
                id,
                Some(revision.parse().map_err(|_| "Invalid fork revision")?),
            ),
            None => (branch, None),
        };
        let project_id = Uuid::parse_str(project).map_err(|_| "Invalid shared project ID")?;
        let branch_id = Uuid::parse_str(branch).map_err(|_| "Invalid branch ID")?;
        if (project_id == branch_id) != fork.is_none() {
            return Err("Invalid branch origin");
        }
        Ok(Self {
            project_id,
            branch_id,
            fork,
        })
    }
}

pub const UPLOAD_CHUNK_BYTES: usize = 4 * 1024 * 1024;
pub const LEGACY_CHECKPOINT_FIELD: &str = "$shrimp";
pub const SERVER_PROTOCOL: u32 = 7;
const HISTORY_PROTOCOL: u32 = 7;
pub const DEFAULT_HTTP_PORT: u16 = 27486;
pub const DNS_SD_SERVICE: &str = "_shrimply._tcp.local.";

pub fn validate_tag_description(description: Option<&str>) -> Result<(), &'static str> {
    if description.is_some_and(|d| d.len() > 16 * 1024) {
        return Err("checkpoint description exceeds 16 KiB");
    }
    Ok(())
}

pub fn version_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err("version name must be 1 to 128 bytes of text");
    }
    Ok(name)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerVersion {
    pub protocol: u32,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ServerVersion {
    pub fn supports_history(&self) -> bool {
        self.protocol >= HISTORY_PROTOCOL
    }

    pub fn same_build(&self, other: &Self) -> bool {
        self.protocol == other.protocol
            && self.version == other.version
            && self.git_hash == other.git_hash
    }

    pub fn matches(&self, release: &str) -> bool {
        self.protocol == SERVER_PROTOCOL
            && self
                .version
                .as_deref()
                .is_none_or(|version| version == release)
    }
}

impl fmt::Display for ServerVersion {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str(self.version.as_deref().unwrap_or("unknown"))?;
        if let Some(hash) = &self.git_hash {
            write!(output, " ({})", hash.get(..7).unwrap_or(hash))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub branch_id: Uuid,
    pub fork: Option<u64>,
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub opened_at: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ProjectVersion<T> {
    pub revision: u64,
    pub project: Arc<T>,
}

#[derive(Serialize, Deserialize)]
pub struct PublishRequest<T> {
    pub operation_id: Uuid,
    pub operation_digest: String,
    pub base_revision: u64,
    pub project: T,
    pub media: Vec<String>,
    pub label: String,
}

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct SyncRequest<P> {
    #[serde(default)]
    pub incremental: bool,
    pub revision: u64,
    pub presence: Option<P>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<P>,
}

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>, P: Deserialize<'de>"))]
pub struct SyncResponse<T, P> {
    #[serde(default)]
    pub branch_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<(u64, Arc<Vec<u8>>)>,
    pub version: Option<ProjectVersion<T>>,
    pub participants: Vec<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_version: Option<ServerVersion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_devices: Vec<MeshHostDevices>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_live_sessions: Vec<LiveSessionSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_recordings: Vec<LiveRecordingSessionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_playback: Vec<LivePlaybackOwner>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MediaBlob {
    pub digest: String,
    pub length: u64,
}

impl MediaBlob {
    pub fn reference_path(&self, source: &Path) -> PathBuf {
        let mut name = self.digest.clone();
        if let Some(extension) = source.extension().and_then(|value| value.to_str())
            && valid_extension(extension)
        {
            name.push('.');
            name.push_str(&extension.to_ascii_lowercase());
        }
        PathBuf::from(format!("blobs/{name}"))
    }
}

fn valid_extension(extension: &str) -> bool {
    !extension.is_empty()
        && extension.len() <= 12
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub fn blob_digest(path: &Path) -> Option<&str> {
    let reference = path.to_str()?;
    let filename = reference
        .strip_prefix("blobs/")
        .or_else(|| reference.strip_prefix("blobs\\"))?;
    let digest = match filename.split_once('.') {
        Some((digest, extension)) if valid_extension(extension) => digest,
        Some(_) => return None,
        None => filename,
    };
    valid_digest(digest).then_some(digest)
}

pub fn valid_digest(digest: &str) -> bool {
    digest.len() == shrimply_resource_pipeline::fingerprint::HEX_DIGEST_BYTES
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}
