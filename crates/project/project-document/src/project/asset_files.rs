use std::{collections::BTreeMap, path::Path, sync::Arc};

use super::{Asset, Project, TextFiles, validate_text_path};

impl Project {
    pub fn project_sources(&self) -> super::ProjectSources {
        super::ProjectSources {
            text: self.text_files.snapshot(),
            assets: self.asset_files.clone(),
        }
    }
    /// Register legacy paths and bind each timeline reference to this project's backing.
    pub fn index_assets(&mut self) -> Result<(), String> {
        let mut files = self.asset_files.clone();
        let mut paths: BTreeMap<_, _> = files
            .iter()
            .map(|(path, asset)| (asset.path().to_owned(), path.clone()))
            .collect();
        let mut result = Ok(());
        let text = self.text_files.clone();
        self.visit_timeline_assets_mut(|asset| {
            if result.is_err() || asset.path().as_os_str().is_empty() {
                return;
            }
            result = (|| {
                let source = asset.path().to_owned();
                let path: &str = if let Some(path) = asset.project_path() {
                    path
                } else if let Some(path) = paths.get(&source) {
                    path
                } else {
                    let path = register(&mut files, &text, asset.clone())?;
                    paths.entry(source).or_insert(path)
                };
                let backing = files
                    .get(path)
                    .ok_or_else(|| format!("project asset {path:?} has no backing"))?;
                *asset = backing.clone().with_project_path(path);
                Ok(())
            })();
        });
        result?;
        self.asset_files = files;
        Ok(())
    }

    pub fn register_asset(&mut self, asset: Asset) -> Result<String, String> {
        if let Some((path, _)) = self
            .asset_files
            .iter()
            .find(|(_, existing)| *existing == &asset)
        {
            return Ok(path.clone());
        }
        register(&mut self.asset_files, &self.text_files, asset)
    }

    pub fn insert_asset(&mut self, path: String, asset: Asset) -> Result<(), String> {
        validate_text_path(&path)?;
        if self.project_path_conflicts(&path) {
            return Err(format!("project path {path:?} is already in use"));
        }
        Arc::make_mut(&mut self.asset_files).insert(path, asset);
        Ok(())
    }

    pub fn project_path_conflicts(&self, path: &str) -> bool {
        conflicts(&self.asset_files, &self.text_files, path)
    }

    pub fn bind_project_files(&mut self) {
        let files = self.asset_files.clone();
        self.visit_timeline_assets_mut(|asset| {
            if let Some(path) = asset.project_path()
                && let Some(backing) = files.get(path)
            {
                *asset = backing.clone().with_project_path(path);
            }
        });
    }

    pub fn validate_asset_files(&self) -> Result<(), String> {
        for (path, asset) in self.asset_files.iter() {
            validate_text_path(path)?;
            if asset.project_path().is_some() || asset.path().as_os_str().is_empty() {
                return Err(format!("project file {path:?} needs a storage backing"));
            }
            if self
                .text_files
                .iter()
                .any(|(text, _)| paths_overlap(text, path))
                || path
                    .match_indices('/')
                    .any(|(index, _)| self.asset_files.contains_key(&path[..index]))
            {
                return Err(format!("project path {path:?} overlaps another file"));
            }
        }
        for asset in self.timeline_assets() {
            if let Some(path) = asset.project_path()
                && !self.asset_files.contains_key(path)
            {
                return Err(format!("project media reference {path:?} has no backing"));
            }
        }
        Ok(())
    }
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a == b
        || a.strip_prefix(b)
            .is_some_and(|suffix| suffix.starts_with('/'))
        || b.strip_prefix(a)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

fn conflicts(files: &BTreeMap<String, Asset>, text: &TextFiles, path: &str) -> bool {
    files.keys().any(|existing| paths_overlap(existing, path))
        || text
            .iter()
            .any(|(existing, _)| paths_overlap(existing, path))
}

fn register(
    files: &mut Arc<BTreeMap<String, Asset>>,
    text: &TextFiles,
    asset: Asset,
) -> Result<String, String> {
    let name = asset
        .path()
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let clean = |part: &str| {
        part.chars()
            .take(40)
            .map(|ch| {
                if ch.is_control() || matches!(ch, '\\' | ':') {
                    '_'
                } else {
                    ch
                }
            })
            .collect::<String>()
    };
    let stem = Path::new(name.as_ref())
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|stem| !stem.is_empty())
        .map_or_else(|| "asset".to_owned(), clean);
    let extension = Path::new(name.as_ref())
        .extension()
        .and_then(|value| value.to_str())
        .map(clean);
    let directory = (1..)
        .map(|index| {
            if index == 1 {
                "media".to_owned()
            } else {
                format!("media-{index}")
            }
        })
        .find(|directory| text.get(directory).is_none() && !files.contains_key(directory))
        .expect("at least one media directory is available");
    for suffix in 1.. {
        let name = if suffix == 1 {
            stem.clone()
        } else {
            format!("{stem}-{suffix}")
        };
        let path = match &extension {
            Some(extension) => format!("{directory}/{name}.{extension}"),
            None => format!("{directory}/{name}"),
        };
        if !conflicts(files, text, &path) {
            validate_text_path(&path)?;
            Arc::make_mut(files).insert(path.clone(), asset);
            return Ok(path);
        }
    }
    unreachable!()
}
