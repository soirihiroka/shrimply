use panko_core::Fraction;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editing_runtime::attached::BuildVersion;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_editing_runtime::attached::restart_local_service;
use shrimply_launcher_ffi::{LOCAL_SOURCE, ProjectFilter, project_filters};
use shrimply_project_document::project;
use shrimply_project_service::catalog::search;
pub use shrimply_project_service::catalog::{ProjectCatalog, ProjectEntry, ProjectSource};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_project_service::catalog::{list as load_projects, local_catalog};
use shrimply_project_types::CanvasSize;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::editor::project_menu::Action;

#[cfg(not(target_arch = "wasm32"))]
mod crash_dump;
#[cfg(not(target_arch = "wasm32"))]
pub use crash_dump::{EDITOR_STOPPED_HEADING, EditorExit, EditorProcess, SHOW_DUMP_LABEL};

#[cfg(not(target_arch = "wasm32"))]
pub use launch::*;
#[cfg(not(target_arch = "wasm32"))]
mod launch {
    use super::*;
    pub(super) const PROJECT_DIALOG_ENV: &str = "SHRIMPLY_LAUNCH_PROJECT_DIALOG";
    pub(super) const EDITOR_CHILD_ENV: &str = "SHRIMPLY_EDITOR_CHILD";

    pub fn is_editor_child() -> bool {
        std::env::var_os(EDITOR_CHILD_ENV).is_some()
    }

    pub fn launch_requested_editor() -> Option<Result<EditorProcess, String>> {
        let args = std::env::args_os().skip(1).collect::<Vec<_>>();
        (!args.is_empty()).then(|| {
            launch(|command| {
                command.args(args);
            })
        })
    }

    pub fn requested_project_dialog() -> Option<Action> {
        Action::from_id(&std::env::var(PROJECT_DIALOG_ENV).ok()?)
            .filter(|action| matches!(action, Action::NewProject | Action::OpenProject))
    }

    pub(super) fn editor_executable() -> Result<PathBuf, String> {
        let path = std::env::current_exe().map_err(|error| format!("locate Shrimply: {error}"))?;
        // Linux appends " (deleted)" to the proc link target after an upgrade
        // or rebuild. Execute the still-open image, never a guessed replacement.
        #[cfg(target_os = "linux")]
        if path.as_os_str().as_encoded_bytes().ends_with(b" (deleted)") {
            return Ok(PathBuf::from("/proc/self/exe"));
        }
        Ok(path)
    }

    pub fn launch_project_dialog(action: Action) -> Result<(), String> {
        assert!(matches!(action, Action::NewProject | Action::OpenProject));
        let executable = editor_executable()?;
        let mut child = Command::new(&executable)
            .env_remove("SHRIMPLY_NORI_INSPECT")
            .env(PROJECT_DIALOG_ENV, action.id())
            .spawn()
            .map_err(|error| format!("could not launch {}: {error}", executable.display()))?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    pub fn version() -> String {
        BuildVersion::display_current()
    }

    pub fn about_version() -> &'static str {
        BuildVersion::application_version()
    }

    pub const EDITOR_OPEN_CANCELED_EXIT_CODE: u8 = 2;

    pub fn project_file_extensions() -> impl Iterator<Item = &'static str> {
        std::iter::once("shrimp").chain(crate::editor::import_extensions())
    }

    pub const UNSUPPORTED_GPU_HEADING: &str = "GPU Not Supported";
    pub const UNSUPPORTED_GPU_MESSAGE: &str = "Your GPU is not supported or the NVIDIA driver is missing or unavailable. Shrimply requires an NVIDIA GPU with a working NVIDIA driver. Install or update the NVIDIA driver if you have an NVIDIA GPU. Shrimply will now exit.";

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub fn check_nvidia_gpu() -> Result<(), String> {
        #[cfg(target_os = "linux")]
        const DRIVER_LIBRARY: &str = "libcuda.so.1";
        #[cfg(target_os = "windows")]
        const DRIVER_LIBRARY: &str = "nvcuda.dll";
        const CUDA_SUCCESS: i32 = 0;

        // Load the driver at runtime so a missing driver can be reported in the UI.
        // SAFETY: These signatures match the CUDA driver API. The library stays
        // loaded while its symbols are used, and the device count pointer is valid.
        unsafe {
            let driver = libloading::Library::new(DRIVER_LIBRARY)
                .map_err(|error| format!("could not load NVIDIA driver: {error}"))?;
            let init = driver
                .get::<unsafe extern "system" fn(u32) -> i32>(b"cuInit\0")
                .map_err(|error| format!("could not load cuInit: {error}"))?;
            let get_count = driver
                .get::<unsafe extern "system" fn(*mut i32) -> i32>(b"cuDeviceGetCount\0")
                .map_err(|error| format!("could not load cuDeviceGetCount: {error}"))?;
            // CUDA requires the initialization flags to be zero.
            let status = init(0);
            if status != CUDA_SUCCESS {
                return Err(format!(
                    "NVIDIA driver initialization failed: CUDA error {status}"
                ));
            }
            let mut count = 0;
            let status = get_count(&mut count);
            if status != CUDA_SUCCESS {
                return Err(format!("NVIDIA GPU detection failed: CUDA error {status}"));
            }
            if count <= 0 {
                return Err("No CUDA-capable NVIDIA GPU was found.".to_string());
            }
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Launcher {
    query: String,
    source: String,
    servers: Vec<ProjectSource>,
    projects: Vec<ProjectEntry>,
    visible: Vec<usize>,
    project_load: u64,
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

    pub fn begin_project_load(&mut self) -> u64 {
        self.project_load += 1;
        self.project_load
    }

    pub fn finish_project_load(
        &mut self,
        load: u64,
        projects: Result<ProjectCatalog, String>,
    ) -> Result<bool, String> {
        if load != self.project_load {
            return Ok(false);
        }
        self.set_catalog(projects?);
        Ok(true)
    }

    pub fn set_search(&mut self, query: &str) {
        self.query = query.to_owned();
        self.refresh_visible();
    }

    pub fn sources(&self) -> impl Iterator<Item = ProjectFilter<'_>> {
        project_filters(&self.servers)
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
                ((self.source.is_empty()
                    || project
                        .remote
                        .as_ref()
                        .map_or(LOCAL_SOURCE, |link| link.server.as_str())
                        == self.source)
                    && matches(project))
                .then_some(index)
            })
            .collect();
    }

    pub fn project_by_key(&self, key: &str) -> Option<&ProjectEntry> {
        self.projects.iter().find(|project| project.key() == key)
    }

    pub fn project_count(&self) -> usize {
        self.visible.len()
    }

    pub fn project(&self, index: usize) -> Option<&ProjectEntry> {
        self.visible.get(index).map(|index| &self.projects[*index])
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use create::*;
#[cfg(not(target_arch = "wasm32"))]
mod create {
    use super::*;
    pub enum ProjectLocation {
        Local(PathBuf),
        Remote(String),
    }

    pub fn create_project(
        location: ProjectLocation,
        name: &str,
        (canvas_size, fps): (CanvasSize, Fraction),
        tags: &[String],
    ) -> Result<PathBuf, String> {
        let project = project::creation::NewProject::from_settings(name, canvas_size, fps, tags)?;
        create_prepared_project(location, project)
    }

    pub fn create_prepared_project(
        location: ProjectLocation,
        project: project::creation::NewProject,
    ) -> Result<PathBuf, String> {
        match location {
            ProjectLocation::Local(path) => project.write(path, true),
            ProjectLocation::Remote(server) => {
                use shrimply_project_service::SharedWorkspace;
                let (workspace, _) = SharedWorkspace::create(&server, &project.into_document())?;
                Ok(workspace.link().session_path())
            }
        }
    }

    pub fn project_servers() -> Vec<String> {
        let store = shrimply_editor_state::preferences::open_with_defaults();
        shrimply_editor_state::preferences::snapshot(&store).project_server_urls
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub fn project_access_label(project: &ProjectEntry) -> Option<String> {
    let date = glib::DateTime::from_unix_local(project.opened_at?)
        .ok()?
        .format("%x %X")
        .ok()?;
    Some(shrimply_i18n::text_args(
        "Last opened %{date}",
        &[("date", date.to_string())],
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
        None => project
            .path
            .as_ref()
            .map_or_else(String::new, |path| path.display().to_string()),
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(access) = project_access_label(project) {
        details.push('\n');
        details.push_str(&access);
    }
    details
}

#[cfg(not(target_arch = "wasm32"))]
pub use files::*;
#[cfg(not(target_arch = "wasm32"))]
mod files {
    use super::*;
    pub fn delete_project(project: &ProjectEntry) -> Result<(), String> {
        if project.remote.is_none()
            && let Some(path) = &project.path
        {
            shrimply_editing_runtime::attached::stop_local_service(path)?;
        }
        project.delete()
    }

    pub fn default_project_filename(name: &str) -> String {
        let safe_name = project::creation::filename_stem(name);
        let timestamp = glib::DateTime::now_local()
            .and_then(|time| time.format("%Y-%m-%d_%H-%M-%S"))
            .map(|value| value.to_string())
            .unwrap_or_else(|_| "unknown-time".to_string());
        format!("{safe_name}_{timestamp}.shrimp")
    }

    pub fn default_project_path(directory: &Path, name: &str) -> PathBuf {
        directory.join(default_project_filename(name))
    }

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

    fn check_project_file(path: &Path) -> Result<(), String> {
        if shrimply_project_service::SharedWorkspace::open(path)?.is_some()
            || path.is_file()
            || (path.is_dir()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("fcpxmld")))
        {
            return Ok(());
        }
        Err(format!("Project does not exist: {}", path.display()))
    }

    pub fn launch_editor(path: &Path) -> Result<EditorProcess, String> {
        check_project_file(path)?;
        launch(|command| {
            command.arg(path);
        })
    }

    pub fn launch_listed_project(entry: &ProjectEntry) -> Result<EditorProcess, String> {
        launch_editor(&entry.destination()?)
    }

    pub(super) fn launch(configure: impl FnOnce(&mut Command)) -> Result<EditorProcess, String> {
        let editor = editor_executable()?;
        let mut command = Command::new(&editor);
        command
            .env_remove("SHRIMPLY_NORI_INSPECT")
            .env_remove(PROJECT_DIALOG_ENV)
            .env(EDITOR_CHILD_ENV, "1");
        configure(&mut command);
        EditorProcess::spawn(command)
            .map_err(|error| format!("could not launch {}: {error}", editor.display()))
    }

    pub fn project_file_name_filter(label: &str) -> String {
        let patterns: Vec<_> = project_file_extensions()
            .map(|extension| format!("*.{extension}"))
            .collect();
        format!("{label} ({})", patterns.join(" "))
    }
}
#[cfg(target_arch = "wasm32")]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[cfg(target_arch = "wasm32")]
pub fn about_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
