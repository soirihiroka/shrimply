//! Typed reflected Ebi settings use the same metadata and validation as the inspector.
use super::*;
use shrimply_editing_api::protocol::{EbiClipResponse, GetEbiClipRequest, SetEbiClipRequest};
use shrimply_project_document::project::{ProjectSources, VideoItem};
use shrimply_visual_core::ebi::reflection;

async fn inspect_ebi(
    live: &Rc<RefCell<Project>>,
    address: &shrimply_editing_api::protocol::ClipAddress,
    canceled: Arc<AtomicBool>,
    inspection: reflection::Inspection,
) -> Result<(VideoItemSnapshot, reflection::Snapshot), String> {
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
    let source_revision = source_revision(&item, files.as_ref())?;
    let expected = item.clone();
    let (sender, receiver) = async_channel::bounded(1);
    let source_files = files.clone();
    thread::Builder::new()
        .name("editing-ebi-reflection".into())
        .spawn(move || {
            let result = reflection::inspect_project(
                &item,
                viewport,
                &canceled,
                inspection,
                source_files.as_ref(),
            );
            let _ = sender.send_blocking(result);
        })
        .map_err(|e| e.to_string())?;
    let state = receiver.recv().await.map_err(|e| e.to_string())??;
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
            || (current_files.is_none() && current.file.snapshot()?.revision() != source_revision)
            || a.parameters != b.parameters
        {
            return Err("Ebi source or overrides changed during inspection; retry".into());
        }
    }
    Ok((
        VideoItemSnapshot {
            item: expected,
            source_revision,
        },
        state,
    ))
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
                .expect("SHA-256 contains a revision prefix"),
        ));
    }
    Ok(item.file.snapshot()?.revision())
}

pub(super) async fn check_project_file(
    live: &Rc<RefCell<Project>>,
    path: String,
    default_duration: Time,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    let project = live.borrow().clone();
    let (sender, receiver) = async_channel::bounded(1);
    thread::Builder::new().name("ebi-project-check".into()).spawn(move || {
        let result = shrimply_editing_api::imports::inspect_project_ebi(&project, &path, default_duration)
            .map(|info| json!({"path":path,"duration":info.duration,"width":project.canvas_size.width,"height":project.canvas_size.height}));
        let _ = sender.send_blocking(result);
    }).map_err(|error| error.to_string())?;
    let result = receiver.recv().await.map_err(|error| error.to_string())?;
    if canceled.load(Ordering::Acquire) {
        return Err("Ebi check was canceled".into());
    }
    result
}
struct VideoItemSnapshot {
    item: shrimply_project_document::project::VideoItem,
    source_revision: u64,
}

pub(super) async fn get_ebi_clip(
    live: &Rc<RefCell<Project>>,
    request: GetEbiClipRequest,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    let (snapshot, state) = inspect_ebi(
        live,
        &request.address,
        canceled,
        reflection::Inspection::Values,
    )
    .await?;
    let mut error = state.diagnostic.as_ref().map(ToString::to_string);
    let mut parameters = Vec::new();
    if let Some(prepared) = &state.prepared {
        let VideoItemContent::Ebi(settings) = &snapshot.item.content else {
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
    }
    serde_json::to_value(EbiClipResponse {
        address: request.address,
        source: snapshot.item.source_path().to_string_lossy().into_owned(),
        source_revision: snapshot.source_revision,
        parameters_ready: state.prepared.is_some(),
        preparing: state.preparing,
        parameters,
        temporal_layout: state
            .prepared
            .as_ref()
            .map(|prepared| {
                prepared
                    .temporal_layout
                    .iter()
                    .filter(|receipt| receipt.origin.is_some())
                    .map(serde_json::to_value)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
            .map_err(|error| error.to_string())?
            .unwrap_or_default(),
        error,
    })
    .map_err(|e| e.to_string())
}
pub(super) async fn set_ebi_clip(
    live: &Rc<RefCell<Project>>,
    player: &SharedPlayerState,
    selection: &SharedSelectionState,
    remote: Option<&Rc<RefCell<remote::Session>>>,
    request: SetEbiClipRequest,
    canceled: Arc<AtomicBool>,
) -> Result<Value, String> {
    if request.parameters.is_empty() && request.reset_keys.is_empty() {
        return Err("ebi set requires parameter values or reset_keys".into());
    }
    let original = content_revision(&live.borrow())?;
    let address = &request.address;
    let (snapshot, state) = inspect_ebi(
        live,
        address,
        canceled.clone(),
        reflection::Inspection::Schema,
    )
    .await?;
    if canceled.load(Ordering::Acquire) {
        return Err("Ebi edit canceled".into());
    }
    let prepared = state.prepared.ok_or_else(|| {
        state
            .diagnostic
            .map_or("Ebi reflection is not ready".into(), |e| e.to_string())
    })?;
    let mut project = live.borrow().clone();
    if content_revision(&project)? != original {
        return Err("project changed while the Ebi edit was being prepared; retry".into());
    }
    let files = project.project_sources();
    let item = project
        .video_item_mut(address)
        .ok_or("Ebi clip is no longer available")?;
    if source_revision(item, Some(&files))? != snapshot.source_revision {
        return Err("Ebi source changed while editing; retry".into());
    }
    if !reflection::patch(item, &prepared, &request.parameters, &request.reset_keys)? {
        return Err("requested Ebi values are already set".into());
    }
    let (project, _) = commit_candidate(
        live,
        remote,
        project,
        &original,
        "Set Ebi inputs",
        None,
        &canceled,
    )
    .await?;
    replace_live_project(live, player, selection, project);
    let project = live.borrow();
    let presentations = shrimply_editing_api::query::presentations_affected_by_items(
        &project,
        &HashSet::from([address.item_id()]),
    )?;
    serde_json::to_value(EditResponse {
        operations: vec![EditOperationResult {
            details: None,
            index: 0,
            operation: "set_ebi_clip".into(),
            changed_addresses: presentations.iter().map(|p| p.address.clone()).collect(),
            deleted_addresses: vec![],
            changed_tracks: vec![],
            presentations,
        }],
        duration: shrimply_editing_api::query::frame_time_from_time(
            project.duration(),
            project.fps,
            true,
        ),
        revision: player_state::snapshot(player).revision,
    })
    .map_err(|e| e.to_string())
}
