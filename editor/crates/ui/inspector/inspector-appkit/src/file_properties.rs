use block2::RcBlock;
use objc2::{
    MainThreadOnly,
    rc::{Retained, Weak},
};
use objc2_app_kit::{
    NSColor, NSMenu, NSModalResponseOK, NSPopover, NSPopoverBehavior, NSSavePanel, NSTextField,
    NSView, NSViewController, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSEdgeInsets, NSPoint, NSRange, NSRect, NSRectEdge, NSSize,
    NSString, NSURL, ns_string,
};
use shrimply_components_appkit::{
    ActionButton, ScopedUrl, SingleLineTextInput, attach_menu, column_append_intrinsic,
    column_stack, inset, row_stack,
};
use shrimply_i18n::text;
use shrimply_inspector_core::{
    MediaFileProperties, MediaFileSync, MediaSyncAction, file_selection::FileSelection,
};
use shrimply_inspector_ffi::MediaFileAction;
use std::rc::Rc;

use super::control::Context;

pub(super) fn show_menu(
    anchor: &NSView,
    position: NSPoint,
    path: String,
    context: &Context,
    keep: impl Fn(Retained<NSPopover>) + 'static,
    mtm: MainThreadMarker,
) {
    let context = context.clone();
    let properties = match context.controller.media_file_properties(&path) {
        Ok(properties) => properties,
        Err(error) => {
            context.finish(Err(error));
            return;
        }
    };
    let actions = MediaFileAction::for_file(&properties)
        .into_iter()
        .map(|action| (text(action.label()).into_owned(), action));
    menu(anchor, position, actions, mtm, move |anchor, action| {
        let properties = match context.controller.media_file_properties(&path) {
            Ok(properties) => properties,
            Err(error) => {
                context.finish(Err(error));
                return;
            }
        };
        match action {
            MediaFileAction::Rename => keep(rename(anchor, position, &context, properties, mtm)),
            MediaFileAction::Properties => keep(details(anchor, position, properties, mtm)),
            MediaFileAction::ReplaceSource => {
                replace_source(anchor, position, &context, properties, mtm)
            }
            MediaFileAction::Sync(action) => {
                if let Some(sync) = properties.sync {
                    sync_source(anchor, &context, sync, *action, mtm);
                }
            }
        }
    });
}

fn sync_source(
    anchor: &NSView,
    context: &Context,
    sync: MediaFileSync,
    action: MediaSyncAction,
    mtm: MainThreadMarker,
) {
    use MediaSyncAction::*;
    match action {
        Show => {
            if let Some(binding) = sync.binding {
                match NSURL::from_file_path(&binding.path) {
                    Some(url) => NSWorkspace::sharedWorkspace()
                        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url])),
                    None => context.finish(Err("The sync location has no local file path".into())),
                }
            }
        }
        Stop | KeepLocal | UseServer => context.refresh(sync.update(action)),
        Locate => {
            let context = context.clone();
            super::files::choose_url(
                FileSelection {
                    title: action.label(),
                    extensions: &[],
                },
                anchor.window().as_deref(),
                move |result| match result {
                    Ok(Some(url)) => context.refresh(sync_url(&sync, url)),
                    Ok(None) => {}
                    Err(error) => context.finish(Err(error)),
                },
                mtm,
            );
        }
        Enable | ChangeLocation => {
            let panel = NSSavePanel::savePanel(mtm);
            panel.setTitle(Some(&NSString::from_str(&text(action.label()))));
            panel.setNameFieldStringValue(&NSString::from_str(&sync.name.to_string_lossy()));
            panel.setCanCreateDirectories(true);
            let selected = panel.clone();
            let context = context.clone();
            let completion = RcBlock::new(move |response| {
                selected.orderOut(None);
                if response == NSModalResponseOK {
                    context.refresh(
                        selected
                            .URL()
                            .ok_or_else(|| "The sync location has no local file path".to_owned())
                            .and_then(|url| sync_url(&sync, url)),
                    );
                }
            });
            if let Some(window) = anchor.window() {
                panel.beginSheetModalForWindow_completionHandler(&window, &completion);
            } else {
                panel.beginWithCompletionHandler(&completion);
            }
        }
    }
}

fn sync_url(sync: &MediaFileSync, url: Retained<NSURL>) -> Result<(), String> {
    let url = ScopedUrl::new(url)?;
    sync.select_location(url.as_ref())
}

fn menu<T: 'static>(
    anchor: &NSView,
    position: NSPoint,
    items: impl IntoIterator<Item = (String, T)>,
    mtm: MainThreadMarker,
    activate: impl Fn(&NSView, &T) + 'static,
) {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!(""));
    menu.setAutoenablesItems(false);
    let activate = Rc::new(activate);
    for (label, value) in items {
        let item = unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(&label),
                None,
                ns_string!(""),
            )
        };
        item.setEnabled(true);
        let activate = activate.clone();
        let anchor = Weak::new(anchor);
        attach_menu(
            &item,
            move || {
                if let Some(anchor) = anchor.load().filter(|anchor| anchor.window().is_some()) {
                    activate(&anchor, &value);
                }
            },
            mtm,
        );
    }
    menu.popUpMenuPositioningItem_atLocation_inView(None, position, Some(anchor));
}

fn show_popover(
    popover: &NSPopover,
    content: &NSView,
    anchor: &NSView,
    position: NSPoint,
    mtm: MainThreadMarker,
) {
    let panel = inset(
        content,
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
    popover.setBehavior(NSPopoverBehavior::Transient);
    popover.setContentViewController(Some(&controller));
    popover.setContentSize(panel.fittingSize());
    popover.showRelativeToRect_ofView_preferredEdge(
        NSRect::new(position, NSSize::new(1.0, 1.0)),
        anchor,
        NSRectEdge::MinY,
    );
}

fn details(
    anchor: &NSView,
    position: NSPoint,
    properties: MediaFileProperties,
    mtm: MainThreadMarker,
) -> Retained<NSPopover> {
    let popover = NSPopover::new(mtm);
    let rows = std::iter::once(("File path", properties.path.as_str(), false)).chain(
        properties
            .fields
            .iter()
            .map(|(label, value)| (*label, value.as_str(), false)),
    );
    let group = super::info::group(rows);
    show_popover(&popover, &group, anchor, position, mtm);
    popover
}

fn rename(
    anchor: &NSView,
    position: NSPoint,
    context: &Context,
    properties: MediaFileProperties,
    mtm: MainThreadMarker,
) -> Retained<NSPopover> {
    let popover = NSPopover::new(mtm);
    let column = column_stack(super::CONTROL_SPACING, mtm);
    column.setDetachesHiddenViews(true);
    let controls = row_stack(super::CONTROL_SPACING, mtm);
    let error = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    error.setTextColor(Some(&NSColor::systemRedColor()));
    error.setHidden(true);
    let commit = Rc::new({
        let popover = Weak::new(&*popover);
        let error = Weak::new(&*error);
        let context = context.clone();
        let token = properties.rename_token;
        move |value: String| {
            let Some(popover) = popover.load() else {
                return;
            };
            match context.controller.rename_media_file(&token, &value) {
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
            let commit = commit.clone();
            move |value| commit(value)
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
                    commit(field.stringValue().to_string());
                }
            }
        },
        mtm,
    );
    controls.addArrangedSubview(save.view());
    column_append_intrinsic(&column, &controls);
    column_append_intrinsic(&column, &error);
    show_popover(&popover, &column, anchor, position, mtm);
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
    popover
}

fn replace_source(
    anchor: &NSView,
    position: NSPoint,
    context: &Context,
    properties: MediaFileProperties,
    mtm: MainThreadMarker,
) {
    let context = context.clone();
    let token = properties.rename_token;
    if let Some(choices) = properties.replacement_files {
        if choices.is_empty() {
            context.finish(Err(text("No compatible project files").into_owned()));
        } else {
            menu(
                anchor,
                position,
                choices.into_iter().map(|path| (path.clone(), path)),
                mtm,
                move |_, choice| {
                    context.refresh(
                        context
                            .controller
                            .replace_media_file_with_blob(&token, choice),
                    )
                },
            );
        }
        return;
    }
    super::files::choose_url(
        FileSelection {
            title: "Replace Source",
            extensions: &[],
        },
        anchor.window().as_deref(),
        move |result| match result {
            Ok(Some(url)) => context.refresh(ScopedUrl::new(url).and_then(|file| {
                context
                    .controller
                    .replace_media_file_from(&token, move || Ok(file))
            })),
            Ok(None) => {}
            Err(error) => context.finish(Err(error)),
        },
        mtm,
    );
}
