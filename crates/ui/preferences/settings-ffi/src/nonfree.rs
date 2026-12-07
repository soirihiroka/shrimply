use super::desktop::poll;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shrimply_codec_ipc::packages::{self, Codec};
use shrimply_i18n::text;
use std::{
    fs,
    io::{self, Cursor, Read},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

const MAX_METADATA_BYTES: u64 = 64 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

struct Offer {
    codec: Codec,
    agreement: String,
    checksum: String,
    size: u64,
}

enum Task {
    Fetch(Receiver<Result<Offer, String>>),
    Install(Receiver<Result<(), String>>),
}

#[derive(Default)]
pub(super) struct Settings {
    task: Option<Task>,
    offer: Option<Offer>,
}

impl Settings {
    pub(super) fn close(&mut self) {
        self.offer = None;
        if matches!(self.task, Some(Task::Fetch(_))) {
            self.task = None;
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.task.is_some()
    }

    pub(super) fn decorate(&mut self, document: &mut Value) {
        let Some(base) = packages::remote() else {
            return;
        };
        let result = match self.task.as_ref() {
            Some(Task::Fetch(task)) => poll(task).map(|result| result.map(Some)),
            Some(Task::Install(task)) => poll(task).map(|result| result.map(|()| None)),
            None => None,
        };
        if let Some(result) = result {
            self.task = None;
            match result {
                Ok(Some(offer)) => {
                    document["async_dialog"] = json!({
                        "layout": "document",
                        "title": offer.codec.title(),
                        "body": offer.agreement,
                        "close_label": text("Cancel"),
                        "command": {"action": "desktop_codec_cancel"},
                        "choices": [{
                            "label": text("Agree and Download"),
                            "command": {"action": "desktop_codec_accept"}
                        }]
                    });
                    self.offer = Some(offer);
                }
                Ok(None) => {}
                Err(error) => {
                    document["async_dialog"] = json!({
                        "title": text("Codec installation"),
                        "body": error,
                        "close_label": text("Close")
                    });
                }
            }
        }
        let Some(groups) = document["controls"]
            .as_array_mut()
            .and_then(|pages| {
                pages
                    .iter_mut()
                    .find(|page| page["id"] == "preferences:integrations")
            })
            .and_then(|page| page["controls"].as_array_mut())
        else {
            return;
        };
        let busy = self.task.is_some() || self.offer.is_some();
        let mut controls: Vec<_> = Codec::ALL.into_iter().filter(|codec| {
            cfg!(target_os = "linux") || *codec == Codec::Red
        }).map(|codec| {
            let installed = codec.installed();
            let enabled = !busy && codec.directory().is_some() && (installed || !base.is_empty());
            if codec == Codec::Blackmagic {
                let (vendor_label, vendor_command) = if installed {
                    (
                        "Blackmagic".to_owned(),
                        json!({"action": "desktop_codec_enable", "codec": codec.extension(), "value": true}),
                    )
                } else {
                    (
                        format!("Blackmagic ({})", text("Install")),
                        json!({"action": "desktop_codec_install", "codec": codec.extension()}),
                    )
                };
                let selected = usize::from(installed && codec.enabled());
                let display = if selected == 1 {
                    vendor_label.as_str()
                } else {
                    "libcodec"
                };
                json!({
                    "widget": "choice",
                    "label": codec.title(),
                    "enabled": enabled,
                    "selected_index": selected,
                    "display": display,
                    "choices": [
                        {
                            "label": "libcodec",
                            "command": {"action": "desktop_codec_enable", "codec": codec.extension(), "value": false}
                        },
                        {
                            "label": vendor_label,
                            "command": vendor_command,
                            "transient": !installed
                        }
                    ]
                })
            } else if installed {
                json!({
                    "widget": "toggle", "label": codec.title(), "enabled": enabled,
                    "selected": codec.enabled(),
                    "command": {"action": "desktop_codec_enable", "codec": codec.extension()}
                })
            } else {
                json!({
                    "widget": "button",
                    "label": text("Install"),
                    "subtitle": codec.title(),
                    "enabled": enabled,
                    "command": {"action": "desktop_codec_install", "codec": codec.extension()}
                })
            }
        }).collect();
        if self.task.is_some() {
            controls.push(json!({"widget": "loading", "label": text("Preparing codec…")}));
        }
        let mut group =
            json!({"widget": "group", "label": text("Nonfree Codecs"), "controls": controls});
        shrimply_components_core::presentation::normalize_control(
            &mut group,
            "settings:nonfree-codecs",
        );
        groups.push(group);
    }

    pub(super) fn apply(&mut self, action: &str, request: &Value) -> Result<(), String> {
        let base = packages::remote().ok_or("Codec downloads are unavailable")?;
        let codec = || {
            request["codec"]
                .as_str()
                .and_then(Codec::for_extension)
                .ok_or("Unknown vendor codec")
        };
        match action {
            "desktop_codec_install" if self.task.is_none() && self.offer.is_none() => {
                let codec = codec()?;
                self.task = Some(Task::Fetch(start(move || fetch_offer(&base, codec))));
            }
            "desktop_codec_cancel" => self.offer = None,
            "desktop_codec_accept" if self.task.is_none() => {
                let offer = self.offer.take().ok_or("No codec agreement is open")?;
                self.task = Some(Task::Install(start(move || install(&base, offer))));
            }
            "desktop_codec_enable" => {
                let codec = codec()?;
                let enabled = request["value"]
                    .as_bool()
                    .ok_or("Codec setting is required")?;
                if enabled && !codec.installed() {
                    return Err("Install the codec before enabling it".into());
                }
                if codec.installed() {
                    codec
                        .set_enabled(enabled)
                        .map_err(|error| error.to_string())?;
                }
            }
            _ => return Err("Codec action is unavailable".into()),
        }
        Ok(())
    }
}

fn start<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Receiver<Result<T, String>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

fn download(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client.get(url).send().map_err(|error| error.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(text("This codec package is not available for download.").into_owned());
    }
    let mut bytes = Vec::new();
    response
        .error_for_status()
        .map_err(|error| error.to_string())?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("Codec download exceeded its expected size".into());
    }
    Ok(bytes)
}

fn fetch_offer(base: &str, codec: Codec) -> Result<Offer, String> {
    let bytes = download(
        &format!("{base}/{}.json", codec.download_name()),
        MAX_METADATA_BYTES,
    )?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let agreement = manifest["agreement"]
        .as_str()
        .filter(|value| !value.trim().is_empty());
    let checksum = manifest["sha256"]
        .as_str()
        .filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let size = manifest["size"]
        .as_u64()
        .filter(|size| (1..=MAX_ARCHIVE_BYTES).contains(size));
    match (agreement, checksum, size) {
        (Some(agreement), Some(checksum), Some(size)) => Ok(Offer {
            codec,
            agreement: agreement.to_owned(),
            checksum: checksum.to_ascii_lowercase(),
            size,
        }),
        _ => Err("The codec package metadata is invalid".into()),
    }
}

fn install(base: &str, offer: Offer) -> Result<(), String> {
    let bytes = download(
        &format!(
            "{base}/{}-{}.zip",
            offer.codec.download_name(),
            offer.checksum
        ),
        offer.size,
    )?;
    let checksum: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if bytes.len() as u64 != offer.size || checksum != offer.checksum {
        return Err("The codec download checksum did not match".into());
    }
    let codec = offer.codec;
    let directory = codec
        .directory()
        .ok_or("Codec installation directory is unavailable")?;
    let parent = directory
        .parent()
        .ok_or("Codec installation directory is invalid")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let stage = tempfile::tempdir_in(parent).map_err(|error| error.to_string())?;
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let mut remaining = MAX_UNPACKED_BYTES;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let path = stage
            .path()
            .join(entry.enclosed_name().ok_or("Invalid codec archive path")?);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        } else {
            remaining = remaining
                .checked_sub(entry.size())
                .ok_or("Codec archive exceeded its expected unpacked size")?;
            let parent = path.parent().ok_or("Invalid codec archive path")?;
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            let mut file = fs::File::create_new(path).map_err(|error| error.to_string())?;
            io::copy(&mut entry, &mut file).map_err(|error| error.to_string())?;
        }
    }
    if !codec.has_runtime(stage.path()) {
        return Err("The archive is missing the codec adapter or runtime".into());
    }
    let agreement = fs::read_to_string(stage.path().join("END-USER-LICENSE.txt"))
        .map_err(|error| error.to_string())?;
    if agreement != offer.agreement {
        return Err("The codec archive agreement did not match".into());
    }
    fs::write(stage.path().join("enabled"), []).map_err(|error| error.to_string())?;
    fs::rename(stage.path(), directory).map_err(|error| error.to_string())
}
