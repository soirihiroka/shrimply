use super::super::media::ScopedUrl;
use super::{export_progress::poll_export, *};
use block2::RcBlock;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponseOK, NSSavePanel, NSWorkspace,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use shrimply_export_core::output;
use shrimply_export_metal as metal;
use shrimply_timeline_nori::{audio_selection::selected_audio_project, selection_state};

impl CanvasView {
    pub(in crate::macos) fn export_project_media(&self) -> Result<(), String> {
        self.export_media(None)
    }

    pub(super) fn export_selected_audio(&self) -> Result<(), String> {
        let project = selected_audio_project(
            &self.ivars().session.project.borrow(),
            &selection_state::selected_items(&self.ivars().session.selection_state),
            &selection_state::selected_tracks(&self.ivars().session.selection_state),
        )
        .ok_or("No audio is selected.")?
        .at_zero();
        self.export_media(Some(project))
    }

    fn export_media(
        &self,
        selected_audio: Option<shrimply_project_document::Project>,
    ) -> Result<(), String> {
        if self.ivars().media_export.borrow().is_some() {
            return Err("An export is already running.".into());
        }
        let project = self.ivars().session.project.borrow().clone();
        let window = self.window().expect("canvas must be attached");
        if window.attachedSheet().is_some() {
            return Ok(());
        }
        let Some(request) =
            shrimply_export_appkit::choose_settings(&window, &project, selected_audio.is_some())?
        else {
            return Ok(());
        };
        let extension = request.extension();
        let title = shrimply_i18n::text(request.title());
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setTitle(Some(&NSString::from_str(&title)));
        panel.setNameFieldStringValue(&NSString::from_str(&output::default_filename(
            &project, extension,
        )));
        panel.setCanCreateDirectories(true);
        if panel.runModal() != NSModalResponseOK {
            return Ok(());
        }
        let url = panel
            .URL()
            .ok_or("The save panel returned no destination.")?;
        let destination = url
            .to_file_path()
            .ok_or("Media must be saved to a local file.")?;
        let limit = shrimply_editor_state::preferences::snapshot(&self.ivars().session.preferences)
            .temporal_decoder_pool_size as usize;
        let alert = NSAlert::new(self.mtm());
        // `nil` is explicitly supported and suppresses the application icon.
        unsafe { alert.setIcon(None) };
        alert.setMessageText(&NSString::from_str(&title));
        let source_scopes = self.ivars().imports.borrow().retain_scopes();
        let destination_scope = ScopedUrl::new(url)?;
        let job = request.start(
            project,
            selected_audio,
            destination,
            || {},
            move |project, configuration, cancelled, progress| {
                let _scopes = (source_scopes, destination_scope);
                metal::export_configured(project, configuration, limit, cancelled, progress)
            },
        )?;
        self.show_export_progress(&self.ivars().media_export, alert, job);
        Ok(())
    }

    pub(super) fn poll_media_export(&self) -> Result<(), String> {
        let Some(task) = poll_export(&self.ivars().media_export)? else {
            return Ok(());
        };
        let alert = NSAlert::new(self.mtm());
        // `nil` is explicitly supported and suppresses the application icon.
        unsafe { alert.setIcon(None) };
        alert.setMessageText(&NSString::from_str(&task.title));
        alert.setInformativeText(&NSString::from_str(&task.path.display().to_string()));
        alert.addButtonWithTitle(&NSString::from_str(&shrimply_i18n::text("Show in Finder")));
        alert.addButtonWithTitle(&NSString::from_str(&shrimply_i18n::text("Done")));
        let reveal = RcBlock::new(move |response| {
            if response == NSAlertFirstButtonReturn
                && let Some(url) = NSURL::from_file_path(&task.path)
            {
                NSWorkspace::sharedWorkspace()
                    .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
            }
        });
        alert.beginSheetModalForWindow_completionHandler(
            &self.window().expect("canvas must be attached"),
            Some(&reveal),
        );
        Ok(())
    }
}
