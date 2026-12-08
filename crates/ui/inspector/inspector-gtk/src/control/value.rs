use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use shrimply_components_gtk::{
    tr,
    ui::{
        ColorPicker, MultilineTextInput, Number2Picker, Number2PickerParts, Number3Picker,
        labeled_string_selector,
    },
};
use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorController, InspectorTarget,
};
use shrimply_inspector_ffi::control as shared;
use shrimply_project_document::project::Color;

use crate::{InspectorContext, player_state, section::InspectorSection};

const LAYERED_TEXT_MIN_CONTENT_HEIGHT: i32 = 86;

pub(super) fn action(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let button = action_control(context, target, &control);
    let file = control.action.and_then(|action| action.file_selection());
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    button.set_hexpand(true);
    row.append(&button);
    if let Some(action) = control.secondary_action {
        let mut secondary = control.clone();
        secondary.action = Some(action);
        if !control.action_icon.is_empty() {
            row.append(&action_button(
                context,
                target,
                secondary,
                &control.action_icon,
                &control.action_tooltip,
            ));
        }
    }
    if file.is_some() {
        section.add_control_row(&control.label, &row);
    } else {
        section.add_wide_control(&row);
    }
}

pub(in crate::control) fn action_control(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> gtk::Button {
    let model = shared::action(control);
    let button = gtk::Button::with_label(tr!(model.label).as_ref());
    button.set_sensitive(model.enabled);
    match control.action_style {
        shrimply_inspector_core::ActionButtonStyle::Default => {}
        shrimply_inspector_core::ActionButtonStyle::Primary => {
            button.add_css_class("suggested-action");
        }
        shrimply_inspector_core::ActionButtonStyle::Flat => {
            button.add_css_class("flat");
        }
        shrimply_inspector_core::ActionButtonStyle::Destructive => {
            button.add_css_class("destructive-action");
        }
    }
    let activate = action_handler(context, target, control);
    button.connect_clicked(move |button| activate(button.upcast_ref()));
    if let Some(icon) = model.icon {
        if model.icon_only {
            button.set_icon_name(icon);
        } else {
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            content.set_halign(if *target == InspectorTarget::MediaBin {
                gtk::Align::Start
            } else {
                gtk::Align::Center
            });
            content.append(&gtk::Image::from_icon_name(icon));
            let label = gtk::Label::new(Some(tr!(model.label).as_ref()));
            if *target == InspectorTarget::MediaBin {
                label.set_xalign(0.0);
                label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            }
            content.append(&label);
            button.set_child(Some(&content));
        }
        button.set_tooltip_text(Some(tr!(model.tooltip).as_ref()));
    }
    button
}

pub(super) fn action_handler(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> impl Fn(&gtk::Widget) + use<> {
    let action = control.action.expect("action control requires an action");
    let file = action.file_selection();
    let controller = context.inspector_core.clone();
    let activation_target = target.clone();
    let refresh = context.refresh.clone();
    let error_anchor = context.category_bar.downgrade();
    let preferences = context.preferences.clone();
    let activation = control.clone();
    move |anchor| {
        if let Some(selection) = file {
            let filter = gtk::FileFilter::new();
            for extension in selection.extensions {
                filter.add_pattern(&format!("*.{extension}"));
            }
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let mut dialog = gtk::FileDialog::builder().title(tr!(selection.title).as_ref());
            if !selection.extensions.is_empty() {
                dialog = dialog.filters(&filters).default_filter(&filter);
            }
            let dialog = dialog.build();
            let controller = controller.clone();
            let target = activation_target.clone();
            let refresh = refresh.clone();
            let error_anchor = error_anchor.clone();
            shrimply_components_gtk::file_picker::open(
                selection.title,
                &dialog,
                anchor.root().and_downcast::<gtk::Window>().as_ref(),
                move |result| {
                    if let Some(path) = result.ok().and_then(|file| file.path()) {
                        if let Err(error) = controller.set_control_file(&target, action, &path)
                            && let Some(anchor) = error_anchor.upgrade()
                        {
                            shrimply_components_gtk::toast::show_confirmation_text_for_widget(
                                &anchor, &error,
                            );
                        }
                        refresh();
                    }
                },
            );
        } else {
            let server_url =
                shrimply_editor_state::preferences::snapshot(&preferences).compute_server_url;
            if let Err(error) =
                controller.activate_control(&activation_target, &activation, &server_url)
            {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(anchor, &error);
            }
            refresh();
        }
    }
}

pub(super) fn boolean(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let toggle = gtk::Switch::builder()
        .active(control.value.parse().expect("boolean presentation"))
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    let updating = Rc::new(Cell::new(false));
    let edited = control.clone();
    let controller = context.inspector_core.clone();
    let edit_target = target.clone();
    let changing = updating.clone();
    toggle.connect_active_notify(move |toggle| {
        if !changing.get() {
            report(
                controller
                    .set_basic_control_value(&edit_target, &edited, &toggle.is_active().to_string())
                    .and_then(|_| controller.commit_basic_control(&edit_target, &edited)),
            );
        }
    });
    if control.kind == ControlKind::LayeredBoolean {
        let display = toggle.downgrade();
        listen(
            context,
            target,
            &control,
            move |controller, target, control| {
                if let Some(display) = display.upgrade()
                    && let Ok(value) = controller.bool_expression_output(target, path(control))
                {
                    updating.set(true);
                    display.set_active(value.value);
                    updating.set(false);
                }
            },
        );
    }
    if control.kind == ControlKind::Boolean && !control.subtitle.is_empty() {
        let row = adw::ActionRow::builder()
            .title(tr!(&control.label).as_ref())
            .subtitle(tr!(&control.subtitle).as_ref())
            .sensitive(control.editable && control.sensitive)
            .build();
        row.add_suffix(&toggle);
        row.set_activatable_widget(Some(&toggle));
        if !control.tooltip.is_empty() {
            row.set_tooltip_text(Some(tr!(&control.tooltip).as_ref()));
        }
        section.add_wide_control(&row);
    } else {
        attach(section, context, target, control, toggle.upcast());
    }
}

pub(super) fn selector(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let choices: Vec<_> = shared::choices(&control).collect();
    let controller = context.inspector_core.clone();
    let edited = control.clone();
    let edit_target = target.clone();
    let layered = control.kind == ControlKind::LayeredSelector;
    let changed = move |value: String| {
        report(
            controller
                .set_basic_control_value(&edit_target, &edited, &value)
                .and_then(|_| controller.commit_basic_control(&edit_target, &edited)),
        );
    };
    if !control.icons.is_empty() {
        assert_eq!(
            control.icons.len(),
            choices.len(),
            "icon choices need icons"
        );
        let group = adw::ToggleGroup::builder()
            .halign(gtk::Align::End)
            .homogeneous(true)
            .build();
        for (choice, icon) in choices.iter().zip(&control.icons) {
            group.add(
                adw::Toggle::builder()
                    .name(&choice.value)
                    .icon_name(icon)
                    .tooltip(&choice.label)
                    .build(),
            );
        }
        group.set_active(
            choices
                .iter()
                .position(|choice| choice.value == control.value)
                .expect("selected icon choice exists")
                .try_into()
                .expect("choice index fits u32"),
        );
        let updating = Rc::new(Cell::new(false));
        let changing = updating.clone();
        let values = control.values.clone();
        group.connect_active_notify(move |group| {
            if !changing.get()
                && let Some(value) = values.get(group.active() as usize)
            {
                changed(value.clone());
            }
        });
        if layered {
            let display = group.downgrade();
            listen(
                context,
                target,
                &control,
                move |controller, target, control| {
                    if let Some(display) = display.upgrade()
                        && let Ok(value) = controller.step_expression_output(
                            target,
                            path(control),
                            control.timeline_id,
                        )
                        && let Some(index) = control
                            .values
                            .iter()
                            .position(|choice| *choice == value.value)
                    {
                        let index = index.try_into().expect("choice index fits u32");
                        if display.active() != index {
                            updating.set(true);
                            display.set_active(index);
                            updating.set(false);
                        }
                    }
                },
            );
        }
        attach(section, context, target, control, group.upcast());
        return;
    }
    let selector = labeled_string_selector(
        if layered { "" } else { &control.label },
        &control.value,
        choices.clone(),
        changed,
    );
    selector.set_sensitive(control.editable && control.sensitive);
    if layered {
        let display = selector.clone();
        let displayed = RefCell::new(control.value.clone());
        listen(
            context,
            target,
            &control,
            move |controller, target, control| {
                if let Ok(value) =
                    controller.step_expression_output(target, path(control), control.timeline_id)
                    && *displayed.borrow() != value.value
                {
                    display.set_choices(&value.value, choices.clone());
                    *displayed.borrow_mut() = value.value;
                }
            },
        );
        attach(section, context, target, control, selector.widget().clone());
    } else {
        section.add_wide_control(selector.widget());
    }
}

pub(super) fn color(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let values: Vec<u8> = control
        .components
        .iter()
        .map(|value| value.parse().expect("color component"))
        .collect();
    let [red, green, blue, alpha] = values.as_slice() else {
        panic!("color presentation needs four components")
    };
    let controller = context.inspector_core.clone();
    let edited = control.clone();
    let edit_target = target.clone();
    let picker = ColorPicker::builder(Color::from_rgba(*red, *green, *blue, *alpha))
        .title(
            tr!(if control.tooltip.is_empty() {
                &control.label
            } else {
                &control.tooltip
            })
            .as_ref(),
        )
        .with_alpha(control.with_alpha)
        .hexpand(true)
        .on_change(move |color| {
            report(
                controller
                    .set_basic_control_components(
                        &edit_target,
                        &edited,
                        &color.to_array().map(f64::from),
                    )
                    .and_then(|_| controller.commit_basic_control(&edit_target, &edited)),
            );
        })
        .build_with_handle();
    if control.kind == ControlKind::LayeredColor {
        let display = picker.handle.downgrade();
        listen(
            context,
            target,
            &control,
            move |controller, target, control| {
                if let Ok(value) = controller.color_expression_output(
                    target,
                    path(control),
                    control.timeline_id.expect("color timeline"),
                ) {
                    display.set_color(value.value);
                }
            },
        );
    }
    attach(section, context, target, control, picker.widget);
}

pub(super) fn text(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    if control.kind == ControlKind::Tags {
        let controller = context.inspector_core.clone();
        let editor = shrimply_components_gtk::ui::tag_editor(control.values, move |tags| {
            controller.set_project_tags(tags)
        });
        editor.set_sensitive(control.editable && control.sensitive);
        section.add_wide_control(&editor);
        return;
    }
    if control.kind == ControlKind::Text {
        let controller = context.inspector_core.clone();
        let edited = control.clone();
        let target = target.clone();
        let commit_controller = controller.clone();
        let commit_control = control.clone();
        let commit_target = target.clone();
        let editor = shrimply_components_gtk::ui::SingleLineTextInput::builder(&control.value)
            .on_change(move |value| {
                report(controller.set_basic_control_value(&target, &edited, &value));
            })
            .on_commit(move |_| {
                report(commit_controller.commit_basic_control(&commit_target, &commit_control));
            })
            .build();
        editor.set_sensitive(control.editable && control.sensitive);
        if !control.tooltip.is_empty() {
            editor.set_tooltip_text(Some(tr!(&control.tooltip).as_ref()));
        }
        section.add_control_row(&control.label, &editor);
        return;
    }
    let controller = context.inspector_core.clone();
    let edited = control.clone();
    let edit_target = target.clone();
    let commit_controller = controller.clone();
    let commit_control = control.clone();
    let commit_target = target.clone();
    let mut editor = MultilineTextInput::builder(&control.value);
    if control.kind == ControlKind::LayeredText {
        editor = editor.min_content_height(LAYERED_TEXT_MIN_CONTENT_HEIGHT);
    }
    let editor = editor
        .on_change(move |value| {
            report(controller.set_basic_control_value(&edit_target, &edited, &value))
        })
        .on_commit(move || {
            report(commit_controller.commit_basic_control(&commit_target, &commit_control));
        })
        .build();
    if control.kind == ControlKind::LayeredText {
        let display = editor.set_text_handler();
        listen(
            context,
            target,
            &control,
            move |controller, target, control| {
                if let Ok(value) = controller.text_expression_output(
                    target,
                    path(control),
                    control.timeline_id.expect("text timeline"),
                ) {
                    display(&value.value);
                }
            },
        );
    }
    attach(section, context, target, control, editor.widget().clone());
}

pub(crate) fn vector2_picker(
    control: &InspectorControl,
    on_change: impl Fn([f64; 2]) + 'static,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> Number2PickerParts {
    let [x, y] = vector_values(control)
        .try_into()
        .expect("two vector values");
    let mut picker = Number2Picker::builder(x, y)
        .minimum(control.number.minimum)
        .maximum(control.number.maximum)
        .drag_step(control.number.drag_step)
        .digits(
            control
                .number
                .digits
                .try_into()
                .expect("nonnegative digits"),
        )
        .width_chars(control.width_characters)
        .unit_name(control.number.unit);
    if let [x, y] = control.prefixes.as_slice() {
        picker = picker.first_prefix(x).second_prefix(y);
    }
    if control.lock {
        picker = picker.enable_lock();
    }
    picker
        .on_change(move |values, _| on_change(values))
        .on_first_commit(on_commit.clone())
        .on_second_commit(on_commit)
        .build_with_handles()
}

pub(super) fn vector(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let values = vector_values(&control);
    let current = Rc::new(RefCell::new(values.clone()));
    let digits = control
        .number
        .digits
        .try_into()
        .expect("nonnegative digits");
    let commit = {
        let controller = context.inspector_core.clone();
        let edited = control.clone();
        let target = target.clone();
        let refresh = context.refresh.clone();
        move |_| {
            report(controller.commit_basic_control(&target, &edited));
            refresh();
        }
    };
    type SetRatio = Box<dyn Fn(&[f64])>;
    let (widget, handles, set_ratio): (_, Vec<_>, SetRatio) = match values.as_slice() {
        [_, _] => {
            let controller = context.inspector_core.clone();
            let edited = control.clone();
            let edit_target = target.clone();
            let parts = vector2_picker(
                &control,
                move |values| {
                    report(controller.set_basic_control_components(&edit_target, &edited, &values));
                },
                commit,
            );
            (
                parts.widget.clone(),
                vec![parts.first.downgrade(), parts.second.downgrade()],
                Box::new(move |values| {
                    parts.set_model_ratio(values.try_into().expect("two vector values"))
                }),
            )
        }
        [x, y, z] => {
            let mut picker = Number3Picker::builder(*x, *y, *z)
                .minimum(control.number.minimum)
                .drag_step(control.number.drag_step)
                .digits(digits)
                .width_chars(control.width_characters)
                .unit_name(control.number.unit);
            if let [x, y, z] = control.prefixes.as_slice() {
                picker = picker.prefixes([x, y, z]);
            }
            if control.lock {
                picker = picker.enable_lock();
            }
            for axis in 0..values.len() {
                let controller = context.inspector_core.clone();
                let edited = control.clone();
                let edit_target = target.clone();
                let current = current.clone();
                picker = picker.on_change(axis, move |value| {
                    current.borrow_mut()[axis] = value;
                    let values = current.borrow().clone();
                    report(controller.set_basic_control_components(&edit_target, &edited, &values));
                });
                picker = picker.on_commit(axis, commit.clone());
            }
            let parts = picker.build_with_handles();
            (
                parts.widget.clone(),
                parts
                    .handles
                    .iter()
                    .map(|handle| handle.downgrade())
                    .collect(),
                Box::new(move |values| {
                    parts.set_model_ratio(values.try_into().expect("three vector values"))
                }),
            )
        }
        _ => panic!("vector presentation needs two or three components"),
    };
    let display = Rc::new(move |values: Vec<f64>| {
        for (handle, value) in handles.iter().zip(&values) {
            if let Some(handle) = handle.upgrade() {
                handle.set_f64(*value);
            }
        }
        *current.borrow_mut() = values;
    });
    if matches!(
        control.kind,
        ControlKind::LayeredVector2 | ControlKind::LayeredVector3
    ) {
        let display = display.clone();
        listen(
            context,
            target,
            &control,
            move |controller, target, control| {
                if let Some(values) = evaluated_vector(controller, target, control) {
                    display(values);
                }
            },
        );
    }
    let model_controller = context.inspector_core.clone();
    let model_target = target.clone();
    let previous = RefCell::new(values);
    let sync_snapshot = move |control: &InspectorControl| {
        let values = control
            .layered
            .expression
            .then(|| evaluated_vector(&model_controller, &model_target, control))
            .flatten()
            .unwrap_or_else(|| vector_values(control));
        if *previous.borrow() != values {
            set_ratio(&values);
            previous.borrow_mut().clone_from(&values);
        }
        display(values);
    };
    sync_snapshot(&control);
    section.update.replace(Some(Box::new(sync_snapshot)));
    attach(section, context, target, control, widget);
}

fn evaluated_vector(
    controller: &InspectorController,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> Option<Vec<f64>> {
    let values = match control.kind {
        ControlKind::LayeredVector2 => controller
            .vector2_expression_output(target, path(control), control.timeline_id)
            .ok()?
            .value
            .to_array()
            .to_vec(),
        ControlKind::LayeredVector3 => controller
            .vector3_expression_output(
                target,
                path(control),
                control.timeline_id.expect("vector timeline"),
            )
            .ok()?
            .value
            .to_array()
            .to_vec(),
        _ => return None,
    };
    Some(
        values
            .into_iter()
            .map(|value| f64::from(value) / control.store_multiplier)
            .collect(),
    )
}

fn vector_values(control: &InspectorControl) -> Vec<f64> {
    control
        .components
        .iter()
        .map(|value| value.parse().expect("vector component"))
        .collect()
}

fn attach(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
    editor: gtk::Widget,
) {
    editor.set_sensitive(control.editable && control.sensitive);
    let editor = if control.action.is_some() && !control.action_icon.is_empty() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        editor.set_hexpand(true);
        row.append(&editor);
        row.append(&action_button(
            context,
            target,
            control.clone(),
            &control.action_icon,
            &control.action_tooltip,
        ));
        row.upcast()
    } else {
        editor
    };
    let tooltip = if control.tooltip.is_empty() {
        &control.subtitle
    } else {
        &control.tooltip
    };
    if !tooltip.is_empty() {
        editor.set_tooltip_text(Some(tr!(tooltip).as_ref()));
    }
    if matches!(
        control.kind,
        ControlKind::LayeredBoolean
            | ControlKind::LayeredSelector
            | ControlKind::LayeredColor
            | ControlKind::LayeredText
            | ControlKind::LayeredVector2
            | ControlKind::LayeredVector3
            | ControlKind::LayeredDrawing
    ) {
        section.add_wide_control(&super::layered::wrap(context, target, control, editor).0);
    } else {
        section.add_control_row(&control.label, &editor);
    }
}

fn listen(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: &InspectorControl,
    update: impl Fn(&InspectorController, &InspectorTarget, &InspectorControl) + 'static,
) {
    let alive = Rc::downgrade(&context.listener_scope);
    let controller = context.inspector_core.clone();
    let target = target.clone();
    let control = control.clone();
    player_state::connect_while_alive_named(
        &context.player_state,
        "native value display",
        move || alive.upgrade().is_some(),
        move |_| update(&controller, &target, &control),
    );
}

fn path(control: &InspectorControl) -> &str {
    control.timeline_path.as_deref().unwrap_or(&control.path)
}

fn report<T>(result: Result<T, String>) -> bool {
    match result {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error,"Could not edit inspector value");
            false
        }
    }
}

pub(super) fn fonts(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let families = context
        .inspector_core
        .control_font_families(target, &control)
        .expect("font control has families");
    let controller = context.inspector_core.clone();
    let target = target.clone();
    let label = control.label.clone();
    let editable = control.editable && control.sensitive;
    let picker = crate::font_selector::font_selector_list(&families, move |families| {
        report(controller.set_basic_control_value(
            &target,
            &control,
            &serde_json::to_string(&families).expect("font families serialize"),
        ));
    });
    picker.set_sensitive(editable);
    section.add_control_row(&label, &picker);
}

pub(super) fn drawing(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let summary = gtk::Label::builder()
        .label(&control.value)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    attach(section, context, target, control, summary.upcast());
}

fn action_button(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
    icon: &str,
    tooltip: &str,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tr!(tooltip).as_ref())
        .css_classes(["flat"])
        .sensitive(control.sensitive && control.action_sensitive)
        .build();
    let controller = context.inspector_core.clone();
    let target = target.clone();
    let preferences = context.preferences.clone();
    let refresh = context.refresh.clone();
    button.connect_clicked(move |button| {
        let server_url =
            shrimply_editor_state::preferences::snapshot(&preferences).compute_server_url;
        if let Err(error) = controller.activate_control(&target, &control, &server_url) {
            shrimply_components_gtk::toast::show_confirmation_text_for_widget(button, &error);
        }
        refresh();
    });
    button
}
