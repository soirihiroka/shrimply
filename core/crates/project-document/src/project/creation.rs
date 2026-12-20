use panko_core::Fraction;

use super::{AudioTrack, CanvasSize, CaptionTrack, Project, VisualTrack, normalize_tags};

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
