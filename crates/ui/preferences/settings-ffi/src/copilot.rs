use serde_json::{Value, json};
use shrimply_components_core::{
    copilot::client::{Account, Client, with_client},
    presentation,
};
use shrimply_i18n::text;

pub fn state() -> Value {
    with_client(|client| {
        client.poll();
        json!({
            "connected":client.account() == Account::LoggedIn,
            "loggingIn":client.account() == Account::LoggingIn,
            "enabled":client.enabled(),
            "browser":client.browser_url(),
            "code":client.device_code().map(|code| &code.code),
            "browserLink":client.device_code().and_then(|code| code.browser_link.as_deref())
        })
    })
}

pub fn completion_state() -> (bool, bool) {
    with_client(|client| {
        client.poll();
        (client.account() == Account::LoggedIn, client.enabled())
    })
}

pub fn browser_opened(success: bool) {
    with_client(|client| client.browser_opened(success));
}

pub fn cancel_login() {
    with_client(Client::cancel_login);
}

pub fn toggle() {
    with_client(Client::toggle);
}

pub(super) fn account_action() -> Result<(), String> {
    with_client(|client| {
        client.account_action(&shrimply_path_core::config_directory().join("copilot"))
    })
}

pub(super) fn settings_group() -> Value {
    with_client(|client| {
        client.poll();
        let account = client.account();
        let label = text(account.label());
        let mut controls = vec![
            json!({
                "widget":"text","label":text("Inline suggestions"),
                "display":text("Shares the active expression and relevant Ebi reference text with GitHub Copilot.")
            }),
            json!({"widget":"button","label":label,"enabled":account != Account::LoggingOut,
                "command":{"action":"desktop_copilot_account"}}),
        ];
        if let Some(error) = client.error() {
            controls.push(json!({"widget":"text","label":text("GitHub Copilot"),"display":error}));
        }
        let mut group = json!({"widget":"group","label":"GitHub Copilot","controls":controls});
        presentation::normalize_control(&mut group, "settings:copilot");
        group
    })
}
