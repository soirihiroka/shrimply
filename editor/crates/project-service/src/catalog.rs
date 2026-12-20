use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{
    acquire_project_lock, is_project_path, release_project_lock,
};

use crate::ProjectLink;
#[cfg(not(target_arch = "wasm32"))]
use crate::{ProjectClient, SharedWorkspace, text};

#[derive(Clone, Deserialize, Serialize)]
pub struct ProjectEntry {
    pub name: String,
    pub tags: Vec<String>,
    pub path: Option<PathBuf>,
    pub remote: Option<ProjectLink>,
    #[serde(default)]
    pub opened_at: Option<i64>,
}

impl ProjectEntry {
    pub fn key(&self) -> String {
        match &self.remote {
            Some(link) => link.argument(),
            None => format!("{:?}", self.path),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn delete(&self) -> Result<(), String> {
        if let Some(link) = &self.remote {
            return ProjectClient::new(&link.server)?
                .delete(link.target.project_id)
                .map_err(text);
        }
        let path = self.path.as_deref().ok_or("Project file is missing")?;
        if !is_project_path(path) {
            return Err("Only project files can be deleted here".into());
        }
        acquire_project_lock(path)
            .map_err(|e| format!("Could not acquire the project for deletion: {e:?}"))?;
        let result = (|| {
            if shrimply_project_document::project::is_database_file(path) {
                let prefix = format!(
                    "{}#",
                    path.file_name()
                        .ok_or("Missing project filename")?
                        .to_string_lossy()
                );
                for entry in std::fs::read_dir(path.parent().ok_or("Missing project directory")?)
                    .map_err(text)?
                {
                    let entry = entry.map_err(text)?;
                    let name = entry.file_name();
                    if let Some(session) = name
                        .to_string_lossy()
                        .strip_suffix(".lock")
                        .filter(|s| s.starts_with(&prefix))
                        && shrimply_project_document::project::project_lock_owner(
                            &path.with_file_name(session),
                        )?
                        .is_some()
                    {
                        return Err("Close all branches of the project before deleting it".into());
                    }
                }
            }
            std::fs::remove_file(path).map_err(text)
        })();
        release_project_lock(path);
        result
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn destination(&self) -> Result<PathBuf, String> {
        self.remote
            .as_ref()
            .map(ProjectLink::session_path)
            .or_else(|| self.path.clone())
            .ok_or_else(|| "catalog entry has no project location".into())
    }
}

pub fn search(query: &str) -> impl Fn(&ProjectEntry) -> bool {
    let query = query.trim().to_lowercase();
    move |p| {
        query.is_empty()
            || p.name.to_lowercase().contains(&query)
            || p.tags.iter().any(|t| t.to_lowercase().contains(&query))
            || p.path
                .as_ref()
                .is_some_and(|path| path.to_string_lossy().to_lowercase().contains(&query))
            || p.remote
                .as_ref()
                .is_some_and(|link| link.server.to_lowercase().contains(&query))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn register(
    path: &Path,
    project: &shrimply_project_document::project::Project,
) -> Result<(), String> {
    register_metadata(path, &project.name, &project.tags)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn register_metadata(path: &Path, name: &str, tags: &[String]) -> Result<(), String> {
    if SharedWorkspace::open(path)?.is_some()
        || shrimply_path_core::cache_directory().is_ok_and(|cache| path.starts_with(cache))
    {
        return Ok(());
    }
    let file = shrimply_project_document::project::database_path(path).unwrap_or(path);
    shrimply_recent_projects::touch(file, name, tags)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn local_projects() -> Result<Vec<ProjectEntry>, String> {
    Ok(shrimply_recent_projects::load()?
        .into_iter()
        .filter(|entry| is_project_path(&entry.path))
        .map(|entry| ProjectEntry {
            name: entry.name,
            tags: entry.tags,
            path: Some(entry.path),
            remote: None,
            opened_at: i64::try_from(entry.opened_at).ok(),
        })
        .collect())
}

#[derive(Clone, Serialize)]
pub struct ProjectSource {
    pub url: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct ProjectCatalog {
    pub projects: Vec<ProjectEntry>,
    pub servers: Vec<ProjectSource>,
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;

    fn new_source(url: String) -> ProjectSource {
        let name = url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_owned();
        ProjectSource {
            url,
            name,
            error: None,
        }
    }

    pub fn local_catalog() -> Result<ProjectCatalog, String> {
        let prefs = shrimply_preferences_core::open_with_defaults();
        Ok(ProjectCatalog {
            projects: local_projects()?,
            servers: shrimply_preferences_core::snapshot(&prefs)
                .project_server_urls
                .into_iter()
                .map(new_source)
                .collect(),
        })
    }

    pub fn list() -> Result<ProjectCatalog, String> {
        Ok(load_remote(local_catalog()?))
    }

    pub fn list_server(server: &str) -> Result<ProjectCatalog, String> {
        let server = shrimply_preferences_core::normalize_project_server_url(server)?;
        let catalog = load_remote(ProjectCatalog {
            projects: Vec::new(),
            servers: vec![new_source(server)],
        });
        if let Some(error) = &catalog.servers[0].error {
            return Err(format!(
                "Could not list projects on {}: {error}",
                catalog.servers[0].url
            ));
        }
        Ok(catalog)
    }

    pub fn load_remote(mut catalog: ProjectCatalog) -> ProjectCatalog {
        std::thread::scope(|scope| {
            let tasks: Vec<_> = catalog
                .servers
                .iter_mut()
                .map(|source| {
                    scope.spawn(move || {
                        match ProjectClient::new(&source.url)
                            .and_then(|c| c.list_projects().map_err(text))
                        {
                            Ok((projects, name)) => {
                                if let Some(name) = name {
                                    source.name = name;
                                }
                                projects
                                    .into_iter()
                                    .map(|entry| ProjectEntry {
                                        name: entry.name,
                                        tags: Vec::new(),
                                        path: None,
                                        remote: Some(ProjectLink {
                                            server: source.url.clone(),
                                            target: crate::ProjectTarget {
                                                project_id: entry.id,
                                                branch_id: entry.branch_id,
                                                fork: entry.fork,
                                            },
                                        }),
                                        opened_at: entry.opened_at,
                                    })
                                    .collect()
                            }
                            Err(error) => {
                                tracing::warn!(server = %source.url, %error, "Could not list projects");
                                source.error = Some(error);
                                Vec::new()
                            }
                        }
                    })
                })
                .collect();
            for task in tasks {
                catalog
                    .projects
                    .extend(task.join().expect("project listing worker panicked"));
            }
        });
        catalog.projects.sort_by_cached_key(|entry| {
            (
                std::cmp::Reverse(entry.opened_at),
                entry.name.to_lowercase(),
            )
        });
        catalog
    }
}
