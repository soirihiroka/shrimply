use super::{Action, App, Event, Screen, TextField, launcher};
use nori::virtual_list::VirtualList;
use nori_ui::ControlEvent;
use shrimply_project_document::project::creation::NewProject;
use shrimply_project_types::{DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const SEARCH_DELAY: Duration = Duration::from_millis(150);

pub struct LauncherScreen {
    pub model: launcher::Launcher,
    pub projects: VirtualList,
    pub sources: VirtualList,
    pub search: TextField,
    pub refreshing: bool,
    refresh_queued: bool,
    search_deadline: Option<Instant>,
}

impl Default for LauncherScreen {
    fn default() -> Self {
        Self {
            model: launcher::Launcher::default(),
            projects: VirtualList::default(),
            sources: VirtualList::default(),
            search: TextField::new(String::new()),
            refreshing: false,
            refresh_queued: false,
            search_deadline: None,
        }
    }
}

impl LauncherScreen {
    pub fn update_search(&mut self) {
        self.search_deadline = Some(Instant::now() + SEARCH_DELAY);
    }

    pub fn apply_search(&mut self) {
        self.search_deadline = None;
        self.model.set_search(self.search.text());
        self.projects.reset();
    }

    pub fn poll_search(&mut self) -> bool {
        if self
            .search_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.apply_search();
            return true;
        }
        false
    }

    pub fn select_source(&mut self, index: usize) {
        let source = self
            .model
            .sources()
            .nth(index)
            .map(|filter| filter.url.to_owned());
        if let Some(source) = source {
            self.model.set_source(source);
            self.projects.reset();
        }
    }
}

impl App {
    pub(super) fn cancel_pressed_project(&mut self) {
        if matches!(
            self.controls.captured(),
            Some(Action::Project(_) | Action::ProjectOptions(_) | Action::Source(_))
        ) {
            self.controls.dispatch(ControlEvent::Cancel);
        }
    }

    pub(super) fn create_launcher_project(&mut self, path: PathBuf) -> Result<(), String> {
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or("Enter a project filename")?;
        let project =
            NewProject::from_settings(name, DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, &[])?;
        let path = project.write(path, false)?;
        self.refresh_catalog();
        self.watch_child(launcher::launch_editor(&path)?);
        Ok(())
    }

    pub(super) fn refresh_catalog(&mut self) {
        let Screen::Launcher(launcher) = &mut self.screen else {
            return;
        };
        if launcher.refreshing {
            launcher.refresh_queued = true;
            return;
        }
        launcher.refreshing = true;
        let load = launcher.model.begin_project_load();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(Event::Catalog(load, launcher::load_projects()));
        });
    }

    pub(super) fn finish_catalog(
        &mut self,
        load: u64,
        result: Result<launcher::ProjectCatalog, String>,
    ) {
        if let Screen::Launcher(launcher) = &mut self.screen {
            launcher.refreshing = false;
            if std::mem::take(&mut launcher.refresh_queued) {
                self.refresh_catalog();
                return;
            }
            match launcher.model.finish_project_load(load, result) {
                Ok(true) => self.cancel_pressed_project(),
                Err(error) => tracing::warn!(%error, "Could not refresh the project catalog"),
                _ => {}
            }
        }
    }

    pub(super) fn watch_child(&self, editor: launcher::EditorProcess) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = editor.wait().map_err(|error| error.to_string());
            let _ = proxy.send_event(Event::EditorClosed(result));
        });
    }
}
