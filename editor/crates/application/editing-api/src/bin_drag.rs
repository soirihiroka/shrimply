use shrimply_project_document::project::active_project_path;
use std::{collections::HashSet, path::Path, sync::Arc};

/// An ordered, nonempty media selection shared by the drag, preview and import worker.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BinFiles {
    project_path: Arc<Path>,
    paths: Arc<[Box<str>]>,
}

impl BinFiles {
    pub fn new<'a>(paths: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let mut seen = HashSet::new();
        let paths: Arc<[Box<str>]> = paths
            .into_iter()
            .filter(|path| !path.is_empty() && seen.insert(*path))
            .map(Box::from)
            .collect();
        (!paths.is_empty()).then(|| Self {
            project_path: active_project_path().into(),
            paths,
        })
    }

    pub fn is_current(&self) -> bool {
        self.project_path.as_ref() == active_project_path()
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(AsRef::as_ref)
    }

    pub fn first(&self) -> &str {
        &self.paths[0]
    }
}
