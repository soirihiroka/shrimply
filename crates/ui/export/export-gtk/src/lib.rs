use shrimply_components_gtk::tr;
pub use shrimply_export_core::audio;
use shrimply_export_core::job::{Job, Outcome, Update};
pub use shrimply_export_core::vulkan as video;
use shrimply_export_core::{media::Request, output};

pub use shrimply_components_gtk::desktop_open;
pub use shrimply_export_core::{caption, project, time_format};

use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_editor_state::preferences;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub fn build_export_button(
    window: &adw::ApplicationWindow,
    project: Rc<RefCell<project::Project>>,
    preferences: preferences::SharedPreferences,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("share-symbolic")
        .tooltip_text(tr!("Export").as_ref())
        .has_frame(false)
        .build();
    let window = window.clone();
    button.connect_clicked(move |_| {
        open_export_page(&window, project.clone(), preferences.clone(), None)
    });
    button
}

pub fn open_export_page(
    parent: &adw::ApplicationWindow,
    project: Rc<RefCell<project::Project>>,
    preferences: preferences::SharedPreferences,
    selected_audio: Option<project::Project>,
) {
    use shrimply_export_core::video::settings;
    let backend = video::settings_backend();
    let snapshot = project.borrow().clone();
    let initial = selected_audio
        .as_ref()
        .map(|_| serde_json::json!({"kind":"audio"}));
    let schema = settings::schema_for(&snapshot, backend, initial.as_ref());
    let values = Rc::new(RefCell::new(schema["values"].clone()));
    let rows = Rc::new(RefCell::new(
        Vec::<(String, glib::WeakRef<gtk::Widget>)>::new(),
    ));
    let groups = Rc::new(RefCell::new(Vec::<(
        String,
        glib::WeakRef<adw::PreferencesGroup>,
    )>::new()));
    let choices = Rc::new(RefCell::new(
        BTreeMap::<String, Vec<serde_json::Value>>::new(),
    ));
    let refreshing = Rc::new(Cell::new(false));
    let refresh: Rc<dyn Fn()> = Rc::new({
        let values = values.clone();
        let rows = rows.clone();
        let groups = groups.clone();
        let choices = choices.clone();
        let refreshing = refreshing.clone();
        move || {
            let schema = settings::schema_for(&snapshot, backend, Some(&values.borrow()));
            *values.borrow_mut() = schema["values"].clone();
            refreshing.set(true);
            for field in schema["fields"].as_array().expect("export fields") {
                if let Some(row) = rows
                    .borrow()
                    .iter()
                    .find(|(id, _)| field["id"] == id.as_str())
                    .and_then(|(_, row)| row.upgrade())
                {
                    row.set_visible(field["visible"].as_bool().expect("field visibility"));
                    row.set_sensitive(field["enabled"] == true);
                    if let Some(combo) = row.downcast_ref::<adw::ComboRow>() {
                        let next = field["choices"].as_array().expect("combo choices");
                        let id = field["id"].as_str().expect("field id");
                        let changed = choices.borrow().get(id) != Some(next);
                        if changed {
                            let labels: Vec<_> = next
                                .iter()
                                .map(|choice| choice["label"].as_str().expect("choice label"))
                                .collect();
                            choices.borrow_mut().insert(id.to_owned(), next.clone());
                            combo.set_model(Some(&gtk::StringList::new(&labels)));
                        }
                        let value = field["value"]
                            .as_str()
                            .map_or_else(|| field["value"].to_string(), str::to_owned);
                        combo.set_selected(
                            next.iter()
                                .position(|choice| choice["value"] == value)
                                .map_or(gtk::INVALID_LIST_POSITION, |index| index as u32),
                        );
                    } else if let Some(spin) = row.downcast_ref::<adw::SpinRow>() {
                        let range = field["range"].as_array().expect("export range");
                        let step = range[2].as_f64().expect("step");
                        spin.adjustment().configure(
                            field["value"].as_f64().expect("export number"),
                            range[0].as_f64().expect("minimum"),
                            range[1].as_f64().expect("maximum"),
                            step,
                            step,
                            0.0,
                        );
                        spin.set_subtitle(field["subtitle"].as_str().unwrap_or_default());
                    } else if let Some(toggle) = row.downcast_ref::<adw::SwitchRow>() {
                        toggle.set_active(field["value"].as_bool().expect("export toggle"));
                    }
                }
            }
            for group in schema["groups"].as_array().expect("export groups") {
                if let Some(row) = groups
                    .borrow()
                    .iter()
                    .find(|(label, _)| group["label"] == label.as_str())
                    .and_then(|(_, row)| row.upgrade())
                {
                    row.set_visible(group["visible"].as_bool().expect("group visibility"));
                }
            }
            refreshing.set(false);
        }
    });
    let page = adw::PreferencesPage::builder()
        .title(schema["title"].as_str().expect("export title"))
        .name("export")
        .build();
    let mut group_rows = std::collections::BTreeMap::new();
    for group in schema["groups"].as_array().expect("export groups") {
        let label = group["label"].as_str().expect("group label");
        let row = adw::PreferencesGroup::builder().title(label).build();
        groups
            .borrow_mut()
            .push((label.to_owned(), row.downgrade()));
        page.add(&row);
        group_rows.insert(label.to_owned(), row);
    }
    for field in schema["fields"].as_array().expect("export fields") {
        let id = field["id"].as_str().expect("export field id").to_owned();
        let label = field["label"].as_str().expect("export field label");
        let subtitle = field["subtitle"].as_str().unwrap_or_default();
        let update: Rc<dyn Fn(serde_json::Value)> = Rc::new({
            let values = values.clone();
            let refresh = refresh.clone();
            let id = id.clone();
            let refreshing = refreshing.clone();
            move |value| {
                if refreshing.get() {
                    return;
                }
                values.borrow_mut()[&id] = value;
                refresh();
            }
        });
        let row: gtk::Widget = match field["widget"].as_str().expect("export widget") {
            "choice" => {
                let row = adw::ComboRow::builder()
                    .title(label)
                    .subtitle(subtitle)
                    .build();
                shrimply_components_gtk::ui::adaptive_choice(&row);
                row.connect_selected_notify({
                    let id = id.clone();
                    let choices = choices.clone();
                    let refreshing = refreshing.clone();
                    move |row| {
                        if !refreshing.get() {
                            let selected = choices
                                .borrow()
                                .get(&id)
                                .and_then(|items| items.get(row.selected() as usize))
                                .map(|choice| choice["value"].clone());
                            if let Some(value) = selected {
                                update(value);
                            }
                        }
                    }
                });
                row.upcast()
            }
            "number" => {
                let row = adw::SpinRow::builder().title(label).digits(0).build();
                row.connect_value_notify(move |row| update(serde_json::json!(row.value() as u64)));
                row.upcast()
            }
            "toggle" => {
                let row = adw::SwitchRow::builder()
                    .title(label)
                    .subtitle(subtitle)
                    .build();
                row.connect_active_notify(move |row| update(serde_json::json!(row.is_active())));
                row.upcast()
            }
            _ => unreachable!("export native widget"),
        };
        rows.borrow_mut().push((id, row.downgrade()));
        group_rows
            .get(field["group"].as_str().expect("field group"))
            .expect("export group")
            .add(&row);
    }
    refresh();
    let actions = adw::PreferencesGroup::new();
    let export = adw::ButtonRow::builder()
        .title(schema["submit_label"].as_str().expect("export label"))
        .build();
    export.add_css_class("suggested-action");
    actions.add(&export);
    page.add(&actions);
    let dialog = adw::PreferencesDialog::builder()
        .title(schema["title"].as_str().expect("export title"))
        .search_enabled(false)
        .build();
    dialog.add(&page);
    export.connect_activated({
        let parent = parent.clone();
        let dialog = dialog.downgrade();
        move |_| {
            let project_snapshot = project.borrow().clone();
            let preferences = preferences::snapshot(&preferences);
            let request = match Request::parse(&project_snapshot, &values.borrow(), backend) {
                Ok(request) => request,
                Err(error) => {
                    show_export_error(&parent, "Could not export", &error);
                    return;
                }
            };
            let resources = video::RenderResourceConfig {
                maximum_temporal_decoders: preferences.temporal_decoder_pool_size as usize,
                gpu_host_memory_gib: preferences.gpu_host_memory_gib,
            };
            let selected = if matches!(&request, Request::Audio(_)) {
                selected_audio.clone()
            } else {
                None
            };
            let label = request.title();
            let picker = gtk::FileDialog::builder()
                .title(tr!(label).as_ref())
                .initial_name(output::default_filename(
                    &project_snapshot,
                    request.extension(),
                ))
                .build();
            let parent_for_result = parent.clone();
            shrimply_components_gtk::file_picker::save(
                label,
                &picker,
                Some(parent.upcast_ref::<gtk::Window>()),
                move |result| {
                    let Some(file) = result.ok() else {
                        return;
                    };
                    let Some(path) = file.path() else {
                        show_export_error(
                            &parent_for_result,
                            "Could not export",
                            "Could not resolve the selected file path.",
                        );
                        return;
                    };
                    let path = output::ensure_extension(path, request.extension());
                    let project = if let Some(selected) = selected {
                        if let Err(error) = shrimply_export_core::ensure_output_is_not_an_asset(
                            &project_snapshot,
                            &path,
                        ) {
                            show_export_error(&parent_for_result, "Could not export", &error);
                            return;
                        }
                        selected
                    } else {
                        project_snapshot
                    };
                    start_export(&parent_for_result, project, request, path, resources);
                },
            );
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        }
    });
    dialog.present(Some(parent.upcast_ref::<gtk::Widget>()));
}

fn start_export(
    parent: &adw::ApplicationWindow,
    project: project::Project,
    request: Request,
    path: std::path::PathBuf,
    resources: video::RenderResourceConfig,
) {
    let title = request.title();
    let kind = request.kind();
    let job = Job::spawn(
        move |cancelled, progress| {
            request.write(
                project,
                path,
                cancelled,
                progress,
                |project, configuration, cancelled, progress| {
                    video::export_project(
                        project,
                        video::configure(configuration, resources),
                        cancelled,
                        progress,
                    )
                },
            )
        },
        || {},
    );
    let started = Instant::now();
    let dialog_parent = parent.clone();
    present_export_job(parent, title, job, move |outcome| match outcome {
        Outcome::Complete(paths) => {
            let title = match kind {
                "video" => shrimply_components_gtk::i18n::text_args(
                    "Video exported in %{duration}",
                    &[("duration", time_format::human_duration(started.elapsed()))],
                ),
                "audio" => tr!("Audio exported").into_owned(),
                _ => tr!("Subtitles exported").into_owned(),
            };
            shrimply_components_gtk::export_feedback::show_export_finished(
                &dialog_parent,
                &title,
                &paths[0],
            );
        }
        Outcome::Failed(error) => show_export_error(&dialog_parent, "Could not export", &error),
        Outcome::Cancelled => {}
    });
}

pub fn present_export_job<T: Send + 'static>(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    job: Result<Job<T>, String>,
    on_outcome: impl Fn(Outcome<T>) + 'static,
) {
    let job = match job {
        Ok(job) => Rc::new(RefCell::new(job)),
        Err(error) => {
            on_outcome(Outcome::Failed(error));
            return;
        }
    };
    let dialog = adw::Dialog::builder()
        .title(tr!(title).as_ref())
        .content_width(460)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let mut bars: Vec<gtk::ProgressBar> = Vec::new();
    let mut progress = Vec::new();
    dialog.connect_closed({
        let job = job.clone();
        move |_| job.borrow().cancel()
    });
    dialog.present(Some(parent));
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let update = job.borrow_mut().poll();
        match update {
            Some(Update::Finished(outcome)) => {
                dialog.close();
                on_outcome(outcome);
                return glib::ControlFlow::Break;
            }
            Some(Update::Progress { rows, .. }) => {
                for bar in bars.drain(rows.len().min(bars.len())..) {
                    content.remove(&bar);
                }
                bars.resize_with(rows.len(), || {
                    let bar = gtk::ProgressBar::builder().show_text(true).build();
                    content.append(&bar);
                    bar
                });
                for (bar, row) in bars.iter().zip(&rows) {
                    bar.set_text(Some(&row.text));
                    if let Some(fraction) = row.fraction {
                        bar.set_fraction(fraction);
                    }
                }
                progress = rows;
            }
            None => {}
        }
        for (bar, row) in bars.iter().zip(&progress) {
            if row.fraction.is_none() {
                bar.pulse();
            }
        }
        glib::ControlFlow::Continue
    });
}

fn show_export_error(parent: &adw::ApplicationWindow, heading: &str, body: &str) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.add_response("close", tr!("Close").as_ref());
    dialog.set_close_response("close");
    dialog.set_default_response(Some("close"));
    dialog.choose(
        Some(parent.upcast_ref::<gtk::Widget>()),
        None::<&gio::Cancellable>,
        |_| {},
    );
}
