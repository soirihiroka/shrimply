use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use serde_json::{Value, json};
use shrimply_editing_api::protocol::{
    ApiCall, DiffVersionsRequest, ListVersionsRequest, NameVersionRequest, RestoreVersionRequest,
    ShowVersionRequest,
};
use shrimply_project_document::project::{ProjectChanges, validate_text_path};
use shrimply_project_service::{ProjectClient, SharedWorkspace};
use uuid::Uuid;

pub(super) async fn execute(
    path: PathBuf,
    call: ApiCall,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("shrimply-project-history".into())
        .spawn(move || {
            let result = run(&path, call, &canceled);
            let _ = sender.send_blocking(result);
        })
        .map_err(|error| error.to_string())?;
    receiver.recv().await.map_err(|error| error.to_string())?
}

fn run(path: &Path, call: ApiCall, canceled: &AtomicBool) -> Result<Value, String> {
    macro_rules! decode {
        ($ty:ty) => {
            serde_json::from_value::<$ty>(call.arguments).map_err(text)?
        };
    }
    let workspace =
        SharedWorkspace::open(path)?.ok_or("Version history requires a shared project")?;
    let link = workspace.link();
    let client = ProjectClient::new(&link.server)?;
    let id = link.project_id;
    if canceled.load(Ordering::Acquire) {
        return Err("Version history request was canceled".into());
    }
    match call.name.as_str() {
        "list_project_versions" => {
            let request = decode!(ListVersionsRequest);
            serde_json::to_value(
                client
                    .revisions(id, request.before, request.limit.unwrap_or(50))
                    .map_err(text)?,
            )
            .map_err(text)
        }
        "show_project_version" => {
            let request = decode!(ShowVersionRequest);
            let version = client.revision(id, request.revision).map_err(text)?;
            Ok(json!({"revision":version.revision,"project":version.project.as_ref()}))
        }
        "diff_project_versions" => {
            let request = decode!(DiffVersionsRequest);
            let before = client.revision(id, request.from).map_err(text)?.project;
            let after = client.revision(id, request.to).map_err(text)?.project;
            if let Some(path) = request.path {
                validate_text_path(&path)?;
                let (old, new) = (before.text_files.get(&path), after.text_files.get(&path));
                Ok(
                    json!({"from":request.from,"to":request.to,"path":path,"changed":old != new,"before":old,"after":new}),
                )
            } else {
                let changes = ProjectChanges::between(&before, &after).map_err(text)?;
                Ok(
                    json!({"from":request.from,"to":request.to,"changed":!changes.is_empty(),"diff":changes}),
                )
            }
        }
        "name_project_version" => {
            let request = decode!(NameVersionRequest);
            if call.dry_run {
                let name = shrimply_project_service::version_name(&request.name)?;
                client.revision(id, request.revision).map_err(text)?;
                return Ok(json!({"dry_run":true,"revision":request.revision,"name":name}));
            }
            serde_json::to_value(
                client
                    .name_revision(id, request.revision, request.name)
                    .map_err(text)?,
            )
            .map_err(text)
        }
        "restore_project_version" => {
            let request = decode!(RestoreVersionRequest);
            let operation = request.operation_id.unwrap_or_else(Uuid::new_v4);
            let revision = workspace.restore_revision(
                &client,
                request.revision,
                request.expected_head,
                operation,
                call.dry_run,
            )?;
            Ok(
                json!({"dry_run":call.dry_run,"revision":revision,"restored_from":request.revision,"operation_id":operation}),
            )
        }
        _ => unreachable!("project history command"),
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}
