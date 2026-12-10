use super::{Action, App, Event, Screen, TextField, launcher};
use nori::virtual_list::VirtualList;
use nori_signals::{ReadSignal, Runtime, WriteSignal};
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
    pub content: ReadSignal<LauncherContent>,
    pub refresh_indicator: ReadSignal<bool>,
    set_content: WriteSignal<LauncherContent>,
    set_refresh_indicator: WriteSignal<bool>,
    pub refreshing: bool,
    refresh_queued: bool,
    search_deadline: Option<Instant>,
}

#[derive(PartialEq)]
pub struct LauncherContent {
    pub sources: Vec<SourceRow>,
    pub projects: Vec<ProjectRow>,
}

#[derive(PartialEq)]
pub struct SourceRow {
    pub name: String,
    pub icon: &'static str,
    pub selected: bool,
}

#[derive(PartialEq)]
pub struct ProjectRow {
    pub title: String,
    pub subtitle: String,
    pub icon: &'static str,
}

fn launcher_content(model: &launcher::Launcher) -> LauncherContent {
    LauncherContent {
        sources: model
            .sources()
            .map(|source| SourceRow {
                name: source.name.into_owned(),
                icon: source.icon,
                selected: source.url == model.source(),
            })
            .collect(),
        projects: (0..model.project_count())
            .map(|index| {
                let project = model.project(index).expect("visible project");
                ProjectRow {
                    title: project.name.clone(),
                    subtitle: launcher::project_subtitle(project),
                    icon: if project.remote.is_some() {
                        "folder-remote-symbolic"
                    } else {
                        "folder-symbolic"
                    },
                }
            })
            .collect(),
    }
}

impl LauncherScreen {
    pub fn new(runtime: &Runtime) -> Self {
        let model = launcher::Launcher::default();
        let (content, set_content) = runtime.create_signal(launcher_content(&model));
        let (refresh_indicator, set_refresh_indicator) = runtime.create_signal(false);
        Self {
            model,
            projects: VirtualList::default(),
            sources: VirtualList::default(),
            search: TextField::new(String::new()),
            content,
            set_content,
            refresh_indicator,
            set_refresh_indicator,
            refreshing: false,
            refresh_queued: false,
            search_deadline: None,
        }
    }

    pub fn set_catalog(&mut self, catalog: launcher::ProjectCatalog) {
        self.model.set_catalog(catalog);
        self.set_content.set(launcher_content(&self.model));
    }

    pub fn update_search(&mut self) {
        self.search_deadline = Some(Instant::now() + SEARCH_DELAY);
    }

    pub fn apply_search(&mut self) {
        self.search_deadline = None;
        self.model.set_search(self.search.text());
        self.set_content.set(launcher_content(&self.model));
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
            self.set_content.set(launcher_content(&self.model));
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
        launcher.set_refresh_indicator.set(true);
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
            launcher.set_refresh_indicator.set(false);
            if std::mem::take(&mut launcher.refresh_queued) {
                self.refresh_catalog();
                return;
            }
            match launcher.model.finish_project_load(load, result) {
                Ok(true) => {
                    launcher.set_content.set(launcher_content(&launcher.model));
                    self.cancel_pressed_project();
                }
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
