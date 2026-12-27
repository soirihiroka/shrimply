//! Feature modules submit their commands beside their implementations.
use nori::input;
mod overlay;
mod presets;
mod settings;
use super::*;
pub(super) use nori::input::shortcut::{Chord, ShortcutStyle};
use nori::input::shortcut::{Handler, Registration, Registry};
pub(super) use presets::FileAction;
pub(super) use settings::{apply, apply_to_keymap, snapshot};
use std::sync::LazyLock;

pub(super) type Keymap = nori::input::shortcut::Keymap<Command, Scope>;
// A cleared or rebound gesture must not fall through to the widget's built-in shortcut.
pub(super) static DEFAULTS: LazyLock<Keymap> = LazyLock::new(|| {
    REGISTRY.keymap(
        ShortcutStyle::CURRENT,
        &app_settings::shortcuts::Shortcuts::default().overrides,
    )
});
pub(super) type Entry = Registration<Command, Scope, App, ActiveEventLoop>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Command(pub(in crate::app) &'static str);

impl AsRef<str> for Command {
    fn as_ref(&self) -> &str {
        self.0
    }
}

pub(super) struct Registered(pub Entry);
inventory::collect!(Registered);

pub(super) static REGISTRY: LazyLock<Registry<Command, Scope, App, ActiveEventLoop>> =
    LazyLock::new(|| Registry::new(inventory::iter::<Registered>.into_iter().map(|e| &e.0)));

// A project menu action already owns its ID and label. Other commands supply
// those two strings locally. Both forms generate a typed ID and one entry.
macro_rules! register {
    (@meta ($id:literal, $label:literal)) => { ($id, $label) };
    (@meta $action:ident) => {{
        let action = $crate::app::project_menu::Action::$action;
        (action.id(), action.label())
    }};
    (@bindings hidden) => { None };
    (@bindings [$($key:literal),*]) => { Some(&[$($key),*]) };
    (@keys { $($style:ident: $keys:tt),+ $(,)? }) => {
        |style| match style {
            $($crate::app::shortcuts::ShortcutStyle::$style => register!(@bindings $keys)),+
        }
    };
    (@keys $keys:tt) => { |_| register!(@bindings $keys) };
    (@repeat once) => { false };
    (@repeat) => { true };
    ($scope:ident { $($(#[$attr:meta])* $name:ident $meta:tt : $keys:tt $($policy:ident)? => $handler:expr;)+ }) => {
        $(
            $(#[$attr])*
            const _: () = {
                use $crate::app::shortcuts::{Command as Id, Entry, Registered, Scope, register};
                const META: (&str, &str) = register!(@meta $meta);
                impl Id {
                    pub(in crate::app) const $name: Self = Self(META.0);
                }
                inventory::submit! {
                    Registered(Entry {
                        command: Id::$name,
                        scope: Scope::$scope,
                        label: META.1,
                        defaults: register!(@keys $keys),
                        repeat: register!(@repeat $($policy)?),
                        handler: $handler,
                    })
                }
            };
        )+
    };
}
pub(super) use register;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Editor,
    Playback,
    Timeline,
    Preview,
    Paint,
    Graph,
    Text,
    Code,
    CodeFind,
}

impl Scope {
    pub const ALL: [Self; 9] = [
        Self::Editor,
        Self::Playback,
        Self::Timeline,
        Self::Preview,
        Self::Paint,
        Self::Graph,
        Self::Text,
        Self::Code,
        Self::CodeFind,
    ];

    const fn meta(self) -> (&'static str, &'static str, &'static str, Color) {
        match self {
            Self::Editor => (
                "editor",
                "General",
                "preferences-desktop-keyboard-shortcuts-symbolic",
                Color::ACCENT_PURPLE,
            ),
            Self::Playback => (
                "playback",
                "Playback",
                "media-playback-start-symbolic",
                Color::ACCENT_GREEN,
            ),
            Self::Timeline => (
                "timeline",
                "Timeline",
                "view-list-symbolic",
                Color::ACCENT_ORANGE,
            ),
            Self::Graph => (
                "graph",
                "Keyframe Graph",
                "view-list-symbolic",
                Color::ACCENT_PURPLE,
            ),
            Self::Text => (
                "text",
                "Text Editing",
                "input-keyboard-symbolic",
                Color::ACCENT_GREEN,
            ),
            Self::Code => (
                "code",
                "Code Editor",
                "input-keyboard-symbolic",
                Color::ACCENT_GREEN,
            ),
            Self::CodeFind => (
                "code-find",
                "Find in Code",
                "system-search-symbolic",
                Color::ACCENT_GREEN,
            ),
            Self::Paint => ("paint", "Paint", "draw-symbolic", Color::ACCENT_BLUE),
            Self::Preview => (
                "preview",
                "Preview",
                "view-fullscreen-symbolic",
                Color::ACCENT_BLUE,
            ),
        }
    }

    pub fn id(self) -> &'static str {
        self.meta().0
    }

    fn overlaps(self, other: Self) -> bool {
        // Code widgets and the graph handle their own commands before
        // falling back to the application and transport respectively.
        if matches!(
            (self, other),
            (Self::Code | Self::CodeFind, Self::Editor)
                | (Self::Editor, Self::Code | Self::CodeFind)
                | (Self::Graph, Self::Playback)
                | (Self::Playback, Self::Graph)
        ) {
            return false;
        }
        Self::ALL
            .into_iter()
            .any(|focus| focus.chain().contains(&self) && focus.chain().contains(&other))
    }
    pub fn chain(self) -> &'static [Scope] {
        match self {
            Self::Editor => &[Scope::Editor],
            Self::Graph => &[Scope::Graph, Scope::Playback, Scope::Editor],
            Self::Text => &[Scope::Text, Scope::Editor],
            Self::Code => &[Scope::Code, Scope::Text, Scope::Editor],
            Self::CodeFind => &[Scope::CodeFind, Scope::Code, Scope::Text, Scope::Editor],
            Self::Playback => &[Scope::Playback, Scope::Editor],
            Self::Timeline => &[Scope::Timeline, Scope::Playback, Scope::Editor],
            Self::Paint => &[Scope::Paint, Scope::Preview, Scope::Playback, Scope::Editor],
            Self::Preview => &[Scope::Preview, Scope::Playback, Scope::Editor],
        }
    }
}

impl Command {
    pub(super) fn entry(self) -> &'static Entry {
        REGISTRY.find(self.0).expect("registered command")
    }

    pub(super) fn from_id(id: &str) -> Option<Self> {
        REGISTRY.find(id).map(|e| e.command)
    }
}

impl App {
    pub(super) fn dispatch_command(
        &mut self,
        command: Command,
        repeat: bool,
        event_loop: &ActiveEventLoop,
    ) {
        let entry = command.entry();
        if repeat && !entry.repeat {
            return;
        }
        if self
            .focused_code()
            .is_some_and(|c| c.editor.composition_utf16().is_some())
        {
            return;
        }
        match entry.handler {
            Handler::Sync(run) => run(self, event_loop),
            Handler::Async(start) => {
                if let Err(error) = self.run_pending(|app| start(app, event_loop)) {
                    self.report(error);
                }
            }
        }
    }
}
