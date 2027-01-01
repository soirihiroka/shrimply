use std::path::{Path, PathBuf};

use async_channel::{Receiver, TryRecvError};

use shrimply_i18n::text;

use crate::{
    self as app_settings, SharedSettings,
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
struct BinarySlot {
    picker: bool,
    task: AsyncTask<PathBuf>,
    error: Option<String>,
}

struct BinaryGroupSpec {
    group_label: &'static str,
    row_label: &'static str,
    picker_title: &'static str,
    checking_label: &'static str,
    error_label: &'static str,
    pick: DesktopCommand,
    cancel: DesktopCommand,
    clear: DesktopCommand,
    set: DesktopCommand,
}

impl BinarySlot {
    fn poll_apply(&mut self, store: &SharedSettings, apply: fn(&SharedSettings, Option<PathBuf>)) {
        if let Some(result) = self.task.poll() {
            match result {
                Ok(path) => apply(store, Some(path)),
                Err(error) => self.error = Some(error),
            }
        }
    }

    fn decorate_picker(&self, document: &mut SettingsDocument, spec: &BinaryGroupSpec) {
        if self.picker {
            document.source_picker = Some(SourcePicker {
                title: text(spec.picker_title).into_owned(),
                accept_label: String::new(),
                folder: false,
                mixed: false,
                complete: SettingsCommand::Desktop(spec.set.clone()),
                cancel: SettingsCommand::Desktop(spec.cancel.clone()),
            });
        }
    }

    fn decorate_group(
        &self,
        groups: &mut [SettingsGroup],
        binary: Option<&Path>,
        spec: &BinaryGroupSpec,
    ) {
        let group_label = text(spec.group_label);
        let Some(group) = groups.iter_mut().find(|g| g.label == group_label.as_ref()) else {
            return;
        };
        let subtitle = binary.map_or_else(
            || text("Not configured").into_owned(),
            |p| p.display().to_string(),
        );
        let ready = !self.task.pending();
        let (label, command) = if binary.is_some() {
            ("Clear", SettingsCommand::Desktop(spec.clear.clone()))
        } else {
            ("Choose…", SettingsCommand::Desktop(spec.pick.clone()))
        };
        let mut rows = vec![SettingsRow::actions(
            text(spec.row_label),
            subtitle,
            vec![SettingsAction::command(text(label), command).enabled(ready)],
        )];
        if !ready {
            rows.push(SettingsRow::loading(spec.checking_label));
        }
        if let Some(error) = &self.error {
            rows.push(SettingsRow::text(text(spec.error_label), error));
        }
        group.rows = rows;
    }
}

fn blender_spec() -> BinaryGroupSpec {
    BinaryGroupSpec {
        group_label: "Blender",
        row_label: "Blender Binary",
        picker_title: "Choose Blender Binary",
        checking_label: "Checking Blender…",
        error_label: "Could not configure Blender",
        pick: DesktopCommand::BlenderPick,
        cancel: DesktopCommand::BlenderCancel,
        clear: DesktopCommand::BlenderClear,
        set: DesktopCommand::BlenderSet,
    }
}

fn chrome_spec() -> BinaryGroupSpec {
    BinaryGroupSpec {
        group_label: "Browser",
        row_label: "Browser Binary",
        picker_title: "Choose Browser Binary",
        checking_label: "Checking browser…",
        error_label: "Could not configure browser",
        pick: DesktopCommand::ChromePick,
        cancel: DesktopCommand::ChromeCancel,
        clear: DesktopCommand::ChromeClear,
        set: DesktopCommand::ChromeSet,
    }
}

#[derive(Default)]
pub(super) struct Settings {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    nonfree: super::nonfree::Settings,
    blender: BinarySlot,
    chrome: BinarySlot,
    copilot_login: Option<u64>,
    copilot: super::copilot::Settings,
    cli: AsyncTask<Option<String>>,
    cli_status: Option<Result<Option<String>, String>>,
}

impl Settings {
    pub(super) fn has_overlay(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.has_overlay() {
            return true;
        }
        self.blender.picker || self.chrome.picker || self.copilot_login.is_some()
    }

    pub(super) fn close(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.close();
        if let Some(login) = self.copilot_login.take() {
            super::copilot::cancel_login(login);
        }
        self.blender.picker = false;
        self.chrome.picker = false;
    }

    pub(super) fn pending(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.pending() {
            return true;
        }
        self.blender.task.pending()
            || self.chrome.task.pending()
            || self.cli.pending()
            || self.copilot.pending(self.copilot_login.is_some())
    }

    pub(super) fn has_ready_tasks(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.ready() {
            return true;
        }
        self.blender.task.is_ready()
            || self.chrome.task.is_ready()
            || self.cli.is_ready()
            || self.copilot.installing_ready()
    }

    pub(super) fn poll_changes(&self, integrations_visible: bool) -> bool {
        self.has_ready_tasks() || self.copilot.ready(integrations_visible, self.copilot_login)
    }

    pub(super) fn decorate(&mut self, store: &SharedSettings, document: &mut SettingsDocument) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.decorate(document);
        self.copilot.poll_install();
        self.blender
            .poll_apply(store, app_settings::apply_blender_binary);
        self.chrome
            .poll_apply(store, app_settings::apply_chrome_binary);
        if let Some(result) = self.cli.poll() {
            self.cli_status = Some(result);
        }
        let blender = blender_spec();
        let chrome = chrome_spec();
        self.blender.decorate_picker(document, &blender);
        self.chrome.decorate_picker(document, &chrome);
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
        let snap = app_settings::snapshot(store);
        self.blender
            .decorate_group(&mut page.groups, snap.blender_binary.as_deref(), &blender);
        self.chrome
            .decorate_group(&mut page.groups, snap.chrome_binary.as_deref(), &chrome);
        page.groups.push(self.copilot.settings_group());
        if app_settings::cli::managed_by_windows() {
            return;
        }
        if self.cli_status.is_none() && !self.cli.pending() {
            self.check_cli(false);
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
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedSettings,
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
            D::CliInstall if !self.cli.pending() && !app_settings::cli::managed_by_windows() => {
                self.check_cli(true)
            }
            D::BlenderPick if !self.blender.task.pending() => {
                self.chrome.picker = false;
                self.blender.picker = true;
            }
            D::BlenderCancel => self.blender.picker = false,
            D::BlenderClear if !self.blender.task.pending() => {
                self.blender.error = None;
                app_settings::apply_blender_binary(store, None);
            }
            D::BlenderSet if self.blender.picker && !self.blender.task.pending() => {
                self.blender.picker = false;
                self.blender.error = None;
                let path = path.ok_or("Blender binary is required")?.to_owned();
                self.blender
                    .task
                    .start(move || app_settings::validate_blender_binary(&path));
            }
            D::ChromePick if !self.chrome.task.pending() => {
                self.blender.picker = false;
                self.chrome.picker = true;
            }
            D::ChromeCancel => self.chrome.picker = false,
            D::ChromeClear if !self.chrome.task.pending() => {
                self.chrome.error = None;
                app_settings::apply_chrome_binary(store, None);
            }
            D::ChromeSet if self.chrome.picker && !self.chrome.task.pending() => {
                self.chrome.picker = false;
                self.chrome.error = None;
                let path = path.ok_or("Browser binary is required")?.to_owned();
                self.chrome
                    .task
                    .start(move || app_settings::validate_chrome_binary(&path));
            }
            D::CliInstall
            | D::BlenderPick
            | D::BlenderClear
            | D::BlenderSet
            | D::ChromePick
            | D::ChromeClear
            | D::ChromeSet => {
                return Err("Settings action is unavailable".into());
            }
        }
        Ok(())
    }

    fn check_cli(&mut self, install: bool) {
        self.cli
            .start(move || app_settings::cli::configure(install));
    }
}
