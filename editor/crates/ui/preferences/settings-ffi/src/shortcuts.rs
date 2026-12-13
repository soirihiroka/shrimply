use shrimply_i18n::text;
use shrimply_preferences_core::{
    SharedPreferences,
    remote::{
        ConfirmPrompt, ControlKind, FormTarget, HeaderAction, SettingsAction, SettingsCommand,
        SettingsDocument, SettingsGroup, SettingsPage, SettingsRow, ShortcutPrompt,
    },
    shortcuts::{self, Change, Chord, Command, Platform, Scope},
};

pub struct ShortcutSettings {
    platform: Platform,
}

fn search_keywords(command: Command, bindings: &[Chord]) -> Vec<String> {
    std::iter::once(command.id().to_owned())
        .chain(bindings.is_empty().then(|| text("Unassigned").into_owned()))
        .chain(bindings.iter().flat_map(|chord| {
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

impl ShortcutSettings {
    pub const fn new(platform: Platform) -> Self {
        Self { platform }
    }

    pub fn snapshot(&self, store: &SharedPreferences) -> SettingsDocument {
        let keymap = shortcuts::keymap(store);
        let platform = self.platform;
        let groups = Scope::ALL.map(|scope| {
            let rows = Command::ALL
                .iter()
                .copied()
                .filter(|&command| command.scope() == scope && command.available(platform))
                .map(|command| {
                    let bindings = keymap.bindings(command, platform).collect::<Vec<_>>();
                    let display = if bindings.is_empty() {
                        text("Unassigned").into_owned()
                    } else {
                        bindings.iter().map(|c| c.label(platform)).collect::<Vec<_>>().join(" / ")
                    };
                    let key = command.id().to_owned();
                    let label = text(command.label()).into_owned();
                    let prompt = ShortcutPrompt {
                        title: label.clone(),
                        instruction: text("Press the keys you want to assign.").into_owned(),
                        confirm_label: text("Apply").into_owned(),
                        command_key: key.clone(),
                        clear: SettingsAction::command(
                            text("Clear Shortcut"),
                            SettingsCommand::ShortcutClear { key: key.clone() },
                        )
                        .enabled(!bindings.is_empty()),
                        reset: SettingsAction::command(
                            text("Restore Default"),
                            SettingsCommand::ShortcutReset { key },
                        )
                        .enabled(keymap.customized(command)),
                    };
                    SettingsRow::new(label, ControlKind::Shortcut { display, prompt })
                        .selector(command.id())
                        .keywords(search_keywords(command, &bindings))
                })
                .collect();
            SettingsGroup::new(scope.label(), rows)
        });
        let mut all = SettingsPage::new(
            "shortcuts:all",
            "All Shortcuts",
            "keys-symbolic",
            "#7651A6",
            groups.to_vec(),
        );
        all.searchable = false;
        let categories = Scope::ALL.into_iter().zip(groups).map(|(scope, group)| {
            let (icon, color) = match scope {
                Scope::Editor => ("preferences-desktop-keyboard-shortcuts-symbolic", "#7651A6"),
                Scope::Playback => ("media-playback-start-symbolic", "#218051"),
                Scope::Timeline => ("view-list-symbolic", "#B95728"),
                Scope::Preview => ("view-fullscreen-symbolic", "#336AC6"),
            };
            SettingsPage::new(format!("shortcuts:{}", scope.id()), scope.label(), icon, color, vec![group])
        });
        let mut document = SettingsDocument::new(std::iter::once(all).chain(categories));
        document.header_action = Some(HeaderAction {
            category: Some("shortcuts:all".into()),
            action: SettingsAction::form(
                text("Reset"),
                FormTarget::Confirm(ConfirmPrompt {
                    title: text("Reset All Shortcuts").into_owned(),
                    body: text("Restore the default shortcuts for every command?").into_owned(),
                    choices: vec![SettingsAction::command(text("Reset All"), SettingsCommand::ShortcutResetAll)],
                }),
            )
            .enabled(Command::ALL.iter().copied().any(|command| keymap.customized(command))),
        });
        document
    }

    pub fn apply(&self, store: &SharedPreferences, command: &SettingsCommand) -> Result<(), String> {
        let lookup = |key: &str| {
            Command::from_id(key)
                .filter(|&command| command.available(self.platform))
                .ok_or_else(|| text("Unknown shortcut command").into_owned())
        };
        let change = match command {
            SettingsCommand::ShortcutSet { key, chord } => Change::Set(
                lookup(key)?,
                chord
                    .as_deref()
                    .and_then(|c| c.parse().ok())
                    .ok_or_else(|| text("Press a supported key combination.").into_owned())?,
            ),
            SettingsCommand::ShortcutClear { key } => Change::Disable(lookup(key)?),
            SettingsCommand::ShortcutReset { key } => Change::Reset(lookup(key)?),
            SettingsCommand::ShortcutResetAll => Change::ResetAll,
            _ => return Err(text("Unknown shortcut command").into_owned()),
        };
        shortcuts::change(store, change)
    }
}
