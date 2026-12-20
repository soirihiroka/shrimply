use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use shrimply_editing_api::protocol::{
    ApiCall, DiffVersionsRequest, HistoryBranchRequest, ListVersionsRequest, NameVersionRequest,
    RenameBranchRequest, RestoreVersionRequest, ShowVersionRequest,
};
use shrimply_project_document::project::{ProjectChanges, validate_text_path};
use shrimply_project_service::{HistoryWorkspace, ProjectClient};
use shrimply_resource_pipeline::CancelToken;
use uuid::Uuid;

use crate::{decode, to_json};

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
    let workspace = HistoryWorkspace::open(path)?
        .ok_or("Open a local database or a shared project to use history")?;
    let target = workspace.target();
    if canceled.is_cancelled() {
        return Err("Version history request was canceled".into());
    }
    match call.name.as_str() {
        "list_project_versions" => {
            let req = decode!(ListVersionsRequest, call.arguments);
            to_json(&workspace.revisions(
                target,
                req.grouped,
                None,
                req.before,
                req.limit.unwrap_or(50),
            )?)
        }
        "list_project_branches" => {
            let branches = workspace
                .branches()?
                .branches
                .into_iter()
                .map(|b| {
                    let target = workspace.argument(workspace.branch(&b)?);
                    Ok(json!({"branch":b,"target":target}))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(json!({"branches":branches,"current":target.branch_id}))
        }
        "checkout_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            workspace.revision(req.revision)?;
            Ok(
                json!({"revision":req.revision,"target":workspace.argument(workspace.checkout(req.revision))}),
            )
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
                let branches = workspace.branches()?.branches;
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
                workspace.update_branch(branch.clone(), name.clone(), name.is_none())?;
            }
            Ok(
                json!({"branch":branch,"name":name,"make_default":name.is_none(),"dry_run":call.dry_run}),
            )
        }
        "untag_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            if call.dry_run {
                workspace.revision(req.revision)?;
                return Ok(json!({"revision":req.revision,"dry_run":true}));
            }
            to_json(&workspace.name_revision(req.revision, String::new(), None, true)?)
        }
        "show_project_version" => {
            let req = decode!(ShowVersionRequest, call.arguments);
            let version = workspace.revision(req.revision)?;
            Ok(json!({"revision": version.revision, "project": version.project.as_ref()}))
        }
        "diff_project_versions" => {
            let req = decode!(DiffVersionsRequest, call.arguments);
            let before = workspace.revision(req.from)?.project;
            let after = workspace.revision(req.to)?.project;
            if let Some(path) = req.path {
                validate_text_path(&path)?;
                let (old, new) = (before.text_files.get(&path), after.text_files.get(&path));
                Ok(
                    json!({"from": req.from, "to": req.to, "path": path, "changed": old != new, "before": old, "after": new}),
                )
            } else {
                let changes = ProjectChanges::between(&before, &after).map_err(crate::text)?;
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
                workspace.revision(req.revision)?;
                return Ok(
                    json!({"dry_run": true, "revision": req.revision, "name": name, "description": req.description}),
                );
            }
            to_json(&workspace.name_revision(req.revision, req.name, req.description, false)?)
        }
        "restore_project_version" => {
            let req = decode!(RestoreVersionRequest, call.arguments);
            let operation = req.operation_id.unwrap_or_else(Uuid::new_v4);
            let HistoryWorkspace::Shared(workspace) = workspace else {
                return Err("Local restore requires an active editing session".into());
            };
            let revision = workspace.restore_revision(
                &ProjectClient::new(&workspace.link().server)?,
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
