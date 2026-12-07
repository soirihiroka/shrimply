use super::super::media::ScopedUrl;
use super::{export_progress::poll_export, *};
use block2::RcBlock;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponseOK, NSSavePanel, NSWorkspace,
};
use objc2_foundation::{NSArray, NSString, NSURL, ns_string};
use shrimply_export_core::job::Job;
use shrimply_export_core::{media::Request, output};
use shrimply_export_metal as metal;
use shrimply_timeline_nori::{audio_selection::selected_audio_project, selection_state};

impl CanvasView {
    pub(in crate::macos) fn export_video(&self) -> Result<(), String> {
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
        let Some(request) =
            shrimply_export_appkit::choose_settings(&window, &project, selected_audio.is_some())?
        else {
            return Ok(());
        };
        let extension = request.extension();
        let title = request.title();
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setTitle(Some(&NSString::from_str(title)));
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
        let destination = output::ensure_extension(destination, extension);
        shrimply_export_core::ensure_output_is_not_an_asset(&project, &destination)?;
        let project = if matches!(&request, Request::Audio(_)) {
            selected_audio.unwrap_or(project)
        } else {
            project
        };
        let path = destination.clone();
        let limit = shrimply_editor_state::preferences::snapshot(&self.ivars().session.preferences)
            .temporal_decoder_pool_size as usize;
        let alert = NSAlert::new(self.mtm());
        // `nil` is explicitly supported and suppresses the application icon.
        unsafe { alert.setIcon(None) };
        alert.setMessageText(&NSString::from_str(title));
        let source_scopes = self.ivars().imports.borrow().retain_scopes();
        let destination_scope = ScopedUrl::new(url)?;
        let job = Job::spawn(
            move |cancelled, progress| {
                let _source_scopes = source_scopes;
                let _destination_scope = destination_scope;
                request.write(
                    project,
                    path,
                    cancelled,
                    progress,
                    |project, configuration, cancelled, progress| {
                        metal::export_configured(project, configuration, limit, cancelled, progress)
                    },
                )
            },
            || {},
        )?;
        self.show_export_progress(&self.ivars().media_export, alert, destination, job);
        Ok(())
    }

    pub(super) fn poll_media_export(&self) -> Result<(), String> {
        let Some(task) = poll_export(&self.ivars().media_export)? else {
            return Ok(());
        };
        let alert = NSAlert::new(self.mtm());
        // `nil` is explicitly supported and suppresses the application icon.
        unsafe { alert.setIcon(None) };
        alert.setMessageText(&NSString::from_str(&format!(
            "Exported in {}",
            shrimply_export_core::time_format::human_duration(task.started.elapsed())
        )));
        alert.setInformativeText(&NSString::from_str(&task.destination.display().to_string()));
        alert.addButtonWithTitle(ns_string!("Show in Finder"));
        alert.addButtonWithTitle(ns_string!("Done"));
        let reveal = RcBlock::new(move |response| {
            if response == NSAlertFirstButtonReturn {
                let url = NSURL::fileURLWithPath(&NSString::from_str(
                    &task.destination.display().to_string(),
                ));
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
