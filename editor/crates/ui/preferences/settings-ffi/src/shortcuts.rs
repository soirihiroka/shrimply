use serde_json::{Value, json};
use shrimply_i18n::text;
use shrimply_preferences_core::{
    SharedPreferences,
    remote::{SettingsEntry, category_document, category_page},
    shortcuts::{self, Change, Chord, Command, Platform, Scope},
};

pub struct ShortcutSettings {
    platform: Platform,
}

struct ShortcutEntry<'a> {
    command: Command,
    bindings: &'a [Chord],
}

impl SettingsEntry for ShortcutEntry<'_> {
    fn category(&self) -> String {
        format!("shortcuts:{}", self.command.scope().id())
    }

    fn name(&self) -> &str {
        self.command.label()
    }

    fn search_keywords(&self) -> Vec<String> {
        std::iter::once(self.command.id().to_owned())
            .chain(
                self.bindings
                    .is_empty()
                    .then(|| text("Unassigned").into_owned()),
            )
            .chain(self.bindings.iter().flat_map(|chord| {
                let ctrl = chord.label(Platform::Gtk);
                [
                    chord.to_string(),
                    chord.label(Platform::AppKit),
                    ctrl.replace("Ctrl", "Cmd"),
                    ctrl.replace("Ctrl", "Command"),
                    ctrl,
                ]
            }))
            .collect()
    }
}

impl ShortcutSettings {
    pub const fn new(platform: Platform) -> Self {
        Self { platform }
    }

    pub fn snapshot(&self, store: &SharedPreferences) -> Value {
        let keymap = shortcuts::keymap(store);
        let platform = self.platform;
        let groups = Scope::ALL.map(|scope| {
            let controls = Command::ALL.iter().copied()
                .filter(|&command| command.scope() == scope && command.available(platform))
                .map(|command| {
                    let bindings = keymap.bindings(command, platform).collect::<Vec<_>>();
                    let display = if bindings.is_empty() {
                        text("Unassigned").into_owned()
                    } else {
                        bindings.iter().map(|chord| chord.label(platform)).collect::<Vec<_>>().join(" / ")
                    };
                    let id = command.id();
                    ShortcutEntry { command, bindings: &bindings }.register(json!({
                        "widget":"editor",
                        "display":display,
                        "editor":{
                            "title":text(command.label()),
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
            json!({"widget":"group","label":text(scope.label()),"controls":controls})
        });
        let reset = json!({
            "widget":"button","label":text("Reset"),"category":"shortcuts:all",
            "enabled":Command::ALL.iter().copied().any(|command| keymap.customized(command)),
            "choices":[{"label":text("Reset All"),"command":{"action":"shortcut_reset_all"}}],
            "title":text("Reset All Shortcuts"),
            "close_label":text("Cancel"),
            "body":text("Restore the default shortcuts for every command?"),
        });
        let mut all = category_page(
            "shortcuts:all",
            "All Shortcuts",
            "keys-symbolic",
            "#7651A6",
            groups.to_vec(),
        );
        all["searchable"] = json!(false);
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
        let mut document = category_document("Shortcuts", std::iter::once(all).chain(categories));
        document["header_action"] = reset;
        document
    }

    pub fn apply(&self, store: &SharedPreferences, request: &Value) -> Result<(), String> {
        let command = || {
            request["key"]
                .as_str()
                .and_then(Command::from_id)
                .filter(|&command| command.available(self.platform))
                .ok_or_else(|| text("Unknown shortcut command").into_owned())
        };
        let change = match request["action"].as_str().unwrap_or_default() {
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
        shortcuts::change(store, change)
    }
}
