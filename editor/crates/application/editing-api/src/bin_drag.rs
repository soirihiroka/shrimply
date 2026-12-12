use std::{collections::HashSet,path::PathBuf};
pub const PROJECT_FILE_DRAG_MIME: &str = "application/x-shrimply-project-file";

pub fn bin_drag_payload(path: &str) -> String {
    let project = shrimply_project_document::project::active_project_path();
    serde_json::to_string(&(project, path)).unwrap_or_default()
}

/// Accept a native single row or an ordered group of the same scoped row payloads.
pub fn dragged_bin_files(payload: &str) -> Option<(PathBuf, Vec<String>)> {
    let active = shrimply_project_document::project::active_project_path();
    let decode = |payload| {
        let (project, path): (PathBuf, String) = serde_json::from_str(payload).ok()?;
        (project == active).then_some(path)
    };
    if let Some(path) = decode(payload) {
        return Some((active, vec![path]));
    }
    let rows = serde_json::from_str::<Vec<String>>(payload).ok()?;
    let mut seen = HashSet::new();
    let mut paths = Vec::with_capacity(rows.len());
    for row in &rows {
        let path = decode(row)?;
        if seen.insert(path.clone()) {
            paths.push(path);
        }
    }
    (!paths.is_empty()).then_some((active, paths))
}

