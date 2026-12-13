use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shrimply_project_document::project::Project;

use crate::{edit, protocol::*, query, text, to_json};

struct Sha256Writer(Sha256);

impl std::io::Write for Sha256Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub fn revision(project: &Project) -> Result<String, String> {
    let mut value = to_json(project)?;
    if let Some(map) = value.as_object_mut() {
        map.insert("cursor_position".into(), Value::Null);
        map.insert("timeline_zoom".into(), Value::Null);
        map.insert("expanded_sequence_paths".into(), Value::Array(Vec::new()));
    }
    let mut writer = Sha256Writer(Sha256::new());
    serde_json::to_writer(&mut writer, &value).map_err(text)?;
    Ok(writer
        .0
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub fn saved_snapshot(project: Project, project_path: String) -> LiveSnapshot {
    LiveSnapshot {
        project_path,
        player: PlayerSnapshot {
            position: project.cursor_position.unwrap_or_default(),
            duration: project.duration(),
            playing: false,
            revision: 0,
        },
        project,
        active_scope: ActiveScopeSnapshot {
            instance_path: Vec::new(),
            video_paths: vec![ScopeRef::default()],
            audio_paths: vec![ScopeRef::default()],
        },
        focused_item: None,
        selected_items: Vec::new(),
        focused_track: None,
        selected_tracks: Vec::new(),
        asset_revisions: BTreeMap::new(),
    }
}

pub fn query_call(name: &str, arguments: Value, snapshot: &LiveSnapshot) -> Result<Value, String> {
    macro_rules! decode {
        ($ty:ty) => {
            serde_json::from_value::<$ty>(arguments).map_err(text)?
        };
    }
    match name {
        "get_editor_state" | "project_get" => to_json(query::editor_state(snapshot)?),
        "get_inspector" => crate::inspector::get(&snapshot.project, &decode!(GetInspectorRequest)),
        "list_project_files" => crate::text_files::list(
            &snapshot.project,
            decode!(ListProjectFilesRequest).prefix.as_deref(),
        ),
        "read_project_file" => {
            crate::text_files::read(&snapshot.project, &decode!(ProjectFileRequest).path)
        }
        "list_scopes" => to_json(query::list_scopes(snapshot)?),
        "tracks_list" => Ok(json!({
            "tracks": query::list_scopes(snapshot)?.scopes.into_iter().flat_map(|s| s.tracks).collect::<Vec<_>>()
        })),
        "player_get" => {
            let s = query::editor_state(snapshot)?;
            Ok(
                json!({"playhead": s.playhead, "duration": s.duration, "playing": s.playing, "revision": s.revision}),
            )
        }
        "query_clips" => {
            let mut req = decode!(QueryClipsRequest);
            req.scope.get_or_insert_with(ScopeRef::default);
            to_json(query::query_clips(snapshot, &req)?)
        }
        "get_clip" => {
            let req = decode!(GetClipRequest);
            to_json(query::get_clip(
                snapshot,
                req.address.as_ref(),
                req.item_id,
            )?)
        }
        "get_clip_info" => {
            let req = decode!(GetClipInfoRequest);
            let mut info = query::get_clip_info(snapshot, req.address.as_ref(), req.item_id)?;
            if !req.include_artwork
                && let Some(source) = &mut info.source
            {
                source.artwork.clear();
            }
            to_json(info)
        }
        "get_track" => to_json(query::get_track(snapshot, &decode!(GetTrackRequest))?),
        "query_expressions" => to_json(query::query_expressions(
            snapshot,
            &decode!(QueryExpressionsRequest),
        )?),
        _ => Err(format!("{name} requires an editing runtime")),
    }
}

pub fn is_snapshot_query(name: &str) -> bool {
    matches!(
        name,
        "get_editor_state"
            | "project_get"
            | "get_inspector"
            | "list_scopes"
            | "tracks_list"
            | "player_get"
            | "query_clips"
            | "get_clip"
            | "get_clip_info"
            | "get_track"
            | "query_expressions"
            | "list_project_files"
            | "read_project_file"
    )
}

pub fn edit_request(name: &str, arguments: Value) -> Result<Option<EditRequest>, String> {
    if name == "run_edit_script" {
        let req: RunEditScriptRequest = serde_json::from_value(arguments).map_err(text)?;
        return Ok(Some(EditRequest {
            history_label: "CLI edit batch".into(),
            frame: req.frame,
            scope: Some(req.scope.unwrap_or_default()),
            operations: req.operations,
        }));
    }
    if name.parse::<EditOperationDiscriminants>().is_err() {
        return Ok(None);
    }
    let operation =
        serde_json::from_value(json!({ "type": name, "args": arguments })).map_err(text)?;
    Ok(Some(EditRequest {
        history_label: format!("CLI {}", name.replace('_', " ")),
        frame: None,
        scope: Some(ScopeRef::default()),
        operations: vec![operation],
    }))
}

pub fn dry_run(call: &ApiCall, snapshot: &LiveSnapshot) -> Result<Value, String> {
    let base_revision = revision(&snapshot.project)?;
    if call
        .if_revision
        .as_ref()
        .is_some_and(|e| e != &base_revision)
    {
        return Err("revision conflict: project changed; inspect it and retry".into());
    }
    if is_snapshot_query(&call.name) {
        return query_call(&call.name, call.arguments.clone(), snapshot);
    }
    if matches!(call.name.as_str(), "history_undo" | "history_redo") {
        let mut changes = Vec::new();
        if let Some(mut candidate) =
            shrimply_project_document::project::history_destination(call.name == "history_redo")
        {
            candidate.copy_view_state_from(&snapshot.project);
            diff(
                "",
                &to_json(&snapshot.project)?,
                &to_json(candidate)?,
                &mut changes,
            );
        }
        return Ok(
            json!({"dry_run": true, "base_revision": base_revision, "validation": "complete", "changed": !changes.is_empty(), "changes": changes}),
        );
    }
    let Some(request) = edit_request(&call.name, call.arguments.clone())? else {
        return Ok(
            json!({"dry_run": true, "validation": "request_only", "planned": {"operation": call.name, "arguments": call.arguments}, "deferred": ["Execution, service calls, source code execution, cache generation, and output creation were not performed"]}),
        );
    };
    if request.operations.is_empty() {
        return Err("edit request requires at least one operation".into());
    }
    let mut project = snapshot.project.clone();
    let scope = edit::resolve_scope(&project, &request.scope.clone().unwrap_or_default())?.logical;
    let anchor = request
        .frame
        .unwrap_or(snapshot.player.position.as_frame(project.fps));
    let mut deferred = Vec::new();
    let mut details = Vec::new();
    for (index, operation) in request.operations.iter().enumerate() {
        if !deferred.is_empty() {
            deferred.push(json!({"index": index, "operation": operation, "reason": "depends on deferred operations"}));
            continue;
        }
        let mut is_deferred = true;
        match operation {
            EditOperation::InsertFiles(req) => {
                if let Some(s) = &req.scope {
                    edit::resolve_scope(&project, s)?;
                }
                if req.files.is_empty() {
                    return Err("insert_files requires at least one source file".into());
                }
                for file in &req.files {
                    if !std::path::Path::new(&file.source).is_file() {
                        return Err(format!("source file does not exist: {}", file.source));
                    }
                    for track in &file.targets {
                        if project.track(track).is_none() {
                            return Err("import target track was not found".into());
                        }
                    }
                }
            }
            EditOperation::AddMediaBinFiles(req) => edit::validate_media_bin_sources(&req.sources)?,
            EditOperation::ReplaceClipSource(req) => {
                edit::source_replacement_target(&project, req)?;
            }
            EditOperation::InsertTts(req) => {
                if let Some(s) = &req.scope {
                    edit::resolve_scope(&project, s)?;
                }
            }
            EditOperation::InsertProjectEbi(req) => {
                if let Some(s) = &req.scope {
                    edit::resolve_scope(&project, s)?;
                }
                if req
                    .track
                    .as_ref()
                    .is_some_and(|t| t.kind() != ClipKind::Video || project.track(t).is_none())
                {
                    return Err("Ebi insertion requires an existing video target track".into());
                }
                validate_project_ebi_path(&project, &req.path)?;
            }
            EditOperation::ReplaceProjectEbi(req) => {
                if project.video_item(&req.address).is_none() {
                    return Err("Ebi replacement target video clip was not found".into());
                }
                validate_project_ebi_path(&project, &req.path)?;
            }
            _ => is_deferred = false,
        }
        if is_deferred {
            deferred.push(json!({"index": index, "operation": operation, "reason": "media inspection, conversion, or generation requires execution"}));
            continue;
        }
        if let Some(detail) =
            edit::apply_non_import(&mut project, operation, anchor, &scope)?.details
        {
            details.push(detail);
        }
    }
    if deferred.is_empty() {
        project.validate()?;
    }
    let mut changes = Vec::new();
    diff(
        "",
        &to_json(&snapshot.project)?,
        &to_json(&project)?,
        &mut changes,
    );
    Ok(json!({
        "dry_run": true,
        "base_revision": base_revision,
        "validation": if deferred.is_empty() { "complete" } else { "partial" },
        "changes": changes,
        "details": details,
        "deferred": deferred,
        "generated_ids": "IDs for newly created items are provisional",
    }))
}

fn validate_project_ebi_path(project: &Project, path: &str) -> Result<(), String> {
    shrimply_project_document::project::validate_text_path(path)?;
    if project.text_files.get(path).is_none() {
        return Err(format!("project text file {path:?} does not exist"));
    }
    Ok(())
}

pub(crate) fn escape_json_pointer(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn diff(path: &str, before: &Value, after: &Value, changes: &mut Vec<Value>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(b), Value::Object(a)) => {
            let keys: std::collections::BTreeSet<_> = b.keys().chain(a.keys()).collect();
            for key in keys {
                diff(
                    &format!("{path}/{}", escape_json_pointer(key)),
                    b.get(key).unwrap_or(&Value::Null),
                    a.get(key).unwrap_or(&Value::Null),
                    changes,
                );
            }
        }
        (Value::Array(b), Value::Array(a)) => {
            for i in 0..b.len().max(a.len()) {
                diff(
                    &format!("{path}/{i}"),
                    b.get(i).unwrap_or(&Value::Null),
                    a.get(i).unwrap_or(&Value::Null),
                    changes,
                );
            }
        }
        _ => changes.push(json!({"path": path, "before": before, "after": after})),
    }
}

/// Attach provenance without replacing a revision captured by a read operation.
pub fn with_state(mut value: Value, project: &Project, mode: &str) -> Result<Value, String> {
    if let Some(object) = value.as_object_mut() {
        if !object.contains_key("content_revision") {
            object.insert("content_revision".into(), json!(revision(project)?));
        }
        object.insert("execution_mode".into(), json!(mode));
    }
    Ok(value)
}
