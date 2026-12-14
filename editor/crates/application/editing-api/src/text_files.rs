use serde_json::{Value, json};
use shrimply_project_document::project::{Project, text_digest as digest, validate_text_path};

use crate::{edit::MutationResult, protocol::EditOperation};

pub(super) fn list(project: &Project, prefix: Option<&str>) -> Result<Value, String> {
    if let Some(prefix) = prefix {
        validate_text_path(prefix)?;
    }
    let files: Vec<_> = project
        .text_files
        .iter()
        .filter(|(path, _)| {
            prefix.is_none_or(|prefix| {
                path.strip_prefix(prefix)
                    .is_some_and(|suffix| suffix.starts_with('/'))
            })
        })
        .map(|(path, text)| json!({"path":path,"digest":digest(text),"length":text.len()}))
        .collect();
    Ok(json!({"files":files}))
}

pub(crate) fn require_exists<'a>(project: &'a Project, path: &str) -> Result<&'a str, String> {
    validate_text_path(path)?;
    project
        .text_files
        .get(path)
        .map(|text| text.as_ref())
        .ok_or_else(|| format!("project text file {path:?} does not exist"))
}

pub(super) fn read(project: &Project, path: &str) -> Result<Value, String> {
    let text = require_exists(project, path)?;
    Ok(json!({"path":path,"digest":digest(text),"text":text}))
}

pub(super) fn edit(
    project: &mut Project,
    operation: &EditOperation,
) -> Result<MutationResult, String> {
    let details = match operation {
        EditOperation::WriteProjectFile(request) => {
            project.text_files.write(
                request.path.clone(),
                request.text.as_str().into(),
                request.if_digest.as_deref(),
            )?;
            json!({"path":request.path,"digest":digest(&request.text)})
        }
        EditOperation::MoveProjectFile(request) => {
            project.move_text_file(
                &request.path,
                request.destination.clone(),
                &request.if_digest,
            )?;
            json!({"path":request.destination,"digest":request.if_digest})
        }
        EditOperation::RemoveProjectFile(request) => {
            project
                .text_files
                .remove(&request.path, &request.if_digest)?;
            json!({"removed":request.path})
        }
        _ => unreachable!("project text operation"),
    };
    Ok(MutationResult {
        details: Some(details),
        ..Default::default()
    })
}
