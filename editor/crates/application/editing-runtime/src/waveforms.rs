use std::collections::HashSet;

use shrimply_audio_engine::waveform;
use shrimply_project_document::project::Project;
use shrimply_project_service::{ProjectClient, RequestError};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

static WORKER: Semaphore = Semaphore::const_new(1);

pub(super) async fn load(
    clip: waveform::Clip,
    shared: Option<(ProjectClient, Uuid)>,
    cancel: CancellationToken,
) -> Result<Vec<u8>, String> {
    let permit = tokio::select! {
        _ = cancel.cancelled() => return Err("Waveform request canceled".into()),
        permit = WORKER.acquire() => permit.expect("waveform worker stays open"),
    };
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let count = clip.bin_count()?;
        let mut shared = shared.filter(|_| {
            clip.is_portable() && clip.files().all(|item| item.file.has_bound_reader())
        });
        let key = clip.key();
        if let Some((client, project)) = &shared {
            match client.waveform(*project, &key) {
                Ok(Some(bins)) if bins.len() == count => return Ok(bins),
                Ok(_) => {}
                Err(RequestError::Rpc(error)) if error.code() == tonic::Code::Unimplemented => {
                    shared = None;
                }
                Err(error) => tracing::debug!(%error, "Could not read shared waveform"),
            }
        }
        let bins = clip.load({
            let cancel = cancel.clone();
            move || cancel.is_cancelled()
        })?;
        if let Some((client, project)) = shared
            && !cancel.is_cancelled()
        {
            let upload = bins.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(error) = client.put_waveform(project, &key, upload) {
                    tracing::debug!(%error, "Could not upload shared waveform");
                }
            });
        }
        Ok(bins)
    })
    .await
    .map_err(crate::text)?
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
