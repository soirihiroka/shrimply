use super::{InspectorContext, section::InspectorSection};
use adw::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub fn project_info(
    project: Rc<RefCell<shrimply_project_document::Project>>,
    player: &super::SharedPlayerState,
) -> gtk::ScrolledWindow {
    use shrimply_inspector_core::project::{ProjectLocation, presentation};

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    let refresh = {
        let content = content.downgrade();
        move || {
            let Some(content) = content.upgrade() else {
                return;
            };
            while let Some(child) = content.first_child() {
                content.remove(&child);
            }
            let summary = presentation(&project.borrow());
            let group = adw::PreferencesGroup::new();
            for detail in summary.stats() {
                group.add(&super::info::property_row(detail.label, &detail.value));
            }
            content.append(&group);
            match summary.location {
                ProjectLocation::File(path) => {
                    content.append(&super::info::file_row(path, "Project File"));
                }
                ProjectLocation::Host(host) => {
                    group.add(&super::info::property_row("Host", &host));
                }
            }
        }
    };
    let refresh = Rc::new(refresh);
    refresh();
    let alive = content.downgrade();
    super::player_state::connect_while_alive_named(
        player,
        "project dialog info",
        move || alive.upgrade().is_some(),
        move |event| {
            if matches!(event, super::player_state::PlayerEvent::Project(change) if change.inspector || change.duration.is_some())
            {
                let refresh = refresh.clone();
                gtk::glib::idle_add_local_once(move || refresh());
            }
        },
    );
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build()
}

pub(super) fn settings(
    section: &InspectorSection,
    context: &InspectorContext,
    control: shrimply_inspector_core::InspectorControl,
) {
    use shrimply_components_gtk::{
        tr,
        ui::{I18nAlertDialogExt, labeled_string_selector},
    };
    use shrimply_inspector_core::project as shared;
    let model = control
        .project_settings
        .expect("shared project settings model");
    let actions = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .halign(gtk::Align::End)
        .visible(model.dirty)
        .build();
    let discard = gtk::Button::with_label(tr!(shared::SETTINGS_DISCARD).as_ref());
    let apply = gtk::Button::with_label(tr!(shared::SETTINGS_APPLY).as_ref());
    apply.add_css_class("suggested-action");
    actions.append(&discard);
    actions.append(&apply);
    let controller = context.inspector_core.clone();
    let rate_actions = actions.clone();
    let fps = labeled_string_selector(
        &model.frame_rate.label,
        &model.frame_rate.value,
        shrimply_inspector_ffi::control::choices(&model.frame_rate).collect(),
        move |value| {
            if let Ok(dirty) = controller
                .stage_project_frame_rate(value.parse().expect("shared frame rate choice"))
            {
                rate_actions.set_visible(dirty);
            }
        },
    );
    section.add_wide_control(fps.widget());
    let resolution = &model.resolution;
    let controller = context.inspector_core.clone();
    let dimension_actions = actions.clone();
    let dimensions = super::control::vector2_picker(
        resolution,
        move |values| {
            if let Ok(dirty) = controller.stage_project_resolution(values) {
                dimension_actions.set_visible(dirty);
            }
        },
        |_| {},
    );
    section.add_control_row(&resolution.label, &dimensions.widget);
    section.add_wide_control(&actions);
    let controller = context.inspector_core.clone();
    let refresh = context.refresh.clone();
    discard.connect_clicked(move |_| {
        controller.discard_project_settings();
        refresh();
    });
    let controller = context.inspector_core.clone();
    let refresh = context.refresh.clone();
    apply.connect_clicked(move |button| {
        let dialog = adw::AlertDialog::new(
            Some(tr!(shared::SETTINGS_TITLE).as_ref()),
            Some(tr!(shared::SETTINGS_WARNING).as_ref()),
        );
        dialog.add_responses_i18n(&[
            ("cancel", shared::SETTINGS_CANCEL),
            ("apply", shared::SETTINGS_APPLY),
        ]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("cancel"));
        dialog.set_response_appearance("apply", adw::ResponseAppearance::Destructive);
        let controller = controller.clone();
        let refresh = refresh.clone();
        let button = button.downgrade();
        dialog.choose(
            button.upgrade().as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |response| {
                if response.as_str() == "apply" {
                    match controller.apply_staged_project_settings() {
                        Ok(()) => refresh(),
                        Err(error) => {
                            if let Some(button) = button.upgrade() {
                                let alert = adw::AlertDialog::new(
                                    Some(tr!("Project Settings").as_ref()),
                                    Some(&error),
                                );
                                alert.add_responses_i18n(&[("close", "Close")]);
                                alert.present(Some(&button));
                            }
                        }
                    }
                }
            },
        );
    });
}
