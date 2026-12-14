//! Native system menu bar (macOS `NSApp.mainMenu` & Linux KDE/DBusMenu global menu)
//! and shared native menu item model.

#[cfg(target_os = "linux")]
use crate::WindowHost;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuShortcut {
    pub key: String,
    pub primary: bool,
    pub secondary: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeMenuItem {
    Separator,
    Action {
        label: String,
        enabled: bool,
        checked: Option<bool>,
        id: usize,
        shortcut: Option<MenuShortcut>,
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
    use super::{MenuShortcut, NativeMenuItem};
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

    fn modifier_mask(shortcut: &MenuShortcut) -> NSEventModifierFlags {
        let mut mask = NSEventModifierFlags::empty();
        if shortcut.primary {
            mask |= NSEventModifierFlags::Command;
        }
        if shortcut.secondary {
            mask |= NSEventModifierFlags::Control;
        }
        if shortcut.shift {
            mask |= NSEventModifierFlags::Shift;
        }
        if shortcut.alt {
            mask |= NSEventModifierFlags::Option;
        }
        mask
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
            shortcut: Option<MenuShortcut>,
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
                        LiveNode::Action {
                            label,
                            id,
                            shortcut,
                            ..
                        },
                        NativeMenuItem::Action {
                            label: next_label,
                            id: next_id,
                            shortcut: next_shortcut,
                            ..
                        },
                    ) => label == next_label && id == next_id && shortcut == next_shortcut,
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
                        item: ns_item,
                        ..
                    },
                    NativeMenuItem::Action {
                        enabled: next_enabled,
                        checked: next_checked,
                        ..
                    },
                ) => {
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
                    let title = NSString::from_str(label);
                    let modified = shortcut
                        .as_ref()
                        .filter(|s| s.primary || s.secondary || s.alt);
                    let key = modified
                        .map(|s| NSString::from_str(&s.key))
                        .unwrap_or_else(|| empty.clone());
                    let item = unsafe {
                        NSMenuItem::initWithTitle_action_keyEquivalent(
                            mtm.alloc(),
                            &title,
                            Some(sel!(selectItem:)),
                            &key,
                        )
                    };
                    if let Some(shortcut) = modified {
                        item.setKeyEquivalentModifierMask(modifier_mask(shortcut));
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
                        shortcut: shortcut.clone(),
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
            app_menu.addItem(&NSMenuItem::separatorItem(mtm));
            app_menu.addItem(&selector_item(
                mtm,
                &format!("Quit {app_name}"),
                Some(sel!(terminate:)),
                "q",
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
