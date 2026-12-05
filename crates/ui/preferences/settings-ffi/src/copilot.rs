use serde_json::{Value, json};
use shrimply_components_core::{
    copilot::client::{Account, Client, with_client},
    presentation,
};
use shrimply_i18n::text;

fn config_directory() -> std::path::PathBuf {
    shrimply_path_core::config_directory().join("copilot")
}

fn poll_client(client: &mut Client) {
    client.restore_once(config_directory);
    client.poll();
}

pub fn poll() {
    with_client(poll_client);
}

pub(super) fn state() -> Value {
    with_client(|client| {
        poll_client(client);
        json!({
            "loggingIn":client.account() == Account::LoggingIn,
            "browser":client.browser_url(),
            "browser_reply":{"action":"desktop_copilot_browser_opened"},
            "cancel":{"action":"desktop_copilot_cancel"},
            "title":text("Sign in to GitHub Copilot"),
            "instruction":text("Enter this one-time code in the browser."),
            "copy_label":text("Copy Code"),
            "copied_label":text("Code copied"),
            "browser_label":text("Open GitHub"),
            "cancel_label":text("Cancel"),
            "code":client.device_code().map(|code| &code.code),
            "browserLink":client.device_code().and_then(|code| code.browser_link.as_deref())
        })
    })
}

pub(super) fn browser_opened(success: bool) {
    with_client(|client| client.browser_opened(success));
}

pub(super) fn cancel_login() {
    with_client(Client::cancel_login);
}

pub(super) fn set_inline_enabled(value: bool) -> Result<(), String> {
    with_client(|client| client.set_inline_enabled(value))
}

pub(super) fn log_in() -> Result<bool, String> {
    with_client(|client| client.log_in(&config_directory()))
}

pub(super) fn log_out() -> Result<(), String> {
    with_client(Client::log_out)
}

pub(super) fn settings_group() -> Value {
    with_client(|client| {
        poll_client(client);
        let account = client.account();
        let action = match account {
            Account::LoggedOut | Account::Restoring => "desktop_copilot_login",
            Account::LoggingIn => "desktop_copilot_cancel",
            Account::LoggedIn | Account::LoggingOut => "desktop_copilot_logout",
        };
        let mut controls = vec![json!({
            "widget":"button","label":text(account.label()),"enabled":account != Account::LoggingOut,
            "subtitle":text("Account"),
            "command":{"action":action}
        })];
        if account == Account::LoggedIn {
            let enabled = client.enabled();
            controls.push(
                json!({"widget":"toggle","label":text("Inline Suggestions"),"selected":enabled,
                "command":{"action":"desktop_copilot_set_inline","value":!enabled}}),
            );
        }
        if let Some(error) = client.error() {
            controls.push(json!({"widget":"text","label":text("GitHub Copilot"),"display":error}));
        }
        let mut group = json!({"widget":"group","label":"GitHub Copilot","controls":controls});
        presentation::normalize_control(&mut group, "settings:copilot");
        group
    })
}
