use super::{Entry, REGISTRY, Scope, ShortcutStyle};
use nori::input::{Key, shortcut::Chord};
use shrimply_editor_state::preferences::{self, shortcuts::Shortcuts};
use shrimply_i18n::{text, text_args};

pub(in crate::app) fn snapshot(
    store: &preferences::SharedPreferences,
) -> preferences::remote::SettingsDocument {
    use preferences::remote::*;
    let style = ShortcutStyle::CURRENT;
    let shortcuts = Shortcuts::current(store);
    let keymap = REGISTRY.keymap(style, &shortcuts.overrides);
    let groups = Scope::ALL.map(|scope| {
        let rows = REGISTRY
            .entries()
            .filter(|cmd| cmd.scope == scope && (cmd.defaults)(style).is_some())
            .map(|cmd| {
                let bindings: Vec<_> = keymap.bindings(cmd.command).collect();
                let display = if bindings.is_empty() {
                    text("Unassigned").into_owned()
                } else {
                    bindings
                        .iter()
                        .map(|c| c.label(style))
                        .collect::<Vec<_>>()
                        .join(" / ")
                };
                let key = cmd.command.0.to_owned();
                let label = text(cmd.label).into_owned();
                let keywords = std::iter::once(key.clone())
                    .chain(bindings.is_empty().then(|| text("Unassigned").into_owned()))
                    .chain(bindings.iter().flat_map(|chord| {
                        let ctrl = chord.label(ShortcutStyle::Standard);
                        [
                            chord.to_string(),
                            chord.label(ShortcutStyle::Apple),
                            ctrl.replace("Ctrl", "Cmd"),
                            ctrl.replace("Ctrl", "Command"),
                            ctrl,
                        ]
                    }))
                    .collect();
                SettingsRow::new(
                    label.clone(),
                    ControlKind::Shortcut {
                        display,
                        prompt: Box::new(ShortcutPrompt {
                            title: label,
                            instruction: text("Press the keys you want to assign.").into_owned(),
                            confirm_label: text("Apply").into_owned(),
                            command_key: key.clone(),
                            clear: SettingsAction::command(
                                text("Clear Shortcut"),
                                SettingsCommand::Shortcut(
                                    preferences::remote::ShortcutCommand::Clear(key.clone()),
                                ),
                            )
                            .enabled(!bindings.is_empty()),
                            reset: SettingsAction::command(
                                text("Restore Default"),
                                SettingsCommand::Shortcut(
                                    preferences::remote::ShortcutCommand::Reset(key),
                                ),
                            )
                            .enabled(shortcuts.overrides.contains_key(cmd.command.0)),
                        }),
                    },
                )
                .selector(cmd.command.0)
                .keywords(keywords)
            })
            .collect();
        SettingsGroup::new(scope.meta().1, rows)
    });
    let mut all = SettingsPage::new(
        "shortcuts:all",
        "All Shortcuts",
        "keys-symbolic",
        panko::Color::ACCENT_PURPLE,
        groups.to_vec(),
    );
    all.searchable = false;
    let categories = Scope::ALL.into_iter().zip(groups).map(|(scope, group)| {
        let (id, label, icon, color) = scope.meta();
        SettingsPage::new(format!("shortcuts:{id}"), label, icon, color, vec![group])
    });
    let mut document = SettingsDocument::new(std::iter::once(all).chain(categories));
    document.header_action = Some(HeaderAction {
        category: Some("shortcuts:all".into()),
        action: SettingsAction::form(
            text("Reset"),
            FormTarget::Confirm(ConfirmPrompt {
                title: text("Reset All Shortcuts").into_owned(),
                body: text("Restore the default shortcuts for every command?").into_owned(),
                choices: vec![SettingsAction::command(
                    text("Reset All"),
                    SettingsCommand::Shortcut(preferences::remote::ShortcutCommand::ResetAll),
                )],
            }),
        )
        .enabled(
            REGISTRY
                .entries()
                .any(|c| shortcuts.overrides.contains_key(c.command.0)),
        ),
    });
    document
}

pub(in crate::app) fn apply(
    store: &preferences::SharedPreferences,
    command: &preferences::remote::SettingsCommand,
) -> Result<(), String> {
    Shortcuts::update(store, |next| apply_to_keymap(next, command))
}

fn apply_to_keymap(
    next: &mut Shortcuts,
    command: &preferences::remote::SettingsCommand,
) -> Result<(), String> {
    use preferences::remote::{SettingsCommand as C, ShortcutCommand as S};
    let C::Shortcut(shortcut) = command else {
        return Err(text("Unknown shortcut command").into_owned());
    };
    let lookup = |key: &str| {
        REGISTRY
            .find(key)
            .filter(|cmd| (cmd.defaults)(ShortcutStyle::CURRENT).is_some())
            .ok_or_else(|| text("Unknown shortcut command").into_owned())
    };
    let conflict_err = |cmd: &Entry| {
        text_args(
            "This shortcut is already assigned to %{command}.",
            &[("command", text(cmd.label).into_owned())],
        )
    };
    let validate = |next: &Shortcuts, cmd: &Entry, custom: Option<Chord>| {
        for style in ShortcutStyle::ALL {
            if (cmd.defaults)(style).is_none() {
                continue;
            }
            let map = REGISTRY.keymap(style, &next.overrides);
            for chord in custom
                .into_iter()
                .chain(map.bindings(cmd.command).filter(|_| custom.is_none()))
            {
                if let Some(other) =
                    map.conflict(cmd.command, chord, |scope| scope.overlaps(cmd.scope))
                {
                    return Err(conflict_err(other.entry()));
                }
            }
        }
        Ok(())
    };
    match shortcut {
        S::Set { key, chord } => {
            let cmd = lookup(key)?;
            let chord: Chord = chord
                .as_deref()
                .and_then(|c| c.parse().ok())
                .ok_or_else(|| text("Press a supported key combination.").into_owned())?;
            if cmd.scope == Scope::Editor || cmd.scope.chain().contains(&Scope::Text) {
                let m = chord.modifiers;
                if !m.primary()
                    && !m.secondary()
                    && !m.alt
                    && !matches!(chord.key, Key::Function(_))
                {
                    return Err(
                        text("Use a modifier or function key for a general shortcut.").into_owned(),
                    );
                }
                if m.primary() && !m.secondary() && !m.alt && chord.key == Key::Character('a') {
                    return Err(text("This shortcut is reserved for text editing.").into_owned());
                }
            }
            if chord.key == Key::Function(6)
                && !(chord.modifiers.ctrl || chord.modifiers.meta || chord.modifiers.alt)
            {
                return Err(text("F6 moves focus between panes.").into_owned());
            }
            validate(next, cmd, Some(chord))?;
            next.overrides
                .insert(cmd.command.0.into(), Some(chord.to_string()));
        }
        S::Clear(key) => {
            next.overrides.insert(lookup(key)?.command.0.into(), None);
        }
        S::Reset(key) => {
            let cmd = lookup(key)?;
            next.overrides.remove(cmd.command.0);
            validate(next, cmd, None)?;
        }
        S::ResetAll => next.overrides.clear(),
    }
    Ok(())
}
