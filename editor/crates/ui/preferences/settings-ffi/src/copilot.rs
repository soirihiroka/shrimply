use super::desktop::{self, action_row};
use serde_json::{Value, json};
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

pub(super) fn state(login: u64) -> Option<Value> {
    with_client(|client| {
        owns_login(client, login).then(|| {
            json!({
                "browser":client.browser_url(),
                "browser_reply":{"action":"desktop_copilot_browser_opened","login":login},
                "cancel":{"action":"desktop_copilot_cancel","login":login},
                "title":text("Sign in to GitHub Copilot"),
                "instruction":text("Enter this one-time code in the browser."),
                "copy_label":text("Copy Code"),
                "copied_label":text("Code copied"),
                "browser_label":text("Open GitHub"),
                "cancel_label":text("Cancel"),
                "code":client.device_code().map(|code| &code.code),
                "browserLink":client.device_code().and_then(|code| code.browser_link.as_deref()),
            "notice":client.message().map(|(id, message)| json!({
                "id":[login,id],"title":"GitHub Copilot","body":message["message"],
                "close_label":text("Close"),
                "choices":message["actions"].as_array().into_iter().flatten().enumerate().filter_map(|(index, item)| {
                    Some(json!({"label":item["title"].as_str()?,
                        "command":{"action":"desktop_copilot_message","login":login,"id":id,"choice":index}}))
                }).collect::<Vec<_>>(),
                "command":{"action":"desktop_copilot_message","login":login,"id":id}
            }))
            })
        })
    })
}

fn owns_login(client: &Client, login: u64) -> bool {
    client.account() == Account::LoggingIn && client.generation() == login
}

pub(super) fn browser_opened(login: u64, success: bool) {
    with_client(|client| {
        if owns_login(client, login) {
            client.browser_opened(success);
        }
    });
}

pub(super) fn cancel_login(login: u64) {
    with_client(|client| {
        if owns_login(client, login) {
            client.cancel_login();
        }
    });
}

pub(super) fn answer_message(login: u64, id: &Value, choice: Option<usize>) -> Result<(), String> {
    with_client(|client| {
        if owns_login(client, login) {
            client.answer_message(id, choice)?;
        }
        Ok(())
    })
}

pub(super) fn set_inline_enabled(value: bool) -> Result<(), String> {
    with_client(|client| client.set_inline_enabled(value))
}

pub(super) fn log_in() -> Result<Option<u64>, String> {
    with_client(|client| client.log_in(&config_directory()))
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
                .map_err(|error| error.to_string())
        }));
        Ok(())
    }

    pub(super) fn settings_group(&mut self) -> Value {
        if let Some(result) = self.installing.as_ref().and_then(desktop::poll) {
            self.installing = None;
            self.error = result.err();
        }
        with_client(|client| {
            self.account = client.account();
            self.notice = client.message().is_some();
            let row = if self.installing.is_some() {
                json!({"widget":"loading","label":text("Installing Copilot language server…")})
            } else if self.account == Account::LoggedOut
                && copilot::executable(&config_directory()).is_none()
            {
                let label = text("Language Server");
                match package() {
                    Some(package) => action_row(
                        &label,
                        &format!(
                            "npm · {} · {}",
                            package.version,
                            presentation::format_bytes(package.archive_bytes)
                        ),
                        &[
                            json!({"label":text("Install"),"enabled":true,"command":{"action":"desktop_copilot_install"}}),
                        ],
                    ),
                    None => {
                        json!({"widget":"text","label":label,"display":text("Install copilot-language-server on your PATH.")})
                    }
                }
            } else {
                self.error = None;
                account_row(client)
            };
            let mut controls = vec![row];
            if self.account == Account::LoggedIn {
                let enabled = client.enabled();
                controls.push(
                    json!({"widget":"toggle","label":text("Inline Suggestions"),"selected":enabled,
                "command":{"action":"desktop_copilot_set_inline","value":!enabled}}),
                );
            }
            if let Some(error) = self.error.as_deref() {
                controls.push(action_row(&text("Installation failed"), error, &[]));
            } else if let Some(error) = client.error() {
                controls
                    .push(json!({"widget":"text","label":text("GitHub Copilot"),"display":error}));
            }
            let mut group = json!({"widget":"group","label":"GitHub Copilot","controls":controls});
            presentation::normalize_control(&mut group, "settings:copilot");
            group
        })
    }
}

fn account_row(client: &Client) -> Value {
    let account = client.account();
    let action = match account {
        Account::LoggedOut | Account::Restoring => "desktop_copilot_login",
        Account::LoggingIn => "desktop_copilot_cancel",
        Account::LoggedIn | Account::LoggingOut => "desktop_copilot_logout",
    };
    let command = if account == Account::LoggingIn {
        json!({"action":action,"login":client.generation()})
    } else {
        json!({"action":action})
    };
    action_row(
        &text("Account"),
        "",
        &[
            json!({"label":text(account.label()),"enabled":account != Account::LoggingOut,"command":command}),
        ],
    )
}
