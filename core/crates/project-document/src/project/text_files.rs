use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};
use shrimply_resource_pipeline::fingerprint;

use super::{AudioSource, Project, VideoItemContent};

const MAX_PATH_BYTES: usize = 240;
pub const MAX_TEXT_FILE_BYTES: usize = 256 * 1024;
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
            if text.len() > MAX_TEXT_FILE_BYTES {
                return Err(format!(
                    "project text file {path:?} exceeds {MAX_TEXT_FILE_BYTES} bytes"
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

fn move_inputs<T>(inputs: &mut BTreeMap<String, T>, prefix: &str, to: &str) {
    let moved: Vec<_> = inputs
        .extract_if(.., |key, _| key.starts_with(prefix))
        .collect();
    for (key, value) in moved {
        let name = &key[prefix.len()..];
        inputs.entry(format!("{to}::{name}")).or_insert(value);
    }
}

impl Project {
    /// Copy reflected inputs while a scene and its soundtrack are grouped.
    /// Ungrouping leaves each clip with its own last settings.
    pub fn sync_ebi_audio(&mut self, address: &super::ItemAddress) -> bool {
        let Some(video) = self.video_item(address) else {
            return false;
        };
        let (VideoItemContent::Ebi(settings), Some(group)) = (&video.content, video.group_id)
        else {
            return false;
        };
        let linked = |audio: &super::AudioItem| {
            audio.group_id == Some(group)
                && audio.file == video.file
                && audio.project_text_path() == video.project_text_path()
                && matches!(&audio.source,AudioSource::Ebi(s) if s.parameters!=settings.parameters)
        };
        let ids: Vec<_> = self
            .audio_items()
            .filter(|i| linked(i))
            .map(|i| i.id)
            .collect();
        if ids.is_empty() {
            return false;
        }
        let parameters = settings.parameters.clone();
        for audio in self.audio_items_mut().filter(|i| ids.contains(&i.id)) {
            if let AudioSource::Ebi(s) = &mut audio.source {
                s.parameters.clone_from(&parameters);
            }
        }
        true
    }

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
        let rename = |settings: &mut super::EbiItem| {
            if settings.project_file.is_some() {
                if settings.project_file.as_deref() == Some(from) {
                    settings.project_file = Some(to.clone());
                }
                move_inputs(&mut settings.parameters, &old_input_prefix, &to);
                move_inputs(&mut settings.connections, &old_input_prefix, &to);
            }
        };
        for item in self.video_items_mut() {
            if let VideoItemContent::Ebi(settings) = &mut item.content {
                rename(settings);
            }
        }
        for item in self.audio_items_mut() {
            if let AudioSource::Ebi(settings) = &mut item.source {
                rename(settings);
            }
        }
        Ok(())
    }

    pub fn validate_text_files(&self) -> Result<(), String> {
        self.text_files.validate()?;
        let video = self
            .video_items()
            .map(|i| (i.id, &i.file, i.project_text_path()));
        let audio = self
            .audio_items()
            .map(|i| (i.id, &i.file, i.project_text_path()));
        for (id, file, path) in video.chain(audio) {
            if let Some(path) = path {
                if !file.as_os_str().is_empty() {
                    return Err(format!(
                        "Ebi clip {id} has both a media path and a project file"
                    ));
                }
                if self.text_files.get(path).is_none() {
                    return Err(format!("Ebi clip {id} uses missing project file {path:?}"));
                }
            }
        }
        Ok(())
    }
}
