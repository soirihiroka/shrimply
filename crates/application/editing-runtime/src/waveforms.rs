use shrimply_audio_engine::waveform;
use shrimply_project_document::project::{AudioItem, AudioSource};
use shrimply_project_service::{ProjectClient, RequestError};
use tokio::sync::{Semaphore, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

static WORKER: Semaphore = Semaphore::const_new(1);

pub(super) struct Request {
    pub item: Uuid,
    pub reply: oneshot::Sender<Option<(AudioItem, u32)>>,
}

pub(super) async fn load(
    item: AudioItem,
    density: u32,
    shared: Option<(ProjectClient, Uuid)>,
    cancel: CancellationToken,
) -> Result<Vec<u8>, String> {
    let permit = tokio::select! {
        _ = cancel.cancelled() => return Err("Waveform request canceled".into()),
        permit = WORKER.acquire() => permit.expect("waveform worker stays open"),
    };
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let count = waveform::bin_count(&item, density)?;
        let mut shared = shared.filter(|_| {
            waveform::is_portable(&item)
                && (item.file.has_bound_reader()
                    || matches!(&item.source, AudioSource::Generator(_)))
        });
        let key = waveform::key(&item, density);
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
        let bins = waveform::load(&item, density, {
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
    .map_err(|error| error.to_string())?
}
