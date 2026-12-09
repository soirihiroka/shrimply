use serde_json::{Value, json};
use shrimply_editing_api::{preview, protocol::PlayerBenchmarkRequest};
use shrimply_preview_render_core::benchmark;
use std::path::Path;

pub fn benchmark(
    path: &Path,
    request: PlayerBenchmarkRequest,
    dry_run: bool,
    if_revision: Option<&str>,
) -> Result<Value, String> {
    let project = shrimply_editing_runtime::attached::load_saved_snapshot(path)?;
    if let Some(expected) = if_revision
        && preview::revision(&project)? != expected
    {
        return Err("revision conflict: project changed; inspect it and retry".into());
    }
    let frames = benchmark::frame_count(&project, request.frames)?;
    if dry_run {
        return Ok(json!({
            "success": true, "command": "shrimply player benchmark", "project": path,
            "dry_run": true, "planned": { "frames": frames }
        }));
    }
    shrimply_process_reporting::diagnostics::init();
    #[cfg(not(target_os = "macos"))]
    let report = benchmark::run(project, frames, |project, observer| {
        shrimply_preview_render_vulkan::worker::spawn_worker(
            project,
            Default::default(),
            Some(observer),
            None,
        )
    })?;
    #[cfg(target_os = "macos")]
    let report = benchmark::run(project, frames, |project, observer| {
        let (commands, events, _) = shrimply_preview_render_metal::spawn_worker(
            project,
            Default::default(),
            Some(observer),
            None,
        );
        (commands, events)
    })?;
    Ok(json!({
        "success": true, "command": "shrimply player benchmark", "project": path,
        "result": { "passes": report.passes }
    }))
}
