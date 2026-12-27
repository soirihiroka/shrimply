use super::{Entry, REGISTRY, Scope, ShortcutStyle, presets};
use nori::input::{Key, shortcut::Chord};
use shrimply_editor_state::app_settings::{
    self,
    shortcuts::{ShortcutOverride, Shortcuts},
};
use shrimply_i18n::{text, text_args};

pub(in crate::app) fn snapshot(
    store: &app_settings::SharedSettings,
) -> app_settings::remote::SettingsDocument {
    use app_settings::remote::*;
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
                            instruction: text("Press a shortcut").into_owned(),
                            confirm_label: text("Set").into_owned(),
                            command_key: key.clone(),
                            clear: SettingsAction::command(
                                text("Clear Shortcut"),
                                SettingsCommand::Shortcut(
                                    app_settings::remote::ShortcutCommand::Clear(key.clone()),
                                ),
                            )
                            .enabled(!bindings.is_empty()),
                            reset: SettingsAction::command(
                                text("Restore Default"),
                                SettingsCommand::Shortcut(
                                    app_settings::remote::ShortcutCommand::Reset(key),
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
        category: None,
        action: SettingsAction::command(
            presets::name(&shortcuts).map_or_else(|| text("Custom").into_owned(), String::from),
            SettingsCommand::Shortcut(ShortcutCommand::Presets),
        ),
    });
    document
}

pub(in crate::app) fn apply(
    store: &app_settings::SharedSettings,
    command: &app_settings::remote::SettingsCommand,
) -> Result<(), String> {
    Shortcuts::update(store, |next| apply_to_keymap(next, command))
}

pub(in crate::app) fn apply_to_keymap(
    next: &mut Shortcuts,
    command: &app_settings::remote::SettingsCommand,
) -> Result<(), String> {
    use app_settings::remote::{SettingsCommand as C, ShortcutCommand as S};
    let C::Shortcut(shortcut) = command else {
        return Err(text("Unknown shortcut command").into_owned());
    };
    let key = match shortcut {
        S::Set {
            key,
            chord: Some(chord),
        } => {
            next.overrides
                .insert(key.clone(), ShortcutOverride::single(chord.clone()));
            key
        }
        S::Set { chord: None, .. } => {
            return Err(text("Press a supported key combination.").into_owned());
        }
        S::Clear(key) => {
            next.overrides
                .insert(key.clone(), ShortcutOverride::empty());
            key
        }
        S::Reset(key) => {
            next.overrides.remove(key);
            key
        }
        S::Presets => return Err(text("Unknown shortcut command").into_owned()),
    };
    let cmd = lookup(key)?;
    validate(next, &[cmd])
}

fn lookup(key: &str) -> Result<&'static Entry, String> {
    REGISTRY
        .find(key)
        .filter(|cmd| (cmd.defaults)(ShortcutStyle::CURRENT).is_some())
        .ok_or_else(|| format!("{}: {key}", text("Unknown shortcut command")))
}

pub(super) fn validate_overlay(next: &mut Shortcuts) -> Result<(), String> {
    let entries = next
        .overrides
        .keys()
        .map(|id| lookup(id))
        .collect::<Result<Vec<_>, _>>()?;
    validate(next, &entries)
}

// Check the complete prospective map, so swapping two shortcuts is order-independent.
fn validate(next: &mut Shortcuts, entries: &[&Entry]) -> Result<(), String> {
    for cmd in entries {
        let Some(value) = next.overrides.get(cmd.command.0) else {
            continue;
        };
        let chords: Vec<Chord> = value
            .as_ref()
            .iter()
            .map(|k| k.parse::<Chord>())
            .collect::<Result<_, _>>()
            .map_err(|_| text("Press a supported key combination.").into_owned())?;
        if ShortcutStyle::ALL
            .into_iter()
            .filter_map(cmd.defaults)
            .all(|keys| {
                keys.len() == chords.len()
                    && keys
                        .iter()
                        .zip(&chords)
                        .all(|(default, &chord)| default.parse() == Ok(chord))
            })
        {
            next.overrides.remove(cmd.command.0);
            continue;
        }
        for chord in chords {
            validate_chord(cmd, chord)?;
        }
    }
    for style in ShortcutStyle::ALL {
        let map = REGISTRY.keymap(style, &next.overrides);
        for cmd in entries {
            for chord in map.bindings(cmd.command) {
                if let Some(other) =
                    map.conflict(cmd.command, chord, |scope| scope.overlaps(cmd.scope))
                {
                    return Err(text_args(
                        "This shortcut is already assigned to %{command}.",
                        &[("command", text(other.entry().label).into_owned())],
                    ));
                }
            }
        }
    }
    Ok(())
}

fn validate_chord(cmd: &Entry, chord: Chord) -> Result<(), String> {
    if cmd.scope == Scope::Editor || cmd.scope.chain().contains(&Scope::Text) {
        let m = chord.modifiers;
        if !m.primary() && !m.secondary() && !m.alt && !matches!(chord.key, Key::Function(_)) {
            return Err(
                text("Use a modifier or function key for a general shortcut.").into_owned(),
            );
        }
    }
    if chord.key == Key::Function(6)
        && !(chord.modifiers.ctrl || chord.modifiers.meta || chord.modifiers.alt)
    {
        return Err(text("F6 moves focus between panes.").into_owned());
    }
    Ok(())
}
