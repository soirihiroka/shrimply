use std::{
    error::Error,
    fs,
    io::{self, Cursor},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use shrimply_codec_ipc::packages::{self, Codec};
use shrimply_i18n::text;

use super::desktop::AsyncTask;
use crate::remote::{
    CodecCommand, ControlKind, DesktopCommand, SettingsAction, SettingsCommand, SettingsDocument,
    SettingsGroup, SettingsNotice, SettingsRow,
};

const MAX_METADATA_BYTES: u64 = 64 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

type AnyResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Deserialize)]
struct Manifest {
    agreement: String,
    sha256: String,
    size: u64,
}

struct Offer {
    codec: Codec,
    agreement: String,
    checksum: String,
    size: u64,
}

#[derive(Default)]
pub(super) struct Settings {
    task: AsyncTask<Option<Offer>>,
    fetching: bool,
    offer: Option<Offer>,
}

impl Settings {
    pub(super) fn close(&mut self) {
        self.offer = None;
        if self.fetching {
            self.task.cancel();
            self.fetching = false;
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.task.pending()
    }

    pub(super) fn ready(&self) -> bool {
        self.task.is_ready()
    }

    pub(super) fn has_overlay(&self) -> bool {
        self.task.pending() || self.offer.is_some()
    }

    pub(super) fn decorate(&mut self, document: &mut SettingsDocument) {
        let Some(base) = packages::remote() else {
            return;
        };
        if let Some(result) = self.task.poll() {
            self.fetching = false;
            match result {
                Ok(Some(offer)) => {
                    document.async_dialog = Some(SettingsNotice {
                        title: offer.codec.title().to_owned(),
                        body: offer.agreement.clone(),
                        close_label: text("Cancel").into_owned(),
                        document_layout: true,
                        command: Some(SettingsCommand::Desktop(DesktopCommand::Codec(
                            CodecCommand::Cancel,
                        ))),
                        choices: vec![SettingsAction::command(
                            text("Agree and Download"),
                            SettingsCommand::Desktop(DesktopCommand::Codec(CodecCommand::Accept)),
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
        let busy = self.task.pending() || self.offer.is_some();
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
                            SettingsCommand::Desktop(DesktopCommand::Codec(CodecCommand::Enable {
                                codec: ext.clone(),
                                value: true,
                            })),
                        )
                    } else {
                        (
                            format!("Blackmagic ({})", text("Install")),
                            SettingsCommand::Desktop(DesktopCommand::Codec(CodecCommand::Install(
                                ext.clone(),
                            ))),
                        )
                    };
                    let selected = usize::from(installed && codec.enabled());
                    SettingsRow::new(
                        codec.title(),
                        ControlKind::Choice {
                            display: if selected == 1 {
                                vendor_label.clone()
                            } else {
                                "libcodec".to_owned()
                            },
                            selected: Some(selected),
                            choices: vec![
                                SettingsAction::command(
                                    "libcodec",
                                    SettingsCommand::Desktop(DesktopCommand::Codec(
                                        CodecCommand::Enable {
                                            codec: ext,
                                            value: false,
                                        },
                                    )),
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
                            command: SettingsCommand::Desktop(DesktopCommand::Codec(
                                CodecCommand::Enable {
                                    codec: ext,
                                    value: !active,
                                },
                            )),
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
                                SettingsCommand::Desktop(DesktopCommand::Codec(
                                    CodecCommand::Install(ext),
                                )),
                            )
                            .enabled(enabled),
                        ],
                    )
                }
            })
            .collect();
        if self.task.pending() {
            rows.push(SettingsRow::loading("Preparing codec…"));
        }
        page.groups.push(SettingsGroup::new("Nonfree Codecs", rows));
    }

    pub(super) fn apply(&mut self, command: &CodecCommand) -> Result<(), String> {
        let base = packages::remote().ok_or("Codec downloads are unavailable")?;
        let lookup = |ext: &str| Codec::for_extension(ext).ok_or("Unknown vendor codec");
        match command {
            CodecCommand::Install(codec) if !self.task.pending() && self.offer.is_none() => {
                let codec = lookup(codec)?;
                self.fetching = true;
                self.task.start_async(async move {
                    fetch_offer(&base, codec)
                        .await
                        .map(Some)
                        .map_err(|e| e.to_string())
                });
            }
            CodecCommand::Cancel => self.offer = None,
            CodecCommand::Accept if !self.task.pending() => {
                let offer = self.offer.take().ok_or("No codec agreement is open")?;
                self.fetching = false;
                self.task.start_async(async move {
                    install(&base, offer)
                        .await
                        .map(|()| None)
                        .map_err(|e| e.to_string())
                });
            }
            CodecCommand::Enable { codec, value } => {
                let codec = lookup(codec)?;
                if *value && !codec.installed() {
                    return Err("Install the codec before enabling it".into());
                }
                if codec.installed() {
                    codec.set_enabled(*value).map_err(|e| e.to_string())?;
                }
            }
            CodecCommand::Install(_) | CodecCommand::Accept => {
                return Err("Codec action is unavailable".into());
            }
        }
        Ok(())
    }
}

async fn download(url: &str, limit: u64) -> AnyResult<Vec<u8>> {
    static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        reqwest::Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180))
            .build()
            .expect("HTTPS codec download client")
    });
    let response = CLIENT.get(url).send().await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(text("This codec package is not available for download.")
            .into_owned()
            .into());
    }
    let response = response.error_for_status()?;
    Ok(shrimply_compute_client::read_limited(response, limit as usize).await?)
}

async fn fetch_offer(base: &str, codec: Codec) -> AnyResult<Offer> {
    let bytes = download(
        &format!("{base}/{}.json", codec.download_name()),
        MAX_METADATA_BYTES,
    )
    .await?;
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    if manifest.agreement.trim().is_empty()
        || manifest.sha256.len() != 64
        || !manifest.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=MAX_ARCHIVE_BYTES).contains(&manifest.size)
    {
        return Err("The codec package metadata is invalid".into());
    }
    Ok(Offer {
        codec,
        agreement: manifest.agreement,
        checksum: manifest.sha256.to_ascii_lowercase(),
        size: manifest.size,
    })
}

async fn install(base: &str, offer: Offer) -> AnyResult<()> {
    let bytes = download(
        &format!(
            "{base}/{}-{}.zip",
            offer.codec.download_name(),
            offer.checksum
        ),
        offer.size,
    )
    .await?;
    tokio::task::spawn_blocking(move || extract_install(offer, bytes))
        .await
        .map_err(|e| format!("Codec installer stopped: {e}"))??;
    Ok(())
}

fn extract_install(offer: Offer, bytes: Vec<u8>) -> AnyResult<()> {
    let checksum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.len() as u64 != offer.size || checksum != offer.checksum {
        return Err("The codec download checksum did not match".into());
    }
    let directory = offer
        .codec
        .directory()
        .ok_or("Codec installation directory is unavailable")?;
    let parent = directory
        .parent()
        .ok_or("Codec installation directory is invalid")?;
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut remaining = MAX_UNPACKED_BYTES;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let path = stage
            .path()
            .join(entry.enclosed_name().ok_or("Invalid codec archive path")?);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
        } else {
            remaining = remaining
                .checked_sub(entry.size())
                .ok_or("Codec archive exceeded its expected unpacked size")?;
            fs::create_dir_all(path.parent().ok_or("Invalid codec archive path")?)?;
            io::copy(&mut entry, &mut fs::File::create_new(path)?)?;
        }
    }
    if !offer.codec.has_runtime(stage.path()) {
        return Err("The archive is missing the codec adapter or runtime".into());
    }
    if fs::read_to_string(stage.path().join("END-USER-LICENSE.txt"))? != offer.agreement {
        return Err("The codec archive agreement did not match".into());
    }
    fs::write(stage.path().join("enabled"), [])?;
    fs::rename(stage.path(), directory)?;
    Ok(())
}
