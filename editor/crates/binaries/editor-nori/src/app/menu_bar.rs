//! Native system menu bar for macOS (`NSApp.mainMenu`) and Linux global-menu
//! desktops (KDE Plasma Wayland `org_kde_kwin_appmenu` & X11 `com.canonical.dbusmenu`).

use super::*;
use crate::app::shortcuts::{self, Command as Shortcut, Scope};
use nori::input::{Key, shortcut::Chord};
use nori_winit::menu_bar::NativeMenuItem;

#[derive(PartialEq)]
struct MenuBarKey {
    editing: bool,
    can_undo: bool,
    can_redo: bool,
    export_open: bool,
    inspector_open: bool,
    timeline_open: bool,
    focus: Scope,
    modal: bool,
    shortcuts: Rc<shortcuts::Keymap>,
    locale_ptr: usize,
}

impl MenuBarKey {
    fn binding(&self, command: Shortcut) -> Option<Chord> {
        if self.modal {
            return None;
        }
        self.shortcuts.bindings(command).find(|&chord| {
            let m = chord.modifiers;
            (m.ctrl
                || m.meta
                || m.alt
                || (cfg!(target_os = "linux") && matches!(chord.key, Key::Function(_))))
                && self.shortcuts.resolve(self.focus.chain(), chord) == Some(command)
        })
    }
}

#[derive(Clone, Copy)]
enum Target {
    Command(Shortcut),
    Project(project_menu::Action),
}

pub(super) struct SystemMenuBar {
    key: Option<MenuBarKey>,
    commands: Vec<Option<Target>>,
    #[cfg(target_os = "macos")]
    native: nori_winit::menu_bar::MenuBar,
    #[cfg(target_os = "linux")]
    linux: linux_dbus::Host,
}

impl SystemMenuBar {
    fn new(window: &WindowHost, proxy: EventLoopProxy<Event>) -> Option<Self> {
        #[cfg(target_os = "macos")]
        let native = {
            let _ = window;
            nori_winit::menu_bar::MenuBar::new(move |id| {
                let _ = proxy.send_event(Event::MenuBar(id));
            })?
        };
        #[cfg(target_os = "linux")]
        let linux = linux_dbus::Host::start(window, window.linux_appmenu_target()?, proxy)?;
        Some(Self {
            key: None,
            commands: Vec::new(),
            #[cfg(target_os = "macos")]
            native,
            #[cfg(target_os = "linux")]
            linux,
        })
    }
}

impl App {
    pub(super) fn init_menu_bar(&mut self) {
        if self.ui.menu_bar.is_none()
            && let Some(window) = &self.ui.window
        {
            self.ui.menu_bar = SystemMenuBar::new(window, self.proxy.clone());
        }
        self.sync_menu_bar();
    }

    pub(super) fn sync_menu_bar(&mut self) {
        let Some(bar) = self.ui.menu_bar.as_ref() else {
            return;
        };
        let (editing, can_undo, can_redo, inspector_open, timeline_open) = match &self.screen {
            Screen::Editor(editor) => {
                let layout = editor.panel_layout.get();
                (
                    true,
                    shrimply_project_document::project::can_undo(),
                    shrimply_project_document::project::can_redo(),
                    layout.inspector_visible,
                    layout.timeline_visible,
                )
            }
            _ => (false, false, false, false, false),
        };
        let focus = self.shortcut_focus();
        let accepts_text = focus.chain().contains(&Scope::Text);
        let key = MenuBarKey {
            editing,
            can_undo,
            can_redo,
            export_open: self.export.is_some(),
            inspector_open,
            timeline_open,
            focus,
            modal: self.ui.dialog.is_some(),
            shortcuts: self.shortcuts.get(),
            locale_ptr: shrimply_i18n::text("File").as_ptr() as usize,
        };
        if bar.key.as_ref() == Some(&key) {
            return;
        }

        use Target::{Command, Project};
        use project_menu::Action as ProjectAction;
        let bar = self.ui.menu_bar.as_mut().unwrap();
        bar.commands.clear();
        let mut action = |label: &str, target: Target, enabled: bool| {
            bar.commands.push(enabled.then_some(target));
            NativeMenuItem::Action {
                label: shrimply_i18n::text(label).into_owned(),
                enabled,
                checked: match target {
                    Command(Shortcut::INSPECTOR) => Some(inspector_open),
                    Command(Shortcut::TIMELINE) => Some(timeline_open),
                    _ => None,
                },
                id: bar.commands.len(),
                shortcut: match target {
                    Command(command) => key.binding(command),
                    Project(action) => {
                        Shortcut::from_id(action.id()).and_then(|command| key.binding(command))
                    }
                },
            }
        };

        #[cfg(target_os = "macos")]
        let app_items = vec![
            action("About Shrimply", Project(ProjectAction::About), true),
            NativeMenuItem::Separator,
            action("Settings…", Command(Shortcut::PREFERENCES), true),
            action("Keyboard Shortcuts", Command(Shortcut::SHORTCUTS), true),
            NativeMenuItem::Separator,
            action(Shortcut::QUIT.entry().label, Command(Shortcut::QUIT), true),
        ];

        let new_track = NativeMenuItem::Submenu {
            label: shrimply_i18n::text("New Track").into_owned(),
            enabled: editing,
            items: [
                ProjectAction::NewCommentTrack,
                ProjectAction::NewCaptionTrack,
                ProjectAction::NewVideoTrack,
                ProjectAction::NewAudioTrack,
            ]
            .into_iter()
            .map(|project| action(project.label(), Project(project), editing))
            .collect(),
        };

        let file_items = vec![
            action("New Project", Command(Shortcut::NEW_PROJECT), true),
            action("Open Project…", Command(Shortcut::OPEN_PROJECT), true),
            action("Import…", Command(Shortcut::IMPORT), editing),
            action(
                ProjectAction::MissingMedia.label(),
                Project(ProjectAction::MissingMedia),
                editing,
            ),
            NativeMenuItem::Separator,
            new_track,
            NativeMenuItem::Separator,
            action("Save", Command(Shortcut::SAVE), editing),
            action(
                ProjectAction::SaveAs.label(),
                Command(Shortcut::SAVE_AS),
                editing,
            ),
            action(
                "Export…",
                Command(Shortcut::EXPORT),
                editing && !key.export_open,
            ),
            NativeMenuItem::Separator,
            action("Close Window", Command(Shortcut::CLOSE), !key.export_open),
            #[cfg(target_os = "linux")]
            NativeMenuItem::Separator,
            #[cfg(target_os = "linux")]
            action("Settings…", Command(Shortcut::PREFERENCES), true),
        ];

        let (cut, copy, paste) = match focus {
            _ if accepts_text => (
                Some(Shortcut::TEXT_CUT),
                Shortcut::TEXT_COPY,
                Some(Shortcut::TEXT_PASTE),
            ),
            Scope::Graph => (None, Shortcut::GRAPH_COPY, Some(Shortcut::GRAPH_PASTE)),
            Scope::Preview | Scope::Paint => (None, Shortcut::COPY_PREVIEW_TEXT, None),
            _ => (Some(Shortcut::CUT), Shortcut::COPY, Some(Shortcut::PASTE)),
        };
        let edit_items = vec![
            action("Undo", Command(Shortcut::UNDO), can_undo || accepts_text),
            action("Redo", Command(Shortcut::REDO), can_redo || accepts_text),
            NativeMenuItem::Separator,
            action(
                "Cut",
                Command(cut.unwrap_or(Shortcut::CUT)),
                cut.is_some() && (editing || accepts_text),
            ),
            action("Copy", Command(copy), editing || accepts_text),
            action(
                "Paste",
                Command(paste.unwrap_or(Shortcut::PASTE)),
                paste.is_some() && (editing || accepts_text),
            ),
            NativeMenuItem::Separator,
            action("Split", Command(Shortcut::SPLIT), editing),
            action("Group", Command(Shortcut::GROUP), editing),
            action("Ungroup", Command(Shortcut::UNGROUP), editing),
        ];

        let view_items = vec![
            action("Inspector", Command(Shortcut::INSPECTOR), editing),
            action("Timeline", Command(Shortcut::TIMELINE), editing),
            NativeMenuItem::Separator,
            action("Fullscreen", Command(Shortcut::FULLSCREEN), editing),
            NativeMenuItem::Separator,
            action(
                "Restart Local Service",
                Project(ProjectAction::RestartService),
                editing,
            ),
            #[cfg(target_os = "linux")]
            NativeMenuItem::Separator,
            #[cfg(target_os = "linux")]
            action("Keyboard Shortcuts", Command(Shortcut::SHORTCUTS), true),
            #[cfg(target_os = "linux")]
            action("About Shrimply", Project(ProjectAction::About), true),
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

        bar.key = Some(key);
        #[cfg(target_os = "macos")]
        bar.native.update("Shrimply", &app_items, &menus);
        #[cfg(target_os = "linux")]
        bar.linux.update(menus);
    }

    pub(super) fn dispatch_menu_bar(&mut self, id: usize, event_loop: &ActiveEventLoop) {
        if self.pending_file_op || !self.ui.drag.is_idle() {
            return;
        }
        let Some(cmd) = self.ui.menu_bar.as_ref().and_then(|bar| {
            id.checked_sub(1)
                .and_then(|i| bar.commands.get(i).copied().flatten())
        }) else {
            return;
        };
        match cmd {
            Target::Project(project) => self.project_action(project, event_loop),
            Target::Command(command) => self.dispatch_command(command, false, event_loop),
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
                            if let Some(chord) = shortcut {
                                let m = chord.modifiers;
                                let mut parts = Vec::new();
                                for (active, name) in [
                                    (m.ctrl, "Control"),
                                    (m.meta, "Super"),
                                    (m.shift, "Shift"),
                                    (m.alt, "Alt"),
                                ] {
                                    if active {
                                        parts.push(name.to_string());
                                    }
                                }
                                parts.push(chord.key_label());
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
