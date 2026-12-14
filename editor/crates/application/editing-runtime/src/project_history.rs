use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use shrimply_editing_api::protocol::{
    ApiCall, DiffVersionsRequest, ListVersionsRequest, NameVersionRequest, RestoreVersionRequest,
    ShowVersionRequest,
};
use shrimply_project_document::project::{ProjectChanges, validate_text_path};
use shrimply_project_service::{ProjectClient, SharedWorkspace};
use shrimply_resource_pipeline::CancelToken;
use uuid::Uuid;

use crate::{decode, text, to_json};

pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        "list_project_versions"
            | "show_project_version"
            | "diff_project_versions"
            | "name_project_version"
            | "restore_project_version"
    )
}

pub(super) async fn execute(
    path: PathBuf,
    call: ApiCall,
    canceled: CancelToken,
) -> Result<Value, String> {
    crate::run_blocking("project history", move || run(&path, call, &canceled)).await
}

fn run(path: &Path, call: ApiCall, canceled: &CancelToken) -> Result<Value, String> {
    let workspace =
        SharedWorkspace::open(path)?.ok_or("Version history requires a shared project")?;
    let link = workspace.link();
    let client = ProjectClient::new(&link.server)?;
    let id = link.project_id;
    if canceled.is_cancelled() {
        return Err("Version history request was canceled".into());
    }
    match call.name.as_str() {
        "list_project_versions" => {
            let req = decode!(ListVersionsRequest, call.arguments);
            to_json(
                &client
                    .revisions(id, req.before, req.limit.unwrap_or(50))
                    .map_err(text)?,
            )
        }
        "show_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            let version = client.revision(id, req.revision).map_err(text)?;
            Ok(json!({"revision": version.revision, "project": version.project.as_ref()}))
        }
        "diff_project_versions" => {
            let req = decode!(DiffVersionsRequest, call.arguments);
            let before = client.revision(id, req.from).map_err(text)?.project;
            let after = client.revision(id, req.to).map_err(text)?.project;
            if let Some(path) = req.path {
                validate_text_path(&path)?;
                let (old, new) = (before.text_files.get(&path), after.text_files.get(&path));
                Ok(
                    json!({"from": req.from, "to": req.to, "path": path, "changed": old != new, "before": old, "after": new}),
                )
            } else {
                let changes = ProjectChanges::between(&before, &after).map_err(text)?;
                Ok(
                    json!({"from": req.from, "to": req.to, "changed": !changes.is_empty(), "diff": changes}),
                )
            }
        }
        "name_project_version" => {
            let req = decode!(NameVersionRequest, call.arguments);
            if call.dry_run {
                let name = shrimply_project_service::version_name(&req.name)?;
                client.revision(id, req.revision).map_err(text)?;
                return Ok(json!({"dry_run": true, "revision": req.revision, "name": name}));
            }
            to_json(
                &client
                    .name_revision(id, req.revision, req.name)
                    .map_err(text)?,
            )
        }
        "restore_project_version" => {
            let req = decode!(RestoreVersionRequest, call.arguments);
            let operation = req.operation_id.unwrap_or_else(Uuid::new_v4);
            let revision = workspace.restore_revision(
                &client,
                req.revision,
                req.expected_head,
                operation,
                call.dry_run,
            )?;
            Ok(json!({
                "dry_run": call.dry_run,
                "revision": revision,
                "restored_from": req.revision,
                "operation_id": operation,
            }))
        }
        _ => unreachable!("project history command"),
    }
}
