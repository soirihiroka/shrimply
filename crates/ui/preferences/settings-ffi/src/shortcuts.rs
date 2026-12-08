use serde_json::{Value, json};
use shrimply_i18n::text;
use shrimply_preferences_core::{
    SharedPreferences,
    remote::{category_document, category_page},
    shortcuts::{self, Change, Command, Platform, Scope},
};

pub struct ShortcutSettings {
    platform: Platform,
    query: String,
}

impl ShortcutSettings {
    pub fn new(platform: Platform) -> Self {
        Self {
            platform,
            query: String::new(),
        }
    }

    pub fn snapshot(&self, store: &SharedPreferences) -> Value {
        let keymap = shortcuts::keymap(store);
        let query = self.query.to_lowercase();
        let platform = self.platform;
        let groups = Scope::ALL.map(|scope| {
            let title = text(scope.label());
            let controls = Command::ALL.iter().copied()
                .filter(|&command| command.scope() == scope && command.available(platform))
                .filter_map(|command| {
                    let label = text(command.label());
                    let bindings = keymap.bindings(command, platform).collect::<Vec<_>>();
                    let display = if bindings.is_empty() {
                        text("Unassigned").into_owned()
                    } else {
                        bindings.iter().map(|chord| chord.label(platform)).collect::<Vec<_>>().join(" / ")
                    };
                    let search = format!("{title} {label} {display} {} {}", command.id(),
                        bindings.iter().flat_map(|chord| {
                            let ctrl = chord.label(Platform::Gtk);
                            [chord.to_string(), ctrl.replace("Ctrl", "Cmd"), ctrl.replace("Ctrl", "Command"), ctrl]
                        }).collect::<Vec<_>>().join(" ")).to_lowercase();
                    if !query.split_whitespace().all(|word| search.contains(word)) {
                        return None;
                    }
                    let id = command.id();
                    Some(json!({
                        "widget":"editor",
                        "label":label,
                        "display":display,
                        "editor":{
                            "title":label,
                            "shortcut":true,
                            "instruction":text("Press the keys you want to assign."),
                            "command":{"action":"shortcut_set","key":id},
                            "confirm_label":text("Apply"),
                            "cancel_label":text("Cancel"),
                            "clear":{"label":text("Clear Shortcut"),"enabled":!bindings.is_empty(),"command":{"action":"shortcut_clear","key":id}},
                            "reset":{"label":text("Restore Default"),"enabled":keymap.customized(command),"command":{"action":"shortcut_reset","key":id}},
                        },
                    }))
                }).collect::<Vec<_>>();
            let controls = if controls.is_empty() {
                vec![json!({"widget":"text", "label":text("No matching shortcuts")})]
            } else {
                controls
            };
            json!({"widget":"group","label":title,"controls":controls})
        });
        let mut all_groups = groups.to_vec();
        let mut matches = false;
        for group in &mut all_groups {
            if group["controls"][0]["widget"] == "editor" {
                matches = true;
            } else {
                group["controls"] = json!([]);
            }
        }
        if !matches {
            all_groups[0]["controls"] =
                json!([{"widget":"text","label":text("No matching shortcuts")}]);
        }
        if platform != Platform::AppKit {
            all_groups.insert(0, json!({
                "widget":"group",
                "controls":[],
                "header_action":{
                    "widget":"button","label":text("Reset All Shortcuts"),
                    "enabled":Command::ALL.iter().copied().any(|command| keymap.customized(command)),
                    "choices":[{"label":text("Reset All"),"command":{"action":"shortcut_reset_all"}}],
                    "title":text("Reset All Shortcuts"),
                    "close_label":text("Cancel"),
                    "body":text("Restore the default shortcuts for every command?"),
                },
            }));
        }
        // Keep category and group identities stable as search results change.
        let all = category_page(
            "shortcuts:all",
            "All Shortcuts",
            "preferences-desktop-keyboard-shortcuts-symbolic",
            "#7651A6",
            all_groups,
        );
        let categories = Scope::ALL.into_iter().zip(groups).map(|(scope, group)| {
            let (icon, color) = match scope {
                Scope::Editor => ("preferences-desktop-keyboard-shortcuts-symbolic", "#7651A6"),
                Scope::Playback => ("media-playback-start-symbolic", "#218051"),
                Scope::Timeline => ("view-list-symbolic", "#B95728"),
                Scope::Preview => ("view-fullscreen-symbolic", "#336AC6"),
            };
            category_page(
                &format!("shortcuts:{}", scope.id()),
                scope.label(),
                icon,
                color,
                vec![group],
            )
        });
        let mut document =
            category_document("Keyboard Shortcuts", std::iter::once(all).chain(categories));
        document["search"] = json!({"placeholder":text("Search shortcuts"),"results_page":"shortcuts:all","command":{"action":"category_search"}});
        document
    }

    pub fn apply(&mut self, store: &SharedPreferences, request: &Value) -> Result<Value, String> {
        let action = request["action"].as_str().unwrap_or_default();
        if action == "category_search" {
            self.query = request["query"].as_str().unwrap_or_default().into();
        } else {
            let command = || {
                request["key"]
                    .as_str()
                    .and_then(Command::from_id)
                    .filter(|&command| command.available(self.platform))
                    .ok_or_else(|| text("Unknown shortcut command").into_owned())
            };
            let change = match action {
                "shortcut_set" => Change::Set(
                    command()?,
                    request["chord"]
                        .as_str()
                        .and_then(|chord| chord.parse().ok())
                        .ok_or_else(|| text("Press a supported key combination.").into_owned())?,
                ),
                "shortcut_clear" => Change::Disable(command()?),
                "shortcut_reset" => Change::Reset(command()?),
                "shortcut_reset_all" => Change::ResetAll,
                _ => return Err(text("Unknown shortcut command").into_owned()),
            };
            shortcuts::change(store, change)?;
        }
        Ok(self.snapshot(store))
    }
}
