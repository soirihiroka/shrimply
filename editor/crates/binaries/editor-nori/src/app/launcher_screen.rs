#[cfg(not(target_arch = "wasm32"))]
use super::Event;
use super::{Action, App, Screen, TextField, launcher};
use nori::virtual_list::VirtualList;
use nori_signals::{ReadSignal, Runtime, WriteSignal};
use nori_ui::{ControlEvent, Layer, Mount, canvas::Rect};
use std::time::Duration;

const SEARCH_DELAY: Duration = Duration::from_millis(150);
const PULL_REFRESH_MIN_SPIN: Duration = Duration::from_millis(750);

pub struct LauncherScreen {
    pub model: launcher::Launcher,
    pub projects: VirtualList,
    pub sources: VirtualList,
    pub search: TextField,
    pub source_rows: ReadSignal<Vec<SourceRow>>,
    pub project_rows: ReadSignal<Vec<ProjectRow>>,
    pub toolbar_layer: Layer<Action, (Rect, u64)>,
    pub sidebar_layer: Layer<Action, (Rect, f32, f32)>,
    pub project_list: nori_ui::RecycledList<Action, (usize, u64)>,
    pub projects_rev: u64,
    catalog_load: Option<nori_signals::Task<Result<launcher::ProjectCatalog, String>>>,
    set_sources: WriteSignal<Vec<SourceRow>>,
    set_projects: WriteSignal<Vec<ProjectRow>>,
    #[cfg(not(target_arch = "wasm32"))]
    refresh_queued: bool,
    refresh_hold_until: Option<Instant>,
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
            project_list: nori_ui::RecycledList::default(),
            projects_rev: 0,
            catalog_load: None,
            #[cfg(not(target_arch = "wasm32"))]
            refresh_queued: false,
            refresh_hold_until: None,
            search_deadline: None,
        }
    }

    fn refresh_rows(&mut self) {
        self.set_sources.set(source_rows(&self.model));
        self.set_projects.set(project_rows(&self.model));
        self.projects_rev = self.projects_rev.wrapping_add(1);
    }

    pub fn refreshing(&self) -> bool {
        self.projects.refresh_held()
            || self.catalog_load.is_some()
            || self
                .refresh_hold_until
                .is_some_and(|until| Instant::now() < until)
    }

    pub fn poll_refresh_hold(&mut self) -> bool {
        if self
            .refresh_hold_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.refresh_hold_until = None;
            return true;
        }
        false
    }

    pub fn update_search(&mut self) {
        self.search_deadline = Some(Instant::now() + SEARCH_DELAY);
    }

    pub fn apply_search(&mut self) {
        self.search_deadline = None;
        self.model.set_search(self.search.text());
        self.set_projects.set(project_rows(&self.model));
        self.projects_rev = self.projects_rev.wrapping_add(1);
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

    fn publish_catalog(&mut self, catalog: launcher::ProjectCatalog) {
        if let Screen::Launcher(launcher) = &mut self.screen {
            #[cfg(not(target_arch = "wasm32"))]
            if launcher.refresh_queued {
                return;
            }
            launcher.model.set_catalog(catalog);
            launcher.refresh_rows();
            self.cancel_pressed_project();
        }
    }

    pub(super) fn start_pull_refresh(&mut self) {
        if let Screen::Launcher(launcher) = &mut self.screen {
            launcher.refresh_hold_until = Some(Instant::now() + PULL_REFRESH_MIN_SPIN);
            self.refresh_catalog();
        }
    }

    pub(super) fn refresh_catalog(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.publish_catalog(self.browser.catalog());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let publish = self.complete_later();
            let Screen::Launcher(launcher) = &mut self.screen else {
                return;
            };
            if launcher.catalog_load.is_some() {
                launcher.refresh_queued = true;
                return;
            }
            let empty = launcher.model.catalog_is_empty();
            launcher.catalog_load = Some(self.reactive.task_async(async move {
                use nori_signals::run_blocking;
                if !empty {
                    return run_blocking(launcher::load_projects).await;
                }
                // Offer local projects immediately while remote listings are in flight.
                let (local, snapshot) = run_blocking(|| {
                    launcher::local_catalog().map(|local| {
                        let snapshot = (!local.servers.is_empty()).then(|| local.clone());
                        (local, snapshot)
                    })
                })
                .await?;
                if let Some(snapshot) = snapshot {
                    publish(Box::new(move |app| {
                        app.publish_catalog(snapshot);
                        Ok(())
                    }));
                }
                Ok(run_blocking(move || launcher::load_remote(local)).await)
            }));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_catalog(&mut self) -> bool {
        let Screen::Launcher(launcher) = &mut self.screen else {
            return false;
        };
        let Some(result) = super::take_task(&mut launcher.catalog_load) else {
            return false;
        };
        if std::mem::take(&mut launcher.refresh_queued) {
            self.refresh_catalog();
            return false;
        }
        match result {
            Ok(catalog) => self.publish_catalog(catalog),
            Err(error) => tracing::warn!(%error, "Could not refresh the project catalog"),
        }
        true
    }

    #[cfg(target_os = "android")]
    pub(super) fn launch_editor(&self, path: std::path::PathBuf) {
        if let Err(error) = nori_sys::android::call("openEditor", &path.to_string_lossy()) {
            let _ = self.proxy.send_event(Event::ReportError(error));
        }
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub(super) fn launch_editor(&self, path: std::path::PathBuf) {
        let proxy = self.proxy.clone();
        shrimply_rpc::spawn_blocking(move || {
            // File validation can touch a network mount. Keep it and the
            // process launch on the same worker that reaps the editor.
            let result = launcher::launch_editor(&path)
                .and_then(|editor| editor.wait().map_err(|error| error.to_string()));
            let _ = proxy.send_event(Event::EditorClosed(result));
        });
    }
}

use web_time::Instant;
