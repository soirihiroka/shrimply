use objc2::{
    ClassType,
    rc::{Retained, Weak},
};
use objc2_app_kit::{NSColor, NSPopover, NSPopoverBehavior, NSTextField, NSView, NSViewController};
use objc2_foundation::{
    MainThreadMarker, NSEdgeInsets, NSPoint, NSRange, NSRect, NSRectEdge, NSSize, NSString,
    ns_string,
};
use shrimply_components_appkit::{
    ActionButton, ReadOnlyField, ScopedUrl, SingleLineTextInput, attach_menu,
    column_append_intrinsic, column_stack, inset, row_stack,
};
use shrimply_i18n::text;
use shrimply_inspector_core::file_selection::FileSelection;
use std::rc::Rc;

use super::control::Context;

type Completion = Rc<dyn Fn(Result<(), String>)>;

pub(super) fn show(
    anchor: &NSView,
    position: NSPoint,
    path: &str,
    context: &Context,
    mtm: MainThreadMarker,
) -> Result<Retained<NSPopover>, String> {
    let properties = context.controller.media_file_properties(path)?;
    let popover = NSPopover::new(mtm);
    popover.setBehavior(NSPopoverBehavior::Transient);
    let column = column_stack(super::CONTROL_SPACING, mtm);
    column.setDetachesHiddenViews(true);
    let controls = row_stack(super::CONTROL_SPACING, mtm);
    let error = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    error.setTextColor(Some(&NSColor::systemRedColor()));
    error.setHidden(true);

    let complete: Completion = Rc::new({
        let popover = Weak::new(&*popover);
        let error = Weak::new(&*error);
        let context = context.clone();
        move |result| {
            let Some(popover) = popover.load() else {
                return;
            };
            match result {
                Ok(()) => {
                    popover.close();
                    context.refresh(Ok(()));
                }
                Err(message) => {
                    if popover.isShown()
                        && let Some(error) = error.load()
                    {
                        error.setStringValue(&NSString::from_str(&message));
                        error.setHidden(false);
                        if let Some(controller) = popover.contentViewController() {
                            popover.setContentSize(controller.view().fittingSize());
                        }
                    } else {
                        context.finish(Err(message));
                    }
                }
            }
        }
    });
    let token = Rc::new(properties.rename_token);
    let rename = Rc::new({
        let controller = context.controller.clone();
        let complete = complete.clone();
        let token = token.clone();
        move |value: String| complete(controller.rename_media_file(&token, &value))
    });

    let input = SingleLineTextInput::submit_value(
        &properties.path,
        &text("File path"),
        {
            let rename = rename.clone();
            move |value| rename(value)
        },
        mtm,
    );
    controls.addArrangedSubview(input.view());
    let save = ActionButton::new(
        &text("Rename"),
        {
            let field = Weak::new(input.field());
            move || {
                if let Some(field) = field.load() {
                    rename(field.stringValue().to_string());
                }
            }
        },
        mtm,
    );
    controls.addArrangedSubview(save.view());
    column_append_intrinsic(&column, &controls);
    let replacement = replacement(
        properties.replacement_files,
        &popover,
        anchor,
        context.controller.clone(),
        token,
        complete,
        mtm,
    );
    column_append_intrinsic(&column, &replacement);
    column_append_intrinsic(&column, &error);
    let fields: Vec<_> = properties
        .fields
        .into_iter()
        .map(|(label, value)| (text(label), value))
        .collect();
    let label_width = fields
        .iter()
        .map(|(label, _)| {
            NSTextField::labelWithString(&NSString::from_str(label), mtm)
                .intrinsicContentSize()
                .width
        })
        .fold(0.0, f64::max);
    for (label, value) in fields {
        column_append_intrinsic(
            &column,
            &ReadOnlyField::row(&label, &value, label_width, mtm),
        );
    }

    let panel = inset(
        &column,
        NSEdgeInsets {
            top: super::CONTENT_INSET,
            left: super::CONTENT_INSET,
            bottom: super::CONTENT_INSET,
            right: super::CONTENT_INSET,
        },
        mtm,
    );
    const PANEL_WIDTH: f64 = 360.0;
    panel
        .widthAnchor()
        .constraintEqualToConstant(PANEL_WIDTH)
        .setActive(true);
    let controller = NSViewController::new(mtm);
    controller.setView(&panel);
    popover.setContentViewController(Some(&controller));
    popover.setContentSize(panel.fittingSize());
    popover.showRelativeToRect_ofView_preferredEdge(
        NSRect::new(position, NSSize::new(1.0, 1.0)),
        anchor,
        NSRectEdge::MinY,
    );
    let field = input.field();
    if let Some(window) = field.window() {
        window.makeFirstResponder(Some(field));
        if let Some(editor) = field.currentEditor() {
            let start = properties.path[..properties.selection.start]
                .encode_utf16()
                .count();
            let length = properties.path[properties.selection].encode_utf16().count();
            editor.setSelectedRange(NSRange::new(start, length));
        }
    }
    Ok(popover)
}

fn replacement(
    choices: Option<Vec<String>>,
    popover: &NSPopover,
    anchor: &NSView,
    controller: shrimply_inspector_core::InspectorController,
    token: Rc<String>,
    complete: Completion,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    const LABEL: &str = "Replace source";
    let label = text(LABEL);
    let Some(choices) = choices else {
        let anchor = Weak::new(anchor);
        let popover = Weak::new(popover);
        let button = ActionButton::new(
            &label,
            move || {
                let (Some(panel), Some(view)) = (popover.load(), anchor.load()) else {
                    return;
                };
                let rectangle = panel.positioningRect();
                panel.setBehavior(NSPopoverBehavior::ApplicationDefined);
                let controller = controller.clone();
                let token = token.clone();
                let complete = complete.clone();
                let anchor = anchor.clone();
                super::files::choose_url(
                    FileSelection {
                        title: LABEL,
                        extensions: &[],
                    },
                    view.window().as_deref(),
                    move |result| {
                        panel.setBehavior(NSPopoverBehavior::Transient);
                        let outcome = match result {
                            Ok(Some(url)) => Some(ScopedUrl::new(url).and_then(|file| {
                                controller.replace_media_file_from(&token, move || Ok(file))
                            })),
                            Ok(None) => None,
                            Err(error) => Some(Err(error)),
                        };
                        if !matches!(&outcome, Some(Ok(())))
                            && !panel.isShown()
                            && let Some(view) = anchor.load().filter(|view| view.window().is_some())
                        {
                            panel.showRelativeToRect_ofView_preferredEdge(
                                rectangle,
                                &view,
                                NSRectEdge::MinY,
                            );
                        }
                        if let Some(outcome) = outcome {
                            complete(outcome);
                        }
                    },
                    mtm,
                );
            },
            mtm,
        );
        return Retained::from(button.view().as_super().as_super());
    };
    if choices.is_empty() {
        let value = &text("No compatible project files");
        let width = NSTextField::labelWithString(&NSString::from_str(&label), mtm)
            .intrinsicContentSize()
            .width;
        return ReadOnlyField::row(&label, value, width, mtm);
    }
    let menu = shrimply_components_appkit::menu::popup(NSRect::ZERO, true, mtm);
    menu.addItemWithTitle(&NSString::from_str(&label));
    for choice in choices {
        menu.addItemWithTitle(&NSString::from_str(&choice));
        let item = menu.lastItem().expect("added media choice");
        let controller = controller.clone();
        let token = token.clone();
        let complete = complete.clone();
        attach_menu(
            &item,
            move || {
                complete(controller.replace_media_file_with_blob(&token, &choice));
            },
            mtm,
        );
    }
    menu.into_super().into_super().into_super()
}
