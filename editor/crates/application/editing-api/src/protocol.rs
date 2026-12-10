use panko_core::Time;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shrimply_project_document::project::{
    Interpolation, Project, ProjectChanges, RepeatStrategy, TransitionSide, VisualTransitionKind,
};
pub use shrimply_project_document::project::{
    ItemAddress as ClipAddress, ItemKind as ClipKind, TrackAddress,
};
pub use shrimply_timeline_edit::edit::CollisionBehavior;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExactFraction {
    pub numerator: i64,
    pub denominator: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct FrameTime {
    pub frame: u64,
    pub seconds: ExactFraction,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct FrameRange {
    pub start_frame: u64,
    pub end_frame: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScopeRef {
    /// Concrete folded-sequence presenter item IDs. Empty means the root scope.
    #[serde(default)]
    pub sequence_path: Vec<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub position: Time,
    pub duration: Time,
    pub playing: bool,
    pub revision: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ActiveScopeSnapshot {
    pub instance_path: Vec<String>,
    pub video_paths: Vec<ScopeRef>,
    pub audio_paths: Vec<ScopeRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LiveSnapshot {
    pub project_path: String,
    pub project: Project,
    pub player: PlayerSnapshot,
    pub active_scope: ActiveScopeSnapshot,
    pub focused_item: Option<ClipAddress>,
    pub selected_items: Vec<ClipAddress>,
    pub focused_track: Option<TrackAddress>,
    pub selected_tracks: Vec<TrackAddress>,
    pub asset_revisions: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApiCall {
    pub name: String,
    #[serde(default = "empty_arguments")]
    pub arguments: Value,
    #[serde(default)]
    pub dry_run: bool,
    pub if_revision: Option<String>,
}

fn empty_arguments() -> Value {
    serde_json::json!({})
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectSettingsRequest {
    pub name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<ExactFraction>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetInspectorRequest {
    /// Clip UUID from clips list. With neither ID, inspect the project.
    pub item_id: Option<Uuid>,
    /// Track UUID from tracks list.
    pub track_id: Option<Uuid>,
    /// Property ID from inspector get. Omit to list properties.
    pub property_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetInspectorRequest {
    /// Clip UUID from clips list. With neither ID, edit the project.
    pub item_id: Option<Uuid>,
    /// Track UUID from tracks list.
    pub track_id: Option<Uuid>,
    /// Writable property ID from inspector get.
    pub property_id: String,
    /// JSON value in the property's storage units, or @FILE.
    pub value: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitClipRequest {
    pub address: ClipAddress,
    pub frame: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateClipRequest {
    pub address: ClipAddress,
    pub start_frame: u64,
    pub destination: Option<TrackAddress>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReorderTrackRequest {
    pub address: TrackAddress,
    /// Zero-based destination within the same track kind and sequence scope.
    pub index: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextReplaceRequest {
    pub addresses: Option<Vec<ClipAddress>>,
    pub track_id: Option<Uuid>,
    pub range: Option<FrameRange>,
    pub scope: Option<ScopeRef>,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub all: bool,
    pub find: Option<String>,
    pub replace: Option<String>,
    /// Rust regex syntax in a sed-style s/pattern/replacement/gi expression.
    pub expression: Option<String>,
    #[serde(default)]
    pub global: bool,
    #[serde(default)]
    pub ignore_case: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Presence {
    pub id: uuid::Uuid,
    pub name: String,
    pub position: Time,
    pub playing: bool,
    #[serde(default)]
    pub scrubbing: bool,
    pub scope: ScopeRef,
    pub clips: Vec<ClipAddress>,
    pub tracks: Vec<TrackAddress>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playing_live: Vec<shrimply_project_protocol::LivePlaybackClaim>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApplyChanges {
    pub id: uuid::Uuid,
    pub label: String,
    pub changes: ProjectChanges,
    #[serde(default)]
    pub replay: bool,
    #[serde(default)]
    pub asset_import_sources: std::collections::BTreeMap<uuid::Uuid, std::path::PathBuf>,
}

pub type MediaRewrites = std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SessionVersion {
    pub epoch: uuid::Uuid,
    pub revision: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionUpdates {
    pub version: Option<SessionVersion>,
    pub presence: Presence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_inventory: Option<shrimply_project_protocol::MeshHostDevices>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recording_requests: Vec<shrimply_project_protocol::LiveRecordingRequest>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionMesh {
    pub hosts: Vec<shrimply_project_protocol::MeshHostDevices>,
    pub streams: Vec<shrimply_project_protocol::LiveSessionSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recordings: Vec<shrimply_project_protocol::LiveRecordingSessionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_playback: Vec<shrimply_project_protocol::LivePlaybackOwner>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionState {
    pub version: SessionVersion,
    pub project: Option<Project>,
    pub participants: Vec<Presence>,
    pub sync_error: Option<String>,
    pub server_connected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<SessionMesh>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_version: Option<shrimply_project_protocol::ServerVersion>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "command", content = "payload")]
pub enum BridgeCommand {
    Snapshot,
    ProjectName,
    FlushCheckpoint,
    ReloadCheckpoint,
    Execute(ApiCall),
    ApplyChanges(ApplyChanges),
    SessionUpdates(Box<SessionUpdates>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RangeMatch {
    #[default]
    Overlaps,
    Contained,
    StartsIn,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectLoginRequest {
    /// Project server base URL.
    pub server: String,
    /// Account name. Supply the password through standard input or SHRIMPLY_PROJECT_SERVER_PASSWORD.
    pub username: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListProjectsRequest {
    /// Project server base URL. Omit to search recent local projects and configured servers.
    pub server: Option<String>,
    /// Case-insensitive substring, matched using the launcher search.
    pub query: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListSessionsRequest {}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectProjectRequest {
    /// Local project path or a shared project target.
    pub project_path: Option<String>,
    /// Project server URL when joining a shared project.
    pub server: Option<String>,
    /// Shared project UUID when joining a project server.
    pub remote_project_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectRequest {
    /// Destination for a local project.
    pub project_path: Option<String>,
    /// Optional project server URL. Projects created without this use local storage.
    pub server: Option<String>,
    /// Defaults to "Untitled Project".
    pub name: Option<String>,
    /// Defaults to 1920.
    pub width: Option<u32>,
    /// Defaults to 1080.
    pub height: Option<u32>,
    /// Defaults to 30/1 and must match a frame rate supported by Shrimply.
    pub fps: Option<ExactFraction>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetEditorStateRequest {}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlayerBenchmarkRequest {
    /// Frames per pass from the start of the project. Defaults to 120 or the project length.
    pub frames: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetVersionRequest {}

pub const EDITING_PROTOCOL: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BuildVersion {
    pub version: String,
    /// Full source commit SHA; absent only when source provenance was unavailable at build time.
    pub git_hash: Option<String>,
    #[serde(default)]
    pub protocol: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_time: Option<u64>,
}

impl BuildVersion {
    const DEV_LABEL: Option<&'static str> = option_env!("SHRIMPLY_DEV_VERSION");

    pub fn application_version() -> &'static str {
        Self::DEV_LABEL.unwrap_or(env!("CARGO_PKG_VERSION"))
    }

    pub fn display_current() -> String {
        Self::DEV_LABEL.map_or_else(|| Self::current().to_string(), str::to_owned)
    }

    pub fn current() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            git_hash: option_env!("SHRIMPLY_BUILD_GIT_HASH").map(str::to_owned),
            protocol: EDITING_PROTOCOL,
            source_time: option_env!("SHRIMPLY_BUILD_SOURCE_TIME")
                .and_then(|time| time.parse().ok()),
        }
    }

    pub fn matches(&self, peer: &Self) -> bool {
        self.protocol == peer.protocol
            && self.version == peer.version
            && self
                .git_hash
                .as_ref()
                .zip(peer.git_hash.as_ref())
                .is_none_or(|(client, service)| client == service)
    }
}

impl std::fmt::Display for BuildVersion {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output.write_str(&self.version)?;
        if let Some(hash) = &self.git_hash {
            write!(output, " ({})", hash.get(..7).unwrap_or(hash))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct VersionResponse {
    pub cli: BuildVersion,
    pub editor: Option<BuildVersion>,
    /// Includes errors from an older editor that does not implement this query.
    pub editor_error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListScopesRequest {}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryClipsRequest {
    /// Return every match; conflicts with offset and limit. Otherwise returns up to 100.
    #[serde(default)]
    pub all: bool,
    /// Defaults to the root sequence scope.
    pub scope: Option<ScopeRef>,
    /// Include clips inside folded sequences; defaults to false.
    #[serde(default)]
    pub recursive: bool,
    pub kind: Option<ClipKind>,
    /// Filter the source type, for example tts, media, caption, or text.
    pub source_kind: Option<String>,
    pub track_id: Option<Uuid>,
    pub item_id: Option<Uuid>,
    pub enabled: Option<bool>,
    pub caption_text: Option<String>,
    pub source_filename: Option<String>,
    /// Independent, stateless half-open frame range selector.
    pub range: Option<FrameRange>,
    #[serde(default)]
    pub range_match: RangeMatch,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetClipRequest {
    pub address: Option<ClipAddress>,
    pub item_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetClipInfoRequest {
    pub address: Option<ClipAddress>,
    pub item_id: Option<Uuid>,
    /// Include embedded artwork metadata, without image bytes.
    #[serde(default)]
    pub include_artwork: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetEbiClipRequest {
    pub address: ClipAddress,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetEbiClipRequest {
    pub address: ClipAddress,
    /// Patch values by reflected config key. JSON null is a valid Option/Data value.
    #[serde(default)]
    pub parameters: BTreeMap<String, Value>,
    /// Remove these overrides to use their declared defaults.
    #[serde(default)]
    pub reset_keys: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EbiClipResponse {
    pub address: ClipAddress,
    pub source: String,
    pub source_revision: u64,
    pub parameters_ready: bool,
    pub preparing: bool,
    pub parameters: Vec<Value>,
    /// Resolved temporal layout receipts from the current immutable animation plan.
    #[serde(default)]
    pub temporal_layout: Vec<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetManimClipRequest {
    pub address: ClipAddress,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ManimColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum ManimParameterValue {
    Integer(i64),
    Float(f64),
    Fraction(ExactFraction),
    Color(ManimColor),
    Option(String),
    Boolean(bool),
    String(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetManimClipRequest {
    pub address: ClipAddress,
    /// Select a discovered scene. Changing scenes clears all parameter overrides.
    pub scene: Option<String>,
    /// Set an override by reflected key, or use null to reset that key to its scene default.
    #[serde(default)]
    pub parameters: BTreeMap<String, Option<ManimParameterValue>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReloadManimSourceRequest {
    pub address: ClipAddress,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ManimClipResponse {
    pub address: ClipAddress,
    pub source: String,
    pub source_revision: u64,
    pub scene: String,
    pub scenes: Vec<String>,
    /// True once the current scene has rendered and reflected its controls.
    pub parameters_ready: bool,
    pub parameters: Vec<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ReloadManimSourceResponse {
    pub address: ClipAddress,
    pub source_revision: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetTrackRequest {
    pub address: TrackAddress,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryExpressionsRequest {
    pub address: Option<ClipAddress>,
    pub source_contains: Option<String>,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeekPlayheadRequest {
    pub frame: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewFrameRequest {
    pub frame: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ViewFrameResponse {
    pub frame: FrameTime,
    pub png: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalyzeTransparentFillRequest {
    pub address: ClipAddress,
    pub modifier_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AnalyzeTransparentFillResponse {
    pub address: ClipAddress,
    pub modifier_id: String,
    pub analysis_generation: u64,
    pub revision: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct InitialClipProperties {
    pub text: Option<String>,
    pub enabled: Option<bool>,
    pub gain_db: Option<f32>,
    pub playback_speed: Option<ExactFraction>,
    pub repeat_strategy: Option<RepeatStrategy>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportEntry {
    pub source: String,
    #[serde(default)]
    pub offset_frames: i64,
    /// Optional explicit compatible tracks. When omitted, an existing track with room is chosen.
    #[serde(default)]
    pub targets: Vec<TrackAddress>,
    #[serde(default)]
    pub properties: InitialClipProperties,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertFilesRequest {
    pub files: Vec<ImportEntry>,
    pub frame: Option<u64>,
    pub scope: Option<ScopeRef>,
    #[serde(default)]
    pub link: bool,
    pub copy_root: Option<String>,
    /// new_track reuses a compatible track with room before creating one.
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddMediaBinFilesRequest {
    /// Local files to copy into the project.
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceClipSourceRequest {
    /// Existing video clip; all timeline placement and effect properties are retained.
    pub address: ClipAddress,
    /// New local source file, such as a .ebi, image or video, with exactly one visual stream.
    pub source: String,
    /// Retain an external source path instead of copying it into project media.
    #[serde(default)]
    pub link: bool,
    /// Copy this directory with the source to retain sibling assets/imports. Conflicts with link.
    pub copy_root: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListProjectFilesRequest {
    /// Optional directory path inside the project.
    pub prefix: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectFileRequest {
    /// Case-sensitive project-relative path using `/` separators.
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteProjectFileRequest {
    pub path: String,
    pub text: String,
    /// Digest returned by `project files read`. Omit to create a new file.
    pub if_digest: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveProjectFileRequest {
    pub path: String,
    pub destination: String,
    pub if_digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveProjectFileRequest {
    pub path: String,
    pub if_digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertProjectEbiRequest {
    pub path: String,
    pub frame: Option<u64>,
    pub scope: Option<ScopeRef>,
    pub track: Option<TrackAddress>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceProjectEbiRequest {
    pub address: ClipAddress,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListVersionsRequest {
    /// Return only revisions older than this cursor.
    pub before: Option<u64>,
    pub limit: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowVersionRequest {
    pub revision: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffVersionsRequest {
    pub from: u64,
    pub to: u64,
    /// Compare the contents of just this project text file when supplied.
    pub path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NameVersionRequest {
    pub revision: u64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoreVersionRequest {
    pub revision: u64,
    /// Shared server revision observed before deciding to restore.
    pub expected_head: u64,
    /// Reuse this ID when retrying after an interrupted request.
    pub operation_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptionCueInput {
    pub start_frame: u64,
    pub end_frame: u64,
    pub text: String,
    /// Optional caption whose styling and layout should be copied.
    pub copy_style_from: Option<ClipAddress>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertCaptionsRequest {
    /// Existing root caption track. Omit to create a new caption track.
    pub track: Option<TrackAddress>,
    pub captions: Vec<CaptionCueInput>,
    /// CLDR locale identifier such as en_US, zh_CN, or ja_JP.
    pub language: Option<String>,
    /// Sets the resolved track state. New tracks default to enabled.
    pub enabled: Option<bool>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertTtsRequest {
    /// Existing audio track. Omit to choose an audio track with room.
    pub track: Option<TrackAddress>,
    /// Defaults to the edit-script anchor or current playhead.
    pub frame: Option<u64>,
    /// Defaults to the editor's configured visual item duration.
    pub duration_frames: Option<u64>,
    /// Defaults to the edit-script scope or root sequence.
    pub scope: Option<ScopeRef>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InsertTextRequest {
    pub text: String,
    /// Existing video track. Omit to choose one with room or create a new track.
    pub track: Option<TrackAddress>,
    /// Defaults to the edit-script anchor or current playhead.
    pub frame: Option<u64>,
    pub duration_frames: u64,
    /// Defaults to the edit-script scope or root sequence.
    pub scope: Option<ScopeRef>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TtsInputValue {
    Text { value: String },
    Select { value: String },
    Audio { path: String },
    Toggle { value: bool },
    Number { value: ExactFraction },
    Table { rows: Vec<BTreeMap<String, String>> },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTtsModelsRequest {}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ListTtsModelsResponse {
    pub models: Vec<Value>,
    pub default_model: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListSttModelsRequest {}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ListSttModelsResponse {
    pub models: Vec<String>,
    pub default_model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TranscribeAudioRequest {
    /// Transcribe every audio clip on this track. Provide exactly one of track or clips.
    pub track: Option<TrackAddress>,
    /// Transcribe these fully addressed audio clips. Provide exactly one of track or clips.
    #[serde(default)]
    pub clips: Vec<ClipAddress>,
    /// Defaults to the editor's last selected model, then the server's first STT model.
    pub model: Option<String>,
    /// Optional CLDR locale identifier for the new caption track.
    pub language: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerateTtsRequest {
    pub text: String,
    /// Defaults to the editor's last selected model, then the server's first model.
    pub model: Option<String>,
    #[serde(default)]
    pub inputs: BTreeMap<String, TtsInputValue>,
    /// Existing audio track. Omit to choose an audio track with room.
    pub track: Option<TrackAddress>,
    /// Defaults to the current playhead.
    pub frame: Option<u64>,
    /// Defaults to the root sequence scope.
    pub scope: Option<ScopeRef>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveClipRequest {
    pub address: ClipAddress,
    /// Absolute projected frame. Provide exactly one of this and offset_frames.
    pub start_frame: Option<u64>,
    /// Signed offset from the edit-script anchor frame.
    pub offset_frames: Option<i64>,
    pub destination: Option<TrackAddress>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrimClipRequest {
    pub address: ClipAddress,
    pub start_frame: Option<u64>,
    pub end_frame: Option<u64>,
    /// Signed replacement start relative to the edit-script anchor.
    pub start_offset_frames: Option<i64>,
    /// Signed replacement end relative to the edit-script anchor.
    pub end_offset_frames: Option<i64>,
    #[serde(default)]
    pub collision: CollisionBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteClipsRequest {
    pub addresses: Vec<ClipAddress>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetClipPropertiesRequest {
    pub address: ClipAddress,
    pub text: Option<String>,
    pub enabled: Option<bool>,
    pub gain_db: Option<f32>,
    pub playback_speed: Option<ExactFraction>,
    pub repeat_strategy: Option<RepeatStrategy>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Vec2Value {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoFitMode {
    Natural,
    Contain,
    Cover,
    Stretch,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CropMode {
    Percentage,
    Pixels,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CropEdges {
    pub mode: CropMode,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetVideoTransformRequest {
    pub address: ClipAddress,
    /// Applied first; explicitly supplied fields then override the fitted transform.
    pub fit_mode: Option<VideoFitMode>,
    pub position: Option<Vec2Value>,
    pub scale: Option<Vec2Value>,
    pub rotation_degrees: Option<f32>,
    pub anchor: Option<Vec2Value>,
    pub shear: Option<Vec2Value>,
    /// Adds or updates the clip's raster Crop modifier.
    pub crop: Option<CropEdges>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum KeyframeValue {
    Scalar(f32),
    Vec2(Vec2Value),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct KeyframeInput {
    /// Projected timeline frame, converted to the addressed clip's local animation time.
    pub frame: u64,
    pub value: KeyframeValue,
    pub interpolation: Interpolation,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpsertKeyframesRequest {
    pub address: ClipAddress,
    /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
    pub property_path: String,
    pub keyframes: Vec<KeyframeInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteKeyframesRequest {
    pub address: ClipAddress,
    /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
    pub property_path: String,
    /// Projected timeline frames to delete.
    pub frames: Vec<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpsertPropertyExpressionRequest {
    pub address: ClipAddress,
    /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
    pub property_path: String,
    pub source: Option<String>,
    /// Defaults to true for a newly created expression.
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeletePropertyExpressionRequest {
    pub address: ClipAddress,
    /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
    pub property_path: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClipTransitionInput {
    pub duration_frames: u64,
    /// Visual clips default to fade. Audio clips only support fade.
    pub kind: Option<VisualTransitionKind>,
    pub interpolation: Option<Interpolation>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClipTransitionUpdate {
    pub side: TransitionSide,
    /// Null removes the transition on this side.
    pub transition: Option<ClipTransitionInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetClipTransitionsRequest {
    pub address: ClipAddress,
    pub updates: Vec<ClipTransitionUpdate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTrackEnabledRequest {
    pub address: TrackAddress,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCaptionTrackLanguageRequest {
    pub address: TrackAddress,
    /// CLDR locale identifier such as en_US, en_GB, or ja_JP. Null clears it.
    pub language: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteTrackRequest {
    pub address: TrackAddress,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTrackRequest {
    pub kind: ClipKind,
    pub scope: Option<ScopeRef>,
    pub enabled: Option<bool>,
}

#[derive(
    Clone, Debug, Serialize, Deserialize, JsonSchema, strum::EnumDiscriminants, strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case", tag = "type", content = "args")]
#[strum(serialize_all = "snake_case")]
#[strum_discriminants(derive(strum::EnumString), strum(serialize_all = "snake_case"))]
pub enum EditOperation {
    SetProjectSettings(ProjectSettingsRequest),
    SetInspector(SetInspectorRequest),
    SplitClip(SplitClipRequest),
    DuplicateClip(DuplicateClipRequest),
    ReorderTrack(ReorderTrackRequest),
    ReplaceText(TextReplaceRequest),
    InsertFiles(InsertFilesRequest),
    AddMediaBinFiles(AddMediaBinFilesRequest),
    ReplaceClipSource(ReplaceClipSourceRequest),
    WriteProjectFile(WriteProjectFileRequest),
    MoveProjectFile(MoveProjectFileRequest),
    RemoveProjectFile(RemoveProjectFileRequest),
    InsertProjectEbi(InsertProjectEbiRequest),
    ReplaceProjectEbi(ReplaceProjectEbiRequest),
    InsertCaptions(InsertCaptionsRequest),
    InsertTts(InsertTtsRequest),
    InsertText(InsertTextRequest),
    CreateTrack(CreateTrackRequest),
    MoveClip(MoveClipRequest),
    TrimClip(TrimClipRequest),
    DeleteClips(DeleteClipsRequest),
    SetClipProperties(SetClipPropertiesRequest),
    SetVideoTransform(SetVideoTransformRequest),
    UpsertKeyframes(UpsertKeyframesRequest),
    DeleteKeyframes(DeleteKeyframesRequest),
    UpsertPropertyExpression(UpsertPropertyExpressionRequest),
    DeletePropertyExpression(DeletePropertyExpressionRequest),
    SetClipTransitions(SetClipTransitionsRequest),
    SetTrackEnabled(SetTrackEnabledRequest),
    SetCaptionTrackLanguage(SetCaptionTrackLanguageRequest),
    DeleteTrack(DeleteTrackRequest),
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunEditScriptRequest {
    pub frame: Option<u64>,
    pub scope: Option<ScopeRef>,
    pub operations: Vec<EditOperation>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditRequest {
    pub history_label: String,
    pub frame: Option<u64>,
    pub scope: Option<ScopeRef>,
    pub operations: Vec<EditOperation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TimeSpan {
    pub start: FrameTime,
    pub end: FrameTime,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TrackSummary {
    pub address: TrackAddress,
    pub enabled: bool,
    /// Set only for caption tracks.
    pub language: Option<String>,
    pub clip_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TrackMetadata {
    pub track: TrackSummary,
    pub clips: Vec<ClipSummary>,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClipSummary {
    pub address: ClipAddress,
    pub label: String,
    pub source_kind: String,
    pub asset_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_file: Option<String>,
    pub enabled: bool,
    pub local: TimeSpan,
    pub projected: TimeSpan,
    pub state: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AssetMetadata {
    pub path: String,
    pub canonical_path: Option<String>,
    pub exists: bool,
    pub size: Option<u64>,
    pub modified_unix_seconds: Option<u64>,
    pub asset_revision: Option<u64>,
    pub inside_project_media: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClipMetadata {
    pub metadata: Value,
    pub owning_track: TrackSummary,
    pub asset: Option<AssetMetadata>,
    pub presentations: Vec<ClipSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ClipInfo {
    pub clip: ClipMetadata,
    pub source: Option<shrimply_media_info::FileInfo>,
    pub selected_stream_index: Option<usize>,
    pub source_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CanvasSummary {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditorState {
    pub project_path: String,
    pub project_name: String,
    pub fps: ExactFraction,
    pub canvas: CanvasSummary,
    pub duration: FrameTime,
    pub playhead: FrameTime,
    pub playing: bool,
    pub revision: u64,
    pub active_scope: ActiveScopeSummary,
    pub focused_item: Option<ClipAddress>,
    pub selected_items: Vec<ClipAddress>,
    pub focused_track: Option<TrackAddress>,
    pub selected_tracks: Vec<TrackAddress>,
    pub tracks: Vec<TrackSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ActiveScopeSummary {
    pub instance_path: Vec<String>,
    pub video_presentations: Vec<ScopeRef>,
    pub audio_presentations: Vec<ScopeRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ScopeSummary {
    pub scope: ScopeRef,
    pub tracks: Vec<TrackSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ListScopesResponse {
    pub scopes: Vec<ScopeSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QueryClipsResponse {
    pub clips: Vec<ClipSummary>,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExpressionSummary {
    pub address: ClipAddress,
    pub expression_id: Uuid,
    /// JSON Pointer into the clip metadata returned by get_clip.
    pub property_path: String,
    pub enabled: bool,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QueryExpressionsResponse {
    pub expressions: Vec<ExpressionSummary>,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProjectClipsResource {
    pub clips: Vec<ClipSummary>,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditOperationResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    pub index: usize,
    pub operation: String,
    pub changed_addresses: Vec<ClipAddress>,
    pub deleted_addresses: Vec<ClipAddress>,
    pub changed_tracks: Vec<TrackAddress>,
    pub presentations: Vec<ClipSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditResponse {
    pub operations: Vec<EditOperationResult>,
    pub duration: FrameTime,
    pub revision: u64,
}
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderProjectRequest {
    /// Destination file. Existing files require overwrite=true.
    pub output: String,
    /// h264 or h265 (prefer hardware), h264-cpu, h265-cpu, vp9, gif, or a platform encoder ID.
    pub codec: Option<String>,
    /// mp4, mkv, webm, or gif; defaults to the output extension.
    pub container: Option<String>,
    /// Positive exact rate; defaults to the project frame rate. Named flags also accept decimals or ratios such as 30000/1001.
    pub fps: Option<ExactFraction>,
    /// Video bitrate in Kbps; defaults to 10000.
    pub video_bitrate: Option<u32>,
    /// shrimply-aac, aac, or opus; macOS also supports audiotoolbox-aac.
    pub audio_encoder: Option<String>,
    /// Include the mixed soundtrack when supported by the container. Defaults to true.
    pub include_audio: Option<bool>,
    /// Include enabled subtitle tracks. Defaults to false.
    pub include_subtitles: Option<bool>,
    /// Audio bitrate in Kbps; defaults to 192.
    pub audio_bitrate: Option<u32>,
    /// Audio sample rate in Hz; defaults to 48000.
    pub audio_sample_rate: Option<u32>,
    /// Replace an existing destination file.
    #[serde(default)]
    pub overwrite: bool,
}
