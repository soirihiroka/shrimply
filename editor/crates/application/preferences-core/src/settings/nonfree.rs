use super::desktop::{poll, start};
use crate::remote::{
    ControlKind, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup, SettingsNotice,
    SettingsRow,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use shrimply_codec_ipc::packages::{self, Codec};
use shrimply_i18n::text;
use std::{
    fs,
    io::{self, Cursor, Read},
    sync::mpsc::Receiver,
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

    pub(super) fn decorate(&mut self, document: &mut SettingsDocument) {
        let Some(base) = packages::remote() else {
            return;
        };
        let result = match self.task.as_ref() {
            Some(Task::Fetch(task)) => poll(task).map(|r| r.map(Some)),
            Some(Task::Install(task)) => poll(task).map(|r| r.map(|()| None)),
            None => None,
        };
        if let Some(result) = result {
            self.task = None;
            match result {
                Ok(Some(offer)) => {
                    document.async_dialog = Some(SettingsNotice {
                        title: offer.codec.title().to_owned(),
                        body: offer.agreement.clone(),
                        close_label: text("Cancel").into_owned(),
                        document_layout: true,
                        command: Some(SettingsCommand::DesktopCodecCancel),
                        choices: vec![SettingsAction::command(
                            text("Agree and Download"),
                            SettingsCommand::DesktopCodecAccept,
                        )],
                    });
                    self.offer = Some(offer);
                }
                Ok(None) => {}
                Err(error) => {
                    document.async_dialog = Some(SettingsNotice {
                        title: text("Codec installation").into_owned(),
                        body: error,
                        close_label: text("Close").into_owned(),
                        document_layout: false,
                        command: None,
                        choices: Vec::new(),
                    });
                }
            }
        }
        let Some(page) = document.page_mut("preferences:integrations") else {
            return;
        };
        let busy = self.task.is_some() || self.offer.is_some();
        let mut rows: Vec<_> = Codec::ALL
            .into_iter()
            .map(|codec| {
                let installed = codec.installed();
                let enabled =
                    !busy && codec.directory().is_some() && (installed || !base.is_empty());
                let ext = codec.extension().to_owned();
                if codec == Codec::Blackmagic {
                    let (vendor_label, vendor_cmd) = if installed {
                        (
                            "Blackmagic".to_owned(),
                            SettingsCommand::DesktopCodecEnable {
                                codec: ext.clone(),
                                value: true,
                            },
                        )
                    } else {
                        (
                            format!("Blackmagic ({})", text("Install")),
                            SettingsCommand::DesktopCodecInstall { codec: ext.clone() },
                        )
                    };
                    let selected = usize::from(installed && codec.enabled());
                    let display = if selected == 1 {
                        vendor_label.clone()
                    } else {
                        "libcodec".to_owned()
                    };
                    SettingsRow::new(
                        codec.title(),
                        ControlKind::Choice {
                            display,
                            selected: Some(selected),
                            choices: vec![
                                SettingsAction::command(
                                    "libcodec",
                                    SettingsCommand::DesktopCodecEnable {
                                        codec: ext,
                                        value: false,
                                    },
                                ),
                                SettingsAction::command(vendor_label, vendor_cmd),
                            ],
                        },
                    )
                    .enabled(enabled)
                } else if installed {
                    let active = codec.enabled();
                    SettingsRow::new(
                        codec.title(),
                        ControlKind::Toggle {
                            selected: active,
                            command: SettingsCommand::DesktopCodecEnable {
                                codec: ext,
                                value: !active,
                            },
                        },
                    )
                    .enabled(enabled)
                } else {
                    SettingsRow::actions(
                        codec.title(),
                        "",
                        vec![
                            SettingsAction::command(
                                text("Install"),
                                SettingsCommand::DesktopCodecInstall { codec: ext },
                            )
                            .enabled(enabled),
                        ],
                    )
                }
            })
            .collect();
        if self.task.is_some() {
            rows.push(SettingsRow::loading("Preparing codec…"));
        }
        page.groups.push(SettingsGroup::new("Nonfree Codecs", rows));
    }

    pub(super) fn apply(&mut self, command: &SettingsCommand) -> Result<(), String> {
        let base = packages::remote().ok_or("Codec downloads are unavailable")?;
        let lookup = |ext: &str| Codec::for_extension(ext).ok_or("Unknown vendor codec");
        match command {
            SettingsCommand::DesktopCodecInstall { codec }
                if self.task.is_none() && self.offer.is_none() =>
            {
                let codec = lookup(codec)?;
                self.task = Some(Task::Fetch(start(move || fetch_offer(&base, codec))));
            }
            SettingsCommand::DesktopCodecCancel => self.offer = None,
            SettingsCommand::DesktopCodecAccept if self.task.is_none() => {
                let offer = self.offer.take().ok_or("No codec agreement is open")?;
                self.task = Some(Task::Install(start(move || install(&base, offer))));
            }
            SettingsCommand::DesktopCodecEnable { codec, value } => {
                let codec = lookup(codec)?;
                if *value && !codec.installed() {
                    return Err("Install the codec before enabling it".into());
                }
                if codec.installed() {
                    codec.set_enabled(*value).map_err(|e| e.to_string())?;
                }
            }
            _ => return Err("Codec action is unavailable".into()),
        }
        Ok(())
    }
}

fn download(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(url).send().map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(text("This codec package is not available for download.").into_owned());
    }
    let mut bytes = Vec::new();
    response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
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
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let agreement = manifest["agreement"]
        .as_str()
        .filter(|v| !v.trim().is_empty());
    let checksum = manifest["sha256"]
        .as_str()
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()));
    let size = manifest["size"]
        .as_u64()
        .filter(|s| (1..=MAX_ARCHIVE_BYTES).contains(s));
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
        .map(|b| format!("{b:02x}"))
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
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut remaining = MAX_UNPACKED_BYTES;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let path = stage
            .path()
            .join(entry.enclosed_name().ok_or("Invalid codec archive path")?);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            remaining = remaining
                .checked_sub(entry.size())
                .ok_or("Codec archive exceeded its expected unpacked size")?;
            let parent = path.parent().ok_or("Invalid codec archive path")?;
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let mut file = fs::File::create_new(path).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut file).map_err(|e| e.to_string())?;
        }
    }
    if !codec.has_runtime(stage.path()) {
        return Err("The archive is missing the codec adapter or runtime".into());
    }
    let agreement =
        fs::read_to_string(stage.path().join("END-USER-LICENSE.txt")).map_err(|e| e.to_string())?;
    if agreement != offer.agreement {
        return Err("The codec archive agreement did not match".into());
    }
    fs::write(stage.path().join("enabled"), []).map_err(|e| e.to_string())?;
    fs::rename(stage.path(), directory).map_err(|e| e.to_string())
}
