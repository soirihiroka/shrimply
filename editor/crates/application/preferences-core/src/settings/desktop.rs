use std::path::{Path, PathBuf};

use async_channel::{Receiver, TryRecvError};

use shrimply_i18n::text;

use crate::{
    self as preferences, SharedPreferences,
    remote::{
        DesktopCommand, SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup,
        SettingsRow, SourcePicker,
    },
};

type TaskSlot<T> = (
    Receiver<Result<T, String>>,
    Option<tokio::task::AbortHandle>,
);

pub(super) struct AsyncTask<T>(Option<TaskSlot<T>>);

impl<T> Default for AsyncTask<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Drop for AsyncTask<T> {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl<T> AsyncTask<T> {
    pub(super) fn pending(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn is_ready(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|(rx, _)| !rx.is_empty() || rx.is_closed())
    }

    pub(super) fn cancel(&mut self) {
        if let Some((_, Some(abort))) = self.0.take() {
            abort.abort();
        }
    }

    pub(super) fn start(&mut self, work: impl FnOnce() -> Result<T, String> + Send + 'static)
    where
        T: Send + 'static,
    {
        self.cancel();
        let (tx, rx) = async_channel::bounded(1);
        shrimply_rpc::spawn_blocking(move || {
            let _ = tx.try_send(work());
        });
        self.0 = Some((rx, None));
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub(super) fn start_async(
        &mut self,
        work: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
    ) where
        T: Send + 'static,
    {
        self.cancel();
        let (tx, rx) = async_channel::bounded(1);
        let abort = shrimply_rpc::spawn(async move {
            let _ = tx.try_send(work.await);
        })
        .ok()
        .map(|handle| handle.abort_handle());
        self.0 = Some((rx, abort));
    }

    pub(super) fn poll(&mut self) -> Option<Result<T, String>> {
        let res = match self.0.as_ref()?.0.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Closed) => Err("Settings task stopped".into()),
        };
        self.0 = None;
        Some(res)
    }
}

#[derive(Default)]
pub(super) struct Settings {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    nonfree: super::nonfree::Settings,
    blender_picker: bool,
    copilot_login: Option<u64>,
    copilot: super::copilot::Settings,
    blender: AsyncTask<PathBuf>,
    cli: AsyncTask<Option<String>>,
    cli_status: Option<Result<Option<String>, String>>,
    error: Option<String>,
}

impl Settings {
    pub(super) fn has_overlay(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.has_overlay() {
            return true;
        }
        self.blender_picker || self.copilot_login.is_some()
    }

    pub(super) fn close(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.close();
        if let Some(login) = self.copilot_login.take() {
            super::copilot::cancel_login(login);
        }
        self.blender_picker = false;
    }

    pub(super) fn pending(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.pending() {
            return true;
        }
        self.blender.pending()
            || self.cli.pending()
            || self.copilot.pending(self.copilot_login.is_some())
    }

    pub(super) fn has_ready_tasks(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.ready() {
            return true;
        }
        self.blender.is_ready() || self.cli.is_ready() || self.copilot.installing_ready()
    }

    pub(super) fn poll_changes(&self, integrations_visible: bool) -> bool {
        self.has_ready_tasks() || self.copilot.ready(integrations_visible, self.copilot_login)
    }

    pub(super) fn decorate(&mut self, store: &SharedPreferences, document: &mut SettingsDocument) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.decorate(document);
        self.copilot.poll_install();
        if let Some(result) = self.blender.poll() {
            match result {
                Ok(path) => preferences::apply_blender_binary(store, Some(path)),
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.cli.poll() {
            self.cli_status = Some(result);
        }
        if self.blender_picker {
            document.source_picker = Some(SourcePicker {
                title: text("Choose Blender Binary").into_owned(),
                accept_label: String::new(),
                folder: false,
                mixed: false,
                complete: SettingsCommand::Desktop(DesktopCommand::BlenderSet),
                cancel: SettingsCommand::Desktop(DesktopCommand::BlenderCancel),
            });
        }
        super::copilot::poll();
        if let Some(login) = self.copilot_login {
            document.copilot_login = super::copilot::state(login);
            if document.copilot_login.is_none() {
                self.copilot_login = None;
            }
        }
        let Some(page) = document.page_mut("preferences:integrations") else {
            return;
        };
        if self.cli_status.is_none() && !self.cli.pending() {
            self.check_cli(false);
        }
        let binary = preferences::snapshot(store).blender_binary;
        let blender_label = text("Blender");
        if let Some(group) = page
            .groups
            .iter_mut()
            .find(|g| g.label == blender_label.as_ref())
        {
            let subtitle = binary.as_ref().map_or_else(
                || text("Not configured").into_owned(),
                |p| p.display().to_string(),
            );
            let ready = !self.blender.pending();
            let (label, command) = if binary.is_some() {
                (
                    "Clear",
                    SettingsCommand::Desktop(DesktopCommand::BlenderClear),
                )
            } else {
                (
                    "Choose…",
                    SettingsCommand::Desktop(DesktopCommand::BlenderPick),
                )
            };
            let mut rows = vec![SettingsRow::actions(
                text("Blender Binary"),
                subtitle,
                vec![SettingsAction::command(text(label), command).enabled(ready)],
            )];
            if !ready {
                rows.push(SettingsRow::loading("Checking Blender…"));
            }
            if let Some(error) = &self.error {
                rows.push(SettingsRow::text(
                    text("Could not configure Blender"),
                    error,
                ));
            }
            group.rows = rows;
        }
        let installed = self
            .cli_status
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(Option::as_deref);
        let status = match &self.cli_status {
            Some(Err(error)) => error,
            _ => installed.unwrap_or("shrimply"),
        };
        page.groups.insert(
            0,
            SettingsGroup::new(
                "Command Line",
                vec![SettingsRow::actions(
                    text("CLI"),
                    status,
                    vec![
                        SettingsAction::command(
                            text(if installed.is_some() {
                                "Overwrite"
                            } else {
                                "Install"
                            }),
                            SettingsCommand::Desktop(DesktopCommand::CliInstall),
                        )
                        .enabled(!self.cli.pending()),
                    ],
                )],
            ),
        );
        page.groups.push(self.copilot.settings_group());
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedPreferences,
        command: &DesktopCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        use DesktopCommand as D;
        match command {
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            D::Codec(codec) => self.nonfree.apply(codec)?,
            #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
            D::Codec(_) => return Err("Codec downloads are unavailable".into()),
            D::Copilot(copilot) => self.copilot.apply(copilot, &mut self.copilot_login)?,
            D::CliInstall if !self.cli.pending() => self.check_cli(true),
            D::BlenderPick if !self.blender.pending() => self.blender_picker = true,
            D::BlenderCancel => self.blender_picker = false,
            D::BlenderClear if !self.blender.pending() => {
                self.error = None;
                preferences::apply_blender_binary(store, None);
            }
            D::BlenderSet if self.blender_picker && !self.blender.pending() => {
                self.blender_picker = false;
                self.error = None;
                let path = path.ok_or("Blender binary is required")?.to_owned();
                self.blender
                    .start(move || preferences::validate_blender_binary(&path));
            }
            D::CliInstall | D::BlenderPick | D::BlenderClear | D::BlenderSet => {
                return Err("Settings action is unavailable".into());
            }
        }
        Ok(())
    }

    fn check_cli(&mut self, install: bool) {
        self.cli.start(move || preferences::cli::configure(install));
    }
}
