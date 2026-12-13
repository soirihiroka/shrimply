//! The installed application's LSP uses the same read-only project bridge as the CLI.
use crate::err_str;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use shrimply_editing_api::{
    bridge::Bridge,
    protocol::{ApiCall, BridgeCommand, EbiClipResponse, QueryClipsResponse},
};
use shrimply_project_document::project;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SUMMARY: &str =
    "Serve Ebi language features over stdio with live project reflection values";
const QUERY_TIMEOUT: Duration = Duration::from_secs(3);

pub fn schema() -> Value {
    json!({"command":"shrimply ebi lsp","summary":SUMMARY,"read_only":true,
        "transport":"LSP Content-Length framed JSON-RPC on stdin/stdout; diagnostics on stderr",
        "project":format!("Use --project or {} to select a project. Otherwise discover active projects in source-file ancestor directories.",crate::catalog::PROJECT_ENV),
        "runtime":"Read-only active-owner queries; never opens an editor or starts a headless owner"})
}

pub fn run(project: Option<PathBuf>) -> u8 {
    let mut query = |source: &Path| runtime(project.as_deref(), source);
    match ebi_lsp::run_with_runtime(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        Some(&mut query),
    ) {
        Ok(status) => status,
        Err(error) => {
            eprintln!("shrimply ebi lsp: {error}");
            1
        }
    }
}

fn call_bridge<T: DeserializeOwned>(
    project: &Path,
    name: &str,
    arguments: Value,
    deadline: Instant,
) -> Result<T, String> {
    let timeout = deadline.saturating_duration_since(Instant::now());
    if timeout.is_zero() {
        return Err("Runtime reflection query timed out".into());
    }
    let call = ApiCall {
        name: name.into(),
        arguments,
        dry_run: false,
        if_revision: None,
    };
    let value = Bridge::connect(project)
        .map_err(err_str)?
        .request_with_timeout(BridgeCommand::Execute(call), timeout)
        .map_err(err_str)?;
    serde_json::from_value(value).map_err(err_str)
}

fn same_source(path: &str, source: &Path) -> bool {
    Path::new(path).canonicalize().ok().as_deref() == Some(source)
}

fn runtime(explicit_project: Option<&Path>, source: &Path) -> Result<Value, String> {
    let deadline = Instant::now() + QUERY_TIMEOUT;
    let source = source.canonicalize().map_err(err_str)?;
    let mut projects = std::collections::BTreeSet::new();
    if let Some(path) = explicit_project {
        projects.insert(path.to_path_buf());
    } else {
        for dir in source.ancestors().skip(1) {
            for entry in std::fs::read_dir(dir).map_err(err_str)? {
                let path = entry.map_err(err_str)?.path();
                if project::is_project_path(&path)
                    && project::project_lock_owner(&path).ok().flatten().is_some()
                {
                    projects.insert(project::normalized_project_path(&path));
                }
            }
        }
    }
    let mut contexts = Vec::new();
    for project in projects {
        let clips: QueryClipsResponse = call_bridge(
            &project,
            "query_clips",
            json!({"all":true,"recursive":true,"source_kind":"ebi"}),
            deadline,
        )?;
        for clip in clips.clips {
            if !clip
                .asset_path
                .as_deref()
                .is_some_and(|p| same_source(p, &source))
            {
                continue;
            }
            let state: EbiClipResponse = call_bridge(
                &project,
                "get_ebi_clip",
                json!({"address":clip.address}),
                deadline,
            )?;
            if !same_source(&state.source, &source) {
                return Err("Ebi clip source changed during runtime inspection; retry".into());
            }
            contexts.push(json!({"project":project,"label":clip.label,"state":state}));
        }
    }
    Ok(json!({"contexts":contexts}))
}
