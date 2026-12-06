use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};
use shrimply_resource_pipeline::fingerprint;

use super::{Project, VideoItemContent};

const MAX_PATH_BYTES: usize = 240;
const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TOTAL_BYTES: usize = 2 * 1024 * 1024;
const MAX_FILES: usize = 512;

/// Paths are case-sensitive and always use `/`, independent of the editor's filesystem.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TextFiles(Arc<BTreeMap<String, Arc<str>>>);

pub fn text_digest(text: &str) -> String {
    fingerprint::digest(text.as_bytes())
}

pub fn validate_text_path(path: &str) -> Result<(), String> {
    if path.len() > MAX_PATH_BYTES
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(format!("invalid project text path {path:?}"));
    }
    Ok(())
}

impl TextFiles {
    pub fn snapshot(&self) -> Arc<BTreeMap<String, Arc<str>>> {
        self.0.clone()
    }

    pub fn get(&self, path: &str) -> Option<&str> {
        self.0.get(path).map(AsRef::as_ref)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_ref()))
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut total = 0;
        for (path, text) in self.iter() {
            validate_text_path(path)?;
            if path
                .match_indices('/')
                .any(|(separator, _)| self.0.contains_key(&path[..separator]))
            {
                return Err(format!("project text path {path:?} is inside a file"));
            }
            if text.len() > MAX_FILE_BYTES {
                return Err(format!(
                    "project text file {path:?} exceeds {MAX_FILE_BYTES} bytes"
                ));
            }
            total += text.len();
        }
        if self.0.len() > MAX_FILES || total > MAX_TOTAL_BYTES {
            return Err(format!(
                "project text supports up to {MAX_FILES} files and {MAX_TOTAL_BYTES} bytes"
            ));
        }
        Ok(())
    }

    pub fn write(
        &mut self,
        path: String,
        text: Arc<str>,
        expected: Option<&str>,
    ) -> Result<(), String> {
        validate_text_path(&path)?;
        match expected {
            Some(digest) => {
                self.verify(&path, digest)?;
            }
            None if self.0.contains_key(&path) => {
                return Err(format!(
                    "project text file {path:?} exists; provide its digest to replace it"
                ));
            }
            None => {}
        }
        let mut candidate = self.clone();
        Arc::make_mut(&mut candidate.0).insert(path, text);
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    fn verify(&self, path: &str, expected: &str) -> Result<&Arc<str>, String> {
        validate_text_path(path)?;
        let text = self
            .0
            .get(path)
            .ok_or_else(|| format!("project text file {path:?} does not exist"))?;
        if text_digest(text) != expected {
            return Err(format!(
                "revision conflict: project text file {path:?} changed"
            ));
        }
        Ok(text)
    }

    pub fn remove(&mut self, path: &str, expected: &str) -> Result<(), String> {
        self.verify(path, expected)?;
        Arc::make_mut(&mut self.0).remove(path);
        Ok(())
    }
}

impl Project {
    pub fn move_text_file(&mut self, from: &str, to: String, expected: &str) -> Result<(), String> {
        let text = self.text_files.verify(from, expected)?.clone();
        validate_text_path(&to)?;
        let mut candidate = self.text_files.clone();
        let files = Arc::make_mut(&mut candidate.0);
        files.remove(from);
        match files.entry(to.clone()) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(text);
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                return Err(format!("project text file {to:?} exists"));
            }
        }
        candidate.validate()?;
        self.text_files = candidate;
        let old_input_prefix = format!("{from}::");
        for item in self
            .video_tracks
            .iter_mut()
            .chain(
                self.folded_sequences
                    .iter_mut()
                    .flat_map(|sequence| &mut sequence.video_tracks),
            )
            .flat_map(|track| &mut track.items)
        {
            if let VideoItemContent::Ebi(settings) = &mut item.content
                && settings.project_file.is_some()
            {
                if settings.project_file.as_deref() == Some(from) {
                    settings.project_file = Some(to.clone());
                }
                let moved_inputs: Vec<_> = settings
                    .parameters
                    .keys()
                    .filter_map(|key| {
                        key.strip_prefix(&old_input_prefix)
                            .map(|name| (key.clone(), format!("{to}::{name}")))
                    })
                    .collect();
                for (old, new) in moved_inputs {
                    let value = settings
                        .parameters
                        .remove(&old)
                        .expect("input being moved exists");
                    settings.parameters.entry(new).or_insert(value);
                }
            }
        }
        Ok(())
    }

    pub fn validate_text_files(&self) -> Result<(), String> {
        self.text_files.validate()?;
        for item in self
            .video_tracks
            .iter()
            .chain(
                self.folded_sequences
                    .iter()
                    .flat_map(|sequence| &sequence.video_tracks),
            )
            .flat_map(|track| &track.items)
        {
            if let VideoItemContent::Ebi(settings) = &item.content
                && let Some(path) = &settings.project_file
            {
                if !item.file.as_os_str().is_empty() {
                    return Err(format!(
                        "Ebi clip {} has both a media path and a project file",
                        item.id
                    ));
                }
                if self.text_files.get(path).is_none() {
                    return Err(format!(
                        "Ebi clip {} uses missing project file {path:?}",
                        item.id
                    ));
                }
            }
        }
        Ok(())
    }
}
