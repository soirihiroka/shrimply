use std::{borrow::Cow, collections::BTreeMap, path::Path, sync::Arc};

use super::{Asset, Project, TextFiles, validate_text_path};

/// How media entered the project. Its format and storage are independent.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetOrigin {
    #[default]
    Imported,
    Recording,
    Internet {
        url: String,
    },
}

impl Project {
    /// Read the manifest, registering legacy timeline references when necessary.
    pub fn indexed_assets(&self) -> Result<Cow<'_, Self>, String> {
        if self
            .timeline_assets()
            .iter()
            .any(|asset| asset.project_path().is_none())
        {
            let mut indexed = self.clone();
            indexed.index_assets()?;
            Ok(Cow::Owned(indexed))
        } else {
            Ok(Cow::Borrowed(self))
        }
    }

    pub fn project_sources(&self) -> super::ProjectSources {
        let mut assets = self.asset_files.clone();
        if !self.captured_http_assets.is_empty() {
            Arc::make_mut(&mut assets).extend(self.captured_http_assets.clone());
        }
        super::ProjectSources {
            text: self.text_files.snapshot(),
            assets,
            asset_revision: self.asset_source_revision,
            http: self.project_http_assets.clone(),
        }
    }
    /// Register legacy paths and bind each timeline reference to this project's backing.
    pub fn index_assets(&mut self) -> Result<(), String> {
        let mut files = self.asset_files.clone();
        let mut ids = self.asset_ids.clone();
        let mut paths: BTreeMap<_, _> = files
            .iter()
            .map(|(path, asset)| (asset.path().to_owned(), path.clone()))
            .collect();
        for asset in self.timeline_assets() {
            if let Some(path) = asset.project_path() {
                if !files.contains_key(path) {
                    return Err(format!("project asset {path:?} has no backing"));
                }
            } else if let std::collections::btree_map::Entry::Vacant(entry) =
                paths.entry(asset.path().to_owned())
            {
                let path = register(&mut files, &self.text_files, asset.clone())?;
                if ids.values().any(|id| *id == legacy_asset_id(&path)) {
                    let mut alternate = format!("{path}\0");
                    while ids.values().any(|id| *id == legacy_asset_id(&alternate)) {
                        alternate.push('\0');
                    }
                    Arc::make_mut(&mut ids).insert(path.clone(), legacy_asset_id(&alternate));
                }
                entry.insert(path);
            }
        }
        let recorded = self
            .video_items()
            .filter(|item| item.has_recorded_live_media())
            .map(|item| &item.file)
            .chain(
                self.audio_items()
                    .filter(|item| item.has_recorded_live_media())
                    .map(|item| &item.file),
            );
        let mut origins = self.asset_origins.clone();
        for asset in recorded {
            if let Some(path) = asset
                .project_path()
                .or_else(|| paths.get(asset.path()).map(String::as_str))
                && !origins.contains_key(path)
            {
                Arc::make_mut(&mut origins).insert(path.to_owned(), AssetOrigin::Recording);
            }
        }
        self.asset_origins = origins;
        self.asset_ids = ids;
        self.asset_files = files;
        self.bind_assets(&paths);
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
        let path = register(&mut self.asset_files, &self.text_files, asset)?;
        Arc::make_mut(&mut self.asset_ids).insert(path.clone(), uuid::Uuid::new_v4());
        Ok(path)
    }

    pub fn register_asset_with_origin(
        &mut self,
        asset: Asset,
        origin: AssetOrigin,
    ) -> Result<Asset, String> {
        let path = self.register_asset(asset.clone())?;
        Arc::make_mut(&mut self.asset_origins).insert(path.clone(), origin);
        Ok(asset.with_project_path(path))
    }

    pub fn asset_origin(&self, path: &str) -> &AssetOrigin {
        self.asset_origins
            .get(path)
            .unwrap_or(&AssetOrigin::Imported)
    }

    pub fn asset_id(&self, path: &str) -> uuid::Uuid {
        self.asset_ids
            .get(path)
            .copied()
            .unwrap_or_else(|| legacy_asset_id(path))
    }

    pub fn set_asset_original(&mut self, path: &str, original: Asset) {
        Arc::make_mut(&mut self.asset_originals).insert(path.to_owned(), original);
    }

    pub fn set_asset_import_source(
        &mut self,
        path: &str,
        source: std::path::PathBuf,
        original: Option<Asset>,
    ) {
        self.asset_import_sources
            .insert(self.asset_id(path), source);
        if let Some(original) = original {
            self.set_asset_original(path, original);
        }
    }

    pub fn insert_asset(&mut self, path: String, asset: Asset) -> Result<(), String> {
        validate_text_path(&path)?;
        if self.project_path_conflicts(&path) {
            return Err(format!("project path {path:?} is already in use"));
        }
        Arc::make_mut(&mut self.asset_ids).insert(path.clone(), uuid::Uuid::new_v4());
        Arc::make_mut(&mut self.asset_files).insert(path, asset);
        Ok(())
    }

    pub fn rename_project_file(&mut self, from: &str, to: &str) -> Result<(), String> {
        validate_text_path(to)?;
        let text = self.text_files.get(from);
        if text.is_none() && !self.asset_files.contains_key(from) {
            return Err(format!("Project file {from:?} no longer exists"));
        }
        if from == to {
            return Ok(());
        }
        if self
            .asset_files
            .keys()
            .map(String::as_str)
            .chain(self.text_files.iter().map(|(path, _)| path))
            .any(|path| path != from && paths_overlap(path, to))
        {
            return Err(format!("Project path {to:?} is already in use"));
        }
        if let Some(text) = text {
            return self.move_text_file(from, to.to_owned(), &super::text_digest(text));
        }
        let files = Arc::make_mut(&mut self.asset_files);
        let asset = files.remove(from).expect("located project file");
        files.insert(to.to_owned(), asset);
        let id = self.asset_id(from);
        let ids = Arc::make_mut(&mut self.asset_ids);
        ids.remove(from);
        ids.insert(to.to_owned(), id);
        let originals = Arc::make_mut(&mut self.asset_originals);
        if let Some(original) = originals.remove(from) {
            originals.insert(to.to_owned(), original);
        }
        let origins = Arc::make_mut(&mut self.asset_origins);
        if let Some(origin) = origins.remove(from) {
            origins.insert(to.to_owned(), origin);
        }
        self.visit_timeline_assets_mut(|asset| {
            if asset.project_path() == Some(from) {
                *asset = asset.clone().with_project_path(to);
            }
        });
        Ok(())
    }

    pub fn replace_asset_backing(
        &mut self,
        path: &str,
        asset: Asset,
        origin: AssetOrigin,
    ) -> Result<(), String> {
        let backing = Arc::make_mut(&mut self.asset_files)
            .get_mut(path)
            .ok_or_else(|| format!("Project asset {path:?} no longer exists"))?;
        *backing = asset;
        Arc::make_mut(&mut self.asset_originals).remove(path);
        Arc::make_mut(&mut self.asset_origins).insert(path.to_owned(), origin);
        self.bind_project_files();
        Ok(())
    }

    pub fn project_path_conflicts(&self, path: &str) -> bool {
        conflicts(&self.asset_files, &self.text_files, path)
    }

    pub fn bind_project_files(&mut self) {
        self.bind_assets(&BTreeMap::new());
    }

    fn bind_assets(&mut self, legacy_paths: &BTreeMap<std::path::PathBuf, String>) {
        let files = self.asset_files.clone();
        self.visit_timeline_assets_mut(|asset| {
            if let Some(path) = asset
                .project_path()
                .or_else(|| legacy_paths.get(asset.path()).map(String::as_str))
                && let Some(backing) = files.get(path)
            {
                *asset = backing.clone().with_project_path(path);
            }
        });
    }

    pub fn validate_asset_files(&self) -> Result<(), String> {
        if let Some(path) = self
            .asset_origins
            .keys()
            .chain(self.asset_ids.keys())
            .chain(self.asset_originals.keys())
            .find(|path| !self.asset_files.contains_key(*path))
        {
            return Err(format!("project asset metadata {path:?} has no backing"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for (path, asset) in self.asset_files.iter() {
            validate_text_path(path)?;
            if !ids.insert(self.asset_id(path)) {
                return Err(format!("project file {path:?} has a duplicate asset ID"));
            }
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
        for (path, original) in self.asset_originals.iter() {
            if original.project_path().is_some() || original.path().as_os_str().is_empty() {
                return Err(format!(
                    "project file {path:?} needs an original storage backing"
                ));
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

fn legacy_asset_id(path: &str) -> uuid::Uuid {
    let digest = shrimply_resource_pipeline::fingerprint::digest_bytes(path.as_bytes());
    uuid::Uuid::from_bytes(digest[..16].try_into().expect("SHA-256 contains 32 bytes"))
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
