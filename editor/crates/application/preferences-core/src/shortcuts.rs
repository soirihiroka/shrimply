use std::{collections::BTreeMap, fmt, str::FromStr};

#[cfg(target_arch = "wasm32")]
use crate::write_string;
use crate::{SharedPreferences, read_string_or_default};
use shrimply_i18n::{text, text_args};

const SETTINGS_KEY: &str = "keyboard_shortcuts";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    AppKit,
    Nori,
}

impl Platform {
    const ALL: [Self; 2] = [Self::AppKit, Self::Nori];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Editor,
    Playback,
    Timeline,
    Preview,
}

impl Scope {
    pub const ALL: [Self; 4] = [Self::Editor, Self::Playback, Self::Timeline, Self::Preview];

    const fn meta(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Editor => (
                "editor",
                "General",
                "preferences-desktop-keyboard-shortcuts-symbolic",
                "#7651A6",
            ),
            Self::Playback => (
                "playback",
                "Playback",
                "media-playback-start-symbolic",
                "#218051",
            ),
            Self::Timeline => ("timeline", "Timeline", "view-list-symbolic", "#B95728"),
            Self::Preview => ("preview", "Preview", "view-fullscreen-symbolic", "#336AC6"),
        }
    }

    pub fn id(self) -> &'static str {
        self.meta().0
    }

    fn overlaps(self, other: Self) -> bool {
        [Focus::Editor, Focus::Timeline, Focus::Preview]
            .into_iter()
            .any(|focus| focus.scopes().contains(&self) && focus.scopes().contains(&other))
    }
}

/// The editor surface that currently receives keyboard input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Editor,
    Timeline,
    Preview,
}

impl Focus {
    fn scopes(self) -> &'static [Scope] {
        match self {
            Self::Editor => &[Scope::Editor],
            Self::Timeline => &[Scope::Timeline, Scope::Playback, Scope::Editor],
            Self::Preview => &[Scope::Preview, Scope::Playback, Scope::Editor],
        }
    }
}

macro_rules! commands {
    ($($name:ident $scope:ident $id:literal $label:literal [$($default:literal),*];)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command { $($name,)+ }

        impl Command {
            pub const ALL: &'static [Self] = &[$(Self::$name,)+];

            const fn meta(self) -> (&'static str, &'static str, Scope, &'static [&'static str]) {
                match self { $(Self::$name => ($id, $label, Scope::$scope, &[$($default),*]),)+ }
            }
        }
    };
}

commands! {
    NewProject Editor "new-project" "New Project" ["Primary+N"];
    OpenProject Editor "open-project" "Open Project…" ["Primary+O"];
    Save Editor "save" "Save" ["Primary+S"];
    SaveAs Editor "save-as" "Save As…" ["Primary+Shift+S"];
    Import Editor "import" "Import" ["Primary+I"];
    Export Editor "export" "Export media" ["Primary+E"];
    Undo Editor "undo" "Undo" ["Primary+Z"];
    Redo Editor "redo" "Redo" ["Primary+Shift+Z"];
    Preferences Editor "preferences" "Settings" ["Primary+,"];
    Shortcuts Editor "show-shortcuts" "Shortcuts" [];
    Inspector Editor "toggle-inspector" "Toggle Inspector" ["Primary+1"];
    Timeline Editor "toggle-timeline" "Toggle Timeline" ["Primary+2"];
    Fullscreen Editor "fullscreen-preview" "Fullscreen Preview" [];
    Close Editor "close" "Close Window" ["Primary+W"];
    Quit Editor "quit" "Quit Shrimply" ["Primary+Q"];
    PlayPause Playback "play-pause" "Play / Pause" ["Space"];
    StepPlayback Playback "step-playback" "Step playback" ["L"];
    PreviousFrame Playback "previous-frame" "Previous Frame" ["Left"];
    NextFrame Playback "next-frame" "Next Frame" ["Right"];
    Copy Timeline "timeline-copy" "Copy selection" ["Primary+C"];
    Cut Timeline "timeline-cut" "Cut selection" ["Primary+X"];
    Paste Timeline "timeline-paste" "Paste" ["Primary+V"];
    ReplaceProperties Timeline "timeline-replace-properties" "Replace selected item properties" ["Primary+Shift+V"];
    Group Timeline "timeline-group" "Group selection" ["Primary+G"];
    Ungroup Timeline "timeline-ungroup" "Ungroup selection" ["Primary+Shift+G"];
    Split Timeline "timeline-split" "Split all clips at playhead" ["S"];
    SplitLeft Timeline "timeline-split-left" "Split all clips and select left" ["Shift+S"];
    RippleTrim Timeline "timeline-ripple-trim" "Ripple trim selected clip to playhead" ["Q"];
    Delete Timeline "timeline-delete" "Delete selection" ["D", "Delete", "Backspace"];
    RippleCut Timeline "timeline-ripple-cut" "Ripple cut" ["Shift+D", "Shift+Delete", "Shift+Backspace"];
    Zoom Timeline "timeline-zoom" "Toggle timeline zoom" ["Z"];
    CopyPreviewText Preview "preview-copy-text" "Copy preview text" ["Primary+C"];
}

impl Command {
    pub const fn id(self) -> &'static str {
        self.meta().0
    }

    const fn label(self) -> &'static str {
        self.meta().1
    }

    const fn scope(self) -> Scope {
        self.meta().2
    }

    const fn available(self, platform: Platform) -> bool {
        !matches!((self, platform), (Self::Import, Platform::Nori))
    }

    fn defaults(self, platform: Platform) -> impl Iterator<Item = Chord> {
        let alias = match (self, platform) {
            (Self::Redo, Platform::Nori) => Some("Primary+Y"),
            (Self::Shortcuts, Platform::AppKit) => Some("Primary+Alt+/"),
            (Self::Shortcuts, Platform::Nori) => Some("Primary+?"),
            (Self::Fullscreen, Platform::AppKit) => Some("Primary+Secondary+F"),
            (Self::Fullscreen, Platform::Nori) => Some("F11"),
            _ => None,
        };
        self.meta()
            .3
            .iter()
            .copied()
            .chain(alias)
            .map(|key| key.parse().expect("valid shortcut default"))
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|command| command.id() == id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub primary: bool,
    pub secondary: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub key: char,
    pub modifiers: Modifiers,
}

// AppKit's function-key characters also serve as the shared representation of named keys.
pub const UP: char = '\u{f700}';
pub const DOWN: char = '\u{f701}';
pub const LEFT: char = '\u{f702}';
pub const RIGHT: char = '\u{f703}';
pub const F1: char = '\u{f704}';
pub const F24: char = '\u{f71b}';
pub const HOME: char = '\u{f729}';
pub const END: char = '\u{f72b}';
pub const PAGE_UP: char = '\u{f72c}';
pub const PAGE_DOWN: char = '\u{f72d}';

const NAMED_KEYS: &[(char, &str)] = &[
    (' ', "Space"),
    ('\u{8}', "Backspace"),
    ('\u{7f}', "Delete"),
    (UP, "Up"),
    (DOWN, "Down"),
    (LEFT, "Left"),
    (RIGHT, "Right"),
    (HOME, "Home"),
    (END, "End"),
    (PAGE_UP, "Page Up"),
    (PAGE_DOWN, "Page Down"),
];

pub fn named_key(key: char) -> Option<String> {
    NAMED_KEYS
        .iter()
        .find_map(|&(c, name)| (c == key).then(|| name.to_owned()))
        .or_else(|| {
            (F1..=F24)
                .contains(&key)
                .then(|| format!("F{}", key as u32 - F1 as u32 + 1))
        })
}

impl Chord {
    pub fn new(key: char, mut modifiers: Modifiers) -> Option<Self> {
        // Layouts produce punctuation directly, including symbols that require Shift.
        // Keep Shift on letters, digits and named keys, where it is part of the chord.
        if key.is_ascii_punctuation() {
            modifiers.shift = false;
        }
        let key = key.to_lowercase().next()?;
        (named_key(key).is_some()
            || (!key.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&key)))
        .then_some(Self { key, modifiers })
    }

    pub fn label(self, platform: Platform) -> String {
        let m = self.modifiers;
        let (names, sep) = match platform {
            Platform::AppKit => (
                [
                    (m.secondary, "⌃"),
                    (m.alt, "⌥"),
                    (m.shift, "⇧"),
                    (m.primary, "⌘"),
                ],
                "",
            ),
            Platform::Nori => (
                [
                    (m.primary, "Ctrl"),
                    (m.alt, "Alt"),
                    (m.shift, "Shift"),
                    (m.secondary, "Meta"),
                ],
                "+",
            ),
        };
        let key = named_key(self.key).unwrap_or_else(|| {
            let mut upper = self.key.to_uppercase();
            let first = upper.next().expect("one uppercase key");
            upper.next().map_or(first, |_| self.key).to_string()
        });
        names
            .into_iter()
            .filter_map(|(active, name)| active.then_some(name))
            .chain([key.as_str()])
            .collect::<Vec<_>>()
            .join(sep)
    }

    fn is_native_editing(self) -> bool {
        let m = self.modifiers;
        m.primary && !m.secondary && !m.alt && matches!(self.key, 'a' | 'c' | 'v' | 'x')
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (enabled, name) in [
            (m.primary, "Primary+"),
            (m.secondary, "Secondary+"),
            (m.alt, "Alt+"),
            (m.shift, "Shift+"),
        ] {
            if enabled {
                f.write_str(name)?;
            }
        }
        match named_key(self.key) {
            Some(name) => f.write_str(&name),
            None => write!(f, "{}", self.key),
        }
    }
}

impl FromStr for Chord {
    type Err = ();

    fn from_str(mut value: &str) -> Result<Self, Self::Err> {
        let mut modifiers = Modifiers::default();
        while let Some((modifier, remaining)) = value.split_once('+') {
            match modifier {
                "Primary" => modifiers.primary = true,
                "Secondary" => modifiers.secondary = true,
                "Alt" => modifiers.alt = true,
                "Shift" => modifiers.shift = true,
                _ => break,
            }
            value = remaining;
        }
        let key = if let Some(&(ch, _)) = NAMED_KEYS.iter().find(|&&(_, name)| name == value) {
            ch
        } else {
            let mut chars = value.chars();
            let key = chars.next().ok_or(())?;
            if chars.next().is_none() {
                key
            } else {
                let n: u32 = value.strip_prefix('F').ok_or(())?.parse().map_err(|_| ())?;
                (1..=24)
                    .contains(&n)
                    .then(|| char::from_u32(F1 as u32 + n - 1))
                    .flatten()
                    .ok_or(())?
            }
        };
        Self::new(key, modifiers).ok_or(())
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keymap(BTreeMap<String, Option<String>>);

impl Keymap {
    pub(crate) fn load(conn: Option<&crate::Connection>) -> Self {
        Self(conn.map_or_else(BTreeMap::new, |conn| {
            serde_json::from_str(&read_string_or_default(conn, SETTINGS_KEY, "{}", |v| {
                serde_json::from_str::<BTreeMap<String, Option<String>>>(v).is_ok()
            }))
            .expect("validated shortcut settings")
        }))
    }

    pub fn bindings(&self, command: Command, platform: Platform) -> impl Iterator<Item = Chord> {
        let custom = self.0.get(command.id());
        custom
            .into_iter()
            .filter_map(|entry| entry.as_deref()?.parse().ok())
            .chain(command.defaults(platform).filter(move |_| custom.is_none()))
            .filter(move |_| command.available(platform))
    }

    fn matches(&self, command: Command, platform: Platform, chord: Chord) -> bool {
        self.bindings(command, platform).any(|b| b == chord)
    }

    fn conflict(&self, command: Command, chord: Chord) -> Option<Command> {
        Command::ALL.iter().copied().find(|&other| {
            other != command
                && other.scope().overlaps(command.scope())
                && Platform::ALL
                    .into_iter()
                    .any(|p| command.available(p) && self.matches(other, p, chord))
        })
    }
}

pub fn keymap(store: &SharedPreferences) -> Keymap {
    store.borrow().snapshot.shortcuts.clone()
}

pub fn resolve_in_focus(
    store: &SharedPreferences,
    focus: Focus,
    platform: Platform,
    chord: Chord,
) -> Option<Command> {
    let shortcuts = &store.borrow().snapshot.shortcuts;
    focus.scopes().iter().find_map(|&scope| {
        Command::ALL
            .iter()
            .copied()
            .find(|&cmd| cmd.scope() == scope && shortcuts.matches(cmd, platform, chord))
    })
}

pub struct ShortcutSettings {
    platform: Platform,
}

impl ShortcutSettings {
    pub const fn new(platform: Platform) -> Self {
        Self { platform }
    }

    pub fn snapshot(&self, store: &SharedPreferences) -> crate::remote::SettingsDocument {
        use crate::remote::*;
        let keymap = keymap(store);
        let platform = self.platform;
        let groups = Scope::ALL.map(|scope| {
            let rows = Command::ALL
                .iter()
                .copied()
                .filter(|&cmd| cmd.scope() == scope && cmd.available(platform))
                .map(|cmd| {
                    let bindings: Vec<_> = keymap.bindings(cmd, platform).collect();
                    let display = if bindings.is_empty() {
                        text("Unassigned").into_owned()
                    } else {
                        bindings
                            .iter()
                            .map(|c| c.label(platform))
                            .collect::<Vec<_>>()
                            .join(" / ")
                    };
                    let key = cmd.id().to_owned();
                    let label = text(cmd.label()).into_owned();
                    let keywords = std::iter::once(key.clone())
                        .chain(bindings.is_empty().then(|| text("Unassigned").into_owned()))
                        .chain(bindings.iter().flat_map(|chord| {
                            let ctrl = chord.label(Platform::Nori);
                            [
                                chord.to_string(),
                                chord.label(Platform::AppKit),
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
                                instruction: text("Press the keys you want to assign.")
                                    .into_owned(),
                                confirm_label: text("Apply").into_owned(),
                                command_key: key.clone(),
                                clear: SettingsAction::command(
                                    text("Clear Shortcut"),
                                    SettingsCommand::Shortcut(
                                        crate::remote::ShortcutCommand::Clear(key.clone()),
                                    ),
                                )
                                .enabled(!bindings.is_empty()),
                                reset: SettingsAction::command(
                                    text("Restore Default"),
                                    SettingsCommand::Shortcut(
                                        crate::remote::ShortcutCommand::Reset(key),
                                    ),
                                )
                                .enabled(keymap.0.contains_key(cmd.id())),
                            }),
                        },
                    )
                    .selector(cmd.id())
                    .keywords(keywords)
                })
                .collect();
            SettingsGroup::new(scope.meta().1, rows)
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
                        SettingsCommand::Shortcut(crate::remote::ShortcutCommand::ResetAll),
                    )],
                }),
            )
            .enabled(Command::ALL.iter().any(|c| keymap.0.contains_key(c.id()))),
        });
        document
    }

    fn apply_to_keymap(
        &self,
        next: &mut Keymap,
        command: &crate::remote::SettingsCommand,
    ) -> Result<(), String> {
        use crate::remote::{SettingsCommand as C, ShortcutCommand as S};
        let C::Shortcut(shortcut) = command else {
            return Err(text("Unknown shortcut command").into_owned());
        };
        let lookup = |key: &str| {
            Command::from_id(key)
                .filter(|&cmd| cmd.available(self.platform))
                .ok_or_else(|| text("Unknown shortcut command").into_owned())
        };
        let conflict_err = |cmd: Command| {
            text_args(
                "This shortcut is already assigned to %{command}.",
                &[("command", text(cmd.label()).into_owned())],
            )
        };
        match shortcut {
            S::Set { key, chord } => {
                let cmd = lookup(key)?;
                let chord: Chord = chord
                    .as_deref()
                    .and_then(|c| c.parse().ok())
                    .ok_or_else(|| text("Press a supported key combination.").into_owned())?;
                if cmd.scope() == Scope::Editor {
                    let m = chord.modifiers;
                    if !m.primary && !m.secondary && !m.alt && !(F1..=F24).contains(&chord.key) {
                        return Err(
                            text("Use a modifier or function key for a general shortcut.")
                                .into_owned(),
                        );
                    }
                    if chord.is_native_editing() {
                        return Err(
                            text("This shortcut is reserved for text editing.").into_owned()
                        );
                    }
                }
                if let Some(other) = next.conflict(cmd, chord) {
                    return Err(conflict_err(other));
                }
                next.0.insert(cmd.id().into(), Some(chord.to_string()));
            }
            S::Clear(key) => {
                next.0.insert(lookup(key)?.id().into(), None);
            }
            S::Reset(key) => {
                let cmd = lookup(key)?;
                next.0.remove(cmd.id());
                for p in Platform::ALL {
                    for chord in next.bindings(cmd, p) {
                        if let Some(other) = next.conflict(cmd, chord) {
                            return Err(conflict_err(other));
                        }
                    }
                }
            }
            S::ResetAll => next.0.clear(),
        }
        Ok(())
    }

    pub fn apply(
        &self,
        store: &SharedPreferences,
        command: &crate::remote::SettingsCommand,
    ) -> Result<(), String> {
        let save_err = |e: &dyn fmt::Display| {
            text_args(
                "Could not save shortcuts: %{error}",
                &[("error", e.to_string())],
            )
        };
        let mut state = store.borrow_mut();
        let conn = state
            .conn
            .as_mut()
            .ok_or_else(|| text("Shortcut settings are unavailable.").into_owned())?;
        #[cfg(target_arch = "wasm32")]
        let next = {
            let mut next = Keymap::load(Some(conn));
            self.apply_to_keymap(&mut next, command)?;
            write_string(
                conn,
                SETTINGS_KEY,
                &serde_json::to_string(&next.0).expect("serialize shortcut settings"),
            )
            .map_err(|e| save_err(&e))?;
            next
        };
        #[cfg(not(target_arch = "wasm32"))]
        let next = shrimply_rpc::db::run(shrimply_rpc::db::write_tx(
            conn,
            |e| save_err(&e),
            async |tx| {
                let mut next = Keymap(
                    crate::read_raw_async(tx, SETTINGS_KEY)
                        .await
                        .ok()
                        .flatten()
                        .and_then(|v| serde_json::from_str(&v).ok())
                        .unwrap_or_default(),
                );
                self.apply_to_keymap(&mut next, command)?;
                let encoded = serde_json::to_string(&next.0).expect("serialize shortcut settings");
                crate::write_string_async(tx, SETTINGS_KEY, &encoded)
                    .await
                    .map_err(|e| save_err(&e))?;
                Ok(next)
            },
        ))?;
        if next != state.snapshot.shortcuts {
            state.snapshot.shortcuts = next;
            crate::notify_listeners(state);
        }
        Ok(())
    }
}
