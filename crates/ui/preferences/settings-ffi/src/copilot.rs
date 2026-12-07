use super::desktop::action_row;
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

pub(super) fn state(login: u64) -> Option<Value> {
    with_client(|client| {
        poll_client(client);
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

pub(super) fn settings_group() -> Value {
    with_client(|client| {
        poll_client(client);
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
        let mut controls = vec![action_row(
            &text("Account"),
            "",
            &[
                json!({"label":text(account.label()),"enabled":account != Account::LoggingOut,"command":command}),
            ],
        )];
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
