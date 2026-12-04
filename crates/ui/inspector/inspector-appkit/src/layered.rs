use super::control::Context;
use objc2::ClassType;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::NSView;
use objc2_foundation::MainThreadMarker;
use shrimply_components_appkit::{
    ActionButton, CodeEditorView, FrameGraph, column_append_intrinsic, column_stack,
    control_row_with_suffix, row_stack,
};
use shrimply_inspector_core::{ControlKind, InspectorControl, keyframe_graph::FrameGraphAction};
use std::{cell::RefCell, rc::Rc};

pub(super) fn view(
    control: &InspectorControl,
    editor: &NSView,
    context: &Context,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let root = column_stack(6.0, mtm);
    let suffix = row_stack(4.0, mtm);
    let edited = control.clone();
    let editing = context.clone();
    let keyframes = ActionButton::symbol_toggle(
        "stopwatch",
        "Toggle keyframes",
        control.layered.keyframes,
        move |requested| {
            editing.end_editing();
            let result =
                editing
                    .controller
                    .set_control_keyframes(&editing.target, &edited, requested);
            let accepted = if result.is_ok() {
                requested
            } else {
                !requested
            };
            editing.refresh(result);
            accepted
        },
        mtm,
    );
    keyframes
        .view()
        .setEnabled(control.editable && control.sensitive);
    suffix.addArrangedSubview(keyframes.view());
    let edited = control.clone();
    let editing = context.clone();
    let expression = ActionButton::symbol_toggle(
        "chevron.left.forwardslash.chevron.right",
        "Toggle expression",
        control.layered.expression,
        move |requested| {
            editing.end_editing();
            let result =
                editing
                    .controller
                    .set_control_expression(&editing.target, &edited, requested);
            let accepted = if result.is_ok() {
                requested
            } else {
                !requested
            };
            editing.refresh(result);
            accepted
        },
        mtm,
    );
    expression
        .view()
        .setEnabled(control.editable && control.sensitive);
    suffix.addArrangedSubview(expression.view());
    let prefix = control.automatic.map(|automatic| {
        let edited = control.clone();
        let editing = context.clone();
        let auto = ActionButton::symbol_toggle(
            if automatic {
                "padlock2-open-symbolic"
            } else {
                "padlock2-symbolic"
            },
            &shrimply_i18n::text("Auto"),
            automatic,
            move |requested| {
                editing.end_editing();
                let result =
                    editing
                        .controller
                        .set_control_auto(&editing.target, &edited, requested);
                let accepted = if result.is_ok() {
                    requested
                } else {
                    !requested
                };
                editing.refresh(result);
                accepted
            },
            mtm,
        );
        auto.view()
            .setEnabled(control.editable && control.sensitive);
        let row = row_stack(4.0, mtm);
        row.addArrangedSubview(auto.view());
        row.addArrangedSubview(editor);
        row
    });
    let editor = prefix.as_deref().map_or(editor, |row| row.as_super());
    if control.kind == ControlKind::LayeredText {
        column_append_intrinsic(
            &root,
            &control_row_with_suffix(&control.label, &NSView::new(mtm), Some(&suffix), mtm),
        );
        column_append_intrinsic(&root, editor);
    } else {
        column_append_intrinsic(
            &root,
            &control_row_with_suffix(&control.label, editor, Some(&suffix), mtm),
        );
    }
    if control.layered.keyframes {
        match shrimply_inspector_core::document::graph::frame_graph(control) {
            Ok(state) => {
                let editing = context.clone();
                let edited = control.clone();
                let canvas = Rc::new(RefCell::new(None::<Weak<NSView>>));
                let action_canvas = canvas.clone();
                let state = shrimply_components_appkit::SharedFrameGraphState::single(state);
                let action_state = state.clone();
                let edit = RefCell::new(shrimply_inspector_core::InspectorGraphEdit::default());
                let graph = FrameGraph::with_shared_components(
                    state,
                    move |action| {
                        let action = action.action;
                        if let FrameGraphAction::TextInterpolationRequested {
                            owner_id,
                            x,
                            y,
                            touch,
                        } = action
                        {
                            let Some(canvas) = action_canvas.borrow().as_ref().and_then(Weak::load)
                            else {
                                return;
                            };
                            let menu = match editing.controller.control_text_interpolation_menu(
                                &editing.target,
                                &edited,
                                owner_id,
                            ) {
                                Ok(menu) => menu,
                                Err(error) => {
                                    editing.finish(Err(error));
                                    return;
                                }
                            };
                            let choices =
                                menu.values
                                    .into_iter()
                                    .zip(menu.labels)
                                    .map(|(value, label)| {
                                        shrimply_components_appkit::StringChoice { value, label }
                                    })
                                    .collect();
                            let selected_context = editing.clone();
                            let selected_control = edited.clone();
                            shrimply_components_appkit::show_searchable_menu_at(
                                &canvas,
                                (objc2_foundation::NSPoint::new(x, y), touch),
                                "Search text interpolations",
                                choices,
                                menu.value,
                                move |value| {
                                    selected_context.end_editing();
                                    let selected = value
                                        .parse()
                                        .expect("text interpolation choice is an index");
                                    selected_context.refresh(
                                        selected_context.controller.set_control_text_interpolation(
                                            &selected_context.target,
                                            &selected_control,
                                            owner_id,
                                            selected,
                                        ),
                                    );
                                },
                                mtm,
                            );
                            return;
                        }
                        let moved = matches!(action, FrameGraphAction::KeysMoved(_));
                        let live = matches!(
                            action,
                            FrameGraphAction::EditStarted
                                | FrameGraphAction::KeysMoved(_)
                                | FrameGraphAction::PlayheadChanged(_)
                        );
                        if !live {
                            editing.end_editing();
                        }
                        let mut result = edit.borrow_mut().apply(
                            &editing.controller,
                            &editing.target,
                            action,
                            |action| {
                                editing.controller.apply_control_graph_input(
                                    &editing.target,
                                    &edited,
                                    action,
                                    |moves, times| action_state.settle_key_moves(moves, times),
                                )
                            },
                        );
                        if moved {
                            let reload = editing
                                .controller
                                .control_graph(&editing.target, &edited)
                                .and_then(|source| {
                                    let source =
                                        source.ok_or("inspector keyframe graph is unavailable")?;
                                    let model =
                                        shrimply_inspector_core::document::graph::graph_model(
                                            &edited, &source,
                                        )?;
                                    action_state.replace_active_graph(model);
                                    Ok(())
                                });
                            result = result.and(reload);
                        }
                        if live && result.is_ok() {
                            editing.finish(result);
                        } else {
                            editing.refresh(result);
                        }
                    },
                    mtm,
                );
                canvas.replace(Some(Weak::new(graph.canvas_view())));
                column_append_intrinsic(&root, graph.view());
            }
            Err(error) => {
                let error = shrimply_components_appkit::ReadOnlyField::new(&error, false, mtm);
                column_append_intrinsic(&root, error.view());
            }
        }
    }
    if control.layered.expression {
        let editing = context.clone();
        let edited = control.clone();
        let committing = context.clone();
        let committed = control.clone();
        let input = CodeEditorView::new(
            &control.layered.expression_source,
            shrimply_inspector_core::expression_editor::completion_words(control.kind),
            120.0,
            move |source| {
                let result = editing.controller.set_control_expression_source(
                    &editing.target,
                    &edited,
                    &source,
                );
                editing.finish(result);
            },
            move || committing.commit(&committed),
            mtm,
        );
        input.set_copilot(
            shrimply_inspector_core::expression_editor::property_expression(control.kind),
        );
        column_append_intrinsic(&root, &input);
    }
    root.into_super()
}
