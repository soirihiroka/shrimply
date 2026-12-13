use shrimply_i18n::text;
use shrimply_preferences_core::{
    self as preferences, SharedPreferences,
    remote::{
        SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup, SettingsRow, SourcePicker,
    },
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

#[cfg(target_os = "linux")]
pub type AccelerationDevices = Result<Vec<(String, String)>, String>;

#[cfg(target_os = "linux")]
pub(super) enum Acceleration {
    Loading(fn() -> Option<AccelerationDevices>),
    Ready(AccelerationDevices),
}

#[derive(Default)]
pub(super) struct Settings {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    nonfree: super::nonfree::Settings,
    #[cfg(target_os = "linux")]
    pub(super) acceleration: Option<Acceleration>,
    blender_picker: bool,
    copilot_login: Option<u64>,
    copilot: super::copilot::Settings,
    blender: Option<Receiver<Result<PathBuf, String>>>,
    cli: Option<Receiver<Result<Option<String>, String>>>,
    cli_status: Option<Result<Option<String>, String>>,
    error: Option<String>,
}

impl Settings {
    pub(super) fn close(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.close();
        if let Some(login) = self.copilot_login.take() {
            super::copilot::cancel_login(login);
        }
        self.blender_picker = false;
    }

    pub(super) fn pending(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if self.nonfree.pending() {
            return true;
        }
        self.blender.is_some() || self.cli.is_some() || self.copilot.pending()
    }

    pub(super) fn decorate(&mut self, store: &SharedPreferences, document: &mut SettingsDocument) {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        self.nonfree.decorate(document);
        if let Some(result) = self.blender.as_ref().and_then(poll) {
            self.blender = None;
            match result {
                Ok(path) => preferences::apply_blender_binary(store, Some(path)),
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.cli.as_ref().and_then(poll) {
            self.cli = None;
            self.cli_status = Some(result);
        }
        if self.cli_status.is_none() && self.cli.is_none() {
            self.check_cli(false);
        }
        if self.blender_picker {
            document.source_picker = Some(SourcePicker {
                title: text("Choose Blender Binary").into_owned(),
                accept_label: String::new(),
                folder: false,
                mixed: false,
                complete: SettingsCommand::DesktopBlenderSet,
                cancel: SettingsCommand::DesktopBlenderCancel,
            });
        }
        #[cfg(target_os = "linux")]
        if let Some(acceleration) = &mut self.acceleration
            && let Some(page) = document.page_mut("preferences:performance")
        {
            if let Acceleration::Loading(cached) = acceleration
                && let Some(result) = cached()
            {
                *acceleration = Acceleration::Ready(result);
            }
            let row = match acceleration {
                Acceleration::Loading(_) => SettingsRow::loading("Detecting acceleration devices…"),
                Acceleration::Ready(devices) => {
                    let saved = preferences::snapshot(store).acceleration_device;
                    let mut choices = vec![(String::new(), text("Automatic").into_owned())];
                    if let Ok(devices) = devices {
                        choices.extend(devices.iter().cloned());
                    }
                    if !choices.iter().any(|(id, _)| id == &saved) {
                        choices.push((saved.clone(), format!("{} ({saved})", text("Unavailable"))));
                    }
                    let selected = choices
                        .iter()
                        .position(|(id, _)| id == &saved)
                        .expect("saved acceleration device");
                    let display = choices[selected].1.clone();
                    SettingsRow::new(
                        text("Preferred device"),
                        preferences::remote::ControlKind::Choice {
                            display,
                            selected: Some(selected),
                            choices: choices
                                .into_iter()
                                .map(|(id, label)| {
                                    SettingsAction::command(label, SettingsCommand::DesktopAccelerationDevice { device: id })
                                })
                                .collect(),
                        },
                    )
                    .subtitle(text("Restart required after changing the device"))
                    .keywords(vec!["acceleration-device".into()])
                }
            };
            page.groups.insert(0, SettingsGroup::new("Acceleration Device", vec![row]));
        }
        super::copilot::poll();
        if let Some(login) = self.copilot_login {
            if let Some(state) = super::copilot::state(login) {
                document.copilot_login = Some(state);
            } else {
                self.copilot_login = None;
            }
        }
        let Some(page) = document.page_mut("preferences:integrations") else {
            return;
        };
        let binary = preferences::snapshot(store).blender_binary;
        let blender_label = text("Blender");
        if let Some(group) = page.groups.iter_mut().find(|g| g.label == blender_label.as_ref()) {
            let subtitle = binary.as_ref().map_or_else(
                || text("Not configured").into_owned(),
                |path| path.display().to_string(),
            );
            let ready = self.blender.is_none();
            let (label, command) = if binary.is_some() {
                ("Clear", SettingsCommand::DesktopBlenderClear)
            } else {
                ("Choose…", SettingsCommand::DesktopBlenderPick)
            };
            let mut rows = vec![SettingsRow::actions(
                text("Blender Binary"),
                subtitle,
                vec![SettingsAction::command(text(label), command).enabled(ready)],
            )];
            if !ready {
                rows.push(SettingsRow::loading("Checking Blender…"));
            }
            if let Some(error) = &self.error {
                rows.push(SettingsRow::text(text("Could not configure Blender"), error));
            }
            group.rows = rows;
        }
        let installed = self
            .cli_status
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(Option::as_deref);
        let label = if installed.is_some() { "Overwrite" } else { "Install" };
        let status = match &self.cli_status {
            Some(Err(error)) => error,
            _ => installed.unwrap_or("shrimply"),
        };
        page.groups.insert(
            0,
            SettingsGroup::new(
                "Command Line",
                vec![SettingsRow::actions(
                    text("CLI"),
                    status,
                    vec![SettingsAction::command(text(label), SettingsCommand::DesktopCliInstall).enabled(self.cli.is_none())],
                )],
            ),
        );
        page.groups.push(self.copilot.settings_group());
    }

    pub(super) fn apply(
        &mut self,
        store: &SharedPreferences,
        command: &SettingsCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        match command {
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            SettingsCommand::DesktopCodecInstall { .. }
            | SettingsCommand::DesktopCodecCancel
            | SettingsCommand::DesktopCodecAccept
            | SettingsCommand::DesktopCodecEnable { .. } => self.nonfree.apply(command)?,
            #[cfg(target_os = "linux")]
            SettingsCommand::DesktopAccelerationDevice { device } => {
                preferences::set_acceleration_device(store, device)?;
            }
            SettingsCommand::DesktopCopilotInstall => self.copilot.install()?,
            SettingsCommand::DesktopCopilotLogin => {
                self.copilot_login = super::copilot::log_in()?.or(self.copilot_login);
            }
            SettingsCommand::DesktopCopilotBrowserOpened { login, success } => {
                if self.copilot_login == Some(*login) {
                    super::copilot::browser_opened(*login, *success);
                }
            }
            SettingsCommand::DesktopCopilotMessage { login, id, choice } => {
                if self.copilot_login == Some(*login) {
                    super::copilot::answer_message(*login, id, *choice)?;
                }
            }
            SettingsCommand::DesktopCopilotCancel { login } => super::copilot::cancel_login(*login),
            SettingsCommand::DesktopCopilotLogout => super::copilot::log_out()?,
            SettingsCommand::DesktopCopilotSetInline { value } => {
                super::copilot::set_inline_enabled(*value)?;
            }
            SettingsCommand::DesktopCliInstall if self.cli.is_none() => self.check_cli(true),
            SettingsCommand::DesktopBlenderPick if self.blender.is_none() => self.blender_picker = true,
            SettingsCommand::DesktopBlenderCancel => self.blender_picker = false,
            SettingsCommand::DesktopBlenderClear if self.blender.is_none() => {
                self.error = None;
                preferences::apply_blender_binary(store, None);
            }
            SettingsCommand::DesktopBlenderSet if self.blender_picker && self.blender.is_none() => {
                self.blender_picker = false;
                self.error = None;
                let path = path.ok_or("Blender binary is required")?.to_owned();
                self.blender = Some(start(move || preferences::validate_blender_binary(&path)));
            }
            _ => return Err("Settings action is unavailable".into()),
        }
        Ok(())
    }

    fn check_cli(&mut self, install: bool) {
        self.cli = Some(start(move || {
            if install {
                preferences::cli::install().map(Some)
            } else {
                preferences::cli::status()
            }
        }));
    }
}

pub(super) fn start<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Receiver<Result<T, String>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

pub(super) fn poll<T>(result: &Receiver<Result<T, String>>) -> Option<Result<T, String>> {
    match result.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err("Settings task stopped".into())),
    }
}
