use super::desktop::AsyncTask;
use crate::remote::{
    ControlKind, CopilotCommand, CopilotLogin, CopilotNotice, DesktopCommand, SettingsAction,
    SettingsCommand, SettingsGroup, SettingsRow,
};
use shrimply_components_nori::{
    copilot::{
        self,
        client::{Account, Client, with_client},
    },
    presentation,
};
use shrimply_i18n::text;

const PACKAGES: &[(&str, &str, &str, u64, &str)] = &[
    (
        "linux",
        "aarch64",
        "@github/copilot-language-server-linux-arm64",
        138_758_404,
        "957bc49256c9ce50505cb2ae6a2c3d25c9db9e3d2e3fcf5bde99c7cd2af7b2da",
    ),
    (
        "linux",
        "x86_64",
        "@github/copilot-language-server-linux-x64",
        143_756_173,
        "282e867f822c4d6530f9103fafc122721e755512291540507c3d33ba7168b376",
    ),
    (
        "macos",
        "aarch64",
        "@github/copilot-language-server-darwin-arm64",
        137_698_615,
        "23c553e1e11ba9bdbe3c7d0db84d5e37b8836c9e2a04f83c6ff0561d1c1a8098",
    ),
    (
        "macos",
        "x86_64",
        "@github/copilot-language-server-darwin-x64",
        143_155_494,
        "96e5972ca2bb87435d47b08acf26168f153e9af54c5b47d6a1d29942c1f12966",
    ),
    (
        "windows",
        "aarch64",
        "@github/copilot-language-server-win32-arm64",
        127_764_980,
        "c6e01401da60c6ca306ced46dfc938dec131b21e9f66ab6ef6608dd333a767bb",
    ),
    (
        "windows",
        "x86_64",
        "@github/copilot-language-server-win32-x64",
        131_648_749,
        "45b00443033e04d93591e748e470cfdef7ee2df73e719869cfbe903844b7a3bf",
    ),
];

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

pub(super) fn cancel_login(login: u64) {
    with_client(|c| {
        if owns_login(c, login) {
            c.cancel_login();
        }
    });
}

pub(super) fn state(login: u64) -> Option<CopilotLogin> {
    with_client(|client| {
        owns_login(client, login).then(|| CopilotLogin {
            login,
            browser: client.browser_url().map(str::to_owned),
            instruction: text("Enter this one-time code in the browser.").into_owned(),
            copy_label: text("Copy Code").into_owned(),
            browser_label: text("Open GitHub").into_owned(),
            code: client.device_code().map(|c| c.code.clone()),
            browser_link: client.device_code().and_then(|c| c.browser_link.clone()),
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
                            SettingsCommand::Desktop(DesktopCommand::Copilot(
                                CopilotCommand::Message {
                                    login,
                                    id: id.clone(),
                                    choice: Some(index),
                                },
                            )),
                        ))
                    })
                    .collect(),
                close_command: SettingsCommand::Desktop(DesktopCommand::Copilot(
                    CopilotCommand::Message {
                        login,
                        id: id.clone(),
                        choice: None,
                    },
                )),
            }),
        })
    })
}

fn package() -> Option<shrimply_npm::Binary> {
    let &(_, _, package, archive_bytes, sha256) = PACKAGES
        .iter()
        .find(|&&(os, arch, ..)| os == std::env::consts::OS && arch == std::env::consts::ARCH)?;
    Some(shrimply_npm::Binary {
        package,
        version: "1.580.1",
        archive_bytes,
        sha256,
    })
}

#[derive(Default)]
pub(super) struct Settings {
    installing: AsyncTask<()>,
    error: Option<String>,
    account: Account,
    notice: bool,
    device_code: bool,
}

impl Settings {
    pub(super) fn pending(&self, login_active: bool) -> bool {
        self.installing.pending()
            || login_active
            || with_client(|c| {
                matches!(
                    c.account(),
                    Account::Restoring | Account::LoggingIn | Account::LoggingOut
                )
            })
    }

    pub(super) fn installing_ready(&self) -> bool {
        self.installing.is_ready()
    }

    pub(super) fn poll_install(&mut self) {
        if let Some(result) = self.installing.poll() {
            self.error = result.err();
        }
    }

    pub(super) fn ready(&self, integrations_visible: bool, login: Option<u64>) -> bool {
        (integrations_visible || login.is_some())
            && with_client(|c| {
                login.is_some_and(|id| !owns_login(c, id) || c.browser_url().is_some())
                    || (integrations_visible
                        && (self.account != c.account()
                            || self.notice != c.message().is_some()
                            || self.device_code != c.device_code().is_some()))
            })
    }

    pub(super) fn apply(
        &mut self,
        command: &CopilotCommand,
        active_login: &mut Option<u64>,
    ) -> Result<(), String> {
        match command {
            CopilotCommand::Install => {
                let config = config_directory();
                if !self.installing.pending() && copilot::executable(&config).is_none() {
                    let pkg = package().ok_or("Copilot is unavailable on this platform.")?;
                    self.error = None;
                    self.installing.start(move || {
                        pkg.install(&copilot::install_path(&config))
                            .map_err(|e| e.to_string())
                    });
                }
            }
            CopilotCommand::Login => {
                *active_login = with_client(|c| c.log_in(&config_directory()))?.or(*active_login);
            }
            CopilotCommand::BrowserOpened { login, success } if *active_login == Some(*login) => {
                with_client(|c| {
                    if owns_login(c, *login) {
                        c.browser_opened(*success)
                    }
                });
            }
            CopilotCommand::Message { login, id, choice } if *active_login == Some(*login) => {
                with_client(|c| {
                    if owns_login(c, *login) {
                        c.answer_message(id, *choice)
                    } else {
                        Ok(())
                    }
                })?;
            }
            CopilotCommand::Cancel(login) => cancel_login(*login),
            CopilotCommand::Logout => with_client(Client::log_out)?,
            CopilotCommand::SetInline(value) => with_client(|c| c.set_inline_enabled(*value))?,
            CopilotCommand::BrowserOpened { .. } | CopilotCommand::Message { .. } => {}
        }
        Ok(())
    }

    pub(super) fn settings_group(&mut self) -> SettingsGroup {
        with_client(|client| {
            self.account = client.account();
            self.notice = client.message().is_some();
            self.device_code = client.device_code().is_some();
            let row = if self.installing.pending() {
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
                            SettingsCommand::Desktop(DesktopCommand::Copilot(
                                CopilotCommand::Install,
                            )),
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
                    Account::LoggedOut | Account::Restoring => {
                        SettingsCommand::Desktop(DesktopCommand::Copilot(CopilotCommand::Login))
                    }
                    Account::LoggingIn => SettingsCommand::Desktop(DesktopCommand::Copilot(
                        CopilotCommand::Cancel(client.generation()),
                    )),
                    Account::LoggedIn | Account::LoggingOut => {
                        SettingsCommand::Desktop(DesktopCommand::Copilot(CopilotCommand::Logout))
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
                        command: SettingsCommand::Desktop(DesktopCommand::Copilot(
                            CopilotCommand::SetInline(!enabled),
                        )),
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
