use std::path::Path;

use shrimply_i18n::text;
use shrimply_trust_core::{Entry, Kind};

use crate::{
    PreferencePage,
    remote::{
        ControlKind, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup,
        SettingsListRow, SettingsNotice, SettingsPage, SettingsRow, SourcePicker, TrustCommand,
        TrustKind,
    },
};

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
    pub(super) fn decorate(&self, document: &mut SettingsDocument) {
        if let Some((id, kind)) = &self.pending {
            document.source_picker = Some(SourcePicker {
                title: text("Add trusted source").into_owned(),
                accept_label: text("Trust").into_owned(),
                folder: *kind == Some(Kind::Folder),
                mixed: kind.is_none(),
                complete: SettingsCommand::Trust(TrustCommand::Add {
                    picker: id.clone(),
                    retry_on_error: false,
                }),
                cancel: SettingsCommand::Trust(TrustCommand::Cancel(id.clone())),
            });
        }
        document.dialog = self.dialog.clone();
    }

    fn verify_picker(&self, picker: &str) -> Result<Option<Kind>, String> {
        let (id, expected) = self.pending.as_ref().ok_or("The source picker is closed")?;
        if picker != id {
            return Err("The source picker changed".into());
        }
        Ok(*expected)
    }

    pub(super) fn close_dialog(&mut self) {
        self.dialog = None;
    }

    pub(super) fn has_overlay(&self) -> bool {
        self.pending.is_some() || self.dialog.is_some()
    }

    pub(super) fn apply(
        &mut self,
        command: &TrustCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        match command {
            TrustCommand::Pick(kind) => {
                self.pending = Some((uuid::Uuid::new_v4().to_string(), kind.map(to_kind)));
            }
            TrustCommand::Cancel(picker) => {
                self.verify_picker(picker)?;
                self.pending = None;
            }
            TrustCommand::Add {
                picker,
                retry_on_error,
            } => {
                let expected = self.verify_picker(picker)?;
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
                if expected.is_some_and(|e| e != selected) {
                    return Err("The selected source changed type".into());
                }
                shrimply_trust_core::approve_source(path, selected)?;
                self.pending = None;
            }
            TrustCommand::Remove { kind, path_bytes } => {
                shrimply_trust_core::remove(&find_entry(*kind, path_bytes)?)?;
            }
            TrustCommand::Info { kind, path_bytes } => {
                let p = find_entry(*kind, path_bytes)?.presentation();
                self.dialog = Some(SettingsNotice {
                    title: p.title,
                    body: p.body,
                    close_label: p.close_label,
                    document_layout: false,
                    command: Some(SettingsCommand::CloseDialog),
                    choices: Vec::new(),
                });
            }
            TrustCommand::Show { kind, path_bytes } => {
                find_entry(*kind, path_bytes)?;
            }
        }
        Ok(())
    }

    pub(super) fn page(&self) -> SettingsPage {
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
                        let bytes = path.as_os_str().as_encoded_bytes().to_vec();
                        SettingsListRow {
                            label: path.to_string_lossy().into_owned(),
                            suffix_icon: icon.to_owned(),
                            enabled: true,
                            actions: [
                                (
                                    "Info",
                                    SettingsCommand::Trust(TrustCommand::Info {
                                        kind: trust_kind,
                                        path_bytes: bytes.clone(),
                                    }),
                                ),
                                (
                                    "Show in File Manager",
                                    SettingsCommand::Trust(TrustCommand::Show {
                                        kind: trust_kind,
                                        path_bytes: bytes.clone(),
                                    }),
                                ),
                                (
                                    "Remove",
                                    SettingsCommand::Trust(TrustCommand::Remove {
                                        kind: trust_kind,
                                        path_bytes: bytes,
                                    }),
                                ),
                            ]
                            .into_iter()
                            .map(|(label, cmd)| SettingsAction::command(text(label), cmd))
                            .collect(),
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
                    SettingsCommand::Trust(TrustCommand::Pick(None)),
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
        .find(|e| e.kind == kind && e.path.as_os_str().as_encoded_bytes() == path_bytes)
        .ok_or_else(|| "The trusted source changed".into())
}
