use std::{cell::RefCell, rc::Rc};

use gtk::{gio, prelude::*};
use shrimply_components_core::layered::LayeredPropertyController;
use shrimply_components_gtk::{
    tr,
    ui::{FrameGraph, InspectorLayeredProperty, NumberPicker},
};
use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorTarget, keyframe_graph::FrameGraphAction,
};
use shrimply_inspector_ffi::control::{self as shared, TimelineToggle};

use crate::{
    InspectorContext, player_state,
    section::{InspectorSection, UpdateControl},
};

pub(super) fn fraction(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let fraction_value = |control: &InspectorControl| {
        let [numerator, denominator] = control.components.as_slice() else {
            panic!("fraction control needs exact components");
        };
        format!("{numerator}/{denominator}")
            .parse()
            .expect("valid exact fraction presentation")
    };
    let controller = context.inspector_core.clone();
    let target = target.clone();
    let commit_controller = controller.clone();
    let commit_target = target.clone();
    let commit_control = control.clone();
    let refresh = context.refresh.clone();
    let mut picker = NumberPicker::fraction_builder(fraction_value(&control))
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
        .width_chars(control.width_characters);
    if !control.number.unit.is_empty() {
        picker = picker.unit_name(control.number.unit);
    }
    let label = control.label.clone();
    let editable = control.editable && control.sensitive;
    let tooltip = control.tooltip.clone();
    let picker = picker
        .on_change_fraction(move |value| {
            report(controller.set_basic_control_fraction(&target, &control, value));
        })
        .on_commit(move |_| {
            report(commit_controller.commit_basic_control(&commit_target, &commit_control));
            refresh();
        })
        .build_with_handle();
    picker.widget.set_sensitive(editable);
    if !tooltip.is_empty() {
        picker.widget.set_tooltip_text(Some(tr!(&tooltip).as_ref()));
    }
    section.add_control_row(&label, &picker.widget);
    section.update.replace(Some(Box::new(move |control| {
        picker.handle.set_fraction(fraction_value(control));
    })));
}

pub(super) fn number(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let current = number_value(&control);
    let controller = context.inspector_core.clone();
    let edit_target = target.clone();
    let commit_controller = controller.clone();
    let commit_target = target.clone();
    let commit_control = control.clone();
    let refresh = context.refresh.clone();
    let update_control = control.clone();
    let mut builder = NumberPicker::builder(current)
        .minimum(control.number.minimum)
        .maximum(control.number.maximum)
        .drag_step(control.number.drag_step)
        .width_chars(control.width_characters)
        .digits(
            control
                .number
                .digits
                .try_into()
                .expect("nonnegative digits"),
        );
    if !control.number.unit.is_empty() {
        builder = builder.unit_name(control.number.unit);
    }
    if control.prefix_icon_rotates {
        builder = builder.rotating_prefix_icon_name_with_offset(
            control.prefix_icon.clone(),
            control.prefix_icon_rotation_offset_degrees,
        );
    }
    let picker = builder
        .on_change(move |value| {
            report(controller.set_basic_control_value(
                &edit_target,
                &update_control,
                &value.to_string(),
            ));
        })
        .on_commit(move |_| {
            report(commit_controller.commit_basic_control(&commit_target, &commit_control));
            refresh();
        })
        .build_with_handle();

    if control.path == "/gain/decibels" {
        picker.widget.add_css_class(crate::CLIP_GAIN_EDITOR_CLASS);
    }
    picker.widget.set_sensitive(control.value_editable());
    if let Some(tooltip) = shared::tooltip(&control) {
        picker.widget.set_tooltip_text(Some(tr!(tooltip).as_ref()));
    }
    if control.kind == ControlKind::Number {
        section.add_control_row(&control.label, &picker.widget);
        section.update.replace(Some(Box::new(move |control| {
            picker.handle.set_f64(number_value(control));
        })));
        return;
    }
    let display_controller = context.inspector_core.clone();
    let display_target = target.clone();
    let model = Rc::new(RefCell::new(control.clone()));
    let display_control = model.clone();
    let display = picker.handle.downgrade();
    let sync = Rc::new(move |control: &InspectorControl, snapshot: bool| {
        let Some(display) = display.upgrade() else {
            return;
        };
        let evaluated =
            if control.automatic != Some(true) && (!snapshot || control.layered.expression) {
                display_controller
                    .control_scalar_expression_output(&display_target, control)
                    .ok()
            } else {
                None
            };
        if let Some(value) = evaluated {
            display.set_f64(control.display_number(value.value));
        } else if snapshot {
            display.set_f64(number_value(control));
        }
    });
    let sync_playhead = sync.clone();
    let alive = Rc::downgrade(&context.listener_scope);
    player_state::connect_while_alive_named(
        &context.player_state,
        "native scalar display",
        move || alive.upgrade().is_some(),
        move |_| sync_playhead(&display_control.borrow(), false),
    );
    sync(&control, true);
    let (widget, automatic) = wrap(context, target, control, picker.widget);
    section.add_wide_control(&widget);
    section.update.replace(Some(Box::new(move |control| {
        model.borrow_mut().clone_from(control);
        sync(control, true);
        if let Some(automatic) = &automatic {
            automatic(control);
        }
    })));
}

fn number_value(control: &InspectorControl) -> f64 {
    control.value.parse().expect("numeric presentation")
}

pub(super) fn wrap(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
    editor: gtk::Widget,
) -> (gtk::Widget, Option<UpdateControl>) {
    let state = LayeredPropertyController::default();
    state.set_keyframes(control.layered.keyframes);
    state.set_expression(control.layered.expression);
    let automatic = TimelineToggle::Automatic;
    let (editor, update): (_, Option<UpdateControl>) =
        if let Some(model) = automatic.presentation(&control) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let auto = gtk::ToggleButton::new();
            auto.set_icon_name(model.icon);
            let label = tr!(model.name);
            auto.set_tooltip_text(Some(label.as_ref()));
            auto.update_property(&[gtk::accessible::Property::Label(label.as_ref())]);
            auto.set_active(model.selected);
            auto.set_sensitive(model.enabled);
            let controller = context.inspector_core.clone();
            let target = target.clone();
            let control = control.clone();
            let refresh = context.refresh.clone();
            let handler = auto.connect_toggled(move |button| {
                if !report(automatic.apply(&controller, &target, &control, button.is_active())) {
                    refresh();
                }
            });
            row.append(&auto);
            editor.set_hexpand(true);
            row.append(&editor);
            let update = Box::new(move |control: &InspectorControl| {
                let model = automatic.presentation(control).expect("automatic control");
                if auto.is_active() != model.selected {
                    auto.block_signal(&handler);
                    auto.set_active(model.selected);
                    auto.unblock_signal(&handler);
                }
                if auto.icon_name().as_deref() != Some(model.icon) {
                    auto.set_icon_name(model.icon);
                }
            });
            (row.upcast(), Some(update as UpdateControl))
        } else {
            (editor, None)
        };
    let mut property =
        InspectorLayeredProperty::builder(tr!(&control.label).as_ref(), &editor, state);
    if shared::stacked_editor(&control) {
        property = property.wide();
    }
    if control.layered.keyframes {
        property = property.keyframe_section(&graph(context, target, &control));
    }
    if control.layered.expression {
        property =
            property.expression_section(&super::expression::section(context, target, &control));
    }
    let keyframe_controller = context.inspector_core.clone();
    let keyframe_target = target.clone();
    let keyframe_control = control.clone();
    let expression_controller = context.inspector_core.clone();
    let expression_target = target.clone();
    let widget = property
        .on_keyframes_changed(move |enabled| {
            report(TimelineToggle::Keyframes.apply(
                &keyframe_controller,
                &keyframe_target,
                &keyframe_control,
                enabled,
            ));
        })
        .on_expression_changed(move |enabled| {
            report(TimelineToggle::Expression.apply(
                &expression_controller,
                &expression_target,
                &control,
                enabled,
            ));
        })
        .build()
        .widget()
        .clone();
    (widget, update)
}

fn graph(
    context: &InspectorContext,
    target: &InspectorTarget,
    control: &InspectorControl,
) -> gtk::Widget {
    let initial = shrimply_inspector_core::document::graph::frame_graph(control)
        .expect("keyframed control has graph metadata");
    let scope = format!(
        "inspector:{target:?}:{}:{:?}:{:?}",
        control.path, control.target_id, control.timeline_id
    );
    let initial_graph = initial.graph().clone();
    let state = context.keyframe_graph_state(scope, initial);
    let source = control
        .scalar_graph
        .as_ref()
        .expect("keyframed control has a graph");
    state.replace_active_graph(initial_graph);
    state.set_view(
        source.range,
        source.frame_step,
        source.playhead,
        crate::keyframe_model::graph_snapping(&context.preferences),
        true,
        control.kind == shrimply_inspector_core::ControlKind::LayeredText,
    );
    let controller = context.inspector_core.clone();
    let action_target = target.clone();
    let action_control = control.clone();
    let area = Rc::new(RefCell::new(None::<gtk::glib::WeakRef<gtk::GLArea>>));
    let action_area = area.clone();
    let action_state = state.clone();
    let edit = RefCell::new(shrimply_inspector_core::InspectorGraphEdit::default());
    let graph = FrameGraph::with_shared_components(state.clone(), move |action| {
        let action = action.action;
        let Some(area) = action_area
            .borrow()
            .as_ref()
            .and_then(gtk::glib::WeakRef::upgrade)
        else {
            return;
        };
        let result = edit
            .borrow_mut()
            .apply(&controller, &action_target, action, |action| {
                if let FrameGraphAction::TextInterpolationRequested {
                    owner_id,
                    x,
                    y,
                    touch,
                } = action
                {
                    let Ok(menu) = controller.control_text_interpolation_menu(
                        &action_target,
                        &action_control,
                        owner_id,
                    ) else {
                        return Ok(());
                    };
                    let controller = controller.clone();
                    let target = action_target.clone();
                    let control = action_control.clone();
                    shrimply_components_gtk::ui::searchable_menu_at(
                        &area,
                        (x, y),
                        touch,
                        tr!("Search interpolations").as_ref(),
                        move |query| {
                            menu.values
                                .iter()
                                .zip(&menu.labels)
                                .filter(|(_, label)| {
                                    shrimply_components_gtk::ui::matches_query(label, query)
                                })
                                .map(|(value, label)| {
                                    let selected = value == &menu.value;
                                    let index = value
                                        .parse()
                                        .expect("text interpolation option is numeric");
                                    let controller = controller.clone();
                                    let target = target.clone();
                                    let control = control.clone();
                                    shrimply_components_gtk::ui::SearchMenuItem::new(
                                        tr!(label).as_ref(),
                                        move || {
                                            report(controller.set_control_text_interpolation(
                                                &target, &control, owner_id, index,
                                            ));
                                        },
                                    )
                                    .selected(selected)
                                })
                                .collect()
                        },
                    );
                } else if matches!(action, FrameGraphAction::PasteRequested(_)) {
                    let controller = controller.clone();
                    let target = action_target.clone();
                    let control = action_control.clone();
                    let FrameGraphAction::PasteRequested(time) = action else {
                        unreachable!();
                    };
                    let toast_area = area.clone();
                    area.display().clipboard().read_text_async(
                        None::<&gio::Cancellable>,
                        move |result| {
                            if result.ok().flatten().as_deref()
                                == Some(crate::keyframe_model::KEYFRAME_CLIPBOARD_MARKER)
                                && let Ok(count) =
                                    controller.paste_control_keyframes(&target, &control, time)
                            {
                                confirmation(&toast_area, count, true);
                            }
                        },
                    );
                } else if let FrameGraphAction::CopyRequested(times) = action {
                    if let Ok(count) =
                        controller.copy_control_keyframes(&action_target, &action_control, &times)
                    {
                        if count > 0 {
                            area.display()
                                .clipboard()
                                .set_text(crate::keyframe_model::KEYFRAME_CLIPBOARD_MARKER);
                        }
                        confirmation(&area, count, false);
                    }
                } else {
                    controller.apply_control_graph_input(
                        &action_target,
                        &action_control,
                        action,
                        |moves, times| action_state.settle_key_moves(moves, times),
                    )?;
                }
                Ok(())
            });
        report(result);
    });
    area.replace(Some(graph.graph_area().downgrade()));
    let controller = context.inspector_core.clone();
    let target = target.clone();
    let control = control.clone();
    let refreshed = graph.clone();
    let preferences = context.preferences.clone();
    let alive = Rc::downgrade(&context.listener_scope);
    player_state::connect_while_alive_named(
        &context.player_state,
        "native inspector graph",
        move || alive.upgrade().is_some(),
        move |event| {
            if matches!(event, player_state::PlayerEvent::State(_)) {
                if let Ok(time) = controller.current_keyframe_time(&target) {
                    refreshed.set_playhead(time);
                }
            } else if let Ok(Some(source)) = controller.control_graph(&target, &control) {
                let model =
                    shrimply_inspector_core::document::graph::graph_model(&control, &source)
                        .expect("current keyframe graph");
                state.replace_active_graph(model);
                state.set_view(
                    source.range,
                    source.frame_step,
                    source.playhead,
                    crate::keyframe_model::graph_snapping(&preferences),
                    true,
                    control.kind == shrimply_inspector_core::ControlKind::LayeredText,
                );
                refreshed.refresh();
            }
        },
    );
    graph.widget().clone().upcast()
}

fn report<T>(result: Result<T, String>) -> bool {
    match result {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "Could not edit inspector control");
            false
        }
    }
}

fn confirmation(area: &gtk::GLArea, count: usize, pasted: bool) {
    if let Some(message) = shrimply_inspector_core::document::graph::confirmation(count, pasted) {
        shrimply_components_gtk::toast::show_confirmation_text_for_widget(area, &message);
    }
}
