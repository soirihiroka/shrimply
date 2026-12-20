use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use shrimply_editing_api::protocol::{
    ApiCall, DiffVersionsRequest, HistoryBranchRequest, ListVersionsRequest, NameVersionRequest,
    RenameBranchRequest, RestoreVersionRequest, ShowVersionRequest,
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
            | "list_project_branches"
            | "checkout_project_version"
            | "rename_project_branch"
            | "default_project_branch"
            | "untag_project_version"
            | "tag_project_version"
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
    let id = link.target.project_id;
    if canceled.is_cancelled() {
        return Err("Version history request was canceled".into());
    }
    match call.name.as_str() {
        "list_project_versions" => {
            let req = decode!(ListVersionsRequest, call.arguments);
            to_json(
                &client
                    .revisions(
                        link.target,
                        req.grouped,
                        None,
                        req.before,
                        req.limit.unwrap_or(50),
                    )
                    .map_err(text)?,
            )
        }
        "list_project_branches" => {
            let branches = client
                .branches(id)
                .map_err(text)?
                .branches
                .into_iter()
                .map(|b| {
                    let target = link.branch(&b)?.argument();
                    Ok(json!({"branch":b,"target":target}))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(json!({"branches":branches,"current":link.target.branch_id}))
        }
        "checkout_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            client.revision(id, req.revision).map_err(text)?;
            Ok(json!({"revision":req.revision,"target":link.checkout(req.revision).argument()}))
        }
        "rename_project_branch" | "default_project_branch" => {
            let (branch, name) = if call.name == "rename_project_branch" {
                let req = decode!(RenameBranchRequest, call.arguments);
                (
                    req.branch,
                    Some(shrimply_project_service::version_name(&req.name)?.to_owned()),
                )
            } else {
                (decode!(HistoryBranchRequest, call.arguments).branch, None)
            };
            let branch = branch.to_string();
            if call.dry_run {
                let branches = client.branches(id).map_err(text)?.branches;
                if !branches.iter().any(|b| b.id == branch) {
                    return Err("Branch not found".into());
                }
                if branches
                    .iter()
                    .any(|b| b.id != branch && name.as_ref() == Some(&b.name))
                {
                    return Err("Branch name already in use".into());
                }
            } else {
                client
                    .update_branch(id, branch.clone(), name.clone(), name.is_none())
                    .map_err(text)?;
            }
            Ok(
                json!({"branch":branch,"name":name,"make_default":name.is_none(),"dry_run":call.dry_run}),
            )
        }
        "untag_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            if call.dry_run {
                client.revision(id, req.revision).map_err(text)?;
                return Ok(json!({"revision":req.revision,"dry_run":true}));
            }
            to_json(
                &client
                    .name_revision(id, req.revision, String::new(), None, true)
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
        "tag_project_version" | "name_project_version" => {
            let req = decode!(NameVersionRequest, call.arguments);
            if call.dry_run {
                let name = shrimply_project_service::version_name(&req.name)?;
                shrimply_project_protocol::validate_tag_description(req.description.as_deref())?;
                client.revision(id, req.revision).map_err(text)?;
                return Ok(
                    json!({"dry_run": true, "revision": req.revision, "name": name, "description": req.description}),
                );
            }
            to_json(
                &client
                    .name_revision(id, req.revision, req.name, req.description, false)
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
