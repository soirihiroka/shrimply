#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

use panko_core::Fraction;

use super::{AudioTrack, CanvasSize, CaptionTrack, Project, VisualTrack, normalize_tags};

#[cfg(not(target_arch = "wasm32"))]
use super::{history, with_project_extension};

pub struct NewProject(Project);

impl NewProject {
    pub fn from_settings(
        name: &str,
        size: CanvasSize,
        fps: Fraction,
        tags: &[String],
    ) -> Result<Self, String> {
        let mut project = Project {
            name: project_name(name)?,
            tags: normalize_tags(tags),
            ..Project::default()
        };
        project.set_video_settings(size, fps)?;
        project.caption_tracks.push(CaptionTrack::default());
        project.video_tracks.push(VisualTrack::default());
        project.audio_tracks.push(AudioTrack::default());
        Ok(Self(project))
    }

    pub fn into_document(self) -> Project {
        self.0
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn write(self, path: PathBuf, replace: bool) -> Result<PathBuf, String> {
        let path = with_project_extension(path);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "could not create project directory {}: {error}",
                    parent.display()
                )
            })?;
        }
        if replace {
            history::create_project_file(&path, &self.0)?;
        } else {
            history::create_new_project_file(&path, &self.0)?;
        }
        Ok(path)
    }
}

pub fn filename_stem(name: &str) -> String {
    name.trim()
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            character => character,
        })
        .collect()
}

fn project_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("project name cannot be empty".into());
    }
    Ok(name.into())
}
