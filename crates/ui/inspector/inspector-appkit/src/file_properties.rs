use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSColor, NSPopover, NSPopoverBehavior, NSTextField, NSView, NSViewController};
use objc2_foundation::{
    MainThreadMarker, NSEdgeInsets, NSPoint, NSRange, NSRect, NSRectEdge, NSSize, NSString,
    ns_string,
};
use shrimply_components_appkit::{
    ActionButton, ReadOnlyField, SingleLineTextInput, column_append_intrinsic, column_stack, inset,
    row_stack,
};
use shrimply_i18n::text;
use std::rc::Rc;

use super::control::Context;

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

    let rename = Rc::new({
        let popover = Weak::new(&*popover);
        let error = Weak::new(&*error);
        let context = context.clone();
        move |value: String| {
            let Some(popover) = popover.load() else {
                return;
            };
            match context
                .controller
                .rename_media_file(&properties.rename_token, &value)
            {
                Ok(()) => {
                    popover.close();
                    context.refresh(Ok(()));
                }
                Err(message) => {
                    if let Some(error) = error.load() {
                        error.setStringValue(&NSString::from_str(&message));
                        error.setHidden(false);
                        if let Some(controller) = popover.contentViewController() {
                            popover.setContentSize(controller.view().fittingSize());
                        }
                    }
                }
            }
        }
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
