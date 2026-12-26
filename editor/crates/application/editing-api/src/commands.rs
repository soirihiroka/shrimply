use crate::protocol::*;
use schemars::{JsonSchema, Schema};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

pub struct Command {
    pub name: &'static str,
    pub path: &'static str,
    pub summary: &'static str,
    pub read_only: bool,
    pub schema: fn() -> Schema,
    pub validate: fn(Value) -> Result<Value, String>,
}

fn validate<T: DeserializeOwned + Serialize>(arguments: Value) -> Result<Value, String> {
    serde_json::from_value::<T>(arguments)
        .and_then(serde_json::to_value)
        .map_err(crate::text)
}

fn schema<T: JsonSchema>() -> Schema {
    schemars::schema_for!(T)
}

macro_rules! commands {
    ($(($name:literal, $path:literal, $req:ty, $read:literal, $summary:literal)),* $(,)?) => {
        pub static COMMANDS: &[Command] = &[
            $(
                Command {
                    name: $name,
                    path: $path,
                    summary: $summary,
                    read_only: $read,
                    schema: schema::<$req>,
                    validate: validate::<$req>,
                },
            )*
        ];
    };
}

commands! {
    ("get_inspector", "inspector get", GetInspectorRequest, true, "Discover and read stored inspector properties by project, clip UUID, track UUID, and property ID, including TTS pronunciation glossary and modifier settings"),
    ("set_inspector", "inspector set", SetInspectorRequest, false, "Edit a stored inspector property by ID with a JSON value, including TTS pronunciation glossary on an existing clip"),
    ("list_project_files", "project files list", ListProjectFilesRequest, true, "List project-owned text files and their digests"),
    ("read_project_file", "project files read", ProjectFileRequest, true, "Read a project text file and its digest"),
    ("write_project_file", "project files write", WriteProjectFileRequest, false, "Create or edit project text such as Ebi sources, configuration and text data"),
    ("add_media_bin_files", "project media-bin add", AddMediaBinFilesRequest, false, "Copy images and other local files into the project's Media Bin and return their project-relative paths without inserting timeline clips"),
    ("move_project_file", "project files move", MoveProjectFileRequest, false, "Move a project text file to an unused path"),
    ("remove_project_file", "project files remove", RemoveProjectFileRequest, false, "Remove a project text file by digest"),
    ("check_project_ebi", "ebi check-file", ProjectFileRequest, true, "Check a project-owned Ebi file and its dependencies"),
    ("insert_project_ebi", "ebi insert", InsertProjectEbiRequest, false, "Insert a project-owned Ebi file as a timeline clip"),
    ("replace_project_ebi", "ebi replace-source", ReplaceProjectEbiRequest, false, "Set an existing clip's source to a project-owned Ebi file"),
    ("list_project_versions", "project history list", ListVersionsRequest, true, "List published versions of a project"),
    ("show_project_version", "project history show", ShowVersionRequest, true, "Read the complete project at a revision"),
    ("diff_project_versions", "project history diff", DiffVersionsRequest, true, "Compare two versions of a project"),
    ("list_project_branches", "project history branches", EmptyRequest, true, "List project branches, their fork points and explicit project targets"),
    ("checkout_project_version", "project history checkout", ShowVersionRequest, true, "Return an editable project target pinned to this revision, branching on its first edit"),
    ("rename_project_branch", "project history rename-branch", RenameBranchRequest, false, "Rename a branch"),
    ("default_project_branch", "project history make-default", HistoryBranchRequest, false, "Set the default branch for future project opens"),
    ("untag_project_version", "project history remove-checkpoint", ShowVersionRequest, false, "Remove a checkpoint and recombine its history group"),
    ("tag_project_version", "project history checkpoint", NameVersionRequest, false, "Create or edit a checkpoint at any revision with a title and optional description"),
    ("name_project_version", "project history name", NameVersionRequest, false, "Name a published version of a project"),
    ("restore_project_version", "project history restore", RestoreVersionRequest, false, "Restore a project revision as a new version"),
    ("project_serve", "project serve", EmptyRequest, false, "Own a project in a foreground headless session until project close"),
    ("render_project", "render", RenderProjectRequest, false, "Render a local or shared project to video or GIF without opening an editor"),
    ("create_project", "project create", CreateProjectRequest, false, "Create a native .shrimplydb project without overwriting an existing file"),
    ("project_login", "project login", ProjectLoginRequest, false, "Sign in to a project server with a username and password"),
    ("list_projects", "project list", ListProjectsRequest, true, "List and find recent local and shared remote projects by name using the launcher catalog"),
    ("list_sessions", "project sessions list", EmptyRequest, true, "List active editing sessions on this machine, including sessions for shared remote projects"),
    ("connect_project", "project open", ConnectProjectRequest, false, "Open a database or shared project, or import a .shrimp snapshot into a fresh local database"),
    ("get_editor_state", "editor get", EmptyRequest, true, "Return project, playhead, selection, active scope, and track state from the editing service"),
    ("get_version", "version", EmptyRequest, true, "Return this CLI's version and full Git commit hash; optionally query --project's active owner. editor_error reports connection errors"),
    ("list_scopes", "scopes list", EmptyRequest, true, "List root and concrete folded-sequence presentation scopes with tracks"),
    ("query_clips", "clips list", QueryClipsRequest, true, "List clip summaries from the editing service. Filter TTS with --source-kind tts; use clips get for scripts. Frame range is independent from editor selection"),
    ("get_clip", "clips get", GetClipRequest, true, "Get full clip metadata from the editing service, including stored TTS text at metadata.source.inputs.text.value and source time_offset. Scripts describe the full source, including trimmed-out speech"),
    ("get_clip_info", "clips inspect", GetClipInfoRequest, true, "Inspect clip filesystem, container, streams, tags, and image EXIF metadata. --include-artwork adds embedded artwork metadata; image bytes are not included in JSON"),
    ("get_ebi_clip", "ebi get", GetEbiClipRequest, true, "Inspect typed reflected Ebi inputs, config keys, display labels, defaults, values and preparation errors"),
    ("set_ebi_clip", "ebi set", SetEbiClipRequest, false, "Set typed Ebi input overrides or explicitly reset_keys as one validated undoable edit; JSON null remains a value"),
    ("get_manim_clip", "manim get", GetManimClipRequest, true, "Inspect a Manim clip's discovered scenes, reflected parameter controls and values, and current render error"),
    ("get_track", "tracks get", GetTrackRequest, true, "Return one fully addressed track and up to 500 of its clips in projected timeline order"),
    ("query_expressions", "expressions list", QueryExpressionsRequest, true, "Query expression IDs, property paths, enabled state, and source across clip metadata from the editing service"),
    ("seek_playhead", "player seek", SeekPlayheadRequest, false, "Seek the attached editor or headless playhead to a project frame. Use --editor-id from player performance when multiple editors are attached"),
    ("view_frame", "frames render", ViewFrameRequest, false, "Render a project frame with Shrimply's native compositor and return it as a PNG without changing the playhead"),
    ("analyze_transparent_fill", "transparent-fill analyze", AnalyzeTransparentFillRequest, false, "Analyze a Transparent Fill modifier and wait until all frame masks are cached"),
    ("create_track", "tracks create", CreateTrackRequest, false, "Create one caption, video, or audio track as an explicit undoable edit"),
    ("insert_files", "clips insert-files", InsertFilesRequest, false, "Import one or more native files atomically. Omitted targets choose an existing compatible track with room and never create one unless collision=new_track is explicit. Copying into project media is the preferred default; link=true retains external paths"),
    ("replace_clip_source", "clips replace-source", ReplaceClipSourceRequest, false, "Replace a video clip's source file in place, preserving identity, timeline range, offsets, grouping, transforms, modifiers and transitions. Resets source-specific settings; does not add audio. Copying into project media is the default; link=true retains external paths"),
    ("insert_captions", "clips insert-captions", InsertCaptionsRequest, false, "Bulk-insert captions into an existing root caption track or create a new one, with exact frame ranges, optional language, collision handling, and source style copying"),
    ("insert_tts", "clips insert-tts", InsertTtsRequest, false, "Insert an empty text-to-speech item on an explicit or automatically selected audio track for later inspector configuration"),
    ("insert_text", "clips insert-text", InsertTextRequest, false, "Insert a native editable text video clip at an exact projected frame and duration, choosing a video track with room or creating one when omitted"),
    ("list_tts_models", "tts models list", EmptyRequest, true, "List text-to-speech models and their dynamic input definitions from the editor's current compute server"),
    ("list_stt_models", "stt models list", EmptyRequest, true, "List speech-to-text models advertised by the editor's current compute server"),
    ("transcribe_audio", "stt transcribe", TranscribeAudioRequest, false, "Transcribe one audio track or one or more fully addressed audio clips with the current compute server and insert timed captions on a new track"),
    ("generate_tts", "tts generate", GenerateTtsRequest, false, "Generate speech with the editor's current compute server and insert it on an explicit or automatically selected audio track"),
    ("move_clip", "clips move", MoveClipRequest, false, "Move a fully addressed clip to a projected frame and optional compatible track/scope"),
    ("trim_clip", "clips trim", TrimClipRequest, false, "Trim a fully addressed clip using projected frame bounds while preserving source offset"),
    ("delete_clips", "clips delete", DeleteClipsRequest, false, "Delete fully addressed clips as one undoable history action"),
    ("set_clip_properties", "clips set", SetClipPropertiesRequest, false, "Set typed clip properties: caption text, audio enabled/gain, or video/audio playback speed/repeat strategy"),
    ("set_video_transform", "clips transform", SetVideoTransformRequest, false, "Set constant position, scale, rotation, anchor, shear, fit mode, and/or raster crop on a video clip. Supplied transform fields replace any keyframes on those fields"),
    ("upsert_keyframes", "keyframes upsert", UpsertKeyframesRequest, false, "Bulk-create or replace scalar or vec2 keyframes by JSON property path and projected timeline frame"),
    ("delete_keyframes", "keyframes delete", DeleteKeyframesRequest, false, "Delete scalar or vec2 keyframes by JSON property path and projected timeline frame; deleting the last keyframe preserves the property's first keyed value as a constant"),
    ("upsert_property_expression", "property-expressions upsert", UpsertPropertyExpressionRequest, false, "Create, update, or toggle an expression by its clip property path"),
    ("delete_property_expression", "property-expressions delete", DeletePropertyExpressionRequest, false, "Remove the expression from a scalar or vec2 TimelineValue addressed by its get_clip JSON property path"),
    ("set_clip_transitions", "clips set-transitions", SetClipTransitionsRequest, false, "Add, edit, or remove per-clip intro/outro transitions. Each update names one side; a null transition removes it"),
    ("add_clip_modifier", "clips add-modifier", AddClipModifierRequest, false, "Add a visual modifier from the catalog to a video clip by display name or slug, returning its modifier_id"),
    ("remove_clip_modifier", "clips remove-modifier", RemoveClipModifierRequest, false, "Remove a visual modifier from a video clip by modifier_id"),
    ("set_manim_clip", "manim set", SetManimClipRequest, false, "Set a Manim clip's discovered scene and/or typed reflected parameter overrides as one validated undoable edit; null resets a parameter to its scene default"),
    ("reload_manim_source", "manim reload", ReloadManimSourceRequest, false, "Invalidate a Manim clip's cached Python scene state and rebuild it from the current source file"),
    ("set_track_enabled", "tracks set-enabled", SetTrackEnabledRequest, false, "Enable or disable a fully addressed caption, visual, or audio track"),
    ("set_caption_track_language", "tracks set-language", SetCaptionTrackLanguageRequest, false, "Set or clear a caption track's CLDR locale identifier, such as en_US, en_GB, or ja_JP"),
    ("delete_track", "tracks delete", DeleteTrackRequest, false, "Delete a fully addressed caption, visual, or audio track and all of its clips"),
    ("run_edit_script", "edit apply", RunEditScriptRequest, false, "Run an ordered typed edit program atomically as one editing edit script history action"),
    ("project_get", "project get", EmptyRequest, true, "Get project name, canvas, frame rate, duration, and content revision"),
    ("set_project_settings", "project set", ProjectSettingsRequest, false, "Update project name, canvas size, or an empty timeline frame rate"),
    ("export_snapshot", "project export", ExportSnapshotRequest, false, "Export the active revision to a compatible .shrimp snapshot without history"),
    ("project_save", "project save", EmptyRequest, false, "Persist the current project"),
    ("project_close", "project close", EmptyRequest, false, "Save and stop a managed headless owner, waiting until it releases the project. Already closed succeeds; GUI owners must be closed through their window"),
    ("history_undo", "history undo", EmptyRequest, false, "Undo one project edit and save"),
    ("history_redo", "history redo", EmptyRequest, false, "Redo one project edit and save"),
    ("split_clip", "clips split", SplitClipRequest, false, "Split a clip at an exact timeline frame"),
    ("duplicate_clip", "clips duplicate", DuplicateClipRequest, false, "Duplicate a clip with fresh IDs at a timeline frame"),
    ("reorder_track", "tracks reorder", ReorderTrackRequest, false, "Move a track to a zero-based index within its kind and scope"),
    ("replace_text", "text replace", TextReplaceRequest, false, "Find and replace caption, comment, and animated text strings; supports sed substitution and regex captures"),
    ("tracks_list", "tracks list", EmptyRequest, true, "List all tracks, including empty tracks, in root and nested scopes"),
    ("player_get", "player get", EmptyRequest, true, "Read playhead position, duration, and playback state"),
    ("player_performance", "player performance", EmptyRequest, true, "Read rolling timing statistics from editors attached to an active project"),
    ("player_benchmark", "player benchmark", PlayerBenchmarkRequest, true, "Benchmark the preview worker alone or use --editor to measure playback in a new editor window"),
}

impl Command {
    pub fn legacy_path(&self) -> Option<&'static str> {
        match self.name {
            "tag_project_version" => Some("project history tag"),
            "untag_project_version" => Some("project history untag"),
            _ => None,
        }
    }
}

pub fn get(name: &str) -> Result<&'static Command, String> {
    COMMANDS
        .iter()
        .find(|c| c.name == name || c.path == name || c.legacy_path() == Some(name))
        .ok_or_else(|| {
            format!("unknown command {name:?}; use shrimply cli search to find an operation")
        })
}
