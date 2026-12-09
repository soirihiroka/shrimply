use crate::{copilot, editor, render, store::SharedPreferences};
use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};
use shrimply_components_gtk::{desktop_open, file_picker, tr};
use shrimply_settings_ffi::Preferences;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    time::Duration,
};

const REFRESH_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(crate) fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) struct Bridge {
    settings: RefCell<Preferences>,
    store: SharedPreferences,
    dialog: glib::WeakRef<adw::Dialog>,
    config: RefCell<Option<ServerConfig>>,
    closed: Cell<bool>,
    copilot: copilot::Login,
}

impl Bridge {
    pub(crate) fn dialog(&self) -> Option<adw::Dialog> {
        self.dialog.upgrade()
    }

    pub(crate) fn active_dialog(&self) -> Option<adw::Dialog> {
        self.config
            .borrow()
            .as_ref()
            .map(|config| config.dialog.clone())
            .or_else(|| self.dialog())
    }

    pub(crate) fn snapshot(self: &Rc<Self>) -> Value {
        let document = self.settings.borrow_mut().snapshot(&self.store);
        self.update_config(&document["server_config"]);
        self.present_async_dialog(&document);
        document
    }

    fn update_config(self: &Rc<Self>, model: &Value) {
        if self.closed.get() || !model.is_object() {
            let config = self.config.take();
            if let Some(config) = config {
                config.dialog.force_close();
            }
            return;
        }
        if let Some(config) = self.config.borrow_mut().as_mut() {
            config.update(model, self);
            return;
        }
        if let Some(parent) = self.dialog() {
            let config = ServerConfig::new(model, self);
            config.dialog.present(Some(&parent));
            self.config.replace(Some(config));
        }
    }

    fn present_async_dialog(self: &Rc<Self>, document: &Value) {
        if !self.closed.get() && document["async_dialog"].is_object() {
            self.notice(&document["async_dialog"]);
        }
    }

    pub(crate) fn apply(self: &Rc<Self>, command: &Value) -> Result<Value, String> {
        self.apply_with_path(command, None)
    }

    fn apply_with_path(
        self: &Rc<Self>,
        command: &Value,
        path: Option<&Path>,
    ) -> Result<Value, String> {
        let (document, reveal) = {
            let mut settings = self.settings.borrow_mut();
            let document = settings.apply_with_path(&self.store, command, path)?;
            (document, settings.take_reveal())
        };
        self.update_config(&document["server_config"]);
        if let Some(dialog) = self.dialog() {
            if document["source_picker"].is_object() {
                self.pick_file(&dialog, &document["source_picker"]);
            }
            if document["dialog"].is_object() {
                self.notice(&document["dialog"]);
            }
            self.present_async_dialog(&document);
            if let Some(path) = reveal {
                desktop_open::show_path_in_folder(dialog.upcast_ref(), path)?;
            }
        }
        Ok(document)
    }

    pub(crate) fn send(self: &Rc<Self>, command: &Value) -> bool {
        match self.apply(command) {
            Ok(_) => true,
            Err(error) => {
                self.error(&error);
                false
            }
        }
    }

    pub(crate) fn activate(self: &Rc<Self>, action: &Value) {
        if action["editor"].is_object() {
            editor::show(self, &action["editor"]);
        } else if action["choices"].is_array() {
            self.notice(action);
        } else {
            self.send(&action["command"]);
        }
    }

    pub(crate) fn error(&self, error: &str) {
        if let Some(parent) = self.active_dialog() {
            alert(
                &parent,
                tr!("Settings").as_ref(),
                error,
                tr!("Close").as_ref(),
            );
        }
    }

    pub(crate) fn notice(self: &Rc<Self>, notice: &Value) {
        let Some(parent) = self.active_dialog() else {
            return;
        };
        let body = text(&notice["body"]);
        let document = notice["layout"] == "document";
        let builder = adw::AlertDialog::builder()
            .heading(text(&notice["title"]))
            .body_use_markup(false);
        let dialog = if document {
            let text = gtk::Label::builder()
                .label(body)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .selectable(true)
                .build();
            let dialog = builder
                .content_width(640)
                .content_height(560)
                .follows_content_size(false)
                .prefer_wide_layout(true)
                .extra_child(&text)
                .build();
            dialog
                .upcast_ref::<gtk::Widget>()
                .update_relation(&[gtk::accessible::Relation::DescribedBy(&[text.upcast_ref()])]);
            dialog
        } else {
            builder.body(body).build()
        };
        let choices = items(&notice["choices"]).to_vec();
        let close = notice["close_label"]
            .as_str()
            .unwrap_or(tr!("Cancel").as_ref())
            .to_owned();
        dialog.add_response("close", &close);
        dialog.set_close_response("close");
        for (index, choice) in choices.iter().enumerate() {
            dialog.add_response(&index.to_string(), text(&choice["label"]));
        }
        if document {
            dialog.set_default_response(Some("close"));
            dialog.set_focus(dialog.default_widget().as_ref());
            if choices.len() == 1 {
                dialog.set_response_appearance("0", adw::ResponseAppearance::Suggested);
            }
        }
        let bridge = Rc::downgrade(self);
        let close_command = notice["command"].clone();
        dialog.choose(Some(&parent), None::<&gio::Cancellable>, move |answer| {
            if let Some(bridge) = bridge.upgrade() {
                if let Some(command) = answer
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| choices.get(index))
                {
                    bridge.activate(command);
                } else if close_command.is_object() {
                    bridge.send(&close_command);
                }
            }
        });
    }

    fn pick_file(self: &Rc<Self>, parent: &adw::Dialog, request: &Value) {
        let title = text(&request["title"]);
        let mut dialog = gtk::FileDialog::builder().title(title).modal(true);
        if let Some(label) = request["accept_label"].as_str() {
            dialog = dialog.accept_label(label);
        }
        let dialog = dialog.build();
        let window = parent.root().and_downcast::<gtk::Window>();
        let complete = request["complete"].clone();
        let cancel = request["cancel"].clone();
        let bridge = Rc::downgrade(self);
        let finished = move |result: Result<gio::File, glib::Error>| {
            let Some(bridge) = bridge.upgrade().filter(|bridge| bridge.dialog().is_some()) else {
                return;
            };
            match result {
                Ok(file) => {
                    if let Some(path) = file.path() {
                        if let Err(error) = bridge.apply_with_path(&complete, Some(&path)) {
                            bridge.error(&error);
                        }
                    } else {
                        bridge.send(&cancel);
                        bridge.error(tr!("Choose a local file").as_ref());
                    }
                }
                Err(error) => {
                    bridge.send(&cancel);
                    if !error.matches(gtk::DialogError::Dismissed) {
                        bridge.error(error.message());
                    }
                }
            }
        };
        if request["folder"] == true {
            dialog.select_folder(window.as_ref(), None::<&gio::Cancellable>, finished);
        } else {
            file_picker::open(title, &dialog, window.as_ref(), finished);
        }
    }
}

struct ServerConfig {
    dialog: adw::Dialog,
    page: adw::PreferencesPage,
    groups: Vec<render::Section>,
}

impl ServerConfig {
    fn new(model: &Value, bridge: &Rc<Bridge>) -> Self {
        let dialog = adw::Dialog::builder()
            .title(text(&model["title"]))
            .content_width(540)
            .content_height(550)
            .build();
        let header = adw::HeaderBar::new();
        let done = gtk::Button::with_label(text(&model["close_label"]));
        done.add_css_class("suggested-action");
        header.set_show_end_title_buttons(false);
        header.pack_end(&done);
        let page = adw::PreferencesPage::new();
        let content = adw::ToolbarView::new();
        content.add_top_bar(&header);
        content.set_content(Some(&page));
        dialog.set_child(Some(&content));
        done.connect_clicked({
            let dialog = dialog.downgrade();
            move |_| {
                if let Some(dialog) = dialog.upgrade() {
                    dialog.close();
                }
            }
        });
        dialog.connect_closed({
            let bridge = Rc::downgrade(bridge);
            let close = model["close_command"].clone();
            move |_| {
                if let Some(bridge) = bridge.upgrade()
                    && bridge.config.take().is_some()
                {
                    bridge.send(&close);
                }
            }
        });
        let mut config = Self {
            dialog,
            page,
            groups: Vec::new(),
        };
        config.update(model, bridge);
        config
    }

    fn update(&mut self, model: &Value, bridge: &Rc<Bridge>) {
        let groups = items(&model["controls"]);
        while self.groups.len() > groups.len() {
            self.page
                .remove(&self.groups.pop().expect("server config group").widget);
        }
        for (index, model) in groups.iter().enumerate() {
            if index == self.groups.len() {
                let group = render::Section::new();
                self.page.add(&group.widget);
                self.groups.push(group);
            }
            self.groups[index].update(model, bridge);
        }
    }
}

pub(crate) fn alert(parent: &adw::Dialog, title: &str, body: &str, close: &str) {
    let alert = adw::AlertDialog::builder()
        .heading(title)
        .body(body)
        .body_use_markup(false)
        .build();
    alert.add_response("close", close);
    alert.present(Some(parent));
}

/// The native navigation and search shell for application and project settings.
pub struct CategoryDialog {
    pub dialog: adw::Dialog,
    header: adw::HeaderBar,
    navigation: gtk::Stack,
    results: gtk::ListBox,
    current_results: Rc<RefCell<Value>>,
}

impl CategoryDialog {
    pub fn new(
        document: &Value,
        pages: &gtk::Stack,
        search: impl Fn(&str) -> Value + 'static,
        reveal: impl Fn(usize, &Value) + 'static,
    ) -> Self {
        let title = text(&document["title"]);
        let dialog = adw::Dialog::builder()
            .title(title)
            .content_width(880)
            .content_height(620)
            .width_request(360)
            .height_request(240)
            .build();
        let categories = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .build();
        let results = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["navigation-sidebar"])
            .build();
        let page_models = items(&document["controls"]);
        for model in page_models {
            let row = adw::ActionRow::builder()
                .title(text(&model["label"]))
                .use_markup(false)
                .activatable(true)
                .build();
            row.add_prefix(&gtk::Image::from_icon_name(text(&model["icon"])));
            categories.append(&row);
        }
        categories.select_row(categories.row_at_index(0).as_ref());

        let navigation = gtk::Stack::new();
        for (name, list) in [("categories", &categories), ("results", &results)] {
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(list)
                .build();
            navigation.add_named(&scroll, Some(name));
        }

        let sidebar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        sidebar.add_top_bar(&header);
        sidebar.set_content(Some(&navigation));
        let sidebar_page = adw::NavigationPage::builder()
            .title(title)
            .child(&sidebar)
            .build();
        let content = adw::ToolbarView::new();
        let content_header = adw::HeaderBar::new();
        content.add_top_bar(&content_header);
        content.set_content(Some(pages));
        let page = adw::NavigationPage::builder()
            .title(text(&page_models[0]["label"]))
            .child(&content)
            .build();
        let split = adw::NavigationSplitView::builder()
            .sidebar(&sidebar_page)
            .content(&page)
            .min_sidebar_width(210.0)
            .max_sidebar_width(244.0)
            .build();

        let models = page_models
            .iter()
            .map(|model| {
                (
                    text(&model["id"]).to_owned(),
                    text(&model["label"]).to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let select = {
            let split = split.downgrade();
            let categories = categories.downgrade();
            let pages = pages.clone();
            move |index: usize| {
                let (id, title) = &models[index];
                pages.set_visible_child_name(id);
                page.set_title(title);
                if let Some(categories) = categories.upgrade() {
                    categories.select_row(categories.row_at_index(index as i32).as_ref());
                }
                if let Some(split) = split.upgrade() {
                    split.set_show_content(true);
                }
            }
        };
        categories.connect_row_activated({
            let select = select.clone();
            move |_, row| select(row.index() as usize)
        });

        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            550.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        dialog.add_breakpoint(narrow);
        dialog.set_child(Some(&split));

        let current_results = Rc::new(RefCell::new(Value::Null));
        let ids = page_models
            .iter()
            .map(|page| page["id"].clone())
            .collect::<Vec<_>>();
        results.connect_row_activated({
            let current = current_results.clone();
            move |_, row| {
                let result = current.borrow()[row.index() as usize].clone();
                if let Some(index) = ids.iter().position(|id| *id == result["category"]) {
                    select(index);
                    reveal(index, &result);
                }
            }
        });

        let search_model = &document["search"];
        let placeholder = text(&search_model["placeholder"]);
        let entry = gtk::SearchEntry::builder()
            .placeholder_text(placeholder)
            .width_chars(9)
            .hexpand(true)
            .build();
        let search_bar = gtk::SearchBar::builder()
            .child(&entry)
            .show_close_button(true)
            .build();
        search_bar.connect_entry(&entry);
        let button = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text(placeholder)
            .css_classes(["flat"])
            .build();
        header.pack_start(&button);
        search_bar
            .bind_property("search-mode-enabled", &button, "active")
            .bidirectional()
            .build();
        let titles = gtk::Stack::builder().hhomogeneous(false).build();
        titles.add_named(
            &gtk::Label::builder()
                .label(title)
                .css_classes(["title"])
                .build(),
            Some("title"),
        );
        titles.add_named(&search_bar, Some("search"));
        header.set_title_widget(Some(&titles));
        search_bar.connect_search_mode_enabled_notify({
            let titles = titles.downgrade();
            let button = button.downgrade();
            let entry = entry.downgrade();
            move |bar| {
                let active = bar.is_search_mode();
                if let Some(titles) = titles.upgrade() {
                    titles.set_visible_child_name(if active { "search" } else { "title" });
                }
                if let Some(button) = button.upgrade() {
                    button.set_visible(!active);
                }
                if let Some(entry) = entry.upgrade()
                    && active
                {
                    entry.grab_focus();
                }
            }
        });

        let find = gtk::ShortcutController::new();
        find.set_scope(gtk::ShortcutScope::Managed);
        find.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::CallbackAction::new({
                let split = split.downgrade();
                let search_bar = search_bar.downgrade();
                let entry = entry.downgrade();
                move |_, _| {
                    if let (Some(split), Some(search_bar), Some(entry)) =
                        (split.upgrade(), search_bar.upgrade(), entry.upgrade())
                    {
                        split.set_show_content(false);
                        search_bar.set_search_mode(true);
                        entry.grab_focus();
                    }
                    glib::Propagation::Stop
                }
            })),
        ));
        dialog.add_controller(find);

        let shell = Self {
            dialog,
            header: content_header,
            navigation,
            results,
            current_results,
        };
        entry.connect_search_changed({
            let update = shell.search_update();
            move |entry| update(&search(entry.text().as_str()))
        });
        entry.connect_activate({
            let results = shell.results.downgrade();
            move |_| {
                if let Some(list) = results.upgrade()
                    && let Some(row) = list.row_at_index(0).filter(|row| row.is_activatable())
                {
                    list.emit_by_name::<()>("row-activated", &[&row]);
                }
            }
        });
        shell
    }

    fn search_update(&self) -> impl Fn(&Value) + use<> {
        let navigation = self.navigation.downgrade();
        let results = self.results.downgrade();
        let current = self.current_results.clone();
        move |document| {
            let next = &document["search_results"];
            if *current.borrow() == *next {
                return;
            }
            current.replace(next.clone());
            let (Some(navigation), Some(results)) = (navigation.upgrade(), results.upgrade())
            else {
                return;
            };
            results.remove_all();
            if let Some(matches) = next.as_array() {
                for result in matches {
                    let row = adw::ActionRow::builder()
                        .title(text(&result["label"]))
                        .subtitle(text(&result["context"]))
                        .use_markup(false)
                        .activatable(true)
                        .build();
                    row.add_prefix(&gtk::Image::from_icon_name(text(&result["icon"])));
                    results.append(&row);
                }
                if matches.is_empty() {
                    let label = gtk::Label::builder()
                        .label(text(&document["search"]["empty"]))
                        .wrap(true)
                        .margin_top(16)
                        .build();
                    results.append(
                        &gtk::ListBoxRow::builder()
                            .activatable(false)
                            .focusable(false)
                            .child(&label)
                            .build(),
                    );
                }
            }
            navigation.set_visible_child_name(if next.is_array() {
                "results"
            } else {
                "categories"
            });
        }
    }
}

pub fn show_settings(
    window: &adw::ApplicationWindow,
    preferences: SharedPreferences,
) -> adw::Dialog {
    let mut state = Preferences::default();
    #[cfg(target_os = "linux")]
    {
        crate::warm_up_adapters();
        state.load_acceleration_devices(|| {
            ika_video_render::device::cached_adapters().map(|result| {
                result
                    .as_ref()
                    .map(|devices| {
                        devices
                            .iter()
                            .map(|device| (device.id.clone(), device.name.clone()))
                            .collect()
                    })
                    .map_err(Clone::clone)
            })
        });
    }
    show_category_settings(window, preferences, state)
}

pub fn show_shortcuts(
    window: &adw::ApplicationWindow,
    preferences: SharedPreferences,
) -> adw::Dialog {
    show_category_settings(
        window,
        preferences,
        Preferences::for_shortcuts(crate::store::shortcuts::Platform::Gtk),
    )
}

fn show_category_settings(
    window: &adw::ApplicationWindow,
    preferences: SharedPreferences,
    mut state: Preferences,
) -> adw::Dialog {
    let document = state.snapshot(&preferences);
    let bridge = Rc::new(Bridge {
        settings: RefCell::new(state),
        store: preferences,
        dialog: glib::WeakRef::new(),
        config: RefCell::new(None),
        closed: Cell::new(false),
        copilot: Default::default(),
    });
    let pages = gtk::Stack::new();
    let sections = Rc::new(RefCell::new(Vec::new()));
    for model in items(&document["controls"]) {
        let page = adw::PreferencesPage::new();
        let groups = items(&model["controls"])
            .iter()
            .map(|model| {
                let mut group = render::Section::new();
                group.update(model, &bridge);
                page.add(&group.widget);
                group
            })
            .collect::<Vec<_>>();
        sections.borrow_mut().push(groups);
        pages.add_named(&page, model["id"].as_str());
    }
    let command = document["search"]["command"].clone();
    let shell = CategoryDialog::new(
        &document,
        &pages,
        {
            let bridge = Rc::downgrade(&bridge);
            move |query| {
                let mut request = command.clone();
                request["query"] = json!(query);
                bridge
                    .upgrade()
                    .and_then(|bridge| bridge.apply(&request).ok())
                    .unwrap_or_default()
            }
        },
        {
            let sections = sections.clone();
            move |page, result| {
                let Some(index) = result["section"].as_u64() else {
                    return;
                };
                let target = sections.borrow()[page][index as usize].target(result["row"].as_u64());
                if let Some(viewport) = target
                    .ancestor(gtk::Viewport::static_type())
                    .and_downcast::<gtk::Viewport>()
                {
                    viewport.scroll_to(&target, None);
                }
            }
        },
    );
    let update_search = shell.search_update();
    let action = document["header_action"].as_object().map(|_| {
        let button = render::action_button(&document["header_action"], &bridge);
        shell.header.pack_end(&button);
        button
    });
    let settings = shell.dialog;
    bridge.dialog.set(Some(&settings));

    settings.connect_closed({
        let bridge = Rc::downgrade(&bridge);
        move |_| {
            if let Some(bridge) = bridge.upgrade() {
                bridge.closed.set(true);
                let _ = bridge
                    .settings
                    .borrow_mut()
                    .apply(&bridge.store, &json!({"action":"preferences_close"}));
            }
        }
    });
    glib::timeout_add_local(REFRESH_INTERVAL, move || {
        if let Some(dialog) = bridge.dialog().filter(|_| !bridge.closed.get()) {
            let next = bridge.snapshot();
            bridge
                .copilot
                .refresh(&dialog, &bridge, &next["copilot_login"]);
            update_search(&next);
            if let Some(button) = &action {
                button.set_sensitive(next["header_action"]["enabled"] != false);
            }
            for (groups, page) in sections
                .borrow_mut()
                .iter_mut()
                .zip(items(&next["controls"]))
            {
                for (group, model) in groups.iter_mut().zip(items(&page["controls"])) {
                    group.update(model, &bridge);
                }
            }
        } else {
            let next = bridge.snapshot();
            if next["pending"] != true {
                return glib::ControlFlow::Break;
            }
        }
        glib::ControlFlow::Continue
    });
    settings.present(Some(window));
    settings
}
