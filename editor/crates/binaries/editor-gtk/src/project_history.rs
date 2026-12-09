use adw::prelude::*;
use gtk::{gio, glib};
use shrimply_components_gtk::{i18n::text_args, tr};
use shrimply_preferences_core::SharedPreferences;
use shrimply_project_service::{ProjectClient, RevisionInfo, SharedWorkspace};
use std::{cell::Cell, rc::Rc};

const PAGE_SIZE: u32 = 30;

pub(super) fn page(
    workspace: SharedWorkspace,
    editor: &adw::ApplicationWindow,
    preferences: SharedPreferences,
) -> gtk::ScrolledWindow {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(4)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    let revisions = adw::PreferencesGroup::new();
    content.append(&revisions);
    let status = gtk::Label::builder().wrap(true).visible(false).build();
    content.append(&status);
    let more = gtk::Button::builder()
        .label(tr!("Load Older Versions").as_ref())
        .halign(gtk::Align::Center)
        .visible(false)
        .build();
    content.append(&more);
    let next_before = Rc::new(Cell::new(None));
    more.connect_clicked({
        let revisions = revisions.downgrade();
        let status = status.downgrade();
        let editor = editor.downgrade();
        move |more| {
            more.set_sensitive(false);
            let Some(status_label) = status.upgrade() else {
                return;
            };
            status_label.set_label(tr!("Loading history…").as_ref());
            status_label.set_visible(true);
            let workspace = workspace.clone();
            let preferences = preferences.clone();
            let cursor = next_before.get();
            let revisions = revisions.clone();
            let status = status.clone();
            let editor = editor.clone();
            let more = more.downgrade();
            let next_before = next_before.clone();
            glib::spawn_future_local(async move {
                let link = workspace.link().clone();
                let result = gio::spawn_blocking(move || {
                    ProjectClient::new(&link.server)?
                        .revisions(link.project_id, cursor, PAGE_SIZE)
                        .map_err(|error| error.to_string())
                })
                .await
                .expect("project history worker");
                let (Some(revisions), Some(status), Some(editor), Some(more)) = (
                    revisions.upgrade(),
                    status.upgrade(),
                    editor.upgrade(),
                    more.upgrade(),
                ) else {
                    return;
                };
                more.set_sensitive(true);
                match result {
                    Ok(page) => {
                        for entry in &page.revisions {
                            let row = revision_row(entry);
                            let editor = editor.downgrade();
                            let workspace = workspace.clone();
                            let preferences = preferences.clone();
                            let revision = entry.revision;
                            row.connect_activated(move |_| {
                                if let Some(editor) = editor.upgrade() {
                                    open_revision(
                                        &editor,
                                        workspace.clone(),
                                        revision,
                                        preferences.clone(),
                                    );
                                }
                            });
                            revisions.add(&row);
                        }
                        let empty = cursor.is_none() && page.revisions.is_empty();
                        status.set_label(tr!("No project versions yet").as_ref());
                        status.set_visible(empty);
                        next_before.set(page.next_before);
                        more.set_label(tr!("Load Older Versions").as_ref());
                        more.set_visible(page.next_before.is_some());
                    }
                    Err(error) => {
                        status.set_label(&error);
                        more.set_label(tr!("Retry").as_ref());
                        more.set_visible(true);
                    }
                }
            });
        }
    });
    let started = Cell::new(false);
    content.connect_map(move |_| {
        if !started.replace(true) {
            more.emit_clicked();
        }
    });
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build()
}

fn revision_title(revision: u64) -> String {
    text_args(
        "Revision %{revision}",
        &[("revision", revision.to_string())],
    )
}

fn revision_row(entry: &RevisionInfo) -> adw::ActionRow {
    let revision = revision_title(entry.revision);
    let date = entry
        .created_at
        .and_then(shrimply_inspector_gtk::format_date);
    let subtitle = if let Some(date) = date {
        format!("{revision} · {date}")
    } else {
        revision
    };
    let label = tr!(&entry.label);
    let row = adw::ActionRow::builder()
        .title(entry.name.as_deref().unwrap_or(label.as_ref()))
        .subtitle(subtitle)
        .use_markup(false)
        .activatable(true)
        .tooltip_text(tr!("Open read-only version").as_ref())
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("window-new-symbolic"));
    row
}

fn open_revision(
    editor: &adw::ApplicationWindow,
    workspace: SharedWorkspace,
    revision: u64,
    preferences: SharedPreferences,
) {
    let Some(app) = editor.application() else {
        return;
    };
    let revision_name = revision_title(revision);
    let window = adw::ApplicationWindow::builder()
        .application(&app)
        .title(&revision_name)
        .default_width(super::LOADING_WINDOW_WIDTH)
        .default_height(super::LOADING_WINDOW_HEIGHT)
        .build();
    window.set_content(Some(&super::project_loading_view_with_subtitle(
        &revision_name,
    )));
    window.present();

    let pending_window = window.downgrade();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || workspace.checkout_revision(revision))
            .await
            .expect("project checkout worker");
        let Some(window) = pending_window.upgrade() else {
            return;
        };
        let result = result.and_then(|project| {
            let title = format!("{} — {revision_name}", project.name);
            let preview = shrimply_preview_gtk::snapshot(project, preferences)?;
            Ok((title, preview))
        });
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        match result {
            Ok((title, preview)) => {
                let subtitle = tr!("Read Only");
                window.set_title(Some(&format!("{title} — {subtitle}")));
                header.set_title_widget(Some(&adw::WindowTitle::new(&title, subtitle.as_ref())));
                toolbar.set_content(Some(&preview));
            }
            Err(error) => {
                let failure = adw::StatusPage::builder()
                    .title(tr!("Could not open project version").as_ref())
                    .description(&error)
                    .icon_name("dialog-error-symbolic")
                    .build();
                toolbar.set_content(Some(&failure));
            }
        }
        toolbar.add_top_bar(&header);
        window.set_content(Some(&toolbar));
    });
}
