//! Native system menu bar for macOS (`NSApp.mainMenu`) and Linux global-menu
//! desktops (KDE Plasma Wayland `org_kde_kwin_appmenu` & X11 `com.canonical.dbusmenu`).

use super::*;
use nori_winit::menu_bar::{MenuShortcut, NativeMenuItem};
use shrimply_editor_state::preferences::shortcuts::{self, Command as Shortcut};
use shrimply_preferences_core::SharedPreferences;
use shrimply_timeline_nori::scene::KeyAction;
use winit::keyboard::Key;

#[derive(Clone, Copy, PartialEq, Eq)]
struct MenuBarKey {
    editing: bool,
    accepts_text: bool,
    can_undo: bool,
    can_redo: bool,
    export_open: bool,
    inspector_open: bool,
    timeline_open: bool,
    prefs_version: u64,
    locale_ptr: usize,
}

#[derive(Clone, Copy)]
enum MenuCommand {
    Project(project_menu::Action),
    Export,
    Inspector,
    Timeline,
    Fullscreen,
    Cut,
    Copy,
    Paste,
    Split,
    Group,
    Ungroup,
}

pub(super) struct SystemMenuBar {
    key: Option<MenuBarKey>,
    commands: Vec<MenuCommand>,
    prefs_version: Rc<Cell<u64>>,
    #[cfg(target_os = "macos")]
    native: nori_winit::menu_bar::MenuBar,
    #[cfg(target_os = "linux")]
    linux: linux_dbus::Host,
}

impl SystemMenuBar {
    pub(super) fn new(
        window: &WindowHost,
        preferences: &SharedPreferences,
        proxy: EventLoopProxy<Event>,
    ) -> Option<Self> {
        let track_prefs = || {
            let version = Rc::new(Cell::new(0u64));
            preferences::connect_weak(preferences, &version, |v, _| {
                v.set(v.get().wrapping_add(1));
            });
            version
        };
        #[cfg(target_os = "macos")]
        {
            let _ = window;
            let native = nori_winit::menu_bar::MenuBar::new(move |id| {
                let _ = proxy.send_event(Event::MenuBar(id));
            })?;
            Some(Self {
                key: None,
                commands: Vec::new(),
                prefs_version: track_prefs(),
                native,
            })
        }
        #[cfg(target_os = "linux")]
        {
            let target = window.linux_appmenu_target()?;
            let linux = linux_dbus::Host::start(window, target, proxy)?;
            Some(Self {
                key: None,
                commands: Vec::new(),
                prefs_version: track_prefs(),
                linux,
            })
        }
    }
}

fn shortcut_for(keymap: &shortcuts::Keymap, command: Shortcut) -> Option<MenuShortcut> {
    let chord = keymap.bindings(command, settings::PLATFORM).next()?;
    let m = chord.modifiers;
    let is_fn_key = (shortcuts::F1..=shortcuts::F24).contains(&chord.key);
    if !(m.primary || m.secondary || m.alt || (cfg!(target_os = "linux") && is_fn_key)) {
        return None;
    }
    let key = if cfg!(target_os = "linux") {
        shortcuts::named_key(chord.key).unwrap_or_else(|| chord.key.to_uppercase().to_string())
    } else {
        chord.key.to_lowercase().to_string()
    };
    Some(MenuShortcut {
        key,
        primary: m.primary,
        secondary: m.secondary,
        shift: m.shift,
        alt: m.alt,
    })
}

impl App {
    pub(super) fn init_menu_bar(&mut self) {
        if self.ui.menu_bar.is_none()
            && let Some(window) = &self.ui.window
        {
            self.ui.menu_bar = SystemMenuBar::new(window, &self.preferences, self.proxy.clone());
        }
        self.sync_menu_bar();
    }

    pub(super) fn sync_menu_bar(&mut self) {
        let Some(bar) = self.ui.menu_bar.as_ref() else {
            return;
        };
        let prefs_version = bar.prefs_version.get();
        let (editing, can_undo, can_redo, inspector_open, timeline_open) = match &self.screen {
            Screen::Editor(editor) => (
                true,
                shrimply_project_document::project::can_undo(),
                shrimply_project_document::project::can_redo(),
                editor.view.inspector_visible,
                editor.view.timeline_visible,
            ),
            _ => (false, false, false, false, false),
        };
        let accepts_text = self.accepts_text();
        let key = MenuBarKey {
            editing,
            accepts_text,
            can_undo,
            can_redo,
            export_open: self.export.is_some(),
            inspector_open,
            timeline_open,
            prefs_version,
            locale_ptr: shrimply_i18n::text("File").as_ptr() as usize,
        };
        if self
            .ui
            .menu_bar
            .as_ref()
            .is_some_and(|m| m.key == Some(key))
        {
            return;
        }
        let keymap = shortcuts::keymap(&self.preferences);
        let mut commands = Vec::new();
        let mut action = |label: &str,
                          cmd: MenuCommand,
                          enabled: bool,
                          checked: Option<bool>,
                          shortcut: Option<Shortcut>| {
            let id = commands.len() + 1;
            commands.push(cmd);
            NativeMenuItem::Action {
                label: shrimply_i18n::text(label).into_owned(),
                enabled,
                checked,
                id,
                shortcut: shortcut.and_then(|s| shortcut_for(&keymap, s)),
            }
        };

        use project_menu::Action as Project;
        #[cfg(target_os = "macos")]
        let app_items = vec![
            action(
                "About Shrimply",
                MenuCommand::Project(Project::About),
                true,
                None,
                None,
            ),
            NativeMenuItem::Separator,
            action(
                "Settings…",
                MenuCommand::Project(Project::Preferences),
                true,
                None,
                Some(Shortcut::Preferences),
            ),
            action(
                "Keyboard Shortcuts",
                MenuCommand::Project(Project::Shortcuts),
                true,
                None,
                Some(Shortcut::Shortcuts),
            ),
        ];

        let new_track = NativeMenuItem::Submenu {
            label: shrimply_i18n::text("New Track").into_owned(),
            enabled: editing,
            items: vec![
                action(
                    "Comment Track",
                    MenuCommand::Project(Project::NewCommentTrack),
                    editing,
                    None,
                    None,
                ),
                action(
                    "Caption Track",
                    MenuCommand::Project(Project::NewCaptionTrack),
                    editing,
                    None,
                    None,
                ),
                action(
                    "Video Track",
                    MenuCommand::Project(Project::NewVideoTrack),
                    editing,
                    None,
                    None,
                ),
                action(
                    "Audio Track",
                    MenuCommand::Project(Project::NewAudioTrack),
                    editing,
                    None,
                    None,
                ),
            ],
        };

        let file_items = vec![
            action(
                "New Project",
                MenuCommand::Project(Project::NewProject),
                true,
                None,
                Some(Shortcut::NewProject),
            ),
            action(
                "Open Project…",
                MenuCommand::Project(Project::OpenProject),
                true,
                None,
                Some(Shortcut::OpenProject),
            ),
            NativeMenuItem::Separator,
            new_track,
            NativeMenuItem::Separator,
            action(
                "Save",
                MenuCommand::Project(Project::Save),
                editing,
                None,
                Some(Shortcut::Save),
            ),
            action(
                "Save As…",
                MenuCommand::Project(Project::SaveAs),
                editing,
                None,
                Some(Shortcut::SaveAs),
            ),
            action(
                "Export…",
                MenuCommand::Export,
                editing && !key.export_open,
                None,
                Some(Shortcut::Export),
            ),
            NativeMenuItem::Separator,
            action(
                "Close Window",
                MenuCommand::Project(Project::Close),
                !key.export_open,
                None,
                Some(Shortcut::Close),
            ),
            #[cfg(target_os = "linux")]
            NativeMenuItem::Separator,
            #[cfg(target_os = "linux")]
            action(
                "Settings…",
                MenuCommand::Project(Project::Preferences),
                true,
                None,
                Some(Shortcut::Preferences),
            ),
        ];

        let edit_items = vec![
            action(
                "Undo",
                MenuCommand::Project(Project::Undo),
                can_undo || accepts_text,
                None,
                Some(Shortcut::Undo),
            ),
            action(
                "Redo",
                MenuCommand::Project(Project::Redo),
                can_redo || accepts_text,
                None,
                Some(Shortcut::Redo),
            ),
            NativeMenuItem::Separator,
            action(
                "Cut",
                MenuCommand::Cut,
                editing || accepts_text,
                None,
                Some(Shortcut::Cut),
            ),
            action(
                "Copy",
                MenuCommand::Copy,
                editing || accepts_text,
                None,
                Some(Shortcut::Copy),
            ),
            action(
                "Paste",
                MenuCommand::Paste,
                editing || accepts_text,
                None,
                Some(Shortcut::Paste),
            ),
            NativeMenuItem::Separator,
            action(
                "Split",
                MenuCommand::Split,
                editing,
                None,
                Some(Shortcut::Split),
            ),
            action(
                "Group",
                MenuCommand::Group,
                editing,
                None,
                Some(Shortcut::Group),
            ),
            action(
                "Ungroup",
                MenuCommand::Ungroup,
                editing,
                None,
                Some(Shortcut::Ungroup),
            ),
        ];

        let view_items = vec![
            action(
                "Inspector",
                MenuCommand::Inspector,
                editing,
                Some(inspector_open),
                Some(Shortcut::Inspector),
            ),
            action(
                "Timeline",
                MenuCommand::Timeline,
                editing,
                Some(timeline_open),
                Some(Shortcut::Timeline),
            ),
            NativeMenuItem::Separator,
            action(
                "Fullscreen",
                MenuCommand::Fullscreen,
                editing,
                None,
                Some(Shortcut::Fullscreen),
            ),
            NativeMenuItem::Separator,
            action(
                "Restart Local Service",
                MenuCommand::Project(Project::RestartService),
                editing,
                None,
                None,
            ),
            #[cfg(target_os = "linux")]
            NativeMenuItem::Separator,
            #[cfg(target_os = "linux")]
            action(
                "Keyboard Shortcuts",
                MenuCommand::Project(Project::Shortcuts),
                true,
                None,
                Some(Shortcut::Shortcuts),
            ),
            #[cfg(target_os = "linux")]
            action(
                "About Shrimply",
                MenuCommand::Project(Project::About),
                true,
                None,
                None,
            ),
        ];

        let menus = vec![
            NativeMenuItem::Submenu {
                label: shrimply_i18n::text("File").into_owned(),
                enabled: true,
                items: file_items,
            },
            NativeMenuItem::Submenu {
                label: shrimply_i18n::text("Edit").into_owned(),
                enabled: true,
                items: edit_items,
            },
            NativeMenuItem::Submenu {
                label: shrimply_i18n::text("View").into_owned(),
                enabled: true,
                items: view_items,
            },
        ];

        let bar = self.ui.menu_bar.as_mut().unwrap();
        bar.key = Some(key);
        bar.commands = commands;
        #[cfg(target_os = "macos")]
        bar.native.update("Shrimply", &app_items, &menus);
        #[cfg(target_os = "linux")]
        bar.linux.update(menus);
    }

    pub(super) fn dispatch_menu_bar(&mut self, id: usize, event_loop: &ActiveEventLoop) {
        if self.pending_file_op {
            return;
        }
        let Some(cmd) = self
            .ui
            .menu_bar
            .as_ref()
            .and_then(|bar| id.checked_sub(1).and_then(|i| bar.commands.get(i).copied()))
        else {
            return;
        };
        match cmd {
            MenuCommand::Project(project_menu::Action::NewProject)
                if !matches!(self.screen, Screen::Editor(_)) =>
            {
                self.activate(Action::NewProject, event_loop);
            }
            MenuCommand::Project(project_menu::Action::OpenProject)
                if !matches!(self.screen, Screen::Editor(_)) =>
            {
                self.activate(Action::OpenProject, event_loop);
            }
            MenuCommand::Project(project_menu::Action::Preferences) => {
                self.activate(Action::Settings, event_loop);
            }
            MenuCommand::Project(project_menu::Action::Close) => {
                self.activate(Action::Window(window::Command::Close), event_loop);
            }
            MenuCommand::Project(
                action @ (project_menu::Action::Undo | project_menu::Action::Redo),
            ) if self.accepts_text() => {
                let prev = self.ui.modifiers;
                let mut mods = if cfg!(target_os = "macos") {
                    ModifiersState::SUPER
                } else {
                    ModifiersState::CONTROL
                };
                if matches!(action, project_menu::Action::Redo) {
                    mods |= ModifiersState::SHIFT;
                }
                self.ui.modifiers = mods;
                self.edit_text(&Key::Character("z".into()), None);
                self.ui.modifiers = prev;
            }
            MenuCommand::Project(action) => self.project_action(action, event_loop),
            MenuCommand::Export => self.activate(Action::Export, event_loop),
            MenuCommand::Inspector => self.activate(Action::Inspector, event_loop),
            MenuCommand::Timeline => self.activate(Action::Timeline, event_loop),
            MenuCommand::Fullscreen => self.activate(Action::Fullscreen, event_loop),
            MenuCommand::Cut | MenuCommand::Copy | MenuCommand::Paste => {
                if self.accepts_text() {
                    let key_ch = match cmd {
                        MenuCommand::Cut => "x",
                        MenuCommand::Copy => "c",
                        _ => "v",
                    };
                    let prev = self.ui.modifiers;
                    self.ui.modifiers = if cfg!(target_os = "macos") {
                        ModifiersState::SUPER
                    } else {
                        ModifiersState::CONTROL
                    };
                    self.edit_text(&Key::Character(key_ch.into()), None);
                    self.ui.modifiers = prev;
                } else if let Screen::Editor(editor) = &mut self.screen {
                    let shortcut = match cmd {
                        MenuCommand::Cut => Shortcut::Cut,
                        MenuCommand::Copy => Shortcut::Copy,
                        _ => Shortcut::Paste,
                    };
                    let result = editor
                        .timeline
                        .key_action(KeyAction::from_shortcut(shortcut));
                    self.timeline_result(result);
                }
            }
            MenuCommand::Split | MenuCommand::Group | MenuCommand::Ungroup => {
                if let Screen::Editor(editor) = &mut self.screen {
                    let shortcut = match cmd {
                        MenuCommand::Split => Shortcut::Split,
                        MenuCommand::Group => Shortcut::Group,
                        _ => Shortcut::Ungroup,
                    };
                    let result = editor
                        .timeline
                        .key_action(KeyAction::from_shortcut(shortcut));
                    self.timeline_result(result);
                }
            }
        }
        self.sync_menu_bar();
    }
}

#[cfg(target_os = "linux")]
mod linux_dbus {
    use super::Event;
    use nori_winit::{
        WindowHost,
        menu_bar::{LinuxAppMenuHandle, LinuxAppMenuTarget, NativeMenuItem},
    };
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };
    use tokio::sync::Notify;
    use winit::event_loop::EventLoopProxy;
    use zbus::zvariant::{OwnedValue, Value};

    const OBJECT_PATH: &str = "/MenuBar";
    const STRUCTURAL_ID_START: i32 = 100_000;
    type LayoutNode = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

    #[derive(Clone)]
    struct Node {
        id: i32,
        props: HashMap<String, OwnedValue>,
        children: Vec<i32>,
    }

    struct State {
        revision: u32,
        nodes: HashMap<i32, Node>,
    }

    impl State {
        fn new() -> Self {
            let mut nodes = HashMap::new();
            nodes.insert(
                0,
                Node {
                    id: 0,
                    props: HashMap::from([(
                        "children-display".to_string(),
                        OwnedValue::from(zbus::zvariant::Str::from("submenu")),
                    )]),
                    children: Vec::new(),
                },
            );
            Self { revision: 1, nodes }
        }

        fn replace(&mut self, menus: &[NativeMenuItem]) {
            self.revision = self.revision.wrapping_add(1).max(1);
            self.nodes.clear();
            let mut next_structural_id: i32 = STRUCTURAL_ID_START;
            fn build(
                items: &[NativeMenuItem],
                nodes: &mut HashMap<i32, Node>,
                next_id: &mut i32,
            ) -> Vec<i32> {
                let mut ids = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        NativeMenuItem::Separator => {
                            let id = *next_id;
                            *next_id += 1;
                            let mut props = HashMap::new();
                            props.insert(
                                "type".to_string(),
                                OwnedValue::from(zbus::zvariant::Str::from("separator")),
                            );
                            props.insert("visible".to_string(), OwnedValue::from(true));
                            nodes.insert(
                                id,
                                Node {
                                    id,
                                    props,
                                    children: Vec::new(),
                                },
                            );
                            ids.push(id);
                        }
                        NativeMenuItem::Action {
                            label,
                            enabled,
                            checked,
                            id,
                            shortcut,
                        } => {
                            let nid = *id as i32;
                            let mut props = HashMap::new();
                            props.insert(
                                "label".to_string(),
                                OwnedValue::from(zbus::zvariant::Str::from(label.clone())),
                            );
                            props.insert("enabled".to_string(), OwnedValue::from(*enabled));
                            props.insert("visible".to_string(), OwnedValue::from(true));
                            if let Some(state) = *checked {
                                props.insert(
                                    "toggle-type".to_string(),
                                    OwnedValue::from(zbus::zvariant::Str::from("checkmark")),
                                );
                                props.insert(
                                    "toggle-state".to_string(),
                                    OwnedValue::from(i32::from(state)),
                                );
                            }
                            if let Some(sc) = shortcut {
                                let mut parts = Vec::new();
                                if sc.primary {
                                    parts.push("Control".to_string());
                                }
                                if sc.secondary {
                                    parts.push("Super".to_string());
                                }
                                if sc.shift {
                                    parts.push("Shift".to_string());
                                }
                                if sc.alt {
                                    parts.push("Alt".to_string());
                                }
                                if !sc.key.is_empty() {
                                    parts.push(sc.key.clone());
                                }
                                if let Ok(val) = OwnedValue::try_from(Value::from(vec![parts])) {
                                    props.insert("shortcut".to_string(), val);
                                }
                            }
                            nodes.insert(
                                nid,
                                Node {
                                    id: nid,
                                    props,
                                    children: Vec::new(),
                                },
                            );
                            ids.push(nid);
                        }
                        NativeMenuItem::Submenu {
                            label,
                            enabled,
                            items,
                        } => {
                            let id = *next_id;
                            *next_id += 1;
                            let children = build(items, nodes, next_id);
                            let mut props = HashMap::new();
                            props.insert(
                                "label".to_string(),
                                OwnedValue::from(zbus::zvariant::Str::from(label.clone())),
                            );
                            props.insert("enabled".to_string(), OwnedValue::from(*enabled));
                            props.insert("visible".to_string(), OwnedValue::from(true));
                            props.insert(
                                "children-display".to_string(),
                                OwnedValue::from(zbus::zvariant::Str::from("submenu")),
                            );
                            nodes.insert(
                                id,
                                Node {
                                    id,
                                    props,
                                    children,
                                },
                            );
                            ids.push(id);
                        }
                    }
                }
                ids
            }
            let children = build(menus, &mut self.nodes, &mut next_structural_id);
            let mut root_props = HashMap::new();
            root_props.insert(
                "children-display".to_string(),
                OwnedValue::from(zbus::zvariant::Str::from("submenu")),
            );
            self.nodes.insert(
                0,
                Node {
                    id: 0,
                    props: root_props,
                    children,
                },
            );
        }

        fn layout_node(&self, id: i32, depth: i32) -> LayoutNode {
            let Some(node) = self.nodes.get(&id) else {
                return (id, HashMap::new(), Vec::new());
            };
            let children = if depth == 0 {
                Vec::new()
            } else {
                let next_depth = if depth < 0 { -1 } else { depth - 1 };
                node.children
                    .iter()
                    .filter_map(|&cid| {
                        let sub = self.layout_node(cid, next_depth);
                        OwnedValue::try_from(Value::from(sub)).ok()
                    })
                    .collect()
            };
            (node.id, node.props.clone(), children)
        }
    }

    struct DBusMenu {
        state: Arc<Mutex<State>>,
        proxy: EventLoopProxy<Event>,
    }

    #[zbus::interface(name = "com.canonical.dbusmenu")]
    impl DBusMenu {
        #[zbus(property)]
        fn version(&self) -> u32 {
            3
        }

        #[zbus(property)]
        fn text_direction(&self) -> &str {
            "ltr"
        }

        #[zbus(property)]
        fn status(&self) -> &str {
            "normal"
        }

        #[zbus(property)]
        fn icon_theme_path(&self) -> Vec<String> {
            Vec::new()
        }

        fn get_layout(
            &self,
            parent_id: i32,
            recursion_depth: i32,
            _property_names: Vec<String>,
        ) -> (u32, LayoutNode) {
            let state = self.state.lock().unwrap();
            (
                state.revision,
                state.layout_node(parent_id, recursion_depth),
            )
        }

        fn get_group_properties(
            &self,
            ids: Vec<i32>,
            _property_names: Vec<String>,
        ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
            let state = self.state.lock().unwrap();
            ids.into_iter()
                .filter_map(|id| state.nodes.get(&id).map(|n| (id, n.props.clone())))
                .collect()
        }

        fn get_property(&self, id: i32, name: String) -> zbus::fdo::Result<OwnedValue> {
            let state = self.state.lock().unwrap();
            state
                .nodes
                .get(&id)
                .and_then(|n| n.props.get(&name).cloned())
                .ok_or_else(|| zbus::fdo::Error::Failed("Unknown menu property".into()))
        }

        fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
            if event_id == "clicked" && id > 0 && id < STRUCTURAL_ID_START {
                let _ = self.proxy.send_event(Event::MenuBar(id as usize));
            }
        }

        fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
            for (id, event_id, _, _) in events {
                if event_id == "clicked" && id > 0 && id < STRUCTURAL_ID_START {
                    let _ = self.proxy.send_event(Event::MenuBar(id as usize));
                }
            }
            Vec::new()
        }

        fn about_to_show(&self, _id: i32) -> bool {
            false
        }

        fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
            (Vec::new(), Vec::new())
        }

        #[zbus(signal)]
        async fn layout_updated(
            emitter: &zbus::object_server::SignalEmitter<'_>,
            revision: u32,
            parent: i32,
        ) -> zbus::Result<()>;
    }

    pub(super) struct Host {
        state: Arc<Mutex<State>>,
        notify: Arc<Notify>,
        _handle: LinuxAppMenuHandle,
        task: tokio::task::JoinHandle<()>,
    }

    impl Host {
        pub(super) fn start(
            window: &WindowHost,
            target: LinuxAppMenuTarget,
            proxy: EventLoopProxy<Event>,
        ) -> Option<Self> {
            let state = Arc::new(Mutex::new(State::new()));
            let notify = Arc::new(Notify::new());
            let state_bg = state.clone();
            let notify_bg = notify.clone();
            let (conn, unique) = shrimply_rpc::block_on(async {
                let conn = zbus::Connection::session().await.ok()?;
                if let LinuxAppMenuTarget::X11(_) = target {
                    let dbus = zbus::fdo::DBusProxy::new(&conn).await.ok()?;
                    let name =
                        zbus::names::BusName::try_from("com.canonical.AppMenu.Registrar").ok()?;
                    if !dbus.name_has_owner(name).await.unwrap_or(false) {
                        return None;
                    }
                }
                let unique = conn.unique_name()?.to_string();
                conn.object_server()
                    .at(
                        OBJECT_PATH,
                        DBusMenu {
                            state: state_bg.clone(),
                            proxy,
                        },
                    )
                    .await
                    .ok()?;
                Some((conn, unique))
            })
            .ok()??;
            let handle = window.attach_linux_appmenu(&unique, OBJECT_PATH)?;
            let task = shrimply_rpc::spawn(async move {
                if let LinuxAppMenuTarget::X11(xid) = target
                    && let Ok(registrar) = zbus::Proxy::new(
                        &conn,
                        "com.canonical.AppMenu.Registrar",
                        "/com/canonical/AppMenu/Registrar",
                        "com.canonical.AppMenu.Registrar",
                    )
                    .await
                    && let Ok(path) = zbus::zvariant::ObjectPath::try_from(OBJECT_PATH)
                {
                    let _: zbus::Result<()> = registrar.call("RegisterWindow", &(xid, path)).await;
                }
                loop {
                    notify_bg.notified().await;
                    let rev = state_bg.lock().unwrap().revision;
                    if let Ok(iface) = conn
                        .object_server()
                        .interface::<_, DBusMenu>(OBJECT_PATH)
                        .await
                    {
                        let _ = DBusMenu::layout_updated(iface.signal_emitter(), rev, 0).await;
                    }
                }
            })
            .ok()?;
            Some(Self {
                state,
                notify,
                _handle: handle,
                task,
            })
        }

        pub(super) fn update(&self, menus: Vec<NativeMenuItem>) {
            self.state.lock().unwrap().replace(&menus);
            self.notify.notify_one();
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            self.task.abort();
        }
    }
}
