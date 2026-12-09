use std::{collections::BTreeMap, fmt, str::FromStr};

use crate::{SharedPreferences, read_string_or_default, write_string};
use shrimply_i18n::{text, text_args};

const SETTINGS_KEY: &str = "keyboard_shortcuts";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Gtk,
    AppKit,
    Qt,
    Android,
}

impl Platform {
    const ALL: [Self; 4] = [Self::Gtk, Self::AppKit, Self::Qt, Self::Android];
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

    pub fn id(self) -> &'static str {
        match self {
            Self::Editor => "editor",
            Self::Playback => "playback",
            Self::Timeline => "timeline",
            Self::Preview => "preview",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Editor => "General",
            Self::Playback => "Playback",
            Self::Timeline => "Timeline",
            Self::Preview => "Preview",
        }
    }

    fn overlaps(self, other: Self) -> bool {
        Focus::ALL
            .into_iter()
            .any(|focus| focus.accepts(self) && focus.accepts(other))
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
    pub const ALL: [Self; 3] = [Self::Editor, Self::Timeline, Self::Preview];

    pub fn id(self) -> &'static str {
        match self {
            Self::Editor => Scope::Editor.id(),
            Self::Timeline => Scope::Timeline.id(),
            Self::Preview => Scope::Preview.id(),
        }
    }

    fn scopes(self) -> &'static [Scope] {
        match self {
            Self::Editor => &[Scope::Editor],
            Self::Timeline => &[Scope::Timeline, Scope::Playback, Scope::Editor],
            Self::Preview => &[Scope::Preview, Scope::Playback, Scope::Editor],
        }
    }

    pub fn accepts(self, scope: Scope) -> bool {
        self.scopes().contains(&scope)
    }
}

macro_rules! commands {
    ($($name:ident $scope:ident $id:literal $label:literal [$($default:literal),*] $($platform:ident)*;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command { $($name,)+ }

        impl Command {
            pub const ALL: &'static [Self] = &[$(Self::$name,)+];

            pub const fn id(self) -> &'static str {
                match self { $(Self::$name => $id,)+ }
            }

            pub const fn label(self) -> &'static str {
                match self { $(Self::$name => $label,)+ }
            }

            pub const fn scope(self) -> Scope {
                match self { $(Self::$name => Scope::$scope,)+ }
            }

            pub fn available(self, platform: Platform) -> bool {
                match self { $(Self::$name => matches!(platform, $(Platform::$platform)|+),)+ }
            }

            fn defaults(self, platform: Platform) -> impl Iterator<Item = Chord> {
                let defaults: &[&str] = match self { $(Self::$name => &[$($default),*],)+ };
                let alias = match (self, platform) {
                    (Self::Redo, Platform::Gtk | Platform::Qt | Platform::Android) => Some("Primary+Y"),
                    (Self::Shortcuts, Platform::AppKit) => Some("Primary+Alt+/"),
                    (Self::Shortcuts, Platform::Gtk | Platform::Qt) => Some("Primary+?"),
                    (Self::Fullscreen, Platform::AppKit) => Some("Primary+Secondary+F"),
                    (Self::Fullscreen, Platform::Gtk | Platform::Qt) => Some("F11"),
                    _ => None,
                };
                defaults.iter().copied().chain(alias).map(|key| key.parse().expect("valid shortcut default"))
            }
        }
    };
}

commands! {
    NewProject Editor "new-project" "New Project" ["Primary+N"] Gtk AppKit Qt;
    OpenProject Editor "open-project" "Open Project…" ["Primary+O"] Gtk AppKit Qt;
    Save Editor "save" "Save" ["Primary+S"] Gtk AppKit Qt;
    SaveAs Editor "save-as" "Save As…" ["Primary+Shift+S"] Gtk AppKit Qt;
    Import Editor "import" "Import" ["Primary+I"] AppKit;
    Export Editor "export" "Export media" ["Primary+E"] Gtk AppKit Qt;
    Undo Editor "undo" "Undo" ["Primary+Z"] Gtk AppKit Qt Android;
    Redo Editor "redo" "Redo" ["Primary+Shift+Z"] Gtk AppKit Qt Android;
    Preferences Editor "preferences" "Settings" ["Primary+,"] Gtk AppKit Qt;
    Shortcuts Editor "show-shortcuts" "Keyboard Shortcuts" [] Gtk AppKit Qt;
    Inspector Editor "toggle-inspector" "Toggle Inspector" ["Primary+1"] Gtk AppKit Qt;
    Timeline Editor "toggle-timeline" "Toggle Timeline" ["Primary+2"] Gtk AppKit Qt;
    Fullscreen Editor "fullscreen-preview" "Fullscreen Preview" [] Gtk AppKit Qt;
    Close Editor "close" "Close Window" ["Primary+W"] Gtk AppKit Qt;
    Quit Editor "quit" "Quit Shrimply" ["Primary+Q"] AppKit Qt;
    PlayPause Playback "play-pause" "Play / Pause" ["Space"] Gtk AppKit Qt Android;
    StepPlayback Playback "step-playback" "Step playback" ["L"] Gtk AppKit Qt Android;
    PreviousFrame Playback "previous-frame" "Previous Frame" ["Left"] Gtk AppKit Qt Android;
    NextFrame Playback "next-frame" "Next Frame" ["Right"] Gtk AppKit Qt Android;
    Copy Timeline "timeline-copy" "Copy selection" ["Primary+C"] Gtk AppKit Qt Android;
    Cut Timeline "timeline-cut" "Cut selection" ["Primary+X"] Gtk AppKit Qt Android;
    Paste Timeline "timeline-paste" "Paste" ["Primary+V"] Gtk AppKit Qt Android;
    ReplaceProperties Timeline "timeline-replace-properties" "Replace selected item properties" ["Primary+Shift+V"] Gtk AppKit Qt Android;
    Group Timeline "timeline-group" "Group selection" ["Primary+G"] Gtk AppKit Qt Android;
    Ungroup Timeline "timeline-ungroup" "Ungroup selection" ["Primary+Shift+G"] Gtk AppKit Qt Android;
    Split Timeline "timeline-split" "Split all clips at playhead" ["S"] Gtk AppKit Qt Android;
    SplitLeft Timeline "timeline-split-left" "Split all clips and select left" ["Shift+S"] Gtk AppKit Qt Android;
    RippleTrim Timeline "timeline-ripple-trim" "Ripple trim selected clip to playhead" ["Q"] Gtk AppKit Qt Android;
    Delete Timeline "timeline-delete" "Delete selection" ["D", "Delete", "Backspace"] Gtk AppKit Qt Android;
    RippleCut Timeline "timeline-ripple-cut" "Ripple cut" ["Shift+D", "Shift+Delete", "Shift+Backspace"] Gtk AppKit Qt Android;
    Zoom Timeline "timeline-zoom" "Toggle timeline zoom" ["Z"] Gtk AppKit Qt Android;
    CopyPreviewText Preview "preview-copy-text" "Copy preview text" ["Primary+C"] Gtk AppKit Qt Android;
}

impl Command {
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

impl Chord {
    pub fn new(key: char, mut modifiers: Modifiers) -> Option<Self> {
        // Layouts produce punctuation directly, including symbols that require Shift.
        // Keep Shift on letters, digits and named keys, where it is part of the chord.
        if key.is_ascii_punctuation() {
            modifiers.shift = false;
        }
        let key = key.to_lowercase().next()?;
        (matches!(
            key,
            '\u{8}' | '\u{7f}' | UP..=F24 | HOME | END | PAGE_UP | PAGE_DOWN
        ) || (!key.is_control() && !(('\u{e000}'..='\u{f8ff}').contains(&key))))
        .then_some(Self { key, modifiers })
    }

    pub fn key_label(self) -> String {
        match self.key {
            ' ' => "Space".into(),
            '\u{8}' => "Backspace".into(),
            '\u{7f}' => "Delete".into(),
            UP => "Up".into(),
            DOWN => "Down".into(),
            LEFT => "Left".into(),
            RIGHT => "Right".into(),
            HOME => "Home".into(),
            END => "End".into(),
            PAGE_UP => "Page Up".into(),
            PAGE_DOWN => "Page Down".into(),
            F1..=F24 => format!("F{}", self.key as u32 - F1 as u32 + 1),
            key => {
                let mut uppercase = key.to_uppercase();
                let first = uppercase.next().expect("one uppercase key");
                uppercase.next().map_or(first, |_| key).to_string()
            }
        }
    }

    pub fn label(self, platform: Platform) -> String {
        let m = self.modifiers;
        let (names, separator) = match platform {
            Platform::AppKit => (
                [
                    (m.secondary, "⌃"),
                    (m.alt, "⌥"),
                    (m.shift, "⇧"),
                    (m.primary, "⌘"),
                ],
                "",
            ),
            _ => (
                [
                    (m.primary, "Ctrl"),
                    (m.alt, "Alt"),
                    (m.shift, "Shift"),
                    (m.secondary, "Meta"),
                ],
                "+",
            ),
        };
        let key = self.key_label();
        names
            .into_iter()
            .filter_map(|(active, name)| active.then_some(name))
            .chain([key.as_str()])
            .collect::<Vec<_>>()
            .join(separator)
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
        match self.key {
            ' ' | '\u{8}' | '\u{7f}' | UP..=F24 | HOME | END | PAGE_UP | PAGE_DOWN => {
                f.write_str(&self.key_label())
            }
            key => write!(f, "{key}"),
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
        let key = match value {
            "Space" => ' ',
            "Backspace" => '\u{8}',
            "Delete" => '\u{7f}',
            "Up" => UP,
            "Down" => DOWN,
            "Left" => LEFT,
            "Right" => RIGHT,
            "Home" => HOME,
            "End" => END,
            "Page Up" => PAGE_UP,
            "Page Down" => PAGE_DOWN,
            other => {
                let mut chars = other.chars();
                let key = chars.next().ok_or(())?;
                if chars.next().is_none() {
                    key
                } else {
                    let number: u32 = other.strip_prefix('F').ok_or(())?.parse().map_err(|_| ())?;
                    if !(1..=24).contains(&number) {
                        return Err(());
                    }
                    char::from_u32(F1 as u32 + number - 1).ok_or(())?
                }
            }
        };
        Self::new(key, modifiers).ok_or(())
    }
}

#[derive(Clone, Copy)]
pub enum Change {
    Set(Command, Chord),
    Disable(Command),
    Reset(Command),
    ResetAll,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keymap(BTreeMap<String, Option<String>>);

impl Keymap {
    pub(crate) fn load(conn: Option<&rusqlite::Connection>) -> Self {
        Self(conn.map_or_else(BTreeMap::new, |conn| {
            serde_json::from_str(&read_string_or_default(conn, SETTINGS_KEY, "{}", |value| {
                serde_json::from_str::<BTreeMap<String, Option<String>>>(value).is_ok()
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

    pub fn customized(&self, command: Command) -> bool {
        self.0.contains_key(command.id())
    }

    pub fn matches(&self, command: Command, platform: Platform, chord: Chord) -> bool {
        self.bindings(command, platform)
            .any(|binding| binding == chord)
    }

    pub fn find(&self, scope: Scope, platform: Platform, chord: Chord) -> Option<Command> {
        Command::ALL
            .iter()
            .copied()
            .find(|&command| command.scope() == scope && self.matches(command, platform, chord))
    }

    pub fn find_in_focus(&self, focus: Focus, platform: Platform, chord: Chord) -> Option<Command> {
        focus
            .scopes()
            .iter()
            .find_map(|scope| self.find(*scope, platform, chord))
    }

    fn conflict(&self, command: Command, chord: Chord) -> Option<Command> {
        Command::ALL.iter().copied().find(|&other| {
            other != command
                && other.scope().overlaps(command.scope())
                && Platform::ALL.into_iter().any(|platform| {
                    command.available(platform) && self.matches(other, platform, chord)
                })
        })
    }
}

pub fn keymap(store: &SharedPreferences) -> Keymap {
    store.borrow().shortcuts.clone()
}

pub fn resolve(
    store: &SharedPreferences,
    scope: Scope,
    platform: Platform,
    chord: Chord,
) -> Option<Command> {
    store.borrow().shortcuts.find(scope, platform, chord)
}

pub fn resolve_in_focus(
    store: &SharedPreferences,
    focus: Focus,
    platform: Platform,
    chord: Chord,
) -> Option<Command> {
    store
        .borrow()
        .shortcuts
        .find_in_focus(focus, platform, chord)
}

pub fn change(store: &SharedPreferences, change: Change) -> Result<(), String> {
    let mut state = store.borrow_mut();
    let conn = state
        .conn
        .as_mut()
        .ok_or_else(|| text("Shortcut settings are unavailable.").into_owned())?;
    let transaction = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(save_error)?;
    let mut next = Keymap::load(Some(&transaction));
    match change {
        Change::Set(command, chord) => {
            if command.scope() == Scope::Editor {
                let m = chord.modifiers;
                if !m.primary && !m.secondary && !m.alt && !matches!(chord.key, F1..=F24) {
                    return Err(
                        text("Use a modifier or function key for a general shortcut.").into_owned(),
                    );
                }
                if chord.is_native_editing() {
                    return Err(text("This shortcut is reserved for text editing.").into_owned());
                }
            }
            if let Some(other) = next.conflict(command, chord) {
                return Err(conflict_error(other));
            }
            next.0.insert(command.id().into(), Some(chord.to_string()));
        }
        Change::Disable(command) => {
            next.0.insert(command.id().into(), None);
        }
        Change::Reset(command) => {
            next.0.remove(command.id());
            for platform in Platform::ALL {
                for chord in next.bindings(command, platform) {
                    if let Some(other) = next.conflict(command, chord) {
                        return Err(conflict_error(other));
                    }
                }
            }
        }
        Change::ResetAll => next.0.clear(),
    }
    write_string(
        &transaction,
        SETTINGS_KEY,
        &serde_json::to_string(&next.0).expect("serialize shortcut settings"),
    )
    .map_err(save_error)?;
    transaction.commit().map_err(save_error)?;
    if next == state.shortcuts {
        return Ok(());
    }
    state.shortcuts = next;
    crate::notify_listeners(state);
    Ok(())
}

fn conflict_error(command: Command) -> String {
    text_args(
        "This shortcut is already assigned to %{command}.",
        &[("command", text(command.label()).into_owned())],
    )
}

fn save_error(error: rusqlite::Error) -> String {
    text_args(
        "Could not save shortcuts: %{error}",
        &[("error", error.to_string())],
    )
}

#[cfg(test)]
mod focused_shortcuts {
    use super::*;

    #[test]
    fn same_chord_targets_the_focused_panel() {
        let keymap = Keymap::default();
        let copy = "Primary+C".parse().unwrap();
        let play = "Space".parse().unwrap();
        let undo = "Primary+Z".parse().unwrap();

        for platform in Platform::ALL {
            assert_eq!(
                keymap.find_in_focus(Focus::Timeline, platform, copy),
                Some(Command::Copy)
            );
            assert_eq!(
                keymap.find_in_focus(Focus::Preview, platform, copy),
                Some(Command::CopyPreviewText)
            );
            assert_eq!(keymap.find_in_focus(Focus::Editor, platform, copy), None);
            assert_eq!(keymap.find_in_focus(Focus::Editor, platform, play), None);
            for focus in [Focus::Timeline, Focus::Preview] {
                assert_eq!(
                    keymap.find_in_focus(focus, platform, play),
                    Some(Command::PlayPause)
                );
            }
            for focus in Focus::ALL {
                assert_eq!(
                    keymap.find_in_focus(focus, platform, undo),
                    Some(Command::Undo)
                );
            }
        }

        assert_eq!(keymap.conflict(Command::Copy, copy), None);
        assert_eq!(keymap.conflict(Command::CopyPreviewText, copy), None);
        assert!(keymap.conflict(Command::Split, play).is_some());
    }
}
