use panko_core::time_ticks;
use shrimply_project_document::{
    caption::{CaptionItem, markup},
    project::{CaptionTrack, Project},
};
use std::path::{Path, PathBuf};

mod ass;
mod math;
mod text;
pub use text::escape as escape_cue_text;
mod ytt;

pub(crate) const MILLIS_PER_SECOND: u32 = 1_000;
pub(crate) const CENTIS_PER_SECOND: u32 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptionFormat {
    Ytt,
    Ass,
    Srt,
    Vtt,
    Txt,
}

impl CaptionFormat {
    pub const ALL: [Self; 5] = [Self::Ytt, Self::Ass, Self::Srt, Self::Vtt, Self::Txt];

    fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::Ytt => ("YouTube captions (YTT)", "ytt"),
            Self::Ass => ("Advanced SubStation Alpha (ASS)", "ass"),
            Self::Srt => ("SubRip (SRT)", "srt"),
            Self::Vtt => ("WebVTT (VTT)", "vtt"),
            Self::Txt => ("Plain text (TXT)", "txt"),
        }
    }

    pub fn label(self) -> &'static str {
        self.info().0
    }
    pub fn extension(self) -> &'static str {
        self.info().1
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportMode {
    Merge,
    Separate,
}

#[derive(Clone, Copy, Debug)]
pub struct ExportSettings {
    pub format: CaptionFormat,
    pub mode: ExportMode,
}

pub struct CaptionOutput {
    pub path: PathBuf,
    pub content: String,
}

pub fn exportable_tracks(project: &Project) -> impl Iterator<Item = &CaptionTrack> {
    project
        .caption_tracks
        .iter()
        .filter(|track| track.enabled && track.items.iter().any(has_text))
}

fn has_text(item: &CaptionItem) -> bool {
    !markup::plain_text(&item.text).trim().is_empty()
}

pub(crate) fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Serializes all files without touching the filesystem.
pub fn prepare_export(
    project: &Project,
    path: &Path,
    settings: ExportSettings,
) -> Result<Vec<CaptionOutput>, String> {
    let mut path = path.to_path_buf();
    let ext = settings.format.extension();
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        path.set_extension(ext);
    }
    let tracks = project.caption_tracks.iter().filter(|t| t.enabled);
    let groups: Vec<(PathBuf, Vec<&CaptionItem>)> = match settings.mode {
        ExportMode::Merge => vec![(path, tracks.flat_map(|t| &t.items).collect())],
        ExportMode::Separate => tracks
            .enumerate()
            .map(|(i, t)| {
                let mut stem = path.file_stem().unwrap_or_default().to_os_string();
                stem.push(format!("-track-{}.{ext}", i + 1));
                (path.with_file_name(stem), t.items.iter().collect())
            })
            .collect(),
    };
    let mut outputs = Vec::new();
    for (path, mut items) in groups {
        items.retain(|item| has_text(item));
        if items.is_empty() {
            continue;
        }
        for item in &items {
            if time_ticks(item.start, MILLIS_PER_SECOND).is_none()
                || time_ticks(item.end, MILLIS_PER_SECOND).is_none()
                || item.end <= item.start
            {
                return Err(format!("Caption {} has an invalid time range.", item.id));
            }
            if item.text.contains('\0') {
                return Err(format!("Caption {} contains a null character.", item.id));
            }
        }
        items.sort_by_key(|item| (item.start, item.end));
        let content = match settings.format {
            CaptionFormat::Ytt => ytt::document(&items)?,
            CaptionFormat::Ass => ass::document(&items, project.canvas_size)?,
            CaptionFormat::Srt => text::document(&items, false)?,
            CaptionFormat::Vtt => text::document(&items, true)?,
            CaptionFormat::Txt => format!(
                "{}\n",
                items
                    .iter()
                    .map(|item| normalize_newlines(&markup::plain_text(&item.text)))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            ),
        };
        outputs.push(CaptionOutput { path, content });
    }
    if outputs.is_empty() {
        return Err("There are no nonempty captions on enabled tracks to export.".into());
    }
    Ok(outputs)
}

/// Writes prepared files directly. Callers must confirm replacement first.
pub fn write_export(outputs: Vec<CaptionOutput>) -> Result<Vec<PathBuf>, String> {
    let mut written = Vec::with_capacity(outputs.len());
    for CaptionOutput { path, content } in outputs {
        if let Err(error) = std::fs::write(&path, content) {
            let done: Vec<_> = written
                .iter()
                .map(|p: &PathBuf| p.display().to_string())
                .collect();
            return Err(format!(
                "Could not save {}: {error}.\nFiles already exported: {}",
                path.display(),
                if done.is_empty() {
                    "none".into()
                } else {
                    done.join("\n")
                },
            ));
        }
        written.push(path);
    }
    Ok(written)
}

pub const MOV_TEXT_HEADER: &std::ffi::CStr = c"[Script Info]\nScriptType: v4.00+\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Sans-serif,18,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n";

pub struct SubtitleSample {
    pub start: i64,
    pub end: i64,
    pub data: Vec<u8>,
}

pub fn subtitle_sample(
    item: &CaptionItem,
    prev_end: i64,
    mov_text: bool,
) -> Result<Option<SubtitleSample>, String> {
    let text = markup::plain_text(&item.text);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let start = time_ticks(item.start, MILLIS_PER_SECOND)
        .and_then(|t| i64::try_from(t).ok())
        .ok_or("Subtitle start out of range")?
        .max(prev_end);
    let end = time_ticks(item.end, MILLIS_PER_SECOND)
        .and_then(|t| i64::try_from(t).ok())
        .ok_or("Subtitle end out of range")?
        .max(start.checked_add(1).ok_or("Subtitle end out of range")?);
    let data = if mov_text {
        let len =
            u16::try_from(text.len()).map_err(|_| "MP4 subtitle text exceeds the sample limit")?;
        let mut sample = len.to_be_bytes().to_vec();
        sample.extend_from_slice(text.as_bytes());
        sample
    } else {
        escape_cue_text(&text).into_bytes()
    };

    Ok(Some(SubtitleSample { start, end, data }))
}
