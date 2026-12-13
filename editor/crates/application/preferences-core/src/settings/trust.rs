use crate::{
    PreferencePage,
    remote::{
        ControlKind, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup,
        SettingsListRow, SettingsNotice, SettingsPage, SettingsRow, SourcePicker, TrustKind,
    },
};
use shrimply_i18n::text;
use shrimply_trust_core::{Entry, Kind};
use std::path::Path;

fn to_kind(kind: TrustKind) -> Kind {
    match kind {
        TrustKind::File => Kind::File,
        TrustKind::Folder => Kind::Folder,
    }
}

#[derive(Default)]
pub(super) struct Sources {
    pending: Option<(String, Option<Kind>)>,
    dialog: Option<SettingsNotice>,
}

impl Sources {
    pub fn decorate(&self, document: &mut SettingsDocument) {
        if let Some((id, kind)) = &self.pending {
            document.source_picker = Some(SourcePicker {
                title: text("Add trusted source").into_owned(),
                accept_label: text("Trust").into_owned(),
                folder: *kind == Some(Kind::Folder),
                mixed: kind.is_none(),
                complete: SettingsCommand::TrustAdd {
                    picker: id.clone(),
                    retry_on_error: false,
                },
                cancel: SettingsCommand::TrustCancel { picker: id.clone() },
            });
        }
        document.dialog = self.dialog.clone();
    }

    pub fn apply(
        &mut self,
        command: &SettingsCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        match command {
            SettingsCommand::TrustPick { kind } => {
                self.pending = Some((uuid::Uuid::new_v4().to_string(), kind.map(to_kind)));
            }
            SettingsCommand::TrustCancel { picker } => {
                let (id, _) = self.pending.as_ref().ok_or("The source picker is closed")?;
                if picker != id {
                    return Err("The source picker changed".into());
                }
                self.pending = None;
            }
            SettingsCommand::TrustAdd {
                picker,
                retry_on_error,
            } => {
                let (id, expected) = self.pending.as_ref().ok_or("The source picker is closed")?;
                if picker != id {
                    return Err("The source picker changed".into());
                }
                let expected = *expected;
                if !retry_on_error {
                    self.pending = None;
                }
                let path = path.ok_or_else(|| {
                    text("Open the source project before trusting files in its managed copy.")
                        .into_owned()
                })?;
                let selected = if path.metadata().map_err(|e| e.to_string())?.is_dir() {
                    Kind::Folder
                } else {
                    Kind::File
                };
                if expected.is_some_and(|expected| expected != selected) {
                    return Err("The selected source changed type".into());
                }
                shrimply_trust_core::approve_source(path, selected)?;
                self.pending = None;
            }
            SettingsCommand::TrustRemove { kind, path_bytes } => {
                shrimply_trust_core::remove(&find_entry(*kind, path_bytes)?)?;
            }
            SettingsCommand::TrustInfo { kind, path_bytes } => {
                let presentation = find_entry(*kind, path_bytes)?.presentation();
                self.dialog = Some(SettingsNotice {
                    title: presentation.title,
                    body: presentation.body,
                    close_label: presentation.close_label,
                    document_layout: false,
                    command: Some(SettingsCommand::DialogClose),
                    choices: Vec::new(),
                });
            }
            SettingsCommand::TrustShow { kind, path_bytes } => {
                find_entry(*kind, path_bytes)?;
            }
            SettingsCommand::DialogClose => self.dialog = None,
            _ => return Err("Unknown trust action".into()),
        }
        Ok(())
    }

    pub fn page(&self) -> SettingsPage {
        let (rows, mut controls) = match shrimply_trust_core::entries() {
            Ok(entries) => (
                entries
                    .into_iter()
                    .map(|Entry { path, kind }| {
                        let (icon, _) = kind.icon_and_label();
                        let trust_kind = match kind {
                            Kind::File => TrustKind::File,
                            Kind::Folder => TrustKind::Folder,
                        };
                        let path_bytes = path.as_os_str().as_encoded_bytes().to_vec();
                        SettingsListRow {
                            label: path.to_string_lossy().into_owned(),
                            suffix_icon: icon.to_owned(),
                            enabled: true,
                            actions: vec![
                                SettingsAction::command(
                                    text("Info"),
                                    SettingsCommand::TrustInfo {
                                        kind: trust_kind,
                                        path_bytes: path_bytes.clone(),
                                    },
                                ),
                                SettingsAction::command(
                                    text("Show in File Manager"),
                                    SettingsCommand::TrustShow {
                                        kind: trust_kind,
                                        path_bytes: path_bytes.clone(),
                                    },
                                ),
                                SettingsAction::command(
                                    text("Remove"),
                                    SettingsCommand::TrustRemove {
                                        kind: trust_kind,
                                        path_bytes,
                                    },
                                ),
                            ],
                            ..Default::default()
                        }
                    })
                    .collect(),
                Vec::new(),
            ),
            Err(error) => (
                Vec::new(),
                vec![SettingsRow::text(
                    text("Could not read trusted locations"),
                    error,
                )],
            ),
        };
        controls.push(SettingsRow::new(
            "",
            ControlKind::List {
                kind: "trust",
                radio: false,
                actions_label: text("Source menu").into_owned(),
                rows,
                add: Some(SettingsAction::command(
                    text("Add source"),
                    SettingsCommand::TrustPick { kind: None },
                )),
            },
        ));
        SettingsPage::for_preference(
            PreferencePage::Trust,
            vec![SettingsGroup::new("Trusted sources", controls)],
        )
    }
}

fn find_entry(kind: TrustKind, path_bytes: &[u8]) -> Result<Entry, String> {
    let kind = to_kind(kind);
    shrimply_trust_core::entries()?
        .into_iter()
        .find(|entry| entry.kind == kind && entry.path.as_os_str().as_encoded_bytes() == path_bytes)
        .ok_or_else(|| "The trusted source changed".into())
}
