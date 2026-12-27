use std::collections::BTreeMap;
use std::path::PathBuf;

use panko_core::Time;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use shrimply_asset::FileReference;
use shrimply_project_document::project::{
    Interpolation, Project, ProjectChanges, RepeatStrategy, TransitionSide, VisualTransitionKind,
};
pub use shrimply_project_document::project::{
    ItemAddress as ClipAddress, ItemKind as ClipKind, TrackAddress,
};
use shrimply_project_protocol::{
    LivePlaybackClaim, LivePlaybackOwner, LiveRecordingRequest, LiveRecordingSessionState,
    LiveSessionSummary, MeshHostDevices, ServerVersion,
};
pub use shrimply_timeline_edit::edit::CollisionBehavior;
use uuid::Uuid;

const EDITING_PROTOCOL: u32 = 3;
pub type MediaRewrites = BTreeMap<PathBuf, PathBuf>;

fn empty_arguments() -> Value {
    serde_json::json!({})
}

macro_rules! def_structs {
    ($shared:tt; $( $(#[$meta:meta])* $name:ident { $($fields:tt)* } )*) => {
        $(def_structs!(@one $shared $(#[$meta])* $name { $($fields)* });)*
    };
    (@one [$($shared:meta),*] $(#[$meta:meta])* $name:ident { $( $(#[$fmeta:meta])* $field:ident : $ty:ty ),* $(,)? }) => {
        $(#[$shared])*
        $(#[$meta])*
        pub struct $name { $( $(#[$fmeta])* pub $field: $ty, )* }
    };
}

macro_rules! api_enums {
    ($( $(#[$meta:meta])* $name:ident { $($body:tt)* } )*) => {
        $(
            #[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
            #[serde(rename_all = "snake_case")]
            $(#[$meta])*
            pub enum $name { $($body)* }
        )*
    };
}

def_structs! { [derive(Clone, Debug, Serialize, Deserialize, JsonSchema)];
    ExactFraction { numerator: i64, denominator: i64 }
    FrameTime { frame: u64, seconds: ExactFraction }
    FrameRange { start_frame: u64, end_frame: u64 }
    #[derive(Default, Eq, PartialEq)]
    ScopeRef {
        /// Concrete folded-sequence presenter item IDs. Empty means the root scope.
        #[serde(default)] sequence_path: Vec<Uuid>,
    }
    #[derive(PartialEq, Eq)]
    BuildVersion {
        version: String,
        /// Full source commit SHA; absent only when source provenance was unavailable at build time.
        git_hash: Option<String>,
        #[serde(default)] protocol: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")] source_time: Option<u64>,
    }
    EbiClipResponse {
        address: ClipAddress, source: String, source_revision: u64,
        parameters_ready: bool, preparing: bool, parameters: Vec<Value>,
        /// Resolved temporal layout receipts from the current immutable animation plan.
        #[serde(default)] temporal_layout: Vec<Value>,
        error: Option<String>,
    }
    ManimColor { r: u8, g: u8, b: u8 }
    ManimClipResponse {
        address: ClipAddress, source: String, source_revision: u64,
        scene: String, scenes: Vec<String>,
        /// True once the current scene has rendered and reflected its controls.
        parameters_ready: bool, parameters: Vec<Value>, error: Option<String>,
    }
    ReloadManimSourceResponse { address: ClipAddress, source_revision: u64 }
    AnalyzeTransparentFillResponse {
        address: ClipAddress, modifier_id: String, analysis_generation: u64, revision: u64,
    }
    #[derive(Default)]
    InitialClipProperties {
        text: Option<String>, enabled: Option<bool>, gain_db: Option<f32>,
        playback_speed: Option<ExactFraction>, repeat_strategy: Option<RepeatStrategy>,
    }
    ListTtsModelsResponse { models: Vec<Value>, default_model: Option<String> }
    ListSttModelsResponse { models: Vec<String>, default_model: Option<String> }
    #[derive(Copy)]
    Vec2Value { x: f32, y: f32 }
    #[derive(Copy)]
    CropEdges { mode: CropMode, top: f32, right: f32, bottom: f32, left: f32 }
    #[derive(Copy)]
    KeyframeInput {
        /// Projected timeline frame, converted to the addressed clip's local animation time.
        frame: u64, value: KeyframeValue, interpolation: Interpolation,
    }
    #[derive(Copy)]
    ClipTransitionInput {
        duration_frames: u64,
        /// Visual clips default to fade. Audio clips only support fade.
        kind: Option<VisualTransitionKind>,
        interpolation: Option<Interpolation>,
    }
    #[derive(Copy)]
    ClipTransitionUpdate {
        side: TransitionSide,
        /// Null removes the transition on this side.
        transition: Option<ClipTransitionInput>,
    }
    TimeSpan { start: FrameTime, end: FrameTime }
    TrackSummary {
        address: TrackAddress, enabled: bool,
        /// Set only for caption tracks.
        language: Option<String>,
        clip_count: usize,
    }
    TrackMetadata { track: TrackSummary, clips: Vec<ClipSummary>, offset: usize, limit: usize, total: usize }
    ClipSummary {
        address: ClipAddress, label: String, source_kind: String, asset_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")] project_file: Option<String>,
        enabled: bool, local: TimeSpan, projected: TimeSpan, state: Value,
    }
    AssetMetadata {
        path: String, canonical_path: Option<String>, exists: bool, size: Option<u64>,
        modified_unix_seconds: Option<u64>, asset_revision: Option<u64>, inside_project_media: bool,
    }
    ClipMetadata {
        metadata: Value, owning_track: TrackSummary,
        asset: Option<AssetMetadata>, presentations: Vec<ClipSummary>,
    }
    ClipInfo {
        clip: ClipMetadata, source: Option<shrimply_media_info::FileInfo>,
        selected_stream_index: Option<usize>, source_error: Option<String>,
    }
    CanvasSummary { width: u32, height: u32 }
    EditorState {
        project_path: String, project_name: String, fps: ExactFraction, canvas: CanvasSummary,
        duration: FrameTime, playhead: FrameTime, playing: bool, revision: u64,
        active_scope: ActiveScopeSummary,
        focused_item: Option<ClipAddress>, selected_items: Vec<ClipAddress>,
        focused_track: Option<TrackAddress>, selected_tracks: Vec<TrackAddress>,
        tracks: Vec<TrackSummary>,
    }
    ActiveScopeSummary {
        instance_path: Vec<String>, video_presentations: Vec<ScopeRef>, audio_presentations: Vec<ScopeRef>,
    }
    ScopeSummary { scope: ScopeRef, tracks: Vec<TrackSummary> }
    ListScopesResponse { scopes: Vec<ScopeSummary> }
    QueryClipsResponse { clips: Vec<ClipSummary>, offset: usize, limit: usize, total: usize }
    ExpressionSummary {
        address: ClipAddress, expression_id: Uuid,
        /// JSON Pointer into the clip metadata returned by get_clip.
        property_path: String,
        enabled: bool, source: String,
    }
    QueryExpressionsResponse { expressions: Vec<ExpressionSummary>, offset: usize, limit: usize, total: usize }
    ProjectClipsResource { clips: Vec<ClipSummary>, total: usize }
    EditOperationResult {
        #[serde(default, skip_serializing_if = "Option::is_none")] details: Option<Value>,
        index: usize, operation: String,
        changed_addresses: Vec<ClipAddress>, deleted_addresses: Vec<ClipAddress>,
        changed_tracks: Vec<TrackAddress>, presentations: Vec<ClipSummary>,
    }
    EditResponse { operations: Vec<EditOperationResult>, duration: FrameTime, revision: u64 }
}

def_structs! { [derive(Clone, Debug, Serialize, Deserialize)];
    PlayerSnapshot { position: Time, duration: Time, playing: bool, revision: u64 }
    #[derive(Default)]
    ActiveScopeSnapshot { instance_path: Vec<String>, video_paths: Vec<ScopeRef>, audio_paths: Vec<ScopeRef> }
    LiveSnapshot {
        project_path: String, project: Project, player: PlayerSnapshot, active_scope: ActiveScopeSnapshot,
        focused_item: Option<ClipAddress>, selected_items: Vec<ClipAddress>,
        focused_track: Option<TrackAddress>, selected_tracks: Vec<TrackAddress>,
        asset_revisions: BTreeMap<String, u64>,
    }
    Presence {
        id: Uuid, name: String, position: Time, playing: bool,
        #[serde(default)] scrubbing: bool,
        scope: ScopeRef, clips: Vec<ClipAddress>, tracks: Vec<TrackAddress>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] playing_live: Vec<LivePlaybackClaim>,
    }
    ApplyChanges {
        id: Uuid, label: String, changes: ProjectChanges,
        #[serde(default)] replay: bool,
        #[serde(default)] asset_import_sources: BTreeMap<Uuid, PathBuf>,
    }
    #[derive(Copy, Eq, PartialEq)]
    SessionVersion { epoch: Uuid, revision: u64 }
    SessionUpdates {
        version: Option<SessionVersion>, presence: Presence,
        #[serde(default, skip_serializing_if = "Option::is_none")] applied_seek: Option<Uuid>,
        #[serde(default, skip_serializing_if = "Option::is_none")] performance: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")] device_inventory: Option<MeshHostDevices>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] recording_requests: Vec<LiveRecordingRequest>,
    }
    #[derive(Default)]
    SessionMesh {
        hosts: Vec<MeshHostDevices>, streams: Vec<LiveSessionSummary>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] recordings: Vec<LiveRecordingSessionState>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] live_playback: Vec<LivePlaybackOwner>,
    }
    SessionState {
        version: SessionVersion, project: Option<Project>, participants: Vec<Presence>,
        #[serde(default, skip_serializing_if = "Option::is_none")] seek: Option<(Uuid, Time)>,
        #[serde(default)] shared_revision: Option<u64>,
        #[serde(default)] branch_name: Option<String>,
        sync_error: Option<String>, server_connected: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")] mesh: Option<SessionMesh>,
        #[serde(default, skip_serializing_if = "Option::is_none")] server_version: Option<ServerVersion>,
    }
    ViewFrameResponse { frame: FrameTime, png: String }
    #[serde(deny_unknown_fields)]
    EditRequest { history_label: String, frame: Option<u64>, scope: Option<ScopeRef>, operations: Vec<EditOperation> }
}

def_structs! { [derive(Clone, Debug, Serialize, Deserialize, JsonSchema), serde(deny_unknown_fields)];
    #[derive(Default)]
    EmptyRequest {}
    ApiCall {
        name: String,
        #[serde(default = "empty_arguments")] arguments: Value,
        #[serde(default)] dry_run: bool,
        if_revision: Option<String>,
    }
    #[derive(Default)]
    ProjectSettingsRequest { name: Option<String>, width: Option<u32>, height: Option<u32>, fps: Option<ExactFraction> }
    #[derive(Default)]
    GetInspectorRequest {
        /// Clip UUID from clips list. With neither ID, inspect the project.
        item_id: Option<Uuid>,
        /// Track UUID from tracks list.
        track_id: Option<Uuid>,
        /// Property ID from inspector get. Omit to list properties.
        property_id: Option<String>,
    }
    SetInspectorRequest {
        /// Clip UUID from clips list. With neither ID, edit the project.
        item_id: Option<Uuid>,
        /// Track UUID from tracks list.
        track_id: Option<Uuid>,
        /// Writable property ID from inspector get.
        property_id: String,
        /// JSON value in the property's storage units, or @FILE.
        value: Value,
    }
    SplitClipRequest { address: ClipAddress, frame: u64 }
    DuplicateClipRequest {
        address: ClipAddress, start_frame: u64, destination: Option<TrackAddress>,
        #[serde(default)] collision: CollisionBehavior,
    }
    ReorderTrackRequest {
        address: TrackAddress,
        /// Zero-based destination within the same track kind and sequence scope.
        index: usize,
    }
    #[derive(Default)]
    TextReplaceRequest {
        addresses: Option<Vec<ClipAddress>>, track_id: Option<Uuid>, range: Option<FrameRange>,
        scope: Option<ScopeRef>,
        #[serde(default)] recursive: bool,
        #[serde(default)] all: bool,
        find: Option<String>, replace: Option<String>,
        /// Rust regex syntax in a sed-style s/pattern/replacement/gi expression.
        expression: Option<String>,
        #[serde(default)] global: bool,
        #[serde(default)] ignore_case: bool,
    }
    ProjectLoginRequest {
        /// Project server base URL.
        server: String,
        /// Account name. Supply the password through standard input or SHRIMPLY_PROJECT_SERVER_PASSWORD.
        username: String,
    }
    ListProjectsRequest {
        /// Project server base URL. Omit to search recent local projects and configured servers.
        server: Option<String>,
        /// Case-insensitive substring, matched using the launcher search.
        query: Option<String>,
    }
    ExportSnapshotRequest {
        /// A new .shrimp snapshot file. History stays in the database.
        destination: String,
    }
    ConnectProjectRequest {
        /// Fresh .shrimplydb destination when importing a .shrimp snapshot.
        destination: Option<String>,
        /// Local project path or a shared project target.
        project_path: Option<String>,
        /// Project server URL when joining a shared project.
        server: Option<String>,
        /// Shared project UUID when joining a project server.
        remote_project_id: Option<String>,
    }
    CreateProjectRequest {
        /// Destination for a local project.
        project_path: Option<String>,
        /// Optional project server URL. Projects created without this use local storage.
        server: Option<String>,
        /// Defaults to "Untitled Project".
        name: Option<String>,
        /// Defaults to 1920.
        width: Option<u32>,
        /// Defaults to 1080.
        height: Option<u32>,
        /// Defaults to 30/1 and must match a frame rate supported by Shrimply.
        fps: Option<ExactFraction>,
    }
    #[derive(Default)]
    PlayerBenchmarkRequest {
        /// Frames per pass from the start of the project. Defaults to 120 or the project length.
        frames: Option<u64>,
        /// Open a separate editor window and measure playback at its actual preview size.
        #[serde(default)] editor: bool,
        /// Repeats after initial playback. In worker-only mode, a positive count adds paced playback before throughput passes.
        #[serde(default)] replays: u32,
        /// Worker-only preview bounds [width, height] in pixels. Defaults to the full canvas.
        preview_extent: Option<[u32; 2]>,
    }
    #[derive(Default)]
    QueryClipsRequest {
        /// Return every match; conflicts with offset and limit. Otherwise returns up to 100.
        #[serde(default)] all: bool,
        /// Defaults to the root sequence scope.
        scope: Option<ScopeRef>,
        /// Include clips inside folded sequences; defaults to false.
        #[serde(default)] recursive: bool,
        kind: Option<ClipKind>,
        /// Filter the source type, for example tts, media, caption, or text.
        source_kind: Option<String>,
        track_id: Option<Uuid>, item_id: Option<Uuid>, enabled: Option<bool>,
        caption_text: Option<String>, source_filename: Option<String>,
        /// Independent, stateless half-open frame range selector.
        range: Option<FrameRange>,
        #[serde(default)] range_match: RangeMatch,
        offset: Option<usize>, limit: Option<usize>,
    }
    GetClipRequest { address: Option<ClipAddress>, item_id: Option<Uuid> }
    GetClipInfoRequest {
        address: Option<ClipAddress>, item_id: Option<Uuid>,
        /// Include embedded artwork metadata, without image bytes.
        #[serde(default)] include_artwork: bool,
    }
    GetEbiClipRequest { address: ClipAddress }
    SetEbiClipRequest {
        address: ClipAddress,
        /// Patch values by reflected config key. JSON null is a valid Option/Data value.
        #[serde(default)] parameters: BTreeMap<String, Value>,
        /// Remove these overrides to use their declared defaults.
        #[serde(default)] reset_keys: Vec<String>,
    }
    GetManimClipRequest { address: ClipAddress }
    SetManimClipRequest {
        address: ClipAddress,
        /// Select a discovered scene. Changing scenes clears all parameter overrides.
        scene: Option<String>,
        /// Set an override by reflected key, or use null to reset that key to its scene default.
        #[serde(default)] parameters: BTreeMap<String, Option<ManimParameterValue>>,
    }
    ReloadManimSourceRequest { address: ClipAddress }
    GetTrackRequest { address: TrackAddress, offset: Option<usize>, limit: Option<usize> }
    #[derive(Default)]
    QueryExpressionsRequest {
        address: Option<ClipAddress>, source_contains: Option<String>,
        offset: Option<usize>, limit: Option<usize>,
    }
    SeekPlayheadRequest {
        frame: u64,
        /// Editor UUID from player performance. Required when several local windows are attached.
        editor_id: Option<Uuid>,
    }
    ViewFrameRequest { frame: u64 }
    AnalyzeTransparentFillRequest { address: ClipAddress, modifier_id: String }
    #[derive(Default)]
    ImportEntry {
        /// Local file path or project:/ followed by a project file path.
        source: String,
        #[serde(default)] offset_frames: i64,
        /// Optional explicit compatible tracks. When omitted, an existing track with room is chosen.
        #[serde(default)] targets: Vec<TrackAddress>,
        #[serde(default)] properties: InitialClipProperties,
    }
    InsertFilesRequest {
        files: Vec<ImportEntry>, frame: Option<u64>, scope: Option<ScopeRef>,
        #[serde(default)] link: bool,
        copy_root: Option<String>,
        /// new_track reuses a compatible track with room before creating one.
        #[serde(default)] collision: CollisionBehavior,
    }
    AddMediaBinFilesRequest {
        /// Local files to copy into the project.
        sources: Vec<String>,
    }
    ReplaceClipSourceRequest {
        /// Existing video clip; all timeline placement and effect properties are retained.
        address: ClipAddress,
        /// Local file path or project:/ path with exactly one visual stream.
        source: String,
        /// Retain an external source path instead of copying it into project media.
        #[serde(default)] link: bool,
        /// Copy this directory with the source to retain sibling assets/imports. Conflicts with link.
        copy_root: Option<String>,
    }
    ListProjectFilesRequest {
        /// Optional directory path inside the project.
        prefix: Option<String>,
    }
    ProjectFileRequest {
        /// Case-sensitive project-relative path using `/` separators.
        path: String,
    }
    WriteProjectFileRequest {
        path: String, text: String,
        /// Digest returned by `project files read`. Omit to create a new file.
        if_digest: Option<String>,
    }
    MoveProjectFileRequest { path: String, destination: String, if_digest: String }
    RemoveProjectFileRequest { path: String, if_digest: String }
    InsertProjectEbiRequest {
        path: String, frame: Option<u64>, scope: Option<ScopeRef>, track: Option<TrackAddress>,
        #[serde(default)] collision: CollisionBehavior,
    }
    ReplaceProjectEbiRequest { address: ClipAddress, path: String }
    ListVersionsRequest {
        /// Return only revisions older than this cursor.
        before: Option<u64>, limit: Option<u32>,
        /// Collapse edits between successive tags.
        #[serde(default)] grouped: bool,
    }
    HistoryBranchRequest { branch: Uuid }
    RenameBranchRequest { branch: Uuid, name: String }
    ShowVersionRequest { revision: u64 }
    DiffVersionsRequest {
        from: u64, to: u64,
        /// Compare the contents of just this project text file when supplied.
        path: Option<String>,
    }
    NameVersionRequest { revision: u64, name: String, description: Option<String> }
    RestoreVersionRequest {
        revision: u64,
        /// Branch revision observed before deciding to restore.
        expected_head: u64,
        /// Shared projects only. Reuse this ID when retrying after an interrupted request.
        operation_id: Option<Uuid>,
    }
    CaptionCueInput {
        start_frame: u64, end_frame: u64, text: String,
        /// Optional caption whose styling and layout should be copied.
        copy_style_from: Option<ClipAddress>,
    }
    InsertCaptionsRequest {
        /// Existing root caption track. Omit to create a new caption track.
        track: Option<TrackAddress>,
        captions: Vec<CaptionCueInput>,
        /// CLDR locale identifier such as en_US, zh_CN, or ja_JP.
        language: Option<String>,
        /// Sets the resolved track state. New tracks default to enabled.
        enabled: Option<bool>,
        #[serde(default)] collision: CollisionBehavior,
    }
    InsertTtsRequest {
        /// Existing audio track. Omit to choose an audio track with room.
        track: Option<TrackAddress>,
        /// Defaults to the edit-script anchor or current playhead.
        frame: Option<u64>,
        /// Defaults to the editor's configured visual item duration.
        duration_frames: Option<u64>,
        /// Defaults to the edit-script scope or root sequence.
        scope: Option<ScopeRef>,
        #[serde(default)] collision: CollisionBehavior,
    }
    InsertTextRequest {
        text: String,
        /// Existing video track. Omit to choose one with room or create a new track.
        track: Option<TrackAddress>,
        /// Defaults to the edit-script anchor or current playhead.
        frame: Option<u64>,
        duration_frames: u64,
        /// Defaults to the edit-script scope or root sequence.
        scope: Option<ScopeRef>,
        #[serde(default)] collision: CollisionBehavior,
    }
    TranscribeAudioRequest {
        /// Transcribe every audio clip on this track. Provide exactly one of track or clips.
        track: Option<TrackAddress>,
        /// Transcribe these fully addressed audio clips. Provide exactly one of track or clips.
        #[serde(default)] clips: Vec<ClipAddress>,
        /// Defaults to the editor's last selected model, then the server's first STT model.
        model: Option<String>,
        /// Optional CLDR locale identifier for the new caption track.
        language: Option<String>,
    }
    GenerateTtsRequest {
        text: String,
        /// Defaults to the editor's last selected model, then the server's first model.
        model: Option<String>,
        #[serde(default)] inputs: BTreeMap<String, TtsInputValue>,
        /// Existing audio track. Omit to choose an audio track with room.
        track: Option<TrackAddress>,
        /// Defaults to the current playhead.
        frame: Option<u64>,
        /// Defaults to the root sequence scope.
        scope: Option<ScopeRef>,
        #[serde(default)] collision: CollisionBehavior,
    }
    MoveClipRequest {
        address: ClipAddress,
        /// Absolute projected frame. Provide exactly one of this and offset_frames.
        start_frame: Option<u64>,
        /// Signed offset from the edit-script anchor frame.
        offset_frames: Option<i64>,
        destination: Option<TrackAddress>,
        #[serde(default)] collision: CollisionBehavior,
    }
    TrimClipRequest {
        address: ClipAddress,
        start_frame: Option<u64>, end_frame: Option<u64>,
        /// Signed replacement start relative to the edit-script anchor.
        start_offset_frames: Option<i64>,
        /// Signed replacement end relative to the edit-script anchor.
        end_offset_frames: Option<i64>,
        #[serde(default)] collision: CollisionBehavior,
    }
    DeleteClipsRequest { addresses: Vec<ClipAddress> }
    SetClipPropertiesRequest {
        address: ClipAddress, text: Option<String>, enabled: Option<bool>,
        gain_db: Option<f32>, playback_speed: Option<ExactFraction>,
        repeat_strategy: Option<RepeatStrategy>,
    }
    SetVideoTransformRequest {
        address: ClipAddress,
        /// Applied first; explicitly supplied fields then override the fitted transform.
        fit_mode: Option<VideoFitMode>,
        position: Option<Vec2Value>, scale: Option<Vec2Value>, rotation_degrees: Option<f32>,
        anchor: Option<Vec2Value>, shear: Option<Vec2Value>,
        /// Adds or updates the clip's raster Crop modifier.
        crop: Option<CropEdges>,
    }
    UpsertKeyframesRequest {
        address: ClipAddress,
        /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
        property_path: String, keyframes: Vec<KeyframeInput>,
    }
    DeleteKeyframesRequest {
        address: ClipAddress,
        /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
        property_path: String,
        /// Projected timeline frames to delete.
        frames: Vec<u64>,
    }
    UpsertPropertyExpressionRequest {
        address: ClipAddress,
        /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
        property_path: String, source: Option<String>,
        /// Defaults to true for a newly created expression.
        enabled: Option<bool>,
    }
    DeletePropertyExpressionRequest {
        address: ClipAddress,
        /// JSON Pointer to a scalar or vec2 TimelineValue in get_clip metadata.
        property_path: String,
    }
    SetClipTransitionsRequest { address: ClipAddress, updates: Vec<ClipTransitionUpdate> }
    AddClipModifierRequest {
        address: ClipAddress,
        /// Visual modifier display name or slug (for example "Gaussian Blur" or "gaussian_blur").
        modifier: String,
        /// Inochi2D puppet file, either a local path or project:/ asset.
        model: Option<String>,
        /// Optional zero-based insertion index; appends to the end when omitted.
        index: Option<usize>,
    }
    RemoveClipModifierRequest { address: ClipAddress, modifier_id: Uuid }
    SetTrackEnabledRequest { address: TrackAddress, enabled: bool }
    SetCaptionTrackLanguageRequest {
        address: TrackAddress,
        /// CLDR locale identifier such as en_US, en_GB, or ja_JP. Null clears it.
        language: Option<String>,
    }
    DeleteTrackRequest { address: TrackAddress }
    CreateTrackRequest { kind: ClipKind, scope: Option<ScopeRef>, enabled: Option<bool> }
    RunEditScriptRequest { frame: Option<u64>, scope: Option<ScopeRef>, operations: Vec<EditOperation> }
    RenderProjectRequest {
        /// Destination file. Existing files require overwrite=true.
        output: String,
        /// h264 or h265 (prefer hardware), h264-cpu, h265-cpu, vp9, gif, or a platform encoder ID.
        codec: Option<String>,
        /// mp4, mkv, webm, or gif; defaults to the output extension.
        container: Option<String>,
        /// Positive exact rate; defaults to the project frame rate. Named flags also accept decimals or ratios such as 30000/1001.
        fps: Option<ExactFraction>,
        /// Video bitrate in Kbps; defaults to 10000.
        video_bitrate: Option<u32>,
        /// shrimply-aac, aac, or opus; macOS also supports audiotoolbox-aac.
        audio_encoder: Option<String>,
        /// Include the mixed soundtrack when supported by the container. Defaults to true.
        include_audio: Option<bool>,
        /// Include enabled subtitle tracks. Defaults to false.
        include_subtitles: Option<bool>,
        /// Audio bitrate in Kbps; defaults to 192.
        audio_bitrate: Option<u32>,
        /// Audio sample rate in Hz; defaults to 48000.
        audio_sample_rate: Option<u32>,
        /// Replace an existing destination file.
        #[serde(default)] overwrite: bool,
    }
}

impl SetClipPropertiesRequest {
    pub(crate) fn for_address(address: ClipAddress) -> Self {
        Self {
            address,
            text: None,
            enabled: None,
            gain_db: None,
            playback_speed: None,
            repeat_strategy: None,
        }
    }

    pub(crate) fn has_any(&self) -> bool {
        self.text.is_some()
            || self.enabled.is_some()
            || self.gain_db.is_some()
            || self.playback_speed.is_some()
            || self.repeat_strategy.is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "command", content = "payload")]
pub enum BridgeCommand {
    Snapshot,
    ProjectName,
    Execute(ApiCall),
    ApplyChanges(ApplyChanges),
    SessionUpdates(Box<SessionUpdates>),
}

api_enums! {
    #[derive(Copy, Default, Eq, PartialEq)]
    RangeMatch {
        #[default]
        Overlaps,
        Contained,
        StartsIn,
    }
    #[serde(tag = "kind", content = "value")]
    ManimParameterValue {
        Integer(i64),
        Float(f64),
        Fraction(ExactFraction),
        Color(ManimColor),
        Option(String),
        Boolean(bool),
        String(String),
    }
    #[serde(tag = "kind")]
    TtsInputValue {
        Text { value: String },
        Select { value: String },
        /// Local file path or project:/ path, e.g. project:/media/voice.opus.
        Audio { path: String },
        Toggle { value: bool },
        Number { value: ExactFraction },
        Table { rows: Vec<BTreeMap<String, String>> },
    }
    #[derive(Copy)]
    VideoFitMode { Natural, Contain, Cover, Stretch }
    #[derive(Copy)]
    CropMode { Percentage, Pixels }
    #[derive(Copy)]
    #[serde(tag = "kind", content = "value")]
    KeyframeValue { Scalar(f32), Vec2(Vec2Value) }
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
    AddClipModifier(AddClipModifierRequest),
    RemoveClipModifier(RemoveClipModifierRequest),
    SetTrackEnabled(SetTrackEnabledRequest),
    SetCaptionTrackLanguage(SetCaptionTrackLanguageRequest),
    DeleteTrack(DeleteTrackRequest),
}

impl BuildVersion {
    const RELEASE_CHANNEL: Option<&'static str> = option_env!("SHRIMPLY_RELEASE_CHANNEL");
    const RELEASE_LABEL: Option<&'static str> = option_env!("SHRIMPLY_RELEASE_VERSION");

    pub fn release_channel() -> Option<&'static str> {
        Self::RELEASE_CHANNEL
    }

    pub fn application_version() -> &'static str {
        Self::RELEASE_LABEL.unwrap_or(env!("CARGO_PKG_VERSION"))
    }

    pub fn display_current() -> String {
        Self::RELEASE_LABEL.map_or_else(|| Self::current().to_string(), str::to_owned)
    }

    pub fn current() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            git_hash: option_env!("SHRIMPLY_BUILD_GIT_HASH").map(str::to_owned),
            protocol: EDITING_PROTOCOL,
            source_time: option_env!("SHRIMPLY_BUILD_SOURCE_TIME").and_then(|t| t.parse().ok()),
        }
    }

    pub fn matches(&self, peer: &Self) -> bool {
        self.protocol == peer.protocol
            && self.version == peer.version
            && self
                .git_hash
                .as_ref()
                .zip(peer.git_hash.as_ref())
                .is_none_or(|(a, b)| a == b)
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
