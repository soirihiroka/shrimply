use panko_core::Fraction;

use super::{CanvasSize, Project, normalize_tags};

impl Project {
    pub fn with_default_tracks() -> Self {
        Self {
            video_tracks: vec![Default::default()],
            audio_tracks: vec![Default::default()],
            ..Self::default()
        }
    }
}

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
            ..Project::with_default_tracks()
        };
        project.set_video_settings(size, fps)?;
        Ok(Self(project))
    }

    pub fn into_document(self) -> Project {
        self.0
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
