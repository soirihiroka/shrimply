//! Portable shortcut strings and labels for Nori keyboard events.
use crate::{Key, KeyState, KeyboardEvent, Modifiers};
use std::{fmt, str::FromStr};

mod map;
pub use map::Keymap;

/// Keyboard conventions for default bindings and display. Serialized chords
/// use Primary and Secondary so preferences work with either convention.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShortcutStyle {
    Apple,
    Standard,
}

impl ShortcutStyle {
    pub const ALL: [Self; 2] = [Self::Apple, Self::Standard];
    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::Apple
    } else {
        Self::Standard
    };
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Chord {
    pub key: Key,
    pub modifiers: Modifiers,
}

const NAMED_KEYS: &[(Key, &str)] = &[
    (Key::Space, "Space"),
    (Key::Enter, "Enter"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::ArrowUp, "Up"),
    (Key::ArrowDown, "Down"),
    (Key::ArrowLeft, "Left"),
    (Key::ArrowRight, "Right"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "Page Up"),
    (Key::PageDown, "Page Down"),
];

fn name(key: Key) -> Option<&'static str> {
    NAMED_KEYS
        .iter()
        .find_map(|&(k, label)| (key == k).then_some(label))
}

impl Chord {
    pub fn from_event(event: KeyboardEvent) -> Option<Self> {
        if event.state == KeyState::Released {
            return None;
        }
        let key = match event.physical_digit {
            Some(d @ 0..=9) if event.modifiers.shift => Key::Character((b'0' + d) as char),
            _ => event.key,
        };
        Self::new(key, event.modifiers)
    }

    pub fn new(key: Key, mut modifiers: Modifiers) -> Option<Self> {
        let key = match key {
            Key::Character(' ') => Key::Space,
            Key::Character(c) if !c.is_control() => {
                // Keyboard layouts already apply Shift to punctuation such as ? and +.
                if c.is_ascii_punctuation() {
                    modifiers.shift = false;
                }
                Key::Character(c.to_lowercase().next()?)
            }
            Key::Function(1..=24) => key,
            Key::Enter
                if !(modifiers.ctrl || modifiers.meta || modifiers.alt || modifiers.shift) =>
            {
                return None;
            }
            _ if name(key).is_some() => key,
            _ => return None,
        };
        Some(Self { key, modifiers })
    }

    pub fn key_label(self) -> String {
        match self.key {
            Key::Character(c) => {
                let mut upper = c.to_uppercase();
                let first = upper.next().expect("one uppercase key");
                upper.next().map_or(first, |_| c).to_string()
            }
            Key::Function(n) => format!("F{n}"),
            key => name(key).expect("valid shortcut key").to_owned(),
        }
    }

    pub fn modifier_labels<'a>(
        self,
        style: ShortcutStyle,
    ) -> impl Iterator<Item = &'a str> + Clone {
        let m = self.modifiers;
        let names = match style {
            ShortcutStyle::Apple => [
                (m.secondary(), "⌃"),
                (m.alt, "⌥"),
                (m.shift, "⇧"),
                (m.primary(), "⌘"),
            ],
            ShortcutStyle::Standard => [
                (m.primary(), "Ctrl"),
                (m.alt, "Alt"),
                (m.shift, "Shift"),
                (m.secondary(), "Meta"),
            ],
        };
        names
            .into_iter()
            .filter_map(|(active, name)| active.then_some(name))
    }

    pub fn label(self, style: ShortcutStyle) -> String {
        let mut label = String::new();
        for name in self.modifier_labels(style) {
            label.push_str(name);
            if style == ShortcutStyle::Standard {
                label.push('+');
            }
        }
        label.push_str(&self.key_label());
        label
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (enabled, name) in [
            (m.primary(), "Primary+"),
            (m.secondary(), "Secondary+"),
            (m.alt, "Alt+"),
            (m.shift, "Shift+"),
        ] {
            if enabled {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Character(c) => write!(f, "{c}"),
            _ => f.write_str(&self.key_label()),
        }
    }
}

/// Parse a physical or portable modifier name and preserve the event's key as
/// entered. Chord normalization only applies when resolving a binding.
impl FromStr for KeyboardEvent {
    type Err = ();

    fn from_str(mut value: &str) -> Result<Self, Self::Err> {
        let mut modifiers = Modifiers::default();
        // Stop at a literal + so that "Primary++" binds the plus key.
        while let Some((modifier, remaining)) = value.split_once('+') {
            match modifier {
                "Primary" if ShortcutStyle::CURRENT == ShortcutStyle::Apple => {
                    modifiers.meta = true
                }
                "Secondary" if ShortcutStyle::CURRENT == ShortcutStyle::Apple => {
                    modifiers.ctrl = true
                }
                "Primary" => modifiers.ctrl = true,
                "Secondary" => modifiers.meta = true,
                "Ctrl" => modifiers.ctrl = true,
                "Meta" => modifiers.meta = true,
                "Alt" => modifiers.alt = true,
                "Shift" => modifiers.shift = true,
                _ => break,
            }
            value = remaining;
        }
        let key = if let Some(&(key, _)) = NAMED_KEYS.iter().find(|&&(_, name)| name == value) {
            key
        } else if let Some(n) = value.strip_prefix('F').filter(|n| !n.is_empty()) {
            match n.parse() {
                Ok(n @ 1..=24) => Key::Function(n),
                _ => return Err(()),
            }
        } else {
            match value {
                "Escape" => Key::Escape,
                "Tab" => Key::Tab,
                "BrowserBack" => Key::BrowserBack,
                "PageUp" => Key::PageUp,
                "PageDown" => Key::PageDown,
                _ => match Key::character(value) {
                    Key::Unknown => return Err(()),
                    key => key,
                },
            }
        };
        Ok(Self {
            key,
            modifiers,
            ..Default::default()
        })
    }
}

impl FromStr for Chord {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_event(value.parse()?).ok_or(())
    }
}

/// Start work while the host is borrowed, then return an owned future. A
/// window or component can cancel delivery by dropping its task on unmount.
pub type Pending = std::pin::Pin<Box<dyn Future<Output = Result<(), String>>>>;

pub enum Handler<App, Window> {
    Sync(fn(&mut App, &Window)),
    Async(fn(&mut App, &Window) -> Result<Option<Pending>, String>),
}

pub struct Registration<C, S, App, Window> {
    pub command: C,
    pub scope: S,
    pub label: &'static str,
    /// None hides a style-specific command. An empty list means unbound.
    pub defaults: fn(ShortcutStyle) -> Option<&'static [&'static str]>,
    pub repeat: bool,
    pub handler: Handler<App, Window>,
}

/// The same entries drive dispatch, shortcut settings and menu labels.
pub struct Registry<C: 'static, S: 'static, App: 'static, Window: 'static>(
    Box<[&'static Registration<C, S, App, Window>]>,
);

impl<C: Copy + AsRef<str>, S: Copy, A, W> Registry<C, S, A, W> {
    /// Link order is unspecified. Sort once so menus and conflicts are stable.
    pub fn new(entries: impl IntoIterator<Item = &'static Registration<C, S, A, W>>) -> Self {
        let mut entries: Vec<_> = entries.into_iter().collect();
        entries.sort_unstable_by(|a, b| a.command.as_ref().cmp(b.command.as_ref()));
        for pair in entries.windows(2) {
            let id = pair[0].command.as_ref();
            assert_ne!(id, pair[1].command.as_ref(), "duplicate command {id}");
        }
        Self(entries.into_boxed_slice())
    }

    pub fn entries(&self) -> impl Iterator<Item = &'static Registration<C, S, A, W>> + '_ {
        self.0.iter().copied()
    }

    pub fn find(&self, id: &str) -> Option<&'static Registration<C, S, A, W>> {
        let i = self
            .0
            .binary_search_by(|entry| entry.command.as_ref().cmp(id))
            .ok()?;
        Some(self.0[i])
    }

    pub fn keymap<O: AsRef<[String]>>(
        &self,
        style: ShortcutStyle,
        overrides: &std::collections::BTreeMap<String, O>,
    ) -> Keymap<C, S> {
        self.0
            .iter()
            .flat_map(|entry| {
                let defaults = (entry.defaults)(style);
                let custom = overrides.get(entry.command.as_ref());
                let keys = defaults.filter(|_| custom.is_none()).unwrap_or_default();
                let assigned = defaults
                    .and(custom)
                    .into_iter()
                    .flat_map(|list| list.as_ref().iter())
                    .filter_map(|key| key.parse().ok());
                keys.iter()
                    .map(|key| key.parse().expect("valid default shortcut"))
                    .chain(assigned)
                    .map(|chord| (entry.command, entry.scope, chord))
            })
            .collect()
    }
}
