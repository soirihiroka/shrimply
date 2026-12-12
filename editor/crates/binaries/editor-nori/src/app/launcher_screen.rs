use super::{Action, App, Event, Screen, TextField, launcher};
use nori::virtual_list::VirtualList;
use nori_signals::{ReadSignal, Runtime, WriteSignal};
use nori_ui::{ControlEvent, Layer, Mount, canvas::Rect};
use shrimply_components_nori::theme::Style;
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
    pub source_rows: ReadSignal<Vec<SourceRow>>,
    pub project_rows: ReadSignal<Vec<ProjectRow>>,
    pub toolbar_layer: Layer<Action, (Style, Rect, u64)>,
    pub sidebar_layer: Layer<Action, (Style, Rect, f32)>,
    pub project_layer: Layer<Action, (Style, f32, f32, bool)>,
    pub refresh_indicator: ReadSignal<bool>,
    set_sources: WriteSignal<Vec<SourceRow>>,
    set_projects: WriteSignal<Vec<ProjectRow>>,
    set_refresh_indicator: WriteSignal<bool>,
    pub refreshing: bool,
    refresh_queued: bool,
    search_deadline: Option<Instant>,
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

fn source_rows(model: &launcher::Launcher) -> Vec<SourceRow> {
    model
        .sources()
        .map(|source| SourceRow {
            name: source.name.into_owned(),
            icon: source.icon,
            selected: source.url == model.source(),
        })
        .collect()
}
fn project_rows(model: &launcher::Launcher) -> Vec<ProjectRow> {
    (0..model.project_count())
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
        .collect()
}

impl LauncherScreen {
    pub fn new(runtime: &Runtime, redraw: impl Fn() + 'static) -> Self {
        let mount = Mount::new(runtime, redraw);
        let model = launcher::Launcher::default();
        let (source_rows, set_sources) = runtime.create_signal(source_rows(&model));
        let (project_rows, set_projects) = runtime.create_signal(project_rows(&model));
        let (refresh_indicator, set_refresh_indicator) = runtime.create_signal(false);
        Self {
            model,
            projects: VirtualList::default(),
            sources: VirtualList::default(),
            search: TextField::new(String::new()),
            source_rows,
            set_sources,
            project_rows,
            set_projects,
            toolbar_layer: mount.layer(),
            sidebar_layer: mount.layer(),
            project_layer: mount.layer(),
            refresh_indicator,
            set_refresh_indicator,
            refreshing: false,
            refresh_queued: false,
            search_deadline: None,
        }
    }

    fn refresh_rows(&self) {
        self.set_sources.set(source_rows(&self.model));
        self.set_projects.set(project_rows(&self.model));
    }

    pub fn set_catalog(&mut self, catalog: launcher::ProjectCatalog) {
        self.model.set_catalog(catalog);
        self.refresh_rows();
    }

    pub fn update_search(&mut self) {
        self.search_deadline = Some(Instant::now() + SEARCH_DELAY);
    }

    pub fn apply_search(&mut self) {
        self.search_deadline = None;
        self.model.set_search(self.search.text());
        self.set_projects.set(project_rows(&self.model));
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
            self.refresh_rows();
            self.projects.reset();
        }
    }
}

impl App {
    pub(super) fn cancel_pressed_project(&mut self) {
        if matches!(
            self.ui.controls.captured(),
            Some(Action::Project(_) | Action::ProjectOptions(_) | Action::Source(_))
        ) {
            self.ui.controls.dispatch(ControlEvent::Cancel);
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
                    launcher.refresh_rows();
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
