use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSButton, NSScrollView, NSSearchField, NSView, NSWindow};
use objc2_foundation::{MainThreadMarker, NSArray, NSLocale, NSSize, NSString};
use std::ffi::c_void;

#[repr(i32)]
#[derive(Clone, Copy)]
pub enum WindowRole {
    Launcher,
    Editor,
    Settings,
    Sheet,
}

unsafe extern "C" {
    fn shrimply_window_create(
        role: i32,
        title: *const NSString,
        width: f64,
        height: f64,
        minimum_width: f64,
        minimum_height: f64,
    ) -> *mut NSWindow;
    fn shrimply_window_install_toolbar(window: *const NSWindow, role: i32, owner: *const c_void);
    fn shrimply_launcher_sidebar_layout(
        window: *const NSWindow,
        sidebar: *const NSView,
        identity: *const NSView,
        sources: *const NSView,
        settings: *const NSView,
    );
    fn shrimply_launcher_project_scroll(
        owner: *const AnyObject,
        width: f64,
        height: f64,
    ) -> *mut NSScrollView;
    fn shrimply_launcher_main_menu(owner: *const AnyObject);
    fn shrimply_search_pane(
        scroll: *const NSScrollView,
        search: *const NSSearchField,
        add: *const NSButton,
    ) -> *mut NSView;
    fn shrimply_settings_list_controls(
        owner: *const AnyObject,
        descriptions: *const NSArray<NSString>,
        detail_symbol: *const NSString,
    ) -> *mut NSArray<NSButton>;
}

pub fn initialize_locale() {
    let languages = NSLocale::preferredLanguages()
        .iter()
        .map(|language| language.to_string())
        .collect::<Vec<_>>();
    shrimply_i18n::init_locales(&languages);
}

pub fn window(
    role: WindowRole,
    title: &str,
    size: NSSize,
    minimum: NSSize,
    _mtm: MainThreadMarker,
) -> Retained<NSWindow> {
    let title = NSString::from_str(title);
    // Swift returns a retained window and borrows the title for this call.
    unsafe {
        Retained::from_raw(shrimply_window_create(
            role as i32,
            &*title,
            size.width,
            size.height,
            minimum.width,
            minimum.height,
        ))
    }
    .expect("Swift window factory returned no window")
}

pub fn install_toolbar(window: &NSWindow, role: WindowRole, owner: Option<&AnyObject>) {
    let owner = owner.map_or(std::ptr::null(), |owner| std::ptr::from_ref(owner).cast());
    unsafe { shrimply_window_install_toolbar(window, role as i32, owner) };
}

pub fn layout_launcher_sidebar(
    window: &NSWindow,
    sidebar: &NSView,
    identity: &NSView,
    sources: &NSView,
    settings: &NSView,
) {
    unsafe { shrimply_launcher_sidebar_layout(window, sidebar, identity, sources, settings) };
}

pub fn launcher_project_scroll(owner: &AnyObject, size: NSSize) -> Retained<NSScrollView> {
    unsafe {
        Retained::from_raw(shrimply_launcher_project_scroll(
            owner,
            size.width,
            size.height,
        ))
    }
    .expect("create native launcher project scroller")
}

pub fn install_launcher_main_menu(owner: &AnyObject) {
    unsafe { shrimply_launcher_main_menu(owner) };
}

pub fn launcher_search_pane(scroll: &NSScrollView, search: &NSSearchField) -> Retained<NSView> {
    unsafe { Retained::from_raw(shrimply_search_pane(scroll, search, std::ptr::null())) }
        .expect("create native launcher Search pane")
}

pub(super) fn settings_list_controls(
    owner: &AnyObject,
    descriptions: &[Retained<NSString>; 3],
    detail_symbol: &NSString,
) -> Retained<NSArray<NSButton>> {
    let descriptions = NSArray::from_retained_slice(descriptions);
    unsafe {
        Retained::from_raw(shrimply_settings_list_controls(
            owner,
            &*descriptions,
            detail_symbol,
        ))
    }
    .expect("native list controls")
}
