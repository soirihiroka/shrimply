use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSModalResponseCancel, NSModalResponseOK, NSOpenPanel, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;
use shrimply_inspector_core::{InspectorControlAction, file_selection::FileSelection};

use super::control::Context;

pub(super) fn select(
    context: &Context,
    action: InspectorControlAction,
    selection: FileSelection,
    mtm: MainThreadMarker,
) {
    context.end_editing();
    let context = context.clone();
    choose_url(
        selection,
        None,
        move |result| {
            if matches!(&result, Ok(None)) {
                return;
            }
            let result = result.and_then(|url| {
                let url = url.expect("file selection was not canceled");
                if action == InspectorControlAction::AddBinFile {
                    return context
                        .controller
                        .add_bin_files(vec![shrimply_components_appkit::ScopedUrl::new(url)?]);
                }
                let path = url
                    .to_file_path()
                    .ok_or("selected inspector file has no local path")?;
                context
                    .controller
                    .set_control_file(&context.target, action, &path)
            });
            context.refresh(result);
        },
        mtm,
    );
}

pub(super) fn choose(
    selection: FileSelection,
    on_selected: impl Fn(Result<Option<std::path::PathBuf>, String>) + 'static,
    mtm: MainThreadMarker,
) {
    choose_url(
        selection,
        None,
        move |url| {
            on_selected(url.and_then(|url| {
                url.map(|url| {
                    url.to_file_path()
                        .ok_or_else(|| "selected inspector file has no local path".into())
                })
                .transpose()
            }));
        },
        mtm,
    );
}

pub(super) fn choose_url(
    selection: FileSelection,
    parent: Option<&NSWindow>,
    on_selected: impl Fn(Result<Option<Retained<NSURL>>, String>) + 'static,
    mtm: MainThreadMarker,
) {
    let panel = NSOpenPanel::openPanel(mtm);
    let title = NSString::from_str(&shrimply_i18n::text(selection.title));
    panel.setTitle(Some(&title));
    panel.setMessage(Some(&title));
    panel.setCanChooseDirectories(false);
    panel.setCanChooseFiles(true);
    panel.setAllowsMultipleSelection(false);
    let types = selection
        .extensions
        .iter()
        .map(|extension| {
            UTType::typeWithFilenameExtension(&NSString::from_str(extension))
                .expect("inspector file extension must have a content type")
        })
        .collect::<Vec<_>>();
    if !types.is_empty() {
        panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
    }
    let selected_panel = panel.clone();
    let completion = RcBlock::new(move |response| {
        selected_panel.orderOut(None);
        if response == NSModalResponseCancel {
            on_selected(Ok(None));
            return;
        }
        if response != NSModalResponseOK {
            on_selected(Err(
                "the inspector file picker could not be displayed".into()
            ));
            return;
        }
        let result = selected_panel
            .URL()
            .ok_or_else(|| "selected inspector file has no local path".into());
        on_selected(result.map(Some));
    });
    let window = parent
        .map(Retained::from)
        .or_else(|| NSApplication::sharedApplication(mtm).keyWindow());
    if let Some(window) = window {
        panel.beginSheetModalForWindow_completionHandler(&window, &completion);
    } else {
        panel.beginWithCompletionHandler(&completion);
    }
}
