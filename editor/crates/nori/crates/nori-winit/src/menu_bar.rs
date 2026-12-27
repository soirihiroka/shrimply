//! Native system menu bar (macOS `NSApp.mainMenu` & Linux KDE/DBusMenu global menu)
//! and shared native menu item model.

#[cfg(target_os = "linux")]
use crate::WindowHost;

use nori_input::shortcut::Chord;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeMenuItem {
    Separator,
    Action {
        label: String,
        enabled: bool,
        checked: Option<bool>,
        id: usize,
        shortcut: Option<Chord>,
    },
    Submenu {
        label: String,
        enabled: bool,
        items: Vec<NativeMenuItem>,
    },
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxAppMenuTarget {
    Wayland,
    X11(u32),
}

#[cfg(target_os = "linux")]
pub struct LinuxAppMenuHandle {
    _wayland: Option<crate::wayland::AppMenu>,
}

#[cfg(target_os = "linux")]
impl WindowHost {
    /// Returns the Linux global menu attachment target if the display server
    /// supports KDE/Canonical AppMenu (`org_kde_kwin_appmenu` on Wayland, or X11).
    pub fn linux_appmenu_target(&self) -> Option<LinuxAppMenuTarget> {
        if crate::wayland::AppMenu::supported(self.native()) {
            return Some(LinuxAppMenuTarget::Wayland);
        }
        crate::x11::window_id(self.native()).map(LinuxAppMenuTarget::X11)
    }

    /// Advertise a `com.canonical.dbusmenu` service/object path for this window.
    pub fn attach_linux_appmenu(&self, service: &str, path: &str) -> Option<LinuxAppMenuHandle> {
        if let Some(wayland) = crate::wayland::AppMenu::attach(self.native(), service, path) {
            return Some(LinuxAppMenuHandle {
                _wayland: Some(wayland),
            });
        }
        crate::x11::set_appmenu_properties(self.native(), service, path)
            .map(|_| LinuxAppMenuHandle { _wayland: None })
    }
}

#[cfg(target_os = "macos")]
pub use macos::MenuBar;

#[cfg(target_os = "macos")]
pub(crate) mod macos {
    use super::{Chord, NativeMenuItem};
    use nori_input::Key;
    use objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
        runtime::Sel, sel,
    };
    use objc2_app_kit::{
        NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSMenu,
        NSMenuItem, NSView,
    };
    use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSString};
    use panko_geometry::Vec2;
    use std::cell::Cell;
    use winit::{
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::Window,
    };

    struct CallbackIvars {
        on_select: Box<dyn Fn(usize)>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = CallbackIvars]
        struct MenuTarget;

        unsafe impl NSObjectProtocol for MenuTarget {}

        impl MenuTarget {
            #[unsafe(method(selectItem:))]
            fn select_item(&self, sender: &NSMenuItem) {
                if let Ok(id) = usize::try_from(sender.tag()) {
                    (self.ivars().on_select)(id);
                }
            }
        }
    );

    impl MenuTarget {
        fn new(mtm: MainThreadMarker, on_select: impl Fn(usize) + 'static) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(CallbackIvars {
                on_select: Box::new(on_select),
            });
            unsafe { msg_send![super(this), init] }
        }
    }

    fn set_shortcut(item: &NSMenuItem, shortcut: Option<Chord>) {
        use objc2_app_kit as appkit;
        let Some(Chord { key, modifiers }) = shortcut else {
            item.setKeyEquivalent(&NSString::from_str(""));
            return;
        };
        let value = match key {
            Key::Character(ch) => u32::from(ch),
            Key::Space => u32::from(' '),
            Key::Backspace => appkit::NSBackspaceCharacter,
            Key::Delete => appkit::NSDeleteCharacter,
            Key::ArrowLeft => appkit::NSLeftArrowFunctionKey,
            Key::ArrowRight => appkit::NSRightArrowFunctionKey,
            Key::ArrowUp => appkit::NSUpArrowFunctionKey,
            Key::ArrowDown => appkit::NSDownArrowFunctionKey,
            Key::Home => appkit::NSHomeFunctionKey,
            Key::End => appkit::NSEndFunctionKey,
            Key::PageUp => appkit::NSPageUpFunctionKey,
            Key::PageDown => appkit::NSPageDownFunctionKey,
            Key::Function(n @ 1..=24) => appkit::NSF1FunctionKey + u32::from(n - 1),
            _ => unreachable!("unsupported menu shortcut"),
        };
        let ch = char::from_u32(value).expect("AppKit key equivalent");
        item.setKeyEquivalent(&NSString::from_str(ch.encode_utf8(&mut [0; 4])));
        let mut mask = NSEventModifierFlags::empty();
        if modifiers.meta {
            mask |= NSEventModifierFlags::Command;
        }
        if modifiers.ctrl {
            mask |= NSEventModifierFlags::Control;
        }
        if modifiers.shift {
            mask |= NSEventModifierFlags::Shift;
        }
        if modifiers.alt {
            mask |= NSEventModifierFlags::Option;
        }
        item.setKeyEquivalentModifierMask(mask);
    }

    fn selector_item(
        mtm: MainThreadMarker,
        title: &str,
        action: Option<Sel>,
        key: &str,
        mask: Option<NSEventModifierFlags>,
    ) -> Retained<NSMenuItem> {
        let title = NSString::from_str(title);
        let key = NSString::from_str(key);
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &title, action, &key)
        };
        if let Some(mask) = mask {
            item.setKeyEquivalentModifierMask(mask);
        }
        item
    }

    enum LiveNode {
        Separator,
        Action {
            label: String,
            id: usize,
            shortcut: Option<Chord>,
            enabled: bool,
            checked: Option<bool>,
            item: Retained<NSMenuItem>,
        },
        Submenu {
            label: String,
            enabled: bool,
            item: Retained<NSMenuItem>,
            children: Vec<LiveNode>,
        },
    }

    struct LiveBar {
        app_name: String,
        app_items: Vec<LiveNode>,
        menus: Vec<LiveNode>,
    }

    fn same_structure(nodes: &[LiveNode], items: &[NativeMenuItem]) -> bool {
        nodes.len() == items.len()
            && nodes
                .iter()
                .zip(items)
                .all(|(node, item)| match (node, item) {
                    (LiveNode::Separator, NativeMenuItem::Separator) => true,
                    (
                        LiveNode::Action { label, id, .. },
                        NativeMenuItem::Action {
                            label: next_label,
                            id: next_id,
                            ..
                        },
                    ) => label == next_label && id == next_id,
                    (
                        LiveNode::Submenu {
                            label, children, ..
                        },
                        NativeMenuItem::Submenu {
                            label: next_label,
                            items: next_items,
                            ..
                        },
                    ) => label == next_label && same_structure(children, next_items),
                    _ => false,
                })
    }

    fn apply_flags(nodes: &mut [LiveNode], items: &[NativeMenuItem]) {
        for (node, item) in nodes.iter_mut().zip(items) {
            match (node, item) {
                (
                    LiveNode::Action {
                        enabled,
                        checked,
                        shortcut,
                        item: ns_item,
                        ..
                    },
                    NativeMenuItem::Action {
                        enabled: next_enabled,
                        checked: next_checked,
                        shortcut: next_shortcut,
                        ..
                    },
                ) => {
                    if *shortcut != *next_shortcut {
                        *shortcut = *next_shortcut;
                        set_shortcut(ns_item, *shortcut);
                    }
                    if *enabled != *next_enabled {
                        *enabled = *next_enabled;
                        ns_item.setEnabled(*next_enabled);
                    }
                    if *checked != *next_checked {
                        *checked = *next_checked;
                        ns_item.setState(if *next_checked == Some(true) {
                            NSControlStateValueOn
                        } else {
                            NSControlStateValueOff
                        });
                    }
                }
                (
                    LiveNode::Submenu {
                        enabled,
                        item: ns_item,
                        children,
                        ..
                    },
                    NativeMenuItem::Submenu {
                        enabled: next_enabled,
                        items: next_items,
                        ..
                    },
                ) => {
                    if *enabled != *next_enabled {
                        *enabled = *next_enabled;
                        ns_item.setEnabled(*next_enabled);
                    }
                    apply_flags(children, next_items);
                }
                _ => {}
            }
        }
    }

    fn populate(
        menu: &NSMenu,
        items: &[NativeMenuItem],
        target: &MenuTarget,
        mtm: MainThreadMarker,
        autoenable: bool,
    ) -> Vec<LiveNode> {
        menu.setAutoenablesItems(autoenable);
        let empty = NSString::from_str("");
        let mut live = Vec::with_capacity(items.len());
        for entry in items {
            match entry {
                NativeMenuItem::Separator => {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                    live.push(LiveNode::Separator);
                }
                NativeMenuItem::Action {
                    label,
                    enabled,
                    checked,
                    id,
                    shortcut,
                } => {
                    let item = selector_item(mtm, label, Some(sel!(selectItem:)), "", None);
                    if shortcut.is_some() {
                        set_shortcut(&item, *shortcut);
                    }
                    item.setTag(*id as isize);
                    item.setEnabled(*enabled);
                    if *checked == Some(true) {
                        item.setState(NSControlStateValueOn);
                    }
                    unsafe {
                        item.setTarget(Some(target));
                    }
                    menu.addItem(&item);
                    live.push(LiveNode::Action {
                        label: label.clone(),
                        id: *id,
                        shortcut: *shortcut,
                        enabled: *enabled,
                        checked: *checked,
                        item,
                    });
                }
                NativeMenuItem::Submenu {
                    label,
                    enabled,
                    items,
                } => {
                    let title = NSString::from_str(label);
                    let item = unsafe {
                        NSMenuItem::initWithTitle_action_keyEquivalent(
                            mtm.alloc(),
                            &title,
                            None,
                            &empty,
                        )
                    };
                    item.setEnabled(*enabled);
                    let sub = NSMenu::initWithTitle(mtm.alloc(), &title);
                    let children = populate(&sub, items, target, mtm, false);
                    item.setSubmenu(Some(&sub));
                    menu.addItem(&item);
                    live.push(LiveNode::Submenu {
                        label: label.clone(),
                        enabled: *enabled,
                        item,
                        children,
                    });
                }
            }
        }
        live
    }

    pub struct MenuBar {
        target: Retained<MenuTarget>,
        live: Option<LiveBar>,
    }

    impl MenuBar {
        pub fn new(on_select: impl Fn(usize) + 'static) -> Option<Self> {
            let mtm = MainThreadMarker::new()?;
            Some(Self {
                target: MenuTarget::new(mtm, on_select),
                live: None,
            })
        }

        pub fn update(
            &mut self,
            app_name: &str,
            app_items: &[NativeMenuItem],
            menus: &[NativeMenuItem],
        ) {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            if let Some(live) = &mut self.live
                && live.app_name == app_name
                && same_structure(&live.app_items, app_items)
                && same_structure(&live.menus, menus)
            {
                apply_flags(&mut live.app_items, app_items);
                apply_flags(&mut live.menus, menus);
                return;
            }
            let app = NSApplication::sharedApplication(mtm);
            let menubar = NSMenu::new(mtm);

            // Application menu (Shrimply)
            let app_item = NSMenuItem::new(mtm);
            let app_menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(app_name));
            let live_app_items = populate(&app_menu, app_items, &self.target, mtm, true);
            if !app_items.is_empty() {
                app_menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let services_menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str("Services"));
            let services_item = selector_item(mtm, "Services", None, "", None);
            services_item.setSubmenu(Some(&services_menu));
            app_menu.addItem(&services_item);
            app_menu.addItem(&NSMenuItem::separatorItem(mtm));
            app_menu.addItem(&selector_item(
                mtm,
                &format!("Hide {app_name}"),
                Some(sel!(hide:)),
                "h",
                None,
            ));
            app_menu.addItem(&selector_item(
                mtm,
                "Hide Others",
                Some(sel!(hideOtherApplications:)),
                "h",
                Some(NSEventModifierFlags::Option | NSEventModifierFlags::Command),
            ));
            app_menu.addItem(&selector_item(
                mtm,
                "Show All",
                Some(sel!(unhideAllApplications:)),
                "",
                None,
            ));
            app_item.setSubmenu(Some(&app_menu));
            menubar.addItem(&app_item);

            // Application-defined top-level menus (File, Edit, View, ...)
            let mut live_menus = Vec::with_capacity(menus.len());
            for entry in menus {
                if let NativeMenuItem::Submenu {
                    label,
                    enabled,
                    items,
                } = entry
                {
                    let top = NSMenuItem::new(mtm);
                    top.setEnabled(*enabled);
                    let sub = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(label));
                    let children = populate(&sub, items, &self.target, mtm, false);
                    top.setSubmenu(Some(&sub));
                    menubar.addItem(&top);
                    live_menus.push(LiveNode::Submenu {
                        label: label.clone(),
                        enabled: *enabled,
                        item: top,
                        children,
                    });
                }
            }

            // Standard macOS Window menu
            let window_item = NSMenuItem::new(mtm);
            let window_menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str("Window"));
            window_menu.addItem(&selector_item(
                mtm,
                "Minimize",
                Some(sel!(performMiniaturize:)),
                "m",
                None,
            ));
            window_menu.addItem(&selector_item(
                mtm,
                "Zoom",
                Some(sel!(performZoom:)),
                "",
                None,
            ));
            window_menu.addItem(&NSMenuItem::separatorItem(mtm));
            window_menu.addItem(&selector_item(
                mtm,
                "Bring All to Front",
                Some(sel!(arrangeInFront:)),
                "",
                None,
            ));
            window_item.setSubmenu(Some(&window_menu));
            menubar.addItem(&window_item);

            app.setServicesMenu(Some(&services_menu));
            app.setWindowsMenu(Some(&window_menu));
            app.setMainMenu(Some(&menubar));
            self.live = Some(LiveBar {
                app_name: app_name.to_owned(),
                app_items: live_app_items,
                menus: live_menus,
            });
        }
    }

    impl Drop for MenuBar {
        fn drop(&mut self) {
            if let Some(mtm) = MainThreadMarker::new() {
                NSApplication::sharedApplication(mtm).setMainMenu(None);
            }
        }
    }

    pub(crate) fn show_context_menu(
        window: &Window,
        point: Vec2,
        items: &[NativeMenuItem],
    ) -> Option<usize> {
        let mtm = MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
        let bounds = view.bounds();
        let y = if view.isFlipped() {
            f64::from(point.y)
        } else {
            bounds.size.height - f64::from(point.y)
        };
        let chosen = std::rc::Rc::new(Cell::new(None));
        let sink = chosen.clone();
        let target = MenuTarget::new(mtm, move |id| sink.set(Some(id)));
        let menu = NSMenu::new(mtm);
        let _ = populate(&menu, items, &target, mtm, false);
        let _ = menu.popUpMenuPositioningItem_atLocation_inView(
            None,
            NSPoint::new(f64::from(point.x), y),
            Some(view),
        );
        chosen.get()
    }
}
