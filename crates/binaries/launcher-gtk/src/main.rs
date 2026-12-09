use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_components_gtk::project_settings::ProjectSettingsSelector;
use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::{
    SingleLineTextInput, adaptive_menu, control_row, dropdown, menu_action,
};
use shrimply_cross_ui_core::editor::project_menu::Action;
use shrimply_cross_ui_core::launcher::{self, Launcher, ProjectLocation};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const DEFAULT_WIDTH: i32 = 760;
const DEFAULT_HEIGHT: i32 = 560;
const CREATE_PROJECT_WIDTH: i32 = 520;
const PROJECTS_INSET: i32 = 20;

fn main() -> glib::ExitCode {
    if let Some(status) = shrimply_cli::run_if_requested() {
        return glib::ExitCode::from(status);
    }
    shrimply_process_reporting::diagnostics::init();
    shrimply_components_gtk::i18n::init_system_locale();
    // Linux selects and validates its GPU backend in the editor.
    #[cfg(target_os = "windows")]
    if let Err(error) = shrimply_cross_ui_core::launcher::check_nvidia_gpu() {
        tracing::error!("{error}");
        if let Err(error) = adw::init() {
            eprintln!("could not initialize GTK: {error}");
            return glib::ExitCode::FAILURE;
        }
        let dialog = adw::AlertDialog::builder()
            .heading(tr!(shrimply_cross_ui_core::launcher::UNSUPPORTED_GPU_HEADING).as_ref())
            .body(tr!(shrimply_cross_ui_core::launcher::UNSUPPORTED_GPU_MESSAGE).as_ref())
            .build();
        dialog.add_response("close", tr!("Close").as_ref());
        dialog.set_close_response("close");
        glib::MainContext::default().block_on(dialog.choose_future(None::<&gtk::Widget>));
        return glib::ExitCode::FAILURE;
    }
    match launcher::project_path_argument() {
        Ok(Some(path)) if launcher::is_editor_child() => return shrimply_editor_gtk::run(path),
        Ok(_) => (),
        Err(error) => {
            eprintln!("{error}");
            return glib::ExitCode::FAILURE;
        }
    }

    #[cfg(target_os = "linux")]
    shrimply_preferences_gtk::warm_up_adapters();
    let app = adw::Application::new(
        Some("dev.shrimply.Shrimply"),
        gio::ApplicationFlags::NON_UNIQUE,
    );
    app.connect_activate(build_ui);
    app.run_with_args::<&str>(&[])
}

fn build_ui(app: &adw::Application) {
    shrimply_components_gtk::icons::register_bundled();

    let search = gtk::SearchEntry::builder()
        .hexpand(true)
        .placeholder_text(tr!("Search Projects").as_ref())
        .build();
    let entries = gio::ListStore::new::<glib::BoxedAnyObject>();
    let factory = gtk::SignalListItemFactory::new();
    let list = gtk::ListView::builder()
        .model(&gtk::NoSelection::new(Some(entries.clone())))
        .factory(&factory)
        .single_click_activate(true)
        .margin_start(PROJECTS_INSET)
        .margin_end(PROJECTS_INSET)
        .css_classes(["background", "project-list"])
        .build();
    let style = gtk::CssProvider::new();
    style.load_from_string(
        "listview.project-list > row { background: none; padding: 4px 0; }\n\
         listview.project-list > row > box.card { padding: 8px 12px; }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("GTK display must exist"),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let hint = gtk::Label::new(Some(tr!("No Projects").as_ref()));
    let clamp = adw::ClampScrollable::builder().child(&list).build();
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();
    let project_view = gtk::Stack::new();
    project_view.add_child(&hint);
    project_view.add_child(&scroller);
    let create = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text(tr!("Create Project").as_ref())
        .css_classes(["suggested-action"])
        .build();
    let open = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text(tr!("Open Project").as_ref())
        .build();
    let project_tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    project_tools.set_margin_start(PROJECTS_INSET);
    project_tools.set_margin_end(PROJECTS_INSET);
    project_tools.set_margin_bottom(8);
    for widget in [
        search.upcast_ref::<gtk::Widget>(),
        create.upcast_ref(),
        open.upcast_ref(),
    ] {
        project_tools.append(widget);
    }
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&adw::Clamp::builder().child(&project_tools).build());
    toolbar.set_content(Some(&project_view));
    let projects = adw::NavigationPage::builder()
        .title(tr!("Projects").as_ref())
        .child(&toolbar)
        .build();

    let settings = gtk::Button::builder()
        .icon_name("applications-system-symbolic")
        .tooltip_text(tr!("Settings").as_ref())
        .action_name("win.preferences")
        .halign(gtk::Align::Start)
        .margin_start(12)
        .has_frame(false)
        .build();
    let icon = gtk::Image::builder()
        .gicon(&gio::FileIcon::new(&gio::File::for_uri(
            "resource:///dev/shrimply/icons/dev.shrimply.Shrimply.svg",
        )))
        .pixel_size(56)
        .build();
    let heading = gtk::Label::builder()
        .label(tr!("Shrimply").as_ref())
        .xalign(0.0)
        .css_classes(["title-4"])
        .build();
    let version = gtk::Label::builder()
        .label(launcher::version())
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .build();
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 3);
    labels.set_valign(gtk::Align::Center);
    labels.append(&heading);
    labels.append(&version);
    let identity = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    identity.set_margin_start(18);
    identity.set_margin_end(12);
    identity.append(&icon);
    identity.append(&labels);
    let sources = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["navigation-sidebar"])
        .build();
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
    actions.set_margin_top(12);
    actions.set_margin_bottom(12);
    actions.append(&identity);
    actions.append(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&sources)
            .build(),
    );
    actions.append(&settings);
    let actions = adw::NavigationPage::builder()
        .title(tr!("Shrimply").as_ref())
        .child(&actions)
        .build();
    let split = adw::NavigationSplitView::builder()
        .sidebar(&actions)
        .content(&projects)
        .min_sidebar_width(212.0)
        .max_sidebar_width(212.0)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .build();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(tr!("Shrimply").as_ref())
        .default_width(DEFAULT_WIDTH)
        .default_height(DEFAULT_HEIGHT)
        .content(&split)
        .build();
    factory.connect_bind({
        let window = window.downgrade();
        move |_, item| {
            let item = item
                .downcast_ref::<gtk::ListItem>()
                .expect("project list item");
            let entry = item
                .item()
                .and_downcast::<glib::BoxedAnyObject>()
                .expect("project entry");
            let project = entry.borrow::<launcher::ProjectEntry>();
            item.set_accessible_label(&project.name);
            item.set_child(Some(&project_row(&project, window.upgrade().as_ref())));
        }
    });
    factory.connect_unbind(|_, item| {
        item.downcast_ref::<gtk::ListItem>()
            .expect("project list item")
            .set_child(None::<&gtk::Widget>);
    });
    let model = Rc::new(RefCell::new(Launcher::default()));
    let rebuild_sources = {
        let (sources, model) = (sources.clone(), model.clone());
        move || {
            while let Some(row) = sources.row_at_index(0) {
                sources.remove(&row);
            }
            let model = model.borrow();
            let mut selected = None;
            for filter in model.sources() {
                let source = filter.url;
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                content.set_margin_top(8);
                content.set_margin_bottom(8);
                content.set_margin_start(8);
                content.set_margin_end(8);
                content.append(&gtk::Image::from_icon_name(filter.icon));
                let label = gtk::Label::builder()
                    .label(filter.name.as_ref())
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();
                content.append(&label);
                let row = gtk::ListBoxRow::builder().child(&content).build();
                row.set_tooltip_text(source.starts_with("http").then_some(source));
                sources.append(&row);
                if model.source() == source {
                    selected = Some(row);
                }
            }
            drop(model);
            sources.select_row(selected.as_ref());
        }
    };
    let rebuild = {
        let (entries, search, hint, model, scroller) = (
            entries.clone(),
            search.clone(),
            hint.clone(),
            model.clone(),
            scroller.clone(),
        );
        move || {
            model.borrow_mut().set_search(&search.text());
            hint.set_label(
                tr!(if search.text().trim().is_empty() {
                    "No Projects"
                } else {
                    "No Matching Projects"
                })
                .as_ref(),
            );
            let visible = {
                let model = model.borrow();
                (0..model.project_count())
                    .filter_map(|index| model.project(index).cloned())
                    .map(glib::BoxedAnyObject::new)
                    .collect::<Vec<_>>()
            };
            entries.splice(0, entries.n_items(), &visible);
            project_view.set_visible_child(if visible.is_empty() {
                hint.upcast_ref::<gtk::Widget>()
            } else {
                scroller.upcast_ref()
            });
            scroller.vadjustment().set_value(0.0);
        }
    };
    let reload = {
        let (model, rebuild, rebuild_sources, window, hint) = (
            model.clone(),
            rebuild.clone(),
            rebuild_sources.clone(),
            window.downgrade(),
            hint.clone(),
        );
        move || {
            let (model, rebuild, rebuild_sources, window) = (
                model.clone(),
                rebuild.clone(),
                rebuild_sources.clone(),
                window.clone(),
            );
            hint.set_label(tr!("Loading Projects").as_ref());
            let load = model.borrow_mut().begin_project_load();
            glib::spawn_future_local(async move {
                let projects = gio::spawn_blocking(launcher::load_projects)
                    .await
                    .expect("project catalog worker");
                let result = model.borrow_mut().finish_project_load(load, projects);
                match result {
                    Ok(true) => {
                        rebuild_sources();
                        rebuild();
                    }
                    Ok(false) => (),
                    Err(error) => {
                        if let Some(window) = window.upgrade() {
                            show_error(&window, "Could not load projects", &error);
                        }
                    }
                }
            });
        }
    };
    sources.connect_row_selected({
        let (model, rebuild) = (model.clone(), rebuild.clone());
        move |_, row| {
            let Some(row) = row else { return };
            let mut model = model.borrow_mut();
            let source = model
                .sources()
                .nth(row.index() as usize)
                .map(|filter| filter.url.to_owned());
            if let Some(source) = source
                && model.source() != source
            {
                model.set_source(source);
                drop(model);
                rebuild();
            }
        }
    });
    search.connect_search_changed({
        let rebuild = rebuild.clone();
        move |_| rebuild()
    });
    list.connect_activate({
        let (window, app) = (window.clone(), app.clone());
        move |_, position| {
            if let Some(entry) = entries
                .item(position)
                .and_downcast::<glib::BoxedAnyObject>()
            {
                let entry = entry.borrow::<launcher::ProjectEntry>().clone();
                open_remote(&window, &app, "Could not open project", move || {
                    launcher::launch_listed_project(&entry)
                });
            }
        }
    });
    create.connect_clicked({
        let (window, app) = (window.clone(), app.clone());
        move |_| show_create_project(&window, &app)
    });
    open.connect_clicked({
        let (window, app) = (window.clone(), app.clone());
        move |_| show_open_project(&window, &app)
    });
    match launcher::local_catalog() {
        Ok(catalog) => {
            model.borrow_mut().set_catalog(catalog);
            rebuild_sources();
            rebuild();
        }
        Err(error) => show_error(&window, "Could not load projects", &error),
    }
    reload();
    window.add_action(&menu_action("preferences", None, {
        let window = window.downgrade();
        let reload = reload.clone();
        move || {
            let reload = reload.clone();
            shrimply_preferences_gtk::page::show_settings(
                &window.upgrade()?,
                shrimply_preferences_gtk::store::open_with_defaults(),
            )
            .connect_closed(move |_| reload());
            None
        }
    }));
    for name in ["info", "show", "restart", "delete"] {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let (weak_window, model, reload) = (window.downgrade(), model.clone(), reload.clone());
        action.connect_activate(move |_, value| {
            let Some((window, key)) = weak_window
                .upgrade()
                .zip(value.and_then(|value| value.get::<String>()))
            else {
                return;
            };
            let Some(project) = model.borrow().project_by_key(&key).cloned() else {
                return;
            };
            let reload = reload.clone();
            glib::spawn_future_local(async move {
                match name {
                    "info" => {
                        show_error(&window, &project.name, &launcher::project_details(&project));
                    }
                    "show" => {
                        if let Some(path) = project.path
                            && let Err(error) =
                                shrimply_components_gtk::desktop_open::show_path_in_folder(
                                    window.upcast_ref(),
                                    path,
                                )
                        {
                            show_error(&window, "Could not show project in Files", &error);
                        }
                    }
                    "restart" => {
                        if let Some(path) = project.path
                            && let Err(error) =
                                gio::spawn_blocking(move || launcher::restart_local_service(&path))
                                    .await
                                    .expect("restart worker")
                        {
                            show_error(&window, "Could not restart the project service", &error);
                        }
                    }
                    "delete" => {
                        let message = if project.remote.is_some() {
                            "Delete this project from the server for everyone?"
                        } else {
                            "Permanently delete this project file?"
                        };
                        let dialog =
                            adw::AlertDialog::new(Some(&project.name), Some(tr!(message).as_ref()));
                        dialog.add_response("cancel", tr!("Cancel").as_ref());
                        dialog.add_response("delete", tr!("Delete Project").as_ref());
                        dialog.set_response_appearance(
                            "delete",
                            adw::ResponseAppearance::Destructive,
                        );
                        dialog.set_close_response("cancel");
                        if dialog.choose_future(Some(&window)).await == "delete" {
                            if let Err(error) =
                                gio::spawn_blocking(move || launcher::delete_project(&project))
                                    .await
                                    .expect("delete worker")
                            {
                                show_error(&window, "Could not delete project", &error);
                            }
                            reload();
                        }
                    }
                    _ => unreachable!(),
                }
            });
        });
        window.add_action(&action);
    }
    window.present();
    if let Some(editor) = launcher::launch_requested_editor() {
        start_editor(&window, app, editor);
        return;
    }
    match launcher::requested_project_dialog() {
        Some(Action::NewProject) => show_create_project(&window, app),
        Some(Action::OpenProject) => show_open_project(&window, app),
        _ => {}
    }
}

fn project_row(
    project: &launcher::ProjectEntry,
    window: Option<&adw::ApplicationWindow>,
) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .css_classes(["card", "activatable"])
        .build();
    let icon = gtk::Image::from_icon_name(if project.remote.is_some() {
        "folder-remote-symbolic"
    } else {
        "folder-symbolic"
    });
    row.append(&icon);
    let labels = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    labels.append(
        &gtk::Label::builder()
            .label(&project.name)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    let subtitle = launcher::project_subtitle(project);
    if !subtitle.is_empty() {
        labels.append(
            &gtk::Label::builder()
                .label(&subtitle)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
    }
    row.append(&labels);
    let menu = gio::Menu::new();
    for (visible, label, action) in [
        (true, "Project Information", "win.info"),
        (project.path.is_some(), "Show in Files", "win.show"),
        (
            project.path.is_some(),
            "Restart Local Service",
            "win.restart",
        ),
        (true, "Delete Project…", "win.delete"),
    ] {
        if visible {
            let item = gio::MenuItem::new(Some(tr!(label).as_ref()), None);
            item.set_action_and_target_value(Some(action), Some(&project.key().to_variant()));
            menu.append_item(&item);
        }
    }
    let options = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(tr!("Project options").as_ref())
        .menu_model(&menu)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .build();
    if let Some(window) = window {
        adaptive_menu(&options, "win", window);
    }
    row.append(&options);
    row
}

fn show_open_project(window: &adw::ApplicationWindow, app: &adw::Application) {
    let window = window.clone();
    let app = app.clone();
    shrimply_components_gtk::project_open::open_project(&window.clone(), move |result| {
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                show_error(&window, "Could not open project", &error);
                return;
            }
        };
        open_in_editor(&window, &app, &path);
    });
}

fn open_remote(
    window: &adw::ApplicationWindow,
    app: &adw::Application,
    heading: &'static str,
    operation: impl FnOnce() -> Result<launcher::EditorProcess, String> + Send + 'static,
) {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(operation());
    });
    let window = window.clone();
    let app = app.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match receive.try_recv() {
            Ok(Ok(editor)) => start_editor(&window, &app, Ok(editor)),
            Ok(Err(error)) => show_error(&window, heading, &error),
            Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                show_error(&window, heading, "The project worker stopped unexpectedly.")
            }
        }
        glib::ControlFlow::Break
    });
}

fn show_create_project(window: &adw::ApplicationWindow, app: &adw::Application) {
    let selector = ProjectSettingsSelector::new();
    let name = SingleLineTextInput::builder(tr!("Untitled Project").as_ref()).build();
    let servers = launcher::project_servers();
    let destination = dropdown(
        0,
        std::iter::once("Local".to_owned())
            .chain(servers.iter().cloned())
            .enumerate(),
        |_| {},
    );
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&control_row("Location", &destination));
    content.append(&control_row("Project Name", &name));
    let tags = Rc::new(RefCell::new(Vec::new()));
    content.append(&shrimply_components_gtk::ui::tag_editor(Vec::new(), {
        let tags = tags.clone();
        move |next| *tags.borrow_mut() = next.to_vec()
    }));
    let names = adw::PreferencesGroup::new();
    names.add(&content);
    let create = adw::ButtonRow::builder()
        .title(tr!("Create Project").as_ref())
        .build();
    create.add_css_class("suggested-action");
    let actions = adw::PreferencesGroup::new();
    actions.add(&create);
    let page = adw::PreferencesPage::new();
    page.add(&names);
    page.add(&selector.group);
    page.add(&actions);
    let dialog = adw::PreferencesDialog::builder()
        .title(tr!("Create Project").as_ref())
        .search_enabled(false)
        .content_width(CREATE_PROJECT_WIDTH)
        .build();
    dialog.add(&page);

    name.connect_changed({
        let create = create.clone();
        move |row| create.set_sensitive(!row.text().trim().is_empty())
    });
    create.connect_activated({
        let dialog = dialog.clone();
        let window = window.clone();
        let app = app.clone();
        move |_| {
            let project_name = name.text().trim().to_string();
            let project_tags = tags.borrow().clone();
            let Some((canvas_size, fps)) = selector.settings() else {
                show_error(&window, "Could not create project", "Invalid frame rate.");
                return;
            };
            if let Some(server) = destination
                .selected()
                .checked_sub(1)
                .and_then(|index| servers.get(index as usize))
                .cloned()
            {
                dialog.close();
                open_remote(&window, &app, "Could not create project", move || {
                    let path = launcher::create_project(
                        ProjectLocation::Remote(server),
                        &project_name,
                        (canvas_size, fps),
                        &project_tags,
                    )?;
                    launcher::launch_editor(&path)
                });
                return;
            }
            let filter = shrimply_components_gtk::project_open::project_file_filter();
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let label = "Create Project";
            let save = gtk::FileDialog::builder()
                .title(tr!(label).as_ref())
                .initial_name(shrimply_cross_ui_core::launcher::default_project_filename(
                    &project_name,
                ))
                .filters(&filters)
                .default_filter(&filter)
                .build();
            dialog.close();
            let window_for_save = window.clone();
            let app_for_save = app.clone();
            shrimply_components_gtk::file_picker::save(
                label,
                &save,
                Some(window.upcast_ref::<gtk::Window>()),
                move |result| {
                    let Ok(file) = result else {
                        return;
                    };
                    let Some(path) = file.path() else {
                        show_error(
                            &window_for_save,
                            "Could not create project",
                            "The selected location does not have a local path.",
                        );
                        return;
                    };
                    let path = match launcher::create_project(
                        ProjectLocation::Local(path),
                        &project_name,
                        (canvas_size, fps),
                        &project_tags,
                    ) {
                        Ok(path) => path,
                        Err(error) => {
                            show_error(&window_for_save, "Could not create project", &error);
                            return;
                        }
                    };
                    open_in_editor(&window_for_save, &app_for_save, &path);
                },
            );
        }
    });
    dialog.present(Some(window.upcast_ref::<gtk::Widget>()));
}

fn open_in_editor(window: &adw::ApplicationWindow, app: &adw::Application, path: &Path) {
    tracing::info!(path = %path.display(), "Opening project from launcher");
    start_editor(window, app, launcher::launch_editor(path));
}

fn start_editor(
    window: &adw::ApplicationWindow,
    app: &adw::Application,
    result: Result<launcher::EditorProcess, String>,
) {
    match result {
        Ok(editor) => {
            let mut hold = Some(app.hold());
            window.set_visible(false);
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(editor.wait());
            });
            let app = app.clone();
            let window = window.downgrade();
            glib::timeout_add_local(Duration::from_millis(100), move || {
                match receiver.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Ok(Ok(launcher::EditorExit::Closed)) => app.quit(),
                    result => {
                        if let Some(window) = window.upgrade() {
                            window.present();
                            match result {
                                Ok(Ok(launcher::EditorExit::Stopped { message, dump })) => {
                                    show_alert(
                                        &window,
                                        launcher::EDITOR_STOPPED_HEADING,
                                        &message,
                                        dump,
                                    );
                                }
                                Ok(Err(error)) => show_error(
                                    &window,
                                    "Could not wait for editor",
                                    &error.to_string(),
                                ),
                                Err(error) => show_error(
                                    &window,
                                    "Could not wait for editor",
                                    &error.to_string(),
                                ),
                                Ok(Ok(_)) => (),
                            }
                        }
                    }
                }
                hold.take();
                glib::ControlFlow::Break
            });
        }
        Err(error) => {
            tracing::error!(%error, "Could not start editor");
            show_error(window, "Could not start editor", &error);
        }
    }
}

fn show_error(window: &adw::ApplicationWindow, heading: &str, body: &str) {
    show_alert(window, heading, body, None);
}

fn show_alert(
    window: &adw::ApplicationWindow,
    heading: &str,
    body: &str,
    dump: Option<std::path::PathBuf>,
) {
    let dialog = adw::AlertDialog::new(Some(tr!(heading).as_ref()), Some(body));
    dialog.add_response("close", tr!("Close").as_ref());
    dialog.set_close_response("close");
    if let Some(path) = dump {
        dialog.add_response("show-dump", tr!(launcher::SHOW_DUMP_LABEL).as_ref());
        let window = window.downgrade();
        dialog.connect_response(Some("show-dump"), move |_, _| {
            let Some(parent) = window.upgrade() else {
                return;
            };
            let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
            let window = window.clone();
            launcher.launch(Some(&parent), gio::Cancellable::NONE, move |result| {
                if let Err(error) = result
                    && let Some(window) = window.upgrade()
                {
                    show_error(&window, "Could not open the crash dump", &error.to_string());
                }
            });
        });
    }
    dialog.present(Some(window));
}
