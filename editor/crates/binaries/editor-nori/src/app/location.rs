use super::*;
use nori_sys::PathEntry;
use preferences::remote::{SettingsCommand, SourcePicker};

pub(crate) struct Browser {
    pub picker: SourcePicker,
    pub directory: PathBuf,
    pub entries: Vec<PathEntry>,
    pub pending: Option<nori_signals::Task<std::io::Result<Vec<PathEntry>>>>,
    pub focus_key: Option<(usize, f32, bool, bool)>,
    selected: Option<PathBuf>,
}

impl Browser {
    fn path(&self, input: &TextField) -> PathBuf {
        if let Some(path) = &self.selected
            && path.to_string_lossy() == input.text()
        {
            return path.clone();
        }
        self.directory.join(input.text())
    }
}

impl Dialog {
    pub(super) fn poll_location(&mut self) {
        if let Some(browser) = self.location.as_mut()
            && let Some(result) = browser
                .pending
                .as_ref()
                .and_then(nori_signals::Task::try_take)
        {
            browser.pending = None;
            match result {
                Ok(entries) => browser.entries = entries,
                Err(error) => self.message = error.to_string(),
            }
        }
    }
}

impl App {
    #[cfg(not(target_os = "macos"))]
    pub(super) fn browse_location(
        &mut self,
        picker: SourcePicker,
        category: preferences::PreferencePage,
    ) -> Result<(), String> {
        let directory = std::env::home_dir()
            .map_or_else(std::env::current_dir, Ok)
            .map_err(|err| err.to_string())?;
        let mut dialog = Dialog::new(picker.title.clone(), vec![])
            .input(String::new())
            .return_to(category);
        dialog.location = Some(Box::new(Browser {
            picker,
            directory,
            entries: Vec::new(),
            pending: None,
            focus_key: None,
            selected: None,
        }));
        self.ui.dialog = Some(dialog);
        self.load_directory();
        Ok(())
    }

    fn load_directory(&mut self) {
        let wake = self.window_host().surface_handle();
        let dialog = self.ui.dialog.as_mut().expect("location dialog");
        dialog.message.clear();
        dialog.scroll.reset();
        self.ui.controls.focus(None);
        let browser = dialog.location.as_mut().expect("directory");
        let directory = browser.directory.clone();
        browser.entries.clear();
        browser.pending = Some(self.reactive.task(
            move || wake.request_redraw(),
            move || nori_sys::directory(&directory),
        ));
    }

    pub(super) fn location_action(&mut self, index: usize) -> Result<(), String> {
        let dialog = self.ui.dialog.as_mut().expect("location dialog");
        let browser = dialog.location.as_mut().expect("directory");
        let field = dialog.input.as_mut().expect("location");
        let (path, folder) = match index {
            0 => {
                let path = browser.path(field);
                let folder = path.metadata().map_err(|err| err.to_string())?.is_dir();
                (path, folder)
            }
            1 => {
                if field.text().is_empty() {
                    return Ok(());
                }
                let path = browser.path(field);
                let mut command = browser.picker.complete.clone();
                if let SettingsCommand::TrustAdd { retry_on_error, .. } = &mut command {
                    *retry_on_error = true;
                }
                return self.apply_settings_command(command, Some(&path));
            }
            2 => (
                browser
                    .directory
                    .parent()
                    .unwrap_or(&browser.directory)
                    .to_owned(),
                true,
            ),
            _ => {
                let Some(entry) = browser.entries.get(index - 3) else {
                    return Ok(());
                };
                (entry.path.clone(), entry.folder)
            }
        };
        *field = TextField::new(path.to_string_lossy().into_owned());
        browser.selected = Some(path.clone());
        if folder {
            browser.directory = path;
            self.load_directory();
        }
        Ok(())
    }
}
