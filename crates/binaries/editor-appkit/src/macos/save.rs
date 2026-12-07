use super::media::ScopedUrl;
use block2::StackBlock;
use objc2::MainThreadOnly;
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSApplication, NSModalResponseOK, NSSavePanel, NSWindow,
};
use objc2_foundation::{NSArray, NSString, NSURL, ns_string};
use objc2_uniform_type_identifiers::{UTType, UTTypeData};
use shrimply_cross_ui_core::editor::{EditorSession, suggested_save_as_path};
use shrimply_project_document::project::with_project_extension;
use std::path::{Path, PathBuf};

pub(super) fn show(window: &NSWindow, session: &EditorSession) -> Result<(), String> {
    let suggested = suggested_save_as_path();
    if let Some((path, _scope)) = choose(window, "Save Project As", &suggested)? {
        session.save_as(path)?;
    }
    Ok(())
}

pub(super) fn choose(
    window: &NSWindow,
    title: &str,
    suggested: &Path,
) -> Result<Option<(PathBuf, ScopedUrl)>, String> {
    let mtm = window.mtm();
    let panel = NSSavePanel::savePanel(mtm);
    panel.setTitle(Some(&NSString::from_str(title)));
    panel.setNameFieldStringValue(&NSString::from_str(
        &suggested
            .file_name()
            .expect("save suggestion has a filename")
            .to_string_lossy(),
    ));
    if let Some(parent) = suggested
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        panel.setDirectoryURL(NSURL::from_directory_path(parent).as_deref());
    }
    panel.setCanCreateDirectories(true);
    panel.setAllowsOtherFileTypes(false);
    let content_type =
        UTType::typeWithFilenameExtension_conformingToType(ns_string!("shrimp"), unsafe {
            UTTypeData
        })
        .expect("macOS must provide a project file type");
    panel.setAllowedContentTypes(&NSArray::from_retained_slice(&[content_type]));
    let completion = StackBlock::new(move |response| {
        NSApplication::sharedApplication(mtm).stopModalWithCode(response);
    });
    panel.beginSheetModalForWindow_completionHandler(window, &completion);
    if panel.runModal() != NSModalResponseOK {
        return Ok(None);
    }
    let url = panel
        .URL()
        .ok_or("The save panel returned no destination.")?;
    let selected = url
        .to_file_path()
        .ok_or("Projects must be saved to a local file.")?;
    let scope = ScopedUrl::new(url)?;
    let path = with_project_extension(selected.clone());
    if path != selected && path.exists() {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("Replace existing project?"));
        alert.setInformativeText(&NSString::from_str(&path.to_string_lossy()));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        alert.addButtonWithTitle(ns_string!("Replace"));
        if alert.runModal() != NSAlertSecondButtonReturn {
            return Ok(None);
        }
    }
    Ok(Some((path, scope)))
}
