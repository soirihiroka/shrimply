use shrimply_editing_api::protocol::BuildVersion;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use shrimply_editing_runtime::attached::restart_local_service;
use shrimply_i18n::text;
use shrimply_project_service::catalog::search;
pub use shrimply_project_service::catalog::{ProjectCatalog, ProjectEntry, ProjectSource};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_project_service::catalog::{list as load_projects, load_remote, local_catalog};
use std::borrow::Cow;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod crash_dump;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use crash_dump::{EDITOR_STOPPED_HEADING, EditorExit, EditorProcess, SHOW_DUMP_LABEL};

const LOCAL_SOURCE: &str = "local";

pub struct SavedProperties {
    pub categories: Vec<shrimply_inspector_core::InspectorCategory>,
    #[cfg(not(target_arch = "wasm32"))]
    pub workspace: Option<shrimply_project_service::HistoryWorkspace>,
}

pub struct ProjectFilter<'a> {
    pub url: &'a str,
    pub name: Cow<'a, str>,
    pub icon: &'static str,
}

pub fn version() -> String {
    BuildVersion::display_current()
}

pub fn about_version() -> &'static str {
    BuildVersion::application_version()
}

#[derive(Default)]
pub struct Launcher {
    query: String,
    source: String,
    servers: Vec<ProjectSource>,
    projects: Vec<ProjectEntry>,
    visible: Vec<usize>,
}

impl Launcher {
    pub fn set_catalog(&mut self, catalog: ProjectCatalog) {
        self.servers = catalog.servers;
        if self.source != LOCAL_SOURCE && !self.servers.iter().any(|item| item.url == self.source) {
            self.source.clear();
        }
        self.projects = catalog.projects;
        self.refresh_visible();
    }

    pub fn set_search(&mut self, query: &str) {
        self.query = query.to_owned();
        self.refresh_visible();
    }

    pub fn sources(&self) -> impl Iterator<Item = ProjectFilter<'_>> {
        [
            ("", "All", "view-grid-symbolic"),
            (LOCAL_SOURCE, "Local", "computer-symbolic"),
        ]
        .into_iter()
        .map(|(url, name, icon)| ProjectFilter {
            url,
            name: text(name),
            icon,
        })
        .chain(self.servers.iter().map(|server| ProjectFilter {
            url: &server.url,
            name: Cow::Borrowed(&server.name),
            icon: "network-server-symbolic",
        }))
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn set_source(&mut self, source: String) {
        self.source = source;
        self.refresh_visible();
    }

    fn refresh_visible(&mut self) {
        let matches = search(&self.query);
        self.visible = self
            .projects
            .iter()
            .enumerate()
            .filter_map(|(index, project)| {
                let source = project
                    .remote
                    .as_ref()
                    .map_or(LOCAL_SOURCE, |link| link.server.as_str());
                ((self.source.is_empty() || source == self.source) && matches(project))
                    .then_some(index)
            })
            .collect();
    }

    pub fn catalog_is_empty(&self) -> bool {
        self.projects.is_empty() && self.servers.is_empty()
    }

    pub fn project_count(&self) -> usize {
        self.visible.len()
    }

    pub fn project(&self, index: usize) -> Option<&ProjectEntry> {
        self.visible.get(index).map(|index| &self.projects[*index])
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn project_access_label(project: &ProjectEntry) -> Option<String> {
    let date =
        chrono::DateTime::from_timestamp(project.opened_at?, 0)?.with_timezone(&chrono::Local);
    Some(shrimply_i18n::text_args(
        "Last opened %{date}",
        &[("date", date.format("%x %X").to_string())],
    ))
}

pub fn project_subtitle(project: &ProjectEntry) -> String {
    [
        #[cfg(not(target_arch = "wasm32"))]
        project_access_label(project),
        project.remote.as_ref().map(|remote| remote.server.clone()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

pub fn project_details(project: &ProjectEntry) -> String {
    let mut details = match &project.remote {
        Some(link) => link.server.clone(),
        None => project.path.as_deref().map_or_else(String::new, |path| {
            #[cfg(target_arch = "wasm32")]
            let path = path.file_name().map(std::path::Path::new).unwrap_or(path);
            path.display().to_string()
        }),
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(access) = project_access_label(project) {
        details.push('\n');
        details.push_str(&access);
    }
    details
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::cross_ui::editor::project_menu::Action;
    use panko_core::Fraction;
    use shrimply_project_document::project;
    use shrimply_project_types::CanvasSize;
    use std::path::{Path, PathBuf};
    #[cfg(not(target_os = "android"))]
    use std::process::Command;

    const PROJECT_DIALOG_ENV: &str = "SHRIMPLY_LAUNCH_PROJECT_DIALOG";
    const EDITOR_CHILD_ENV: &str = "SHRIMPLY_EDITOR_CHILD";
    pub const EDITOR_OPEN_CANCELED_EXIT_CODE: u8 = 2;

    pub enum ProjectLocation {
        Local(PathBuf),
        Remote(String),
    }

    pub fn is_editor_child() -> bool {
        std::env::var_os(EDITOR_CHILD_ENV).is_some()
    }

    pub fn requested_project_dialog() -> Option<Action> {
        Action::from_id(&std::env::var(PROJECT_DIALOG_ENV).ok()?)
            .filter(|action| matches!(action, Action::NewProject | Action::OpenProject))
    }

    #[cfg(not(target_os = "android"))]
    fn editor_executable() -> Result<PathBuf, String> {
        shrimply_editing_api::bridge::Bridge::executable()
            .map_err(|error| format!("locate Shrimply: {error}"))
    }

    #[cfg(not(target_os = "android"))]
    pub fn launch_project_dialog(action: Action) -> Result<(), String> {
        assert!(matches!(action, Action::NewProject | Action::OpenProject));
        let executable = editor_executable()?;
        let mut child = Command::new(&executable)
            .env_remove("SHRIMPLY_NORI_INSPECT")
            .env(PROJECT_DIALOG_ENV, action.id())
            .spawn()
            .map_err(|error| format!("could not launch {}: {error}", executable.display()))?;
        shrimply_rpc::spawn_blocking(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    pub fn create_project(
        location: ProjectLocation,
        name: &str,
        (canvas_size, fps): (CanvasSize, Fraction),
        tags: &[String],
    ) -> Result<PathBuf, String> {
        let project = project::creation::NewProject::from_settings(name, canvas_size, fps, tags)?;
        match location {
            ProjectLocation::Local(path) => {
                shrimply_project_service::local::create(&path, &project.into_document())?;
                Ok(path)
            }
            ProjectLocation::Remote(server) => {
                let (workspace, _) = shrimply_project_service::SharedWorkspace::create(
                    &server,
                    &project.into_document(),
                )?;
                Ok(workspace.link().session_path())
            }
        }
    }

    impl SavedProperties {
        pub fn load(path: &Path) -> Result<Self, String> {
            use shrimply_inspector_core::saved_project_properties;
            use shrimply_project_service::{ProjectClient, SharedWorkspace};
            if let Some(workspace) = SharedWorkspace::open(path)? {
                let client = ProjectClient::new(&workspace.link().server)?;
                let snapshot = workspace.get(&client)?;
                let history = client.version().is_ok_and(|v| v.supports_history());
                return Ok(Self {
                    categories: saved_project_properties(&snapshot.project, path),
                    workspace: history.then_some(
                        shrimply_project_service::HistoryWorkspace::Shared(workspace),
                    ),
                });
            }
            Ok(Self {
                categories: saved_project_properties(
                    &shrimply_editing_runtime::attached::load_saved_snapshot(path)?,
                    path,
                ),
                workspace: shrimply_project_service::HistoryWorkspace::open(path)?,
            })
        }
    }

    pub fn delete_project(project: &ProjectEntry) -> Result<(), String> {
        if project.remote.is_none()
            && let Some(path) = &project.path
        {
            #[cfg(target_os = "android")]
            if project::project_lock_owner(path)?.is_some() {
                return Err("Close the project before deleting it".into());
            }
            #[cfg(not(target_os = "android"))]
            if project::is_database_file(path) {
                let file = project::normalized_project_path(path);
                for session in shrimply_editing_api::bridge::active_sessions()? {
                    if project::database_path(&session.project_path) == Some(file.as_path()) {
                        shrimply_editing_runtime::attached::stop_local_service(
                            &session.project_path,
                        )?;
                    }
                }
            } else {
                shrimply_editing_runtime::attached::stop_local_service(path)?;
            }
        }
        project.delete()
    }

    pub(crate) fn local_timestamp() -> String {
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
    }

    pub fn default_project_filename(name: &str) -> String {
        format!(
            "{}_{}.shrimplydb",
            project::creation::filename_stem(name),
            local_timestamp()
        )
    }

    #[cfg(not(target_os = "android"))]
    pub fn project_path_argument() -> Result<Option<PathBuf>, String> {
        let mut args = std::env::args_os().skip(1);
        let Some(argument) = args.next() else {
            return Ok(None);
        };
        let path = shrimply_project_service::project_argument(&argument)?;
        if args.next().is_some() {
            return Err("usage: shrimply [PROJECT]".into());
        }
        check_project_file(&path)?;
        Ok(Some(path))
    }

    #[cfg(not(target_os = "android"))]
    fn check_project_file(path: &Path) -> Result<(), String> {
        let is_fcpxmld = path.is_dir()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("fcpxmld"));
        if shrimply_project_service::SharedWorkspace::open(path)?.is_some()
            || project::database_path(path).unwrap_or(path).is_file()
            || is_fcpxmld
        {
            return Ok(());
        }
        Err(format!("Project does not exist: {}", path.display()))
    }

    #[cfg(not(target_os = "android"))]
    pub fn launch_editor(path: &Path) -> Result<EditorProcess, String> {
        check_project_file(path)?;
        let editor = editor_executable()?;
        let mut command = Command::new(&editor);
        command
            .env_remove("SHRIMPLY_NORI_INSPECT")
            .env_remove(PROJECT_DIALOG_ENV)
            .env(EDITOR_CHILD_ENV, "1")
            .arg(path);
        EditorProcess::spawn(command)
            .map_err(|error| format!("could not launch {}: {error}", editor.display()))
    }
}
