use std::{
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use shrimply_asset::{Asset, remote};
use shrimply_rpc::project::Blob;
use uuid::Uuid;

use crate::{MediaBlob, MediaCache, ProjectClient, workspace::bind_asset};

pub(super) fn capture(
    client: &ProjectClient,
    project: Uuid,
    cache: &MediaCache,
    url: &str,
) -> Result<Asset, String> {
    let url = remote::canonical_url(url)?;
    let deadline = Instant::now() + Duration::from_secs(25 * 60);
    let blob = loop {
        let response = client
            .resolve_http_asset(project, &url, "")
            .map_err(|error| error.to_string())?;
        if let Some(blob) = response.blob {
            break blob;
        }
        if let Some(lease) = response.lease {
            break fetch(client, project, &url, &lease)?;
        }
        if Instant::now() >= deadline {
            return Err("The project server timed out waiting for the HTTP asset capture".into());
        }
        thread::sleep(Duration::from_millis(500));
    };
    asset(
        client,
        project,
        &url,
        MediaBlob {
            digest: blob.digest,
            length: blob.length,
        },
        cache,
    )
}

fn fetch(client: &ProjectClient, project: Uuid, url: &str, lease: &str) -> Result<Blob, String> {
    let result = thread::scope(|scope| {
        let (stop, renew) = mpsc::channel::<()>();
        scope.spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                renew.recv_timeout(Duration::from_secs(20))
            {
                match client.resolve_http_asset(project, url, lease) {
                    Ok(response) if response.lease.is_none() => break,
                    _ => {}
                }
            }
        });
        let result = (|| {
            let directory = crate::staging_directory()?;
            let mut file = tempfile::NamedTempFile::new_in(directory.path())
                .map_err(|error| error.to_string())?;
            remote::copy_once(url, &mut file)?;
            let source = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
            let filename = Path::new(source.path())
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let blob = client
                .upload_named_file(project, file.path(), filename)
                .map_err(|error| error.to_string())?;
            client
                .blob_metadata(project, &blob.digest)
                .map_err(|error| error.to_string())?;
            client
                .finish_http_asset(project, url, lease, Some(blob.digest))
                .map_err(|error| error.to_string())?
                .blob
                .ok_or_else(|| "The project server did not confirm the HTTP asset".to_string())
        })();
        drop(stop);
        result
    });
    if result.is_err() {
        let _ = client.finish_http_asset(project, url, lease, None);
    }
    result
}

pub(super) fn asset(
    client: &ProjectClient,
    project: Uuid,
    url: &str,
    blob: MediaBlob,
    cache: &MediaCache,
) -> Result<Asset, String> {
    let url = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    let mut asset = Asset::new(blob.reference_path(Path::new(url.path())));
    bind_asset(&mut asset, client, project, blob, cache);
    Ok(asset)
}
