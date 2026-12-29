//! Typed reflected Ebi settings use the same metadata and validation as the inspector.
use super::*;
use shrimply_editing_api::protocol::{EbiClipResponse, GetEbiClipRequest, SetEbiClipRequest};
use shrimply_project_document::project::{ProjectSources, VideoItem};
use shrimply_visual::ebi::reflection;

async fn inspect_ebi(
    live: &Rc<RefCell<Project>>,
    address: &shrimply_editing_api::protocol::ClipAddress,
    canceled: CancelToken,
    inspection: reflection::Inspection,
) -> Result<(VideoItem, u64, reflection::Snapshot), String> {
    let (item, files, viewport) = {
        let project = live.borrow();
        let item = project
            .video_item(address)
            .ok_or("Ebi clip is no longer available")?
            .clone();
        if !matches!(item.content, VideoItemContent::Ebi(_)) {
            return Err("addressed clip is not a Ebi clip".into());
        }
        let files = item.project_text_path().map(|_| project.project_sources());
        (
            item,
            files,
            reflection::viewport(
                project.canvas_size.width,
                project.canvas_size.height,
                project.fps,
            ),
        )
    };
    let source_rev = source_revision(&item, files.as_ref())?;
    let (expected, source_files) = (item.clone(), files.clone());
    let state = run_blocking("Ebi reflection", move || {
        reflection::inspect_project(
            &item,
            viewport,
            canceled.flag(),
            inspection,
            source_files.as_ref(),
        )
    })
    .await?;
    {
        let project = live.borrow();
        let current = project
            .video_item(address)
            .ok_or("Ebi clip changed during inspection; retry")?;
        let (VideoItemContent::Ebi(a), VideoItemContent::Ebi(b)) =
            (&expected.content, &current.content)
        else {
            return Err("clip stopped being a Ebi clip during inspection".into());
        };
        let current_files = current
            .project_text_path()
            .map(|_| project.project_sources());
        if current.file != expected.file
            || a.project_file != b.project_file
            || files != current_files
            || (current_files.is_none() && source_revision(current, None)? != source_rev)
            || a.parameters != b.parameters
        {
            return Err("Ebi source or overrides changed during inspection; retry".into());
        }
    }
    Ok((expected, source_rev, state))
}

fn source_revision(item: &VideoItem, files: Option<&ProjectSources>) -> Result<u64, String> {
    if let Some(path) = item.project_text_path() {
        let text = files
            .and_then(|files| files.text.get(path))
            .ok_or_else(|| format!("Missing Ebi project file {path:?}"))?;
        let digest = shrimply_resource_pipeline::fingerprint::digest_bytes(text.as_bytes());
        return Ok(u64::from_be_bytes(
            digest[..size_of::<u64>()]
                .try_into()
                .expect("SHA-256 prefix"),
        ));
    }
    Ok(item.file.snapshot()?.revision())
}

pub(super) async fn check_project_file(
    context: &execute::Context<'_>,
    path: String,
    canceled: CancelToken,
) -> Result<Value, String> {
    let project = context.project.borrow().clone();
    let default_duration = app_settings::snapshot(context.app_settings).default_visual_duration;
    prepare_cancellable("Ebi check", &canceled, move || {
        imports::inspect_project_ebi(&project, &path, default_duration).map(|info| {
            json!({"path": path, "duration": info.duration, "width": project.canvas_size.width, "height": project.canvas_size.height})
        })
    })
    .await
}

pub(super) async fn get_ebi_clip(
    live: &Rc<RefCell<Project>>,
    request: GetEbiClipRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    let (item, source_revision, state) = inspect_ebi(
        live,
        &request.address,
        canceled,
        reflection::Inspection::Values,
    )
    .await?;
    let mut error = state.diagnostic.as_ref().map(ToString::to_string);
    let mut parameters = Vec::new();
    let mut temporal_layout = Vec::new();
    if let Some(prepared) = &state.prepared {
        let VideoItemContent::Ebi(settings) = &item.content else {
            unreachable!()
        };
        let inputs = match reflection::effective_inputs(prepared, &settings.parameters) {
            Ok(inputs) => inputs,
            Err(message) => {
                error = Some(message);
                prepared.reflected.iter().cloned().collect()
            }
        };
        parameters = inputs
            .iter()
            .map(reflection::parameter_json)
            .collect::<Result<Vec<_>, _>>()?;
        temporal_layout = to_json_vec(
            prepared
                .temporal_layout
                .iter()
                .filter(|r| r.origin.is_some()),
        )?;
    }
    to_json(&EbiClipResponse {
        address: request.address,
        source: item.source_path().to_string_lossy().into_owned(),
        source_revision,
        parameters_ready: state.prepared.is_some(),
        preparing: state.preparing,
        parameters,
        temporal_layout,
        error,
    })
}

pub(super) async fn set_ebi_clip(
    context: &execute::Context<'_>,
    request: SetEbiClipRequest,
    canceled: CancelToken,
) -> Result<Value, String> {
    if request.parameters.is_empty() && request.reset_keys.is_empty() {
        return Err("ebi set requires parameter values or reset_keys".into());
    }
    let project_path = active_project_path();
    let original = content_revision(&context.project.borrow())?;
    let address = &request.address;
    let (_, source_revision_before, state) = inspect_ebi(
        context.project,
        address,
        canceled.clone(),
        reflection::Inspection::Schema,
    )
    .await?;
    ensure_project_unchanged(
        context.project,
        &project_path,
        &original,
        &canceled,
        "Ebi edit",
    )?;
    let prepared = state.prepared.ok_or_else(|| {
        state
            .diagnostic
            .map_or("Ebi reflection is not ready".into(), text)
    })?;
    let mut project = context.project.borrow().clone();
    let files = project.project_sources();
    let item = project
        .video_item_mut(address)
        .ok_or("Ebi clip is no longer available")?;
    if source_revision(item, Some(&files))? != source_revision_before {
        return Err("Ebi source changed while editing; retry".into());
    }
    if !reflection::patch(item, &prepared, &request.parameters, &request.reset_keys)? {
        return Err("requested Ebi values are already set".into());
    }
    project.sync_ebi_audio(address);
    context
        .commit(project, &original, "Set Ebi inputs", None, &canceled)
        .await?;
    single_item_edit_response(
        &context.project.borrow(),
        context.player,
        "set_ebi_clip",
        address.item_id(),
    )
}
