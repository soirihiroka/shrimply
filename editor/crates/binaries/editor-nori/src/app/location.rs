use super::*;
use nori_signals::{AsyncState, Memo};
use nori_sys::PathEntry;
use preferences::remote::{SettingsCommand, SourcePicker};
use std::path::Path;

pub(crate) struct Browser {
    pub picker: SourcePicker,
    pub directory: ReadSignal<(Arc<Path>, u64)>,
    navigate: WriteSignal<(Arc<Path>, u64)>,
    pub listing: Memo<AsyncState<Rc<[PathEntry]>, String>>,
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
        self.directory.with(|(path, _)| path.join(input.text()))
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
        // Visiting the same directory again is an explicit refresh.
        let (directory, navigate) = self
            .reactive
            .create_signal((Arc::<Path>::from(directory), 0u64));
        let listing =
            self.reactive
                .create_resource(directory.select(Clone::clone), async |(path, _)| {
                    nori_signals::run_blocking(move || nori_sys::directory(&path))
                        .await
                        .map(Rc::from)
                        .map_err(|error| error.to_string())
                });
        dialog.location = Some(Box::new(Browser {
            picker,
            directory,
            navigate,
            listing,
            focus_key: None,
            selected: None,
        }));
        self.ui.dialog = Some(dialog);
        self.ui.controls.focus(None);
        Ok(())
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
                if let SettingsCommand::Trust(preferences::remote::TrustCommand::Add {
                    retry_on_error,
                    ..
                }) = &mut command
                {
                    *retry_on_error = true;
                }
                return self.apply_settings_command(command, Some(&path));
            }
            2 => {
                let Some(path) = browser
                    .directory
                    .with(|(path, _)| path.parent().map(Path::to_owned))
                else {
                    return Ok(());
                };
                (path, true)
            }
            _ => {
                let AsyncState::Ready(entries) = browser.listing.get() else {
                    return Ok(());
                };
                let Some(entry) = entries.get(index - 3) else {
                    return Ok(());
                };
                (entry.path.clone(), entry.folder)
            }
        };
        *field = TextField::new(path.to_string_lossy().into_owned());
        browser.selected = Some(path.clone());
        if folder {
            browser
                .navigate
                .update(|(_, visit)| (path.into(), visit.wrapping_add(1)));
            dialog.message.clear();
            dialog.scroll.reset();
            self.ui.controls.focus(None);
        }
        Ok(())
    }
}
