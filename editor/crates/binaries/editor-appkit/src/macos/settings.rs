use super::{chrome, error_alert};
use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSBezelStyle,
    NSButton, NSButtonType, NSCellImagePosition, NSColor, NSControl, NSControlSize,
    NSControlStateValueOff, NSControlStateValueOn, NSControlTextEditingDelegate, NSEvent,
    NSEventMask, NSFont, NSImage, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSModalResponseOK, NSOpenPanel, NSPasteboard, NSPasteboardTypeString, NSPopUpButton,
    NSScrollView, NSSearchField, NSStackView, NSStepper, NSTableColumn,
    NSTableColumnResizingOptions, NSTableView, NSTableViewColumnAutoresizingStyle,
    NSTableViewDataSource, NSTableViewDelegate, NSTableViewGridLineStyle, NSTableViewRowSizeStyle,
    NSTableViewStyle, NSTextAlignment, NSTextField, NSTextFieldBezelStyle, NSTextView, NSView,
    NSWindow, NSWorkspace,
};
use objc2_core_graphics::CGPath;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSIndexSet, NSNotification, NSNumber, NSNumberFormatter,
    NSNumberFormatterStyle, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSTimer,
    NSURL, ns_string,
};
use objc2_quartz_core::{CAGradientLayer, kCACornerCurveContinuous};
use serde_json::{Value, json};
use shrimply_components_appkit::{
    ActionButton, ColorPicker, StringChoice, StringSelector, Switch, bundled_symbol, column_append,
    column_stack, row_stack, table_cell,
};
use shrimply_editor_state::preferences::{self, PreferenceId, SharedPreferences};
use shrimply_i18n::text;
use shrimply_settings_ffi::Preferences;
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

const SHEET_SIZE: NSSize = NSSize::new(760.0, 520.0);
const MINIMUM_SHEET_SIZE: NSSize = NSSize::new(560.0, 390.0);
const CATEGORY_ROW_HEIGHT: f64 = 32.0;
const RESULT_ROW_HEIGHT: f64 = 42.0;

type FormParts = NSArray<AnyObject>;

unsafe extern "C" {
    fn shrimply_settings_form_create() -> *mut c_void;
    fn shrimply_settings_layout(
        window: *const NSWindow,
        navigation: *const NSScrollView,
        form: *const NSView,
        search: *const NSSearchField,
        done: *const NSButton,
        reset: *const NSButton,
    );
    fn shrimply_settings_form_update(
        host: *const c_void,
        page: *const c_void,
        sections: *const c_void,
        section: isize,
        row: isize,
        scroll_request: u64,
    );
    fn shrimply_settings_server_config(
        host: *const c_void,
        owner: *const c_void,
        title: *const c_void,
        sections: *const c_void,
        close_label: *const c_void,
    );
    fn shrimply_settings_editor_show(
        host: *const c_void,
        owner: *const c_void,
        document: *const c_void,
    );
    fn shrimply_settings_editor_status(host: *const c_void, pending: bool, message: *const c_void);
    fn shrimply_settings_editor_discovery(host: *const c_void, document: *const c_void);
    fn shrimply_settings_list_row(
        labels: *const NSView,
        button: *const NSButton,
        trailing: bool,
    ) -> *mut NSView;
}

struct Layout {
    window: Retained<NSWindow>,
    navigation: Retained<NSTableView>,
    form: Retained<NSView>,
    reset: Option<Retained<NSButton>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    ProjectServers,
    InferenceServers,
    Trust,
}

struct ListEntry {
    label: String,
    subtitle: String,
    remove: Value,
    details: Value,
    select: Option<Value>,
    selected: bool,
    enabled: bool,
}

impl ListEntry {
    fn selection_command(&self, mode: NSButtonType) -> Option<Value> {
        let mut command = self.select.clone().filter(|_| self.enabled)?;
        if mode == NSButtonType::Switch {
            command["value"] = json!(!self.selected);
        } else if self.selected {
            return None;
        }
        Some(command)
    }
}

struct SettingsList {
    table: Retained<NSTableView>,
    buttons: Retained<NSArray<NSButton>>,
    rows: Vec<ListEntry>,
    kind: ListKind,
    selection: Option<NSButtonType>,
    add: Value,
}

impl SettingsList {
    fn selected(&self) -> Option<&ListEntry> {
        self.rows
            .get(usize::try_from(self.table.selectedRow()).ok()?)
    }

    fn action(&self, index: isize) -> Option<&Value> {
        Some(match index {
            0 => &self.add,
            1 => &self.selected()?.remove,
            2 => &self.selected()?.details,
            _ => return None,
        })
        .filter(|control| !control.is_null() && control["enabled"] != false)
    }

    fn update_actions(&self) {
        for button in self.buttons.iter() {
            button.setEnabled(self.action(button.tag()).is_some());
        }
    }
}

enum InspectorSettings {
    Project(shrimply_inspector_appkit::Inspector, &'static str),
    Properties(Box<shrimply_inspector_appkit::Properties>),
}

impl InspectorSettings {
    fn view(&self) -> &NSView {
        match self {
            Self::Project(inspector, _) => inspector.view(),
            Self::Properties(properties) => properties.view(),
        }
    }
}

pub struct PreferencesIvars {
    store: SharedPreferences,
    settings: RefCell<Preferences>,
    inspector: Option<InspectorSettings>,
    inspector_query: RefCell<String>,
    layout: OnceCell<Layout>,
    categories: OnceCell<Vec<Value>>,
    search_results: RefCell<Value>,
    target_position: Cell<Option<(usize, Option<usize>)>>,
    scroll_request: Cell<u64>,
    selected: Cell<usize>,
    displayed: RefCell<Value>,
    server_config: RefCell<Value>,
    lists: RefCell<Vec<SettingsList>>,
    editor_command: RefCell<Option<Value>>,
    signing_in: Cell<bool>,
    copilot_alert: RefCell<Option<Retained<NSAlert>>>,
    copilot_notice: RefCell<Value>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    closing: Cell<bool>,
    on_close: RefCell<Option<Box<dyn Fn()>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PreferencesIvars]
    pub struct SettingsWindow;

    unsafe impl NSObjectProtocol for SettingsWindow {}

    unsafe impl NSControlTextEditingDelegate for SettingsWindow {}

    unsafe impl NSTableViewDataSource for SettingsWindow {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, table: &NSTableView) -> isize {
            if self.is_sidebar(table) {
                let results = self.ivars().search_results.borrow();
                return results.as_array().map_or(self.categories().len(), |results| results.len().max(1)) as isize;
            }
            self.ivars().lists.borrow().iter()
                .find(|list| &*list.table == table)
                .map_or(0, |list| list.rows.len() as isize)
        }
    }

    unsafe impl NSTableViewDelegate for SettingsWindow {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn table_row(&self, table: &NSTableView, _column: Option<&NSTableColumn>, row: isize) -> Option<Retained<NSView>> {
            usize::try_from(row).ok().and_then(|index| {
                if self.is_sidebar(table) {
                    let results = self.ivars().search_results.borrow();
                    let (category, label) = if let Some(results) = results.as_array() {
                        let Some(row) = results.get(index) else {
                            let label = settings_label(&text("No results found"), self.mtm());
                            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
                            return Some(label.into_super().into_super());
                        };
                        (self.category_index(row)?, Some(row))
                    } else {
                        (index, None)
                    };
                    return self.categories().get(category).map(|page| sidebar_row(page, label, self.mtm()));
                }
                let lists = self.ivars().lists.borrow();
                let list = lists.iter().find(|list| &*list.table == table)?;
                let row = list.rows.get(index)?;
                let mtm = self.mtm();
                let label = settings_label(&row.label, mtm);
                let stack = column_stack(1.0, mtm);
                column_append(&stack, &label);
                if !row.subtitle.is_empty() {
                    let subtitle = settings_label(&row.subtitle, mtm);
                    subtitle.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
                    subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
                    column_append(&stack, &subtitle);
                }
                let cell = if let Some(mode) = list.selection.filter(|_| row.select.is_some()) {
                    let create = if mode == NSButtonType::Radio {
                        NSButton::radioButtonWithTitle_target_action
                    } else {
                        NSButton::checkboxWithTitle_target_action
                    };
                    let button = unsafe {
                        create(ns_string!(""), Some(self), Some(sel!(selectSettingsListEntry:)), mtm)
                    };
                    button.setAccessibilityLabel(Some(&NSString::from_str(&row.label)));
                    button.setEnabled(row.enabled);
                    button.setState(if row.selected { NSControlStateValueOn } else { NSControlStateValueOff });
                    let line = unsafe {
                        Retained::from_raw(shrimply_settings_list_row(
                            &**stack, &*button, mode == NSButtonType::Radio,
                        ))
                    }.expect("native settings list row");
                    table_cell(&line, &label, 5.0, mtm)
                } else {
                    table_cell(&stack, &label, 5.0, mtm)
                };
                Some(cell.into_super())
            })
        }

        #[unsafe(method(tableView:shouldSelectRow:))]
        fn should_select_row(&self, table: &NSTableView, _row: isize) -> bool {
            !self.is_sidebar(table) || !self.ivars().search_results.borrow().as_array().is_some_and(Vec::is_empty)
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn table_selection_changed(&self, notification: &NSNotification) {
            let Some(table) = notification.object().and_then(|object| object.downcast::<NSTableView>().ok()) else {
                return;
            };
            if self.is_sidebar(&table) {
                if let Ok(index) = usize::try_from(table.selectedRow()) {
                    let selection = {
                        let results = self.ivars().search_results.borrow();
                        if let Some(results) = results.as_array() {
                            results.get(index).and_then(|row| {
                                let position = row["section"].as_u64().map(|section| {
                                    (section as usize, row["row"].as_u64().map(|row| row as usize))
                                });
                                Some((self.category_index(row)?, position))
                            })
                        } else {
                            Some((index, None))
                        }
                    };
                    if let Some((category, position)) = selection {
                        let changed = self.ivars().selected.replace(category) != category;
                        if changed || position.is_some() {
                            self.ivars().target_position.set(position);
                            self.refresh();
                        }
                    }
                }
                return;
            }
            let select = self.ivars().lists.borrow().iter()
                .find(|list| list.table == table).and_then(|list| {
                    list.update_actions();
                    let mode = list.selection.filter(|&mode| mode == NSButtonType::Radio)?;
                    list.selected()?.selection_command(mode)
                });
            if let Some(command) = select {
                self.apply(&command);
            }
        }
    }

    impl SettingsWindow {
        #[unsafe(method(pollSettings:))]
        fn poll_settings(&self, _timer: &NSTimer) {
            self.refresh();
            self.finish_closing();
        }

        #[unsafe(method(searchCategories:))]
        fn search_categories(&self, sender: &NSSearchField) {
            let query = sender.stringValue().to_string();
            if self.ivars().inspector.is_some() {
                self.ivars().inspector_query.replace(query);
                self.refresh();
            } else {
                self.apply(&json!({"action":"category_search","query":query}));
            }
        }

        #[unsafe(method(setSettingsNumber:))]
        fn set_settings_number(&self, sender: &NSControl) {
            let id = PreferenceId::ALL[sender.tag() as usize];
            self.apply(&json!({
                "action": "set",
                "key": id.key(),
                "values": [sender.doubleValue().to_string()],
            }));
        }

        #[unsafe(method(changeSettingsList:))]
        fn change_settings_list(&self, sender: &NSButton) {
            let action = self.ivars().lists.borrow().iter()
                .find(|list| list.buttons.iter().any(|button| &*button == sender))
                .and_then(|list| list.action(sender.tag())).cloned();
            if let Some(action) = action {
                if action["widget"] == "editor" {
                    self.edit(&action["editor"]);
                } else if !items(&action["choices"]).is_empty() {
                    self.list_menu(sender, items(&action["choices"]));
                } else {
                    self.apply(&action["command"]);
                }
            }
        }

        #[unsafe(method(selectSettingsListEntry:))]
        fn select_settings_list_entry(&self, sender: &NSButton) {
            let command = self.ivars().lists.borrow().iter().find_map(|list| {
                let mode = list.selection?;
                let index = usize::try_from(list.table.rowForView(sender)).ok()?;
                let row = list.rows.get(index)?;
                sender.setState(if row.selected { NSControlStateValueOn } else { NSControlStateValueOff });
                row.selection_command(mode)
            });
            if let Some(command) = command {
                self.apply(&command);
            }
        }

        #[unsafe(method(applySettingsMenuItem:))]
        fn apply_settings_menu_item(&self, sender: &NSMenuItem) {
            if let Some(command) = sender.representedObject()
                .and_then(|value| value.downcast::<NSString>().ok()) {
                self.apply(&serde_json::from_str(&command.to_string()).expect("settings menu command"));
            }
        }

        #[unsafe(method(submitSettingsEditor:))]
        fn submit_settings_editor(&self, entries: &NSArray<NSString>) {
            let Some(mut command) = self.ivars().editor_command.borrow().clone() else { return };
            command["values"] = json!(entries.iter().map(|entry| entry.to_string()).collect::<Vec<_>>());
            self.apply_request(&command, true);
        }

        #[unsafe(method(dismissServerConfig))]
        fn dismiss_server_config(&self) {
            let close = self.ivars().server_config.borrow()["close_command"].clone();
            if close.is_object() {
                self.apply(&close);
            }
        }

        #[unsafe(method(dismissSettingsEditor))]
        fn dismiss_settings_editor(&self) {
            self.ivars().editor_command.take();
            self.ivars().signing_in.set(false);
        }
    }
);

impl SettingsWindow {
    pub fn new(mtm: MainThreadMarker, store: Option<SharedPreferences>) -> Retained<Self> {
        Self::with_document(
            mtm,
            store.unwrap_or_else(preferences::open_with_defaults),
            Preferences::default(),
            None,
        )
    }

    pub(super) fn new_shortcuts(mtm: MainThreadMarker, store: SharedPreferences) -> Retained<Self> {
        Self::with_document(
            mtm,
            store,
            Preferences::for_shortcuts(preferences::shortcuts::Platform::AppKit),
            None,
        )
    }

    pub(super) fn new_project(
        mtm: MainThreadMarker,
        store: SharedPreferences,
        inspector: shrimply_inspector_appkit::Inspector,
    ) -> Retained<Self> {
        let location = shrimply_settings_ffi::project_location_label(
            &shrimply_project_document::project::active_project_path(),
        );
        Self::with_document(
            mtm,
            store,
            Preferences::default(),
            Some(InspectorSettings::Project(inspector, location)),
        )
    }

    pub(super) fn present_properties(
        parent: &NSWindow,
        properties: shrimply_inspector_appkit::Properties,
        store: SharedPreferences,
        mtm: MainThreadMarker,
    ) {
        Self::with_document(
            mtm,
            store,
            Preferences::default(),
            Some(InspectorSettings::Properties(Box::new(properties))),
        )
        .present(parent);
    }

    fn with_document(
        mtm: MainThreadMarker,
        store: SharedPreferences,
        settings: Preferences,
        inspector: Option<InspectorSettings>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PreferencesIvars {
            store,
            settings: RefCell::new(settings),
            inspector,
            inspector_query: RefCell::new(String::new()),
            layout: OnceCell::new(),
            categories: OnceCell::new(),
            search_results: RefCell::new(Value::Null),
            target_position: Cell::new(None),
            scroll_request: Cell::new(0),
            selected: Cell::new(0),
            displayed: RefCell::new(Value::Null),
            server_config: RefCell::new(Value::Null),
            lists: RefCell::new(Vec::new()),
            editor_command: RefCell::new(None),
            signing_in: Cell::new(false),
            copilot_alert: RefCell::new(None),
            copilot_notice: RefCell::new(Value::Null),
            timer: RefCell::new(None),
            closing: Cell::new(false),
            on_close: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    pub fn present_from_launcher(&self, parent: &NSWindow, on_close: impl Fn() + 'static) {
        self.ivars().on_close.replace(Some(Box::new(on_close)));
        self.present(parent);
    }

    pub fn present(&self, parent: &NSWindow) {
        if parent.attachedSheet().is_some() {
            return;
        }
        let layout = self.ivars().layout.get_or_init(|| {
            let parent_size = parent
                .contentView()
                .expect("settings parent content")
                .bounds()
                .size;
            self.build(NSSize::new(
                parent_size
                    .width
                    .clamp(MINIMUM_SHEET_SIZE.width, SHEET_SIZE.width),
                parent_size
                    .height
                    .clamp(MINIMUM_SHEET_SIZE.height, SHEET_SIZE.height),
            ))
        });
        let window = &layout.window;
        if window.sheetParent().is_some() {
            return;
        }
        self.ivars().closing.set(false);
        let owner = Weak::new(self);
        let completed = RcBlock::new(move |_| {
            if let Some(owner) = owner.load() {
                owner.ivars().closing.set(true);
                if owner.ivars().inspector.is_none() {
                    let _ = owner
                        .ivars()
                        .settings
                        .borrow_mut()
                        .apply(&owner.ivars().store, &json!({"action":"preferences_close"}));
                }
                owner.finish_closing();
            }
        });
        window
            .contentView()
            .expect("settings content")
            .layoutSubtreeIfNeeded();
        layout.navigation.sizeLastColumnToFit();
        parent.beginSheet_completionHandler(window, Some(&completed));
        self.refresh();
        let mut timer = self.ivars().timer.borrow_mut();
        if timer.is_none() {
            *timer = Some(unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    0.25,
                    self,
                    sel!(pollSettings:),
                    None,
                    true,
                )
            });
        }
    }

    fn finish_closing(&self) {
        if !self.ivars().closing.get() || self.ivars().settings.borrow().has_pending_changes() {
            return;
        }
        self.ivars().closing.set(false);
        if let Some(alert) = self.ivars().copilot_alert.take() {
            self.ivars()
                .layout
                .get()
                .expect("settings layout")
                .window
                .endSheet(&alert.window());
        }
        if let Some(timer) = self.ivars().timer.borrow_mut().take() {
            timer.invalidate();
        }
        if let Some(on_close) = self.ivars().on_close.borrow_mut().take() {
            on_close();
        }
    }

    fn categories(&self) -> &[Value] {
        self.ivars()
            .categories
            .get()
            .expect("category settings document")
    }

    fn build(&self, size: NSSize) -> Layout {
        let mtm = self.mtm();
        let document = self.snapshot();
        self.ivars()
            .categories
            .set(items(&document["controls"]).to_vec())
            .expect("set settings categories once");
        let search = NSSearchField::initWithFrame(NSSearchField::alloc(mtm), NSRect::ZERO);
        search.setPlaceholderString(Some(&NSString::from_str(string(
            &document["search"]["placeholder"],
        ))));
        search.setSendsSearchStringImmediately(true);
        unsafe {
            search.setTarget(Some(self));
            search.setAction(Some(sel!(searchCategories:)));
        }
        let window = chrome::window(
            chrome::WindowRole::Settings,
            string(&document["title"]),
            size,
            MINIMUM_SHEET_SIZE,
            mtm,
        );

        let sidebar_rect = NSRect::new(NSPoint::ZERO, NSSize::new(0.0, size.height));
        let navigation = settings_table(
            sidebar_rect,
            NSTableViewStyle::Inset,
            CATEGORY_ROW_HEIGHT,
            mtm,
        );
        navigation.setAllowsEmptySelection(false);
        unsafe {
            navigation.setDataSource(Some(ProtocolObject::from_ref(self)));
            navigation.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        let sidebar_scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), sidebar_rect);
        sidebar_scroll.setDrawsBackground(false);
        sidebar_scroll.setHasVerticalScroller(true);
        sidebar_scroll.setAutohidesScrollers(true);
        sidebar_scroll.setDocumentView(Some(&navigation));
        let form = if let Some(inspector) = &self.ivars().inspector {
            inspector.view().into()
        } else {
            unsafe { Retained::from_raw(shrimply_settings_form_create().cast::<NSView>()) }
                .expect("create native Settings form")
        };
        let owner = Weak::new(self);
        let done = ActionButton::new(
            &text("Done"),
            move || {
                if let Some(owner) = owner.load() {
                    let window = &owner.ivars().layout.get().expect("settings layout").window;
                    if let Some(parent) = window.sheetParent()
                        && window.makeFirstResponder(None)
                    {
                        parent.endSheet(window);
                    }
                }
            },
            mtm,
        );
        let reset = document["header_action"].is_object().then(|| {
            let owner = Weak::new(self);
            let button = ActionButton::new(
                string(&document["header_action"]["label"]),
                move || {
                    if let Some(owner) = owner.load() {
                        owner.show_action_dialog(&owner.snapshot()["header_action"]);
                    }
                },
                mtm,
            );
            let view = button.view();
            view.setEnabled(document["header_action"]["enabled"] == true);
            Retained::from(view)
        });
        unsafe {
            shrimply_settings_layout(
                Retained::as_ptr(&window),
                Retained::as_ptr(&sidebar_scroll),
                Retained::as_ptr(&form),
                Retained::as_ptr(&search),
                done.view(),
                reset
                    .as_deref()
                    .map_or(std::ptr::null(), std::ptr::from_ref),
            );
        }
        Layout {
            window,
            navigation,
            form,
            reset,
        }
    }

    fn is_sidebar(&self, table: &NSTableView) -> bool {
        // The only table with a data source before building Layout is the sidebar.
        self.ivars()
            .layout
            .get()
            .is_none_or(|layout| &*layout.navigation == table)
    }

    fn category_index(&self, result: &Value) -> Option<usize> {
        self.categories()
            .iter()
            .position(|page| page["id"] == result["category"])
    }

    fn update_navigation(&self, navigation: &NSTableView, results: &Value, selected: usize) {
        let searching = results.is_array();
        if *self.ivars().search_results.borrow() != *results {
            self.ivars().search_results.replace(results.clone());
            navigation.setAllowsEmptySelection(true);
            navigation.selectRowIndexes_byExtendingSelection(&NSIndexSet::new(), false);
            navigation.setRowHeight(if searching {
                RESULT_ROW_HEIGHT
            } else {
                CATEGORY_ROW_HEIGHT
            });
            navigation.reloadData();
            navigation.setAllowsEmptySelection(searching);
        }
        if !searching && navigation.selectedRow() != selected as isize {
            navigation.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(selected),
                false,
            );
        }
    }

    fn snapshot(&self) -> Value {
        if let Some(inspector) = &self.ivars().inspector {
            let query = self.ivars().inspector_query.borrow();
            return match inspector {
                InspectorSettings::Project(_, location) => {
                    shrimply_settings_ffi::project_navigation(&query, location, false)
                }
                InspectorSettings::Properties(properties) => {
                    shrimply_settings_ffi::category_search(properties.navigation(), &query)
                }
            };
        }
        self.ivars()
            .settings
            .borrow_mut()
            .snapshot(&self.ivars().store)
    }

    fn refresh(&self) {
        if let Some(InspectorSettings::Properties(properties)) = &self.ivars().inspector
            && !properties.refresh()
        {
            let window = &self.ivars().layout.get().expect("settings layout").window;
            if let Some(parent) = window.sheetParent() {
                parent.endSheet(window);
            }
            return;
        }
        let document = self.snapshot();
        self.render(&document);
        if let Some(inspector) = &self.ivars().inspector {
            if let InspectorSettings::Project(project, _) = inspector {
                for error in project.poll(self.mtm()) {
                    error_alert::show(self.mtm(), &error);
                }
            }
            return;
        }
        self.show_action_dialog(&document["async_dialog"]);
        self.refresh_copilot(&document["copilot_login"]);
    }

    fn show_action_dialog(&self, dialog: &Value) {
        if !dialog.is_object()
            || !self
                .ivars()
                .layout
                .get()
                .expect("settings layout")
                .window
                .isVisible()
        {
            return;
        }
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(string(&dialog["title"])));
        let body = NSString::from_str(string(&dialog["body"]));
        if dialog["layout"] == "document" {
            let scroll = NSTextView::scrollableTextView(mtm);
            scroll.setFrameSize(NSSize::new(500.0, 320.0));
            let view = scroll
                .documentView()
                .and_then(|view| view.downcast::<NSTextView>().ok())
                .expect("scrollable document text view");
            view.setEditable(false);
            view.setTextContainerInset(NSSize::new(10.0, 10.0));
            view.setString(&body);
            alert.setAccessoryView(Some(&scroll));
        } else {
            alert.setInformativeText(&body);
        }
        let choices = items(&dialog["choices"]);
        for choice in choices {
            alert.addButtonWithTitle(&NSString::from_str(string(&choice["label"])));
        }
        alert.addButtonWithTitle(&NSString::from_str(string(&dialog["close_label"])));
        let index = usize::try_from(alert.runModal() - NSAlertFirstButtonReturn).ok();
        let command = index
            .and_then(|index| choices.get(index))
            .map_or(&dialog["command"], |choice| &choice["command"]);
        if command.is_object() {
            self.apply(command);
        }
    }

    fn refresh_copilot(&self, state: &Value) {
        if let Some(url) = state["browser"].as_str() {
            let mut command = state["browser_reply"].clone();
            command["success"] = json!(Self::open_copilot_url(url));
            self.apply(&command);
            return;
        }
        let window = &self.ivars().layout.get().expect("settings layout").window;
        let notice = &state["notice"];
        if window.isVisible()
            && self.ivars().copilot_notice.replace(notice["id"].clone()) != notice["id"]
            && notice.is_object()
        {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(string(&notice["title"])));
            alert.setInformativeText(&NSString::from_str(string(&notice["body"])));
            let choices = items(&notice["choices"]);
            for choice in choices {
                alert.addButtonWithTitle(&NSString::from_str(string(&choice["label"])));
            }
            alert.addButtonWithTitle(&NSString::from_str(string(&notice["close_label"])));
            let index = usize::try_from(alert.runModal() - NSAlertFirstButtonReturn).ok();
            let command = index
                .and_then(|index| choices.get(index))
                .map_or(&notice["command"], |choice| &choice["command"]);
            self.apply(command);
            return;
        }
        if let Some(code) = state["code"].as_str() {
            if !window.isVisible() || self.ivars().copilot_alert.borrow().is_some() {
                return;
            }
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(string(&state["title"])));
            alert.setInformativeText(&NSString::from_str(string(&state["instruction"])));
            alert.addButtonWithTitle(&NSString::from_str(string(&state["cancel_label"])));
            let content = column_stack(6.0, mtm);
            let code = NSString::from_str(code);
            let label = NSTextField::labelWithString(&code, mtm);
            label.setSelectable(true);
            column_append(&content, &label);
            let copied = NSTextField::labelWithString(
                &NSString::from_str(string(&state["copied_label"])),
                mtm,
            );
            copied.setAlignment(NSTextAlignment::Center);
            copied.setBackgroundColor(Some(&NSColor::selectedControlColor()));
            copied.setDrawsBackground(true);
            copied.setAlphaValue(0.0);
            let copy = ActionButton::new(
                string(&state["copy_label"]),
                {
                    let copied = Weak::new(&*copied);
                    let timer = Cell::new(None::<Retained<NSTimer>>);
                    move || {
                        let pasteboard = NSPasteboard::generalPasteboard();
                        pasteboard.clearContents();
                        if unsafe { pasteboard.setString_forType(&code, NSPasteboardTypeString) }
                            && let Some(label) = copied.load()
                        {
                            label.setAlphaValue(1.0);
                            let copied = copied.clone();
                            let hide = RcBlock::new(move |_| {
                                if let Some(label) = copied.load() {
                                    label.setAlphaValue(0.0);
                                }
                            });
                            if let Some(previous) = timer.replace(Some(unsafe {
                                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                                    2.0, false, &hide,
                                )
                            })) {
                                previous.invalidate();
                            }
                        }
                    }
                },
                mtm,
            );
            column_append(&content, copy.view());
            if let Some(url) = state["browserLink"].as_str() {
                let url = url.to_owned();
                let open = ActionButton::new(
                    string(&state["browser_label"]),
                    move || {
                        Self::open_copilot_url(&url);
                    },
                    mtm,
                );
                column_append(&content, open.view());
            }
            column_append(&content, &copied);
            content.setFrameSize(content.fittingSize());
            alert.setAccessoryView(Some(&content));
            let weak = Weak::new(self);
            let cancel = state["cancel"].clone();
            let complete = RcBlock::new(move |_| {
                if let Some(window) = weak.load()
                    && window.ivars().copilot_alert.take().is_some()
                {
                    window.apply(&cancel);
                }
            });
            self.ivars().copilot_alert.replace(Some(alert.clone()));
            alert.beginSheetModalForWindow_completionHandler(window, Some(&complete));
        } else if let Some(alert) = self.ivars().copilot_alert.take() {
            window.endSheet(&alert.window());
        }
    }

    fn open_copilot_url(url: &str) -> bool {
        NSURL::URLWithString(&NSString::from_str(url))
            .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
    }

    fn render(&self, document: &Value) {
        let layout = self.ivars().layout.get().expect("settings layout");
        let index = self.ivars().selected.get();
        self.update_navigation(&layout.navigation, &document["search_results"], index);
        let page = &items(&document["controls"])[index];
        if let Some(inspector) = &self.ivars().inspector {
            let id = string(&page["id"]);
            let row = self.ivars().target_position.take().and_then(|(_, row)| row);
            match inspector {
                InspectorSettings::Project(project, _) => {
                    project.select_project_category(id, self.mtm())
                }
                InspectorSettings::Properties(properties) => properties.show(id, row, self.mtm()),
            }
            return;
        }
        if let Some(reset) = &layout.reset {
            let action = &document["header_action"];
            reset.setHidden(action["category"].is_string() && action["category"] != page["id"]);
            reset.setEnabled(action["enabled"] == true);
        }
        let discovery = NSString::from_str(&document["project_server_discovery"].to_string());
        unsafe {
            shrimply_settings_editor_discovery(
                Retained::as_ptr(&layout.form).cast(),
                Retained::as_ptr(&discovery).cast(),
            );
        }
        let status = &document["project_server_sign_in"];
        if status["pending"] == false && self.ivars().signing_in.replace(false) {
            self.update_editor(false, status["error"].as_str());
        }
        self.render_server_config(&document["server_config"], &layout.form);
        let id = string(&page["id"]);
        let target_position = self.ivars().target_position.take();
        if target_position.is_none() && *self.ivars().displayed.borrow() == *page {
            return;
        }
        layout
            .window
            .setTitle(&NSString::from_str(string(&page["label"])));
        self.ivars().displayed.replace(page.clone());
        let previous_lists = self.ivars().lists.take();
        let focused = layout.window.firstResponder().and_then(|view| {
            let table = view.downcast::<NSTableView>().ok()?;
            previous_lists
                .iter()
                .find(|list| list.table == table)
                .map(|list| list.kind)
        });
        let (sections, scroll_section, scroll_row) =
            self.form_sections(page, &previous_lists, target_position);
        let page = NSString::from_str(id);
        let scroll_request = self.ivars().scroll_request.get() + u64::from(scroll_section >= 0);
        self.ivars().scroll_request.set(scroll_request);
        // Both sides run on the main thread; Swift retains the snapshot's views and strings.
        unsafe {
            shrimply_settings_form_update(
                Retained::as_ptr(&layout.form).cast(),
                Retained::as_ptr(&page).cast(),
                Retained::as_ptr(&sections).cast(),
                scroll_section,
                scroll_row,
                scroll_request,
            )
        }
        layout.form.layoutSubtreeIfNeeded();
        for list in self.ivars().lists.borrow().iter() {
            let row = list.table.selectedRow();
            if row >= 0 {
                list.table.scrollRowToVisible(row);
            }
            if focused == Some(list.kind) {
                layout.window.makeFirstResponder(Some(&list.table));
            }
        }
    }

    fn render_server_config(&self, config: &Value, form: &NSView) {
        if *self.ivars().server_config.borrow() == *config {
            return;
        }
        self.ivars().server_config.replace(config.clone());
        let title = config["title"].as_str().map(NSString::from_str);
        let close = NSString::from_str(string(&config["close_label"]));
        let (sections, _, _) = self.form_sections(config, &[], None);
        unsafe {
            shrimply_settings_server_config(
                std::ptr::from_ref(form).cast(),
                std::ptr::from_ref(self).cast(),
                title
                    .as_ref()
                    .map_or(std::ptr::null(), |value| Retained::as_ptr(value).cast()),
                Retained::as_ptr(&sections).cast(),
                Retained::as_ptr(&close).cast(),
            );
        }
    }

    fn form_sections(
        &self,
        page: &Value,
        previous_lists: &[SettingsList],
        target_position: Option<(usize, Option<usize>)>,
    ) -> (Retained<NSArray<FormParts>>, isize, isize) {
        let mut scroll_section = -1;
        let mut scroll_row = -1;
        let sections: Vec<Retained<FormParts>> = items(&page["controls"])
            .iter()
            .enumerate()
            .filter(|(_, section)| {
                !items(&section["controls"]).is_empty() || section["header_action"].is_object()
            })
            .enumerate()
            .map(|(index, (source, section))| {
                if target_position.is_some_and(|(section, _)| section == source) {
                    scroll_section = index as isize;
                }
                let title = NSString::from_str(if section["label"] == page["label"] {
                    ""
                } else {
                    string(&section["label"])
                });
                let controls = items(&section["controls"]);
                let mut rows = Vec::new();
                for (row, control) in controls.iter().enumerate() {
                    if target_position == Some((source, Some(row))) {
                        scroll_row = rows.len() as isize;
                    }
                    if control["widget"] == "settings_list" {
                        rows.push(self.settings_list(control, previous_lists));
                        if let Some(description) = control["add"]["body"].as_str() {
                            rows.push(settings_row("", description, None));
                        }
                    } else {
                        rows.push(self.control(control));
                    }
                }
                let action = section["header_action"]
                    .is_object()
                    .then(|| self.command_button(&section["header_action"]));
                let heading: Vec<&AnyObject> = std::iter::once(title.as_ref())
                    .chain(action.as_ref().map(|button| button.view().as_ref()))
                    .collect();
                let heading = NSArray::from_slice(&heading);
                let contents: Vec<&AnyObject> = std::iter::once(heading.as_ref())
                    .chain(rows.iter().map(|row| (**row).as_ref()))
                    .collect();
                NSArray::from_slice(&contents)
            })
            .collect();
        let sections = NSArray::from_retained_slice(&sections);
        (sections, scroll_section, scroll_row)
    }

    fn list_menu(&self, anchor: &NSButton, choices: &[Value]) {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(self.mtm()), ns_string!(""));
        for choice in choices {
            let command = NSString::from_str(&choice["command"].to_string());
            unsafe {
                let item = menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(string(&choice["label"])),
                    Some(sel!(applySettingsMenuItem:)),
                    ns_string!(""),
                );
                item.setTarget(Some(self));
                item.setRepresentedObject(Some(&command));
            }
        }
        let bounds = anchor.bounds();
        menu.popUpMenuPositioningItem_atLocation_inView(
            None,
            NSPoint::new(bounds.origin.x, bounds.origin.y),
            Some(anchor),
        );
    }

    fn settings_list(&self, list: &Value, previous: &[SettingsList]) -> Retained<FormParts> {
        let kind = match string(&list["kind"]) {
            "project" => ListKind::ProjectServers,
            "inference" => ListKind::InferenceServers,
            "trust" => ListKind::Trust,
            kind => unreachable!("Unknown settings list kind: {kind}"),
        };
        let (labels, symbol) = match kind {
            ListKind::Trust => (["Add source", "Remove", "Trusted sources"], "ellipsis"),
            ListKind::ProjectServers | ListKind::InferenceServers => {
                (["Add Server", "Remove Server", "Config"], "gearshape")
            }
        };
        let entries = items(&list["rows"]);
        let selection = match string(&list["selection"]) {
            "radio" => Some(NSButtonType::Radio),
            "checkbox" => Some(NSButtonType::Switch),
            _ => None,
        };
        let rows = entries
            .iter()
            .map(|entry| {
                let label = string(&entry["label"]);
                ListEntry {
                    label: match entry["suffix"]["label"].as_str() {
                        Some(suffix) => format!("{label} · {suffix}"),
                        None => label.to_owned(),
                    },
                    subtitle: string(&entry["subtitle"]).to_owned(),
                    remove: entry["remove"].clone(),
                    details: entry["details"].clone(),
                    select: entry["select"].is_object().then(|| entry["select"].clone()),
                    selected: entry["selected"] == true,
                    enabled: entry["enabled"] != false,
                }
            })
            .collect::<Vec<_>>();
        let prior = previous
            .iter()
            .find(|list| list.kind == kind)
            .and_then(SettingsList::selected);
        let mtm = self.mtm();
        let row_height = if kind == ListKind::Trust { 26.0 } else { 38.0 };
        let table = settings_table(NSRect::ZERO, NSTableViewStyle::Plain, row_height, mtm);
        table.setGridStyleMask(NSTableViewGridLineStyle::SolidHorizontalGridLineMask);
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::ZERO);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(rows.len() > 4);
        scroll.setAutohidesScrollers(true);
        scroll.setDocumentView(Some(&table));
        let height = table.rowHeight() + table.intercellSpacing().height;
        scroll
            .heightAnchor()
            .constraintEqualToConstant(height * rows.len().clamp(1, 4) as f64)
            .setActive(true);

        let descriptions = labels.map(|label| NSString::from_str(&text(label)));
        let buttons =
            chrome::settings_list_controls(self, &descriptions, &NSString::from_str(symbol));
        let selected = if selection == Some(NSButtonType::Radio) {
            rows.iter().position(|row| row.selected)
        } else {
            prior.and_then(|prior| {
                rows.iter().position(|row| {
                    row.label == prior.label && row.remove["command"] == prior.remove["command"]
                })
            })
        };
        self.ivars().lists.borrow_mut().push(SettingsList {
            table: table.clone(),
            buttons: buttons.clone(),
            rows,
            kind,
            selection,
            add: list["add"].clone(),
        });
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(self)));
            table.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        table.reloadData();
        if let Some(index) = selected {
            table.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(index),
                false,
            );
        }
        self.ivars()
            .lists
            .borrow()
            .last()
            .expect("settings list installed")
            .update_actions();
        NSArray::from_slice(&[scroll.as_ref(), buttons.as_ref()])
    }

    fn control(&self, control: &Value) -> Retained<FormParts> {
        let mtm = self.mtm();
        let title = string(&control["label"]);
        let display = string(&control["display"]);
        let subtitle = string(&control["subtitle"]);
        let weak = Weak::new(self);
        let send = move |command: Value| {
            if let Some(settings) = weak.load() {
                settings.apply(&command);
            }
        };
        let enabled = control["enabled"].as_bool().unwrap_or(true);
        match string(&control["widget"]) {
            "toggle" => {
                let command = control["command"].clone();
                let toggle = Switch::new(
                    control["selected"] == true,
                    (!subtitle.is_empty()).then_some(subtitle),
                    move |enabled| {
                        let mut command = command.clone();
                        command["value"] = json!(enabled);
                        send(command);
                    },
                    mtm,
                );
                toggle.view().setEnabled(enabled);
                toggle
                    .view()
                    .setAccessibilityLabel(Some(&NSString::from_str(title)));
                settings_row(title, subtitle, Some(toggle.view().as_ref()))
            }
            "choice" if !items(&control["choices"]).is_empty() => {
                let entries = items(&control["choices"]).to_vec();
                let selected = entries
                    .iter()
                    .position(|choice| choice["label"] == display)
                    .map(|index| index.to_string());
                let choices = selected
                    .is_none()
                    .then(|| StringChoice {
                        label: if display.is_empty() {
                            text("Choose…").into_owned()
                        } else {
                            display.into()
                        },
                        value: String::new(),
                    })
                    .into_iter()
                    .chain(
                        entries
                            .iter()
                            .enumerate()
                            .map(|(index, choice)| StringChoice {
                                label: string(&choice["label"]).to_owned(),
                                value: index.to_string(),
                            }),
                    )
                    .collect();
                let picker = StringSelector::new(
                    selected.as_deref().unwrap_or_default(),
                    choices,
                    move |index| {
                        if let Ok(index) = index.parse::<usize>() {
                            send(entries[index]["command"].clone());
                        }
                    },
                    mtm,
                );
                if let Some(control) = picker.view().downcast_ref::<NSControl>() {
                    control.setEnabled(enabled);
                    control.setAccessibilityLabel(Some(&NSString::from_str(title)));
                }
                if let Some(popup) = picker.view().downcast_ref::<NSPopUpButton>() {
                    popup.setBordered(false);
                }
                settings_row(title, subtitle, Some(picker.view().as_ref()))
            }
            "editor" => self.editor_row(control, enabled),
            "font" => {
                let caption = if display.is_empty() {
                    text("Choose…")
                } else {
                    display.into()
                };
                let family: preferences::FontFamily =
                    serde_json::from_value(control["family"].clone()).expect("settings font");
                let weak = Weak::new(self);
                let action = ActionButton::new(
                    &caption,
                    move || {
                        if let Some(settings) = weak.load() {
                            settings.choose_font(family.clone());
                        }
                    },
                    mtm,
                );
                let button = action.view();
                button.setBezelStyle(NSBezelStyle::Push);
                button.setEnabled(enabled);
                button.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                if control["google"] == true {
                    button.setImage(
                        NSImage::imageWithSystemSymbolName_accessibilityDescription(
                            ns_string!("cloud"),
                            Some(&NSString::from_str(&text("Google Fonts"))),
                        )
                        .as_deref(),
                    );
                    button.setImagePosition(NSCellImagePosition::ImageLeading);
                }
                settings_row(title, subtitle, Some((*button).as_ref()))
            }
            "action_row" => {
                let buttons = items(&control["actions"])
                    .iter()
                    .map(|action| self.command_button(action))
                    .collect::<Vec<_>>();
                settings_row(
                    title,
                    subtitle,
                    buttons.iter().map(|button| button.view().as_ref()),
                )
            }
            _ if display.is_empty() => settings_row(title, subtitle, None),
            _ => settings_row(
                title,
                subtitle,
                Some((*NSString::from_str(display)).as_ref()),
            ),
        }
    }

    fn command_button(&self, control: &Value) -> ActionButton {
        let action = control.clone();
        let weak = Weak::new(self);
        let activate = move || {
            if let Some(settings) = weak.load() {
                if action["editor"].is_object() {
                    settings.edit(&action["editor"]);
                } else if action["choices"].is_array() {
                    settings.show_action_dialog(&action);
                } else {
                    settings.apply(&action["command"]);
                }
            }
        };
        let label = string(&control["label"]);
        let button = match control["icon"].as_str() {
            Some(icon) => ActionButton::symbol(icon, label, activate, self.mtm()),
            None => ActionButton::new(label, activate, self.mtm()),
        };
        button
            .view()
            .setEnabled(control["enabled"].as_bool().unwrap_or(true));
        button
            .view()
            .setAccessibilityLabel(Some(&NSString::from_str(label)));
        button
    }

    fn editor_row(&self, control: &Value, enabled: bool) -> Retained<FormParts> {
        let mtm = self.mtm();
        let title = string(&control["label"]);
        let subtitle = string(&control["subtitle"]);
        let display = string(&control["display"]);
        let editor = &control["editor"];
        let id = editor["command"]["key"]
            .as_str()
            .and_then(PreferenceId::from_key);
        let weak = Weak::new(self);
        if let Some(id) = id.filter(|_| control["number"].is_object()) {
            let picker = self.number_picker(id, control, enabled);
            return settings_row(title, subtitle, Some((*picker).as_ref()));
        }
        if control["color"].is_object() {
            let color = serde_json::from_value(control["color"].clone()).expect("settings color");
            let command = editor["command"].clone();
            let picker = ColorPicker::builder(color).title(title).build(
                move |color| {
                    if let Some(settings) = weak.load() {
                        let mut command = command.clone();
                        command["values"] =
                            json!(color.to_array().map(|channel| channel.to_string()));
                        settings.apply(&command);
                    }
                },
                mtm,
            );
            picker.view().setEnabled(enabled);
            return settings_row(title, subtitle, Some(picker.view().as_ref()));
        }
        let shortcut = editor["shortcut"] == true;
        let button_title = if shortcut {
            display.into()
        } else if id.is_none() {
            title.into()
        } else {
            text(if display.is_empty() {
                "Choose…"
            } else {
                "Edit…"
            })
        };
        let editor = editor.clone();
        let button = ActionButton::new(
            &button_title,
            move || {
                if let Some(settings) = weak.load() {
                    settings.edit(&editor);
                }
            },
            mtm,
        );
        button.view().setEnabled(enabled);
        let (label, subtitle) = if shortcut {
            (title, subtitle)
        } else if id.is_some() {
            (
                title,
                if display.is_empty() {
                    subtitle
                } else {
                    display
                },
            )
        } else {
            (display, "")
        };
        settings_row(label, subtitle, Some(button.view().as_ref()))
    }

    fn number_picker(
        &self,
        id: PreferenceId,
        control: &Value,
        enabled: bool,
    ) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let data = &control["number"];
        let scale = data["scale"].as_i64().expect("numeric preference scale") as f64;
        let scaled = |key: &str| data[key].as_i64().expect("numeric preference") as f64 / scale;
        let minimum = scaled("minimum");
        let maximum = scaled("maximum");
        let formatter = NSNumberFormatter::new();
        formatter.setNumberStyle(NSNumberFormatterStyle::DecimalStyle);
        formatter.setUsesGroupingSeparator(false);
        formatter
            .setMaximumFractionDigits(data["digits"].as_u64().expect("numeric precision") as usize);
        formatter.setMinimum(Some(&NSNumber::new_f64(minimum)));
        formatter.setMaximum(Some(&NSNumber::new_f64(maximum)));

        let field = NSTextField::textFieldWithString(ns_string!(""), mtm);
        field.setAlignment(NSTextAlignment::Right);
        field.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
        field.setFormatter(Some(&formatter));
        field
            .widthAnchor()
            .constraintEqualToConstant(55.0)
            .setActive(true);
        field
            .cell()
            .expect("numeric text field cell")
            .setSendsActionOnEndEditing(true);
        let stepper = NSStepper::new(mtm);
        stepper.setMinValue(minimum);
        stepper.setMaxValue(maximum);
        stepper.setIncrement(scaled("step"));
        stepper.setValueWraps(false);

        let tag = PreferenceId::ALL
            .iter()
            .position(|candidate| *candidate == id)
            .expect("numeric preference ID");
        let label = NSString::from_str(string(&control["label"]));
        let row = row_stack(4.0, mtm);
        let controls: [&NSControl; 2] = [&field, &stepper];
        for control in controls {
            control.setTag(tag as isize);
            control.setControlSize(NSControlSize::Small);
            control.setDoubleValue(scaled("value"));
            control.setEnabled(enabled);
            control.setAccessibilityLabel(Some(&label));
            unsafe {
                control.setTarget(Some(self));
                control.setAction(Some(sel!(setSettingsNumber:)));
            }
            row.addArrangedSubview(control);
        }
        row
    }

    fn edit(&self, editor: &Value) {
        if editor["shortcut"] == true {
            self.edit_shortcut(editor);
            return;
        }
        let form = &self.ivars().layout.get().expect("settings layout").form;
        self.ivars()
            .editor_command
            .replace(Some(editor["command"].clone()));
        let document = NSString::from_str(&editor.to_string());
        unsafe {
            shrimply_settings_editor_show(
                Retained::as_ptr(form).cast(),
                std::ptr::from_ref(self).cast(),
                Retained::as_ptr(&document).cast(),
            );
        }
        if editor["discovery"].is_object() {
            self.apply(&editor["discovery"]);
        }
    }

    fn edit_shortcut(&self, editor: &Value) {
        use preferences::shortcuts::Platform;
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(string(&editor["title"])));
        alert.setInformativeText(&NSString::from_str(string(&editor["instruction"])));
        let apply = alert.addButtonWithTitle(&NSString::from_str(string(&editor["confirm_label"])));
        apply.setEnabled(false);
        alert.addButtonWithTitle(&NSString::from_str(string(&editor["cancel_label"])));
        for action in ["clear", "reset"] {
            let button =
                alert.addButtonWithTitle(&NSString::from_str(string(&editor[action]["label"])));
            button.setEnabled(editor[action]["enabled"] == true);
        }
        let recorded = Rc::new(Cell::new(None));
        let handler = RcBlock::new({
            let alert = Weak::new(&*alert);
            let recorded = recorded.clone();
            move |event: std::ptr::NonNull<NSEvent>| {
                let Some(alert) = alert.load() else {
                    return event.as_ptr();
                };
                let key = unsafe { event.as_ref() };
                if key
                    .window(alert.mtm())
                    .is_none_or(|window| window != alert.window())
                    || key.charactersIgnoringModifiers().is_some_and(|value| {
                        matches!(
                            value.to_string().as_str(),
                            "\u{1b}" | "\r" | "\n" | "\t" | "\u{19}"
                        )
                    })
                {
                    return event.as_ptr();
                }
                if let Some(chord) = super::shortcuts::chord(key) {
                    recorded.set(Some(chord));
                    alert.setInformativeText(&NSString::from_str(&chord.label(Platform::AppKit)));
                    apply.setEnabled(true);
                }
                std::ptr::null_mut()
            }
        });
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
        }
        .expect("install shortcut recorder");
        loop {
            let command = match alert.runModal() - NSAlertFirstButtonReturn {
                0 => {
                    let Some(chord) = recorded.get() else { break };
                    let mut command = editor["command"].clone();
                    command["chord"] = json!(chord.to_string());
                    command
                }
                2 => editor["clear"]["command"].clone(),
                3 => editor["reset"]["command"].clone(),
                _ => break,
            };
            let result = self
                .ivars()
                .settings
                .borrow_mut()
                .apply(&self.ivars().store, &command);
            match result {
                Ok(document) => {
                    self.render(&document);
                    break;
                }
                Err(error) => alert.setInformativeText(&NSString::from_str(&error)),
            }
        }
        unsafe { NSEvent::removeMonitor(&monitor) };
    }

    fn update_editor(&self, pending: bool, message: Option<&str>) {
        let form = &self.ivars().layout.get().expect("settings layout").form;
        let message = message.map(NSString::from_str);
        unsafe {
            shrimply_settings_editor_status(
                Retained::as_ptr(form).cast(),
                pending,
                message
                    .as_ref()
                    .map_or(std::ptr::null(), |value| Retained::as_ptr(value).cast()),
            );
        }
    }

    fn choose_font(&self, current: preferences::FontFamily) {
        let window = &self.ivars().layout.get().expect("settings layout").window;
        let weak = Weak::new(self);
        shrimply_inspector_appkit::font_picker::show(
            window,
            Some(current),
            move |family| {
                if let Some(settings) = weak.load() {
                    settings.ivars().settings.borrow_mut().apply(
                        &settings.ivars().store,
                        &json!({"action":"font_select_native","family":family}),
                    )?;
                    settings.refresh();
                }
                Ok(())
            },
            self.mtm(),
        );
    }

    fn apply(&self, command: &Value) {
        self.apply_request(command, false);
    }

    fn apply_request(&self, command: &Value, from_editor: bool) {
        let result = self
            .ivars()
            .settings
            .borrow_mut()
            .apply(&self.ivars().store, command);
        let document = match result {
            Ok(document) => document,
            Err(error) => {
                if from_editor {
                    self.update_editor(false, Some(&error));
                } else {
                    error_alert::show(self.mtm(), &error);
                }
                return;
            }
        };
        if from_editor {
            let signing_in = command["action"] == "project_server_sign_in";
            self.ivars().signing_in.set(signing_in);
            if signing_in {
                self.update_editor(true, Some(&text("Signing In…")));
            } else {
                self.update_editor(false, None);
            }
        }
        self.render(&document);
        if let Some(path) = document["show_in_files"]
            .as_str()
            .and_then(NSURL::from_file_path)
        {
            NSWorkspace::sharedWorkspace()
                .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[path]));
        }
        if let Some(picker) = document["source_picker"].as_object() {
            let panel = NSOpenPanel::openPanel(self.mtm());
            panel.setTitle(Some(&NSString::from_str(string(&picker["title"]))));
            let folder = picker["folder"] == true;
            panel.setCanChooseFiles(!folder);
            panel.setCanChooseDirectories(folder);
            panel.setAllowsMultipleSelection(false);
            let path = (panel.runModal() == NSModalResponseOK)
                .then(|| panel.URL()?.path().map(|value| value.to_string()))
                .flatten();
            let mut command = picker[if path.is_some() { "complete" } else { "cancel" }].clone();
            if let Some(path) = path {
                command["path"] = json!(path);
            }
            self.apply(&command);
        }
        self.show_action_dialog(&document["dialog"]);
        self.show_action_dialog(&document["async_dialog"]);
    }
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn settings_table(
    frame: NSRect,
    style: NSTableViewStyle,
    row_height: f64,
    mtm: MainThreadMarker,
) -> Retained<NSTableView> {
    let table = NSTableView::initWithFrame(NSTableView::alloc(mtm), frame);
    table.setStyle(style);
    table.setRowSizeStyle(NSTableViewRowSizeStyle::Custom);
    table.setRowHeight(row_height);
    table.setHeaderView(None);
    table.setBackgroundColor(&NSColor::clearColor());
    table.setColumnAutoresizingStyle(
        NSTableViewColumnAutoresizingStyle::UniformColumnAutoresizingStyle,
    );
    table.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    let column =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("settings"));
    column.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
    if frame.size.width > 0.0 {
        column.setWidth(frame.size.width);
    }
    table.addTableColumn(&column);
    table
}

fn sidebar_row(page: &Value, result: Option<&Value>, mtm: MainThreadMarker) -> Retained<NSView> {
    const TILE_SIZE: f64 = 20.0;
    const TILE_RADIUS: f64 = 5.0;
    const GLYPH_INSET: f64 = 3.0;
    let bounds = NSRect::new(NSPoint::ZERO, NSSize::new(TILE_SIZE, TILE_SIZE));
    let tile = NSView::initWithFrame(NSView::alloc(mtm), bounds);
    tile.setWantsLayer(true);
    tile.setClipsToBounds(false);
    let gradient = CAGradientLayer::layer();
    gradient.setFrame(bounds);
    gradient.setStartPoint(NSPoint::new(0.5, 1.0));
    gradient.setEndPoint(NSPoint::new(0.5, 0.0));
    gradient.setCornerRadius(TILE_RADIUS);
    gradient.setCornerCurve(unsafe { kCACornerCurveContinuous });
    gradient.setMasksToBounds(true);
    let rgb = u32::from_str_radix(&string(&page["color"])[1..], 16).expect("settings color");
    let base = NSColor::colorWithDeviceRed_green_blue_alpha(
        f64::from((rgb >> 16) & 255) / 255.0,
        f64::from((rgb >> 8) & 255) / 255.0,
        f64::from(rgb & 255) / 255.0,
        1.0,
    );
    let color = NSColor::colorWithHue_saturation_brightness_alpha(
        base.hueComponent(),
        (base.saturationComponent() + 0.12).min(1.0),
        (base.brightnessComponent() + 0.09).min(1.0),
        1.0,
    );
    let top = color
        .blendedColorWithFraction_ofColor(0.12, &NSColor::whiteColor())
        .expect("sRGB blend")
        .CGColor();
    let bottom = color
        .blendedColorWithFraction_ofColor(0.16, &NSColor::blackColor())
        .expect("sRGB blend")
        .CGColor();
    // Core Animation takes CGColor objects bridged as Objective-C objects in its NSArray.
    unsafe {
        let colors = [&*top, &*bottom].map(|color| &*std::ptr::from_ref(color).cast::<AnyObject>());
        gradient.setColors(Some(&NSArray::from_slice(&colors)));
    }
    gradient.setBorderWidth(0.5);
    gradient.setBorderColor(Some(
        &NSColor::whiteColor()
            .colorWithAlphaComponent(0.18)
            .CGColor(),
    ));
    let layer = tile.layer().expect("sidebar icon backing layer");
    let shadow_path =
        unsafe { CGPath::with_rounded_rect(bounds, TILE_RADIUS, TILE_RADIUS, std::ptr::null()) };
    layer.setShadowPath(Some(&shadow_path));
    layer.setShadowOpacity(0.28);
    layer.setShadowRadius(1.5);
    layer.setShadowOffset(NSSize::new(0.0, -1.0));
    layer.addSublayer(&gradient);
    let title = string(&page["label"]);
    let glyph = bundled_symbol(string(&page["icon"]), title);
    let image = NSImageView::imageViewWithImage(&glyph, mtm);
    image.setContentTintColor(Some(&NSColor::whiteColor()));
    let glyph_size = TILE_SIZE - 2.0 * GLYPH_INSET;
    image.setFrame(NSRect::new(
        NSPoint::new(GLYPH_INSET, GLYPH_INSET),
        NSSize::new(glyph_size, glyph_size),
    ));
    image.setAccessibilityElement(false);
    tile.addSubview(&image);
    tile.widthAnchor()
        .constraintEqualToConstant(TILE_SIZE)
        .setActive(true);
    tile.heightAnchor()
        .constraintEqualToConstant(TILE_SIZE)
        .setActive(true);

    let row = row_stack(8.0, mtm);
    let label = settings_label(result.map_or(title, |row| string(&row["label"])), mtm);
    row.addArrangedSubview(&tile);
    if let Some(context) = result.and_then(|row| row["context"].as_str()) {
        let subtitle = settings_label(context, mtm);
        subtitle.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let labels = column_stack(1.0, mtm);
        column_append(&labels, &label);
        column_append(&labels, &subtitle);
        row.addArrangedSubview(&labels);
    } else {
        row.addArrangedSubview(&label);
    }
    table_cell(&row, &label, 2.0, mtm).into_super()
}

fn settings_label(title: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let title = NSString::from_str(title);
    let label = NSTextField::labelWithString(&title, mtm);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    label.setToolTip(Some(&title));
    label
}

fn settings_row<'a>(
    title: &str,
    subtitle: &str,
    accessories: impl IntoIterator<Item = &'a AnyObject>,
) -> Retained<FormParts> {
    let title = NSString::from_str(title);
    let subtitle = NSString::from_str(subtitle);
    let mut parts: Vec<&AnyObject> = vec![title.as_ref(), subtitle.as_ref()];
    for accessory in accessories {
        parts.push(accessory);
    }
    NSArray::from_slice(&parts)
}
