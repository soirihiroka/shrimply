use std::collections::HashSet;

use shrimply_audio_engine::waveform;
use shrimply_project_document::project::Project;
use shrimply_project_service::{ProjectClient, RequestError};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

static WORKER: Semaphore = Semaphore::const_new(1);

pub(super) async fn load(
    mut clip: waveform::Clip,
    shared: Option<(ProjectClient, Uuid)>,
    cancel: CancellationToken,
) -> Result<Vec<u8>, String> {
    let count = clip.bin_count()?;
    let key = clip.key();
    let mut shared = shared
        .filter(|_| clip.is_portable() && clip.files().all(|item| item.file.has_bound_reader()));
    if let Some((client, project)) = shared.clone() {
        let lookup = key.clone();
        match tokio::task::spawn_blocking(move || client.waveform(project, &lookup))
            .await
            .map_err(crate::text)?
        {
            Ok(Some(bins)) if bins.len() == count => return Ok(bins),
            Ok(_) => {}
            Err(RequestError::Rpc(error)) if error.code() == tonic::Code::Unimplemented => {
                shared = None;
            }
            Err(error) => tracing::debug!(%error, "Could not read shared waveform"),
        }
    }
    let bins = match clip.cached()? {
        Some(bins) => bins,
        None => {
            let _copies = clip.stage_remote(|| cancel.is_cancelled()).await?;
            let interrupt = cancel.clone();
            tokio::select! {
                _ = cancel.cancelled() => return Err("Waveform request canceled".into()),
                bins = async {
                    let _permit = WORKER.acquire().await.expect("waveform worker stays open");
                    shrimply_dependency_queue::prepare(move || {
                        let interrupt = interrupt.clone();
                        clip.load(move || interrupt.is_cancelled())
                    })
                    .await
                } => bins?,
            }
        }
    };
    if let Some((client, project)) = shared {
        let upload = bins.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(error) = client.put_waveform(project, &key, upload) {
                tracing::debug!(%error, "Could not upload shared waveform");
            }
        });
    }
    Ok(bins)
}

pub(super) fn publish_recordings(
    project: &Project,
    recordings: &HashSet<Uuid>,
    shared: (ProjectClient, Uuid),
) {
    let Ok(runtime) = shrimply_rpc::client_runtime() else {
        return;
    };
    let items: Vec<_> = project
        .audio_items()
        .filter(|item| recordings.contains(&item.id) && waveform::supports(item))
        .map(|item| waveform::Clip::new(project, item))
        .collect();
    runtime.spawn(async move {
        for item in items {
            if let Err(error) = load(item, Some(shared.clone()), CancellationToken::new()).await {
                tracing::debug!(%error, "Could not prepare recorded waveform");
            }
        }
    });
}
