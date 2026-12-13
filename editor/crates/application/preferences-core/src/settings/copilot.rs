use super::desktop;
use crate::remote::{
    ControlKind, CopilotLogin, CopilotNotice, SettingsAction, SettingsCommand, SettingsGroup,
    SettingsRow,
};
use serde_json::Value;
use shrimply_components_core::{
    copilot::{
        self,
        client::{Account, Client, with_client},
    },
    presentation,
};
use shrimply_i18n::text;

fn config_directory() -> std::path::PathBuf {
    shrimply_path_core::config_directory().join("copilot")
}

pub fn poll() {
    with_client(|client| {
        client.restore_once(config_directory);
        client.poll();
    });
}

fn owns_login(client: &Client, login: u64) -> bool {
    client.account() == Account::LoggingIn && client.generation() == login
}

pub(super) fn state(login: u64) -> Option<CopilotLogin> {
    with_client(|client| {
        owns_login(client, login).then(|| CopilotLogin {
            login,
            browser: client.browser_url().map(str::to_owned),
            instruction: text("Enter this one-time code in the browser.").into_owned(),
            copy_label: text("Copy Code").into_owned(),
            browser_label: text("Open GitHub").into_owned(),
            code: client.device_code().map(|code| code.code.clone()),
            browser_link: client
                .device_code()
                .and_then(|code| code.browser_link.clone()),
            notice: client.message().map(|(id, message)| CopilotNotice {
                body: message["message"].as_str().unwrap_or_default().to_owned(),
                close_label: text("Close").into_owned(),
                choices: message["actions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        Some(SettingsAction::command(
                            item["title"].as_str()?,
                            SettingsCommand::DesktopCopilotMessage {
                                login,
                                id: id.clone(),
                                choice: Some(index),
                            },
                        ))
                    })
                    .collect(),
                close_command: SettingsCommand::DesktopCopilotMessage {
                    login,
                    id: id.clone(),
                    choice: None,
                },
            }),
        })
    })
}

pub(super) fn browser_opened(login: u64, success: bool) {
    with_client(|c| {
        if owns_login(c, login) {
            c.browser_opened(success);
        }
    });
}

pub(super) fn cancel_login(login: u64) {
    with_client(|c| {
        if owns_login(c, login) {
            c.cancel_login();
        }
    });
}

pub(super) fn answer_message(login: u64, id: &Value, choice: Option<usize>) -> Result<(), String> {
    with_client(|c| {
        if owns_login(c, login) {
            c.answer_message(id, choice)?;
        }
        Ok(())
    })
}

pub(super) fn set_inline_enabled(value: bool) -> Result<(), String> {
    with_client(|c| c.set_inline_enabled(value))
}

pub(super) fn log_in() -> Result<Option<u64>, String> {
    with_client(|c| c.log_in(&config_directory()))
}

pub(super) fn log_out() -> Result<(), String> {
    with_client(Client::log_out)
}

fn package() -> Option<shrimply_npm::Binary> {
    use std::env::consts::{ARCH, OS};
    let (package, archive_bytes, sha256) = match (OS, ARCH) {
        ("linux", "aarch64") => (
            "@github/copilot-language-server-linux-arm64",
            138_758_404,
            "957bc49256c9ce50505cb2ae6a2c3d25c9db9e3d2e3fcf5bde99c7cd2af7b2da",
        ),
        ("linux", "x86_64") => (
            "@github/copilot-language-server-linux-x64",
            143_756_173,
            "282e867f822c4d6530f9103fafc122721e755512291540507c3d33ba7168b376",
        ),
        ("macos", "aarch64") => (
            "@github/copilot-language-server-darwin-arm64",
            137_698_615,
            "23c553e1e11ba9bdbe3c7d0db84d5e37b8836c9e2a04f83c6ff0561d1c1a8098",
        ),
        ("macos", "x86_64") => (
            "@github/copilot-language-server-darwin-x64",
            143_155_494,
            "96e5972ca2bb87435d47b08acf26168f153e9af54c5b47d6a1d29942c1f12966",
        ),
        ("windows", "aarch64") => (
            "@github/copilot-language-server-win32-arm64",
            127_764_980,
            "c6e01401da60c6ca306ced46dfc938dec131b21e9f66ab6ef6608dd333a767bb",
        ),
        ("windows", "x86_64") => (
            "@github/copilot-language-server-win32-x64",
            131_648_749,
            "45b00443033e04d93591e748e470cfdef7ee2df73e719869cfbe903844b7a3bf",
        ),
        _ => return None,
    };
    Some(shrimply_npm::Binary {
        package,
        version: "1.580.1",
        archive_bytes,
        sha256,
    })
}

#[derive(Default)]
pub(super) struct Settings {
    installing: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    error: Option<String>,
    account: Account,
    notice: bool,
}

impl Settings {
    pub(super) fn pending(&self) -> bool {
        self.installing.is_some()
            || with_client(|client| {
                self.account != client.account()
                    || client.browser_url().is_some()
                    || self.notice != client.message().is_some()
            })
    }

    pub(super) fn install(&mut self) -> Result<(), String> {
        let config = config_directory();
        if self.installing.is_some() || copilot::executable(&config).is_some() {
            return Ok(());
        }
        let package = package().ok_or("Copilot is unavailable on this platform.")?;
        self.error = None;
        self.installing = Some(desktop::start(move || {
            package
                .install(&copilot::install_path(&config))
                .map_err(|e| e.to_string())
        }));
        Ok(())
    }

    pub(super) fn settings_group(&mut self) -> SettingsGroup {
        if let Some(result) = self.installing.as_ref().and_then(desktop::poll) {
            self.installing = None;
            self.error = result.err();
        }
        with_client(|client| {
            self.account = client.account();
            self.notice = client.message().is_some();
            let row = if self.installing.is_some() {
                SettingsRow::loading("Installing Copilot language server…")
            } else if self.account == Account::LoggedOut
                && copilot::executable(&config_directory()).is_none()
            {
                let label = text("Language Server");
                match package() {
                    Some(pkg) => SettingsRow::actions(
                        label,
                        format!(
                            "npm · {} · {}",
                            pkg.version,
                            presentation::format_bytes(pkg.archive_bytes)
                        ),
                        vec![SettingsAction::command(
                            text("Install"),
                            SettingsCommand::DesktopCopilotInstall,
                        )],
                    ),
                    None => SettingsRow::text(
                        label,
                        text("Install copilot-language-server on your PATH."),
                    ),
                }
            } else {
                self.error = None;
                let account = client.account();
                let command = match account {
                    Account::LoggedOut | Account::Restoring => SettingsCommand::DesktopCopilotLogin,
                    Account::LoggingIn => SettingsCommand::DesktopCopilotCancel {
                        login: client.generation(),
                    },
                    Account::LoggedIn | Account::LoggingOut => {
                        SettingsCommand::DesktopCopilotLogout
                    }
                };
                SettingsRow::actions(
                    text("Account"),
                    "",
                    vec![
                        SettingsAction::command(text(account.label()), command)
                            .enabled(account != Account::LoggingOut),
                    ],
                )
            };
            let mut rows = vec![row];
            if self.account == Account::LoggedIn {
                let enabled = client.enabled();
                rows.push(SettingsRow::new(
                    text("Inline Suggestions"),
                    ControlKind::Toggle {
                        selected: enabled,
                        command: SettingsCommand::DesktopCopilotSetInline { value: !enabled },
                    },
                ));
            }
            if let Some(error) = self.error.as_deref() {
                rows.push(SettingsRow::actions(
                    text("Installation failed"),
                    error,
                    Vec::new(),
                ));
            } else if let Some(error) = client.error() {
                rows.push(SettingsRow::text(text("GitHub Copilot"), error));
            }
            SettingsGroup {
                id: "settings:copilot",
                label: "GitHub Copilot".into(),
                header_action: None,
                rows,
            }
        })
    }
}
