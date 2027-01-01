#[cfg(not(target_arch = "wasm32"))]
use hashbrown::HashMap;
#[cfg(not(target_arch = "wasm32"))]
mod av;
#[cfg(not(target_arch = "wasm32"))]
pub mod interchange;
#[cfg(not(target_arch = "wasm32"))]
mod remux;
#[cfg(not(target_arch = "wasm32"))]
mod staging;
#[cfg(not(target_arch = "wasm32"))]
pub use staging::{StagedSource, stage_source};
#[cfg(test)]
mod ebi_tests;
#[cfg(test)]
mod portable_tests;
#[cfg(not(target_arch = "wasm32"))]
pub use av::video_dimensions;
#[cfg(not(target_arch = "wasm32"))]
pub use interchange::{image_kind, image_reference, interchange_path, save_interchange_project};
#[cfg(not(target_arch = "wasm32"))]
pub use remux::remux;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock, Weak};

use panko::UVec2;
use panko_core::Fraction;
use shrimply_asset::{LayeredFormat, media_extension};
use shrimply_project_document::CanvasSize;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_resource_pipeline::process::ProcessTask;

use shrimply_project_document::project::{
    Asset, AssetSnapshot, AudioItem, AudioRole, CaptionItem, KritaMode, LayerVisibility,
    LayeredImageItem, Project, RepeatStrategy, ResolvedTransform, Time, VideoItem,
    VideoItemContent, VisualModifier,
};
use shrimply_project_document::timeline_search;
use shrimply_property_model::timeline_value::*;
use shrimply_visual_modifiers::{ModifierEffect, scene_3d::Scene3dModifierEffect};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_modifiers::{RasterModifierEffect, color_grading::ColorGradingTransfer};

use shrimply_timeline_edit::{ItemKey, TrackKind, insert_sorted, next_group_id};

#[cfg(not(target_arch = "wasm32"))]
type Inspection = ProcessTask<Arc<MediaInfo>>;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct InspectionKey {
    path: PathBuf,
    canvas_width: u32,
    canvas_height: u32,
    default_visual_duration_nanos: i128,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileKind {
    Visual(VisualMediaKind),
    Audio,
    Vtt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualMediaKind {
    Video,
    Image,
    AnimatedImage,
    Gif,
    Svg,
    Asciinema,
    Pdf,
    Manim,
    Ebi,
    Blender,
    LayeredImage,
    Obj,
    Gaussian,
}

#[derive(Clone)]
pub struct MediaInfo {
    pub source: Asset,
    pub snapshot: AssetSnapshot,
    pub project_file: Option<String>,
    pub duration: Time,
    pub video_streams: usize,
    pub audio_streams: usize,
    pub audio_role: AudioRole,
    pub visual_kind: Option<VisualMediaKind>,
    pub video_sizes: Vec<UVec2>,
    pub video_fps: Option<Fraction>,
    pub layered_image_layers: Vec<LayerVisibility>,
    pub caption_cues: Vec<VttCue>,
}

#[cfg(target_arch = "wasm32")]
pub fn inspect_audio_role(source: &Asset) -> AudioRole {
    shrimply_media_info::inspect(source)
        .map(|info| audio_role(&info))
        .unwrap_or_default()
}

/// Infer a starting role once per import. Tagged speech often has cover art too.
fn audio_role(info: &shrimply_media_info::FileInfo) -> AudioRole {
    let tags = &info.common_tags;
    let spoken = tags.genre.as_deref().is_some_and(|genre| {
        let genre = genre.to_ascii_lowercase();
        [
            "podcast",
            "audiobook",
            "audio book",
            "speech",
            "spoken word",
        ]
        .iter()
        .any(|kind| genre.contains(kind))
    }) || info.tags.iter().any(|tag| match tag.key.as_str() {
        "FlagPodcast" => matches!(tag.value.as_str(), "1" | "true"),
        "PodcastUrl" | "PodcastGlobalUniqueId" => !tag.value.trim().is_empty(),
        _ => false,
    });
    let credited = [tags.artist.as_deref(), tags.album_artist.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .any(|name| {
            !name.is_empty()
                && !name.eq_ignore_ascii_case("unknown")
                && !name.eq_ignore_ascii_case("unknown artist")
        });
    let artwork = !info.artwork.is_empty()
        || info
            .streams
            .iter()
            .any(|s| s.disposition.contains("ATTACHED_PIC"));
    let album_track = tags
        .album
        .as_deref()
        .is_some_and(|name| !name.trim().is_empty())
        && tags.track.is_some_and(|n| n > 0);
    if credited && (artwork || album_track) && !spoken {
        AudioRole::Background
    } else {
        AudioRole::Primary
    }
}

impl MediaInfo {
    fn new(source: Asset, snapshot: AssetSnapshot, duration: Time) -> Self {
        Self {
            source,
            snapshot,
            project_file: None,
            duration,
            video_streams: 0,
            audio_streams: 0,
            audio_role: AudioRole::Primary,
            visual_kind: None,
            video_sizes: Vec::new(),
            video_fps: None,
            layered_image_layers: Vec::new(),
            caption_cues: Vec::new(),
        }
    }

    fn single_visual(
        source: Asset,
        snapshot: AssetSnapshot,
        duration: Time,
        kind: VisualMediaKind,
        size: UVec2,
    ) -> Self {
        Self {
            visual_kind: Some(kind),
            video_streams: 1,
            video_sizes: vec![size],
            ..Self::new(source, snapshot, duration)
        }
    }
}

fn clamped_canvas(canvas_size: CanvasSize) -> UVec2 {
    UVec2::new(canvas_size.width.max(1), canvas_size.height.max(1))
}

#[derive(Default)]
pub struct ImportResult {
    pub selection: Vec<ItemKey>,
    pub video: bool,
    pub audio: bool,
    pub captions: bool,
}

impl ImportResult {
    pub fn append(&mut self, next: Self) {
        self.selection.extend(next.selection);
        self.video |= next.video;
        self.audio |= next.audio;
        self.captions |= next.captions;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn approve_inspection(path: &Path) -> Result<(), String> {
    if matches!(
        file_kind(path),
        Some(FileKind::Visual(
            VisualMediaKind::Manim | VisualMediaKind::Blender
        ))
    ) {
        shrimply_trust::approve_import(vec![path.to_owned()])?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn request_inspection(
    path: PathBuf,
    canvas_size: CanvasSize,
    default_visual_duration: Time,
) -> Arc<Inspection> {
    static ACTIVE: OnceLock<Mutex<HashMap<InspectionKey, Weak<Inspection>>>> = OnceLock::new();
    const MAX_INSPECTION_CACHE: usize = 256;
    type InspectionCache = (
        HashMap<InspectionKey, Arc<MediaInfo>>,
        std::collections::VecDeque<InspectionKey>,
    );
    static CACHE: OnceLock<Mutex<InspectionCache>> = OnceLock::new();
    let key = InspectionKey {
        path,
        canvas_width: canvas_size.width,
        canvas_height: canvas_size.height,
        default_visual_duration_nanos: default_visual_duration.as_nanos_i128(),
    };
    let mut active = ACTIVE
        .get_or_init(Mutex::default)
        .lock()
        .expect("active inspections poisoned");
    if let Some(job) = active.get(&key).and_then(Weak::upgrade)
        && !job.has_result()
    {
        return job;
    }
    if active.len() == active.capacity() {
        active.retain(|_, job| job.strong_count() != 0);
    }
    let request = key.clone();
    let job = Arc::new(shrimply_dependency_queue::enqueue_setup(
        "Inspect imported media",
        move |_| {
            approve_inspection(&request.path)?;
            let cache = CACHE.get_or_init(Mutex::default);
            let reusable = file_kind(&request.path) != Some(FileKind::Visual(VisualMediaKind::Ebi));
            if reusable {
                let cached = cache
                    .lock()
                    .expect("inspection cache poisoned")
                    .0
                    .get(&request)
                    .cloned();
                if let Some(info) = cached
                    && info.snapshot.verify_current().is_ok()
                {
                    return Ok(info);
                }
            }
            let info = Arc::new(inspect(
                request.path.clone(),
                canvas_size,
                default_visual_duration,
            )?);
            if reusable && !shrimply_dependency_queue::pending() {
                let mut guard = cache.lock().expect("inspection cache poisoned");
                if guard.0.insert(request.clone(), info.clone()).is_none() {
                    guard.1.push_back(request.clone());
                    while guard.0.len() > MAX_INSPECTION_CACHE {
                        if let Some(old) = guard.1.pop_front() {
                            guard.0.remove(&old);
                        } else {
                            break;
                        }
                    }
                }
            }
            Ok(info)
        },
    ));
    active.insert(key, Arc::downgrade(&job));
    job
}

pub fn bin_file_accepts_source(previous: &Path, source: &Path) -> bool {
    match file_kind(previous) {
        Some(previous) => Some(previous) == file_kind(source),
        None => match (previous.extension(), source.extension()) {
            (Some(previous), Some(source)) => previous.eq_ignore_ascii_case(source),
            (None, None) => true,
            _ => false,
        },
    }
}

pub fn file_kind(path: &Path) -> Option<FileKind> {
    use VisualMediaKind::*;
    let extension = media_extension(path)?;
    if ebi_lang::is_source_extension(extension) {
        return Some(FileKind::Visual(Ebi));
    }
    // .ts and .mts can also be TypeScript. Only offer binary streams as video.
    #[cfg(not(target_arch = "wasm32"))]
    if (extension.eq_ignore_ascii_case("ts") || extension.eq_ignore_ascii_case("mts"))
        && path.is_file()
    {
        use std::io::Read;
        let mut bytes = [0; 512];
        if let Ok(n) = fs::File::open(path).and_then(|mut file| file.read(&mut bytes))
            && !bytes[..n].contains(&0)
            && std::str::from_utf8(&bytes[..n])
                .err()
                .is_none_or(|error| error.error_len().is_none())
        {
            return None;
        }
    }
    Some(match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "mxf" | "avi" | "mpg" | "mpeg" | "ts" | "m2ts"
        | "mts" | "ogv" | "flv" | "wmv" | "asf" | "nut" | "dv" | "3gp" | "3g2" | "apng"
        | "braw" | "r3d" => FileKind::Visual(Video),
        "gif" => FileKind::Visual(Gif),
        "svg" => FileKind::Visual(Svg),
        "cast" => FileKind::Visual(Asciinema),
        "pdf" => FileKind::Visual(Pdf),
        "py" => FileKind::Visual(Manim),
        #[cfg(not(target_arch = "wasm32"))]
        "blend" if shrimply_blender::SUPPORTED => FileKind::Visual(Blender),
        "obj" | "glb" | "gltf" | "vrm" | "fbx" | "usd" | "usda" | "usdc" | "usdz" => {
            FileKind::Visual(Obj)
        }
        "ply" => FileKind::Visual(Gaussian),
        "vtt" | "srt" => FileKind::Vtt,
        // TIFF and EXR start as raster files until inspection finds multiple layers.
        extension if ika::image::RASTER_EXTENSIONS.contains(&extension) => FileKind::Visual(Image),
        extension if LayeredFormat::from_extension(extension).is_some() => {
            FileKind::Visual(LayeredImage)
        }
        "aac" | "aiff" | "aif" | "alac" | "flac" | "m4a" | "mp3" | "ogg" | "opus" | "wav" => {
            FileKind::Audio
        }
        _ => return None,
    })
}

#[cfg(target_arch = "wasm32")]
pub struct BrowserSources(pub shrimply_project_document::ProjectSources);

#[cfg(target_arch = "wasm32")]
impl BrowserSources {
    fn asset(&self, path: &str) -> Result<&Asset, String> {
        if let Some(asset) = self.0.assets.get(path) {
            return Ok(asset);
        }
        let name = path.strip_prefix("ebi/").unwrap_or(path);
        self.0
            .assets
            .get(&format!("media/{name}"))
            .ok_or_else(|| format!("Missing project resource {path:?}"))
    }
}

#[cfg(target_arch = "wasm32")]
impl ebi_lang::Sources for BrowserSources {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        if let Some(text) = self.0.text.get(path) {
            return Ok(text.as_bytes().to_vec());
        }
        let asset = self.asset(path)?;
        if let Some(bytes) = asset.browser_media::<Vec<u8>>() {
            return Ok(bytes.clone());
        }
        if !asset.has_bound_reader() {
            return Err(format!(
                "Project resource {path:?} is not available as bytes"
            ));
        }
        asset.snapshot()?.read_bounded(64 * 1024 * 1024)
    }

    fn open_video(&self, path: &str) -> Result<ika::video::Source, String> {
        self.asset(path)?
            .browser_media::<ika::video::Source>()
            .cloned()
            .ok_or_else(|| format!("Missing project video {path:?}"))
    }
}

pub fn inspect_project_ebi(
    project: &shrimply_project_document::project::Project,
    entry: &str,
    default_visual_duration: Time,
) -> Result<MediaInfo, String> {
    let (snapshot, sources) = project_ebi_source(project, entry)?;
    let report = ebi_report(
        entry,
        &sources,
        project.canvas_size,
        default_visual_duration,
    )?;
    ebi_info(
        snapshot,
        Some(entry),
        project.canvas_size,
        default_visual_duration,
        report,
    )
}

pub fn inspect_project_ebi_bundle(
    project: &shrimply_project_document::project::Project,
    entry: &str,
    default_duration: Time,
) -> Result<(MediaInfo, Vec<String>), String> {
    let (snapshot, sources) = project_ebi_source(project, entry)?;
    ebi_bundle(
        snapshot,
        entry,
        &sources,
        project.canvas_size,
        default_duration,
    )
}

pub fn project_ebi_source(
    project: &shrimply_project_document::project::Project,
    entry: &str,
) -> Result<(AssetSnapshot, impl ebi_lang::Sources), String> {
    use shrimply_project_document::project::validate_text_path;

    validate_text_path(entry)?;
    if !Path::new(entry)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(ebi_lang::is_source_extension)
    {
        return Err(format!("{entry:?} needs an Ebi source extension"));
    }
    let sources = project.project_sources();
    let asset = sources.project_file(entry)?;
    #[cfg(target_arch = "wasm32")]
    let sources = BrowserSources(sources);
    Ok((asset.snapshot()?, sources))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn inspect_ebi_bundle(
    source: &Path,
    root: &Path,
    project: &shrimply_project_document::project::Project,
    default_duration: Time,
) -> Result<(MediaInfo, Vec<String>), String> {
    let canvas_size = project.canvas_size;
    let entry = source
        .strip_prefix(root)
        .map_err(|_| format!("{} is outside the Ebi import root", source.display()))?
        .to_str()
        .ok_or("Ebi source path must be UTF-8")?
        .replace('\\', "/");
    let sources =
        ebi_lang::FileSources::new(root)?.with_project_http(project.project_http_assets.clone());
    let snapshot = Asset::new(source).snapshot()?;
    ebi_bundle(snapshot, &entry, &sources, canvas_size, default_duration)
}

fn ebi_bundle(
    snapshot: AssetSnapshot,
    entry: &str,
    sources: &dyn ebi_lang::Sources,
    canvas_size: CanvasSize,
    default_duration: Time,
) -> Result<(MediaInfo, Vec<String>), String> {
    let report = ebi_report(entry, sources, canvas_size, default_duration)?;
    let mut paths: Vec<_> = report
        .dependencies
        .keys()
        .map(|path| ebi_lang::source::dependency_path(path))
        .filter(|path| shrimply_project_document::project::validate_text_path(path).is_ok())
        .map(str::to_owned)
        .collect();
    paths.push(entry.to_owned());
    paths.sort();
    paths.dedup();
    let info = ebi_info(snapshot, Some(entry), canvas_size, default_duration, report)?;
    Ok((info, paths))
}

fn ebi_report(
    entry: &str,
    sources: &dyn ebi_lang::Sources,
    canvas_size: CanvasSize,
    default_duration: Time,
) -> Result<ebi_lang::DurationReport, String> {
    let mut engine = ebi_lang::Engine::default();
    engine.viewport.width = canvas_size.width.max(1);
    engine.viewport.height = canvas_size.height.max(1);
    let evaluate = |engine: &mut ebi_lang::Engine| {
        engine
            .prepare(entry, sources, &Default::default())
            .and_then(ebi_lang::DurationReport::from_prepared)
    };
    evaluate(&mut engine)
        .or_else(|error| {
            if error.code != "S138" {
                return Err(error);
            }
            engine.available_duration = Some(default_duration.seconds);
            evaluate(&mut engine)
        })
        .map_err(|error| error.to_string())
}

fn ebi_info(
    snapshot: AssetSnapshot,
    project_file: Option<&str>,
    canvas_size: CanvasSize,
    default_visual_duration: Time,
    report: ebi_lang::DurationReport,
) -> Result<MediaInfo, String> {
    snapshot.verify_current()?;
    let duration = Time {
        seconds: if report.indefinite {
            report.duration.max(default_visual_duration.seconds)
        } else if report.duration > Fraction::from(0) {
            report.duration
        } else {
            default_visual_duration.seconds
        },
    };
    if project_file.is_none() {
        shrimply_project_document::source_events::publish_import(
            snapshot.path(),
            canvas_size,
            shrimply_project_document::source_events::Events {
                duration,
                natural_duration: report.natural_duration().map(|seconds| Time { seconds }),
                index: report.event_index.clone(),
            },
        );
    }
    let mut info = MediaInfo::single_visual(
        if project_file.is_some() {
            Asset::default()
        } else {
            snapshot.asset().clone()
        },
        snapshot,
        duration,
        VisualMediaKind::Ebi,
        clamped_canvas(canvas_size),
    );
    if report.has_audio {
        info.audio_streams = 1;
        if !report.has_layers {
            info.video_streams = 0;
            info.video_sizes.clear();
        }
    }
    info.project_file = project_file.map(str::to_owned);
    info.video_fps = Some(report.viewport.rate);
    Ok(info)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn inspect(
    path: PathBuf,
    canvas_size: CanvasSize,
    default_visual_duration: Time,
) -> Result<MediaInfo, String> {
    inspect_asset(Asset::new(path), canvas_size, default_visual_duration)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pdf_page_sizes(snapshot: &AssetSnapshot) -> Result<Vec<UVec2>, String> {
    shrimply_pdf::page_sizes(snapshot.read()?).map(|pages| {
        pages
            .into_iter()
            .map(|page| UVec2::new(page.width, page.height))
            .collect()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn inspect_asset(
    source: Asset,
    canvas_size: CanvasSize,
    default_visual_duration: Time,
) -> Result<MediaInfo, String> {
    let snapshot = source.snapshot()?;
    let path = snapshot.path();
    let file_kind = file_kind(path).ok_or_else(|| "unsupported file type".to_string())?;
    let file_kind = if media_extension(path).is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        && ika::image::is_animated_png(std::io::BufReader::new(
            snapshot.open_reader().map_err(|error| error.to_string())?,
        )) {
        FileKind::Visual(VisualMediaKind::Video)
    } else if file_kind == FileKind::Visual(VisualMediaKind::Image)
        && shrimply_layered_image_parser::is_layered_raster(&snapshot)?
    {
        FileKind::Visual(VisualMediaKind::LayeredImage)
    } else {
        file_kind
    };
    match file_kind {
        FileKind::Visual(VisualMediaKind::Ebi) => {
            let parent = path.parent().unwrap_or(Path::new("."));
            let entry = path
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or("Ebi filename must be UTF-8")?;
            let sources = ebi_lang::FileSources::new(parent)?;
            let report = ebi_report(entry, &sources, canvas_size, default_visual_duration)?;
            ebi_info(snapshot, None, canvas_size, default_visual_duration, report)
        }
        FileKind::Vtt => {
            let caption_cues = parse_vtt_contents(&snapshot.read_to_string()?);
            let duration = caption_cues
                .iter()
                .map(|cue| cue.end)
                .max()
                .ok_or_else(|| format!("{} has no VTT cues", path.display()))?;
            snapshot.verify_current()?;
            let mut info = MediaInfo::new(source, snapshot, duration);
            info.caption_cues = caption_cues;
            Ok(info)
        }
        FileKind::Visual(kind @ (VisualMediaKind::Manim | VisualMediaKind::Blender)) => {
            shrimply_trust::require(path)?;
            let duration = match kind {
                VisualMediaKind::Blender => Time {
                    seconds: shrimply_blender::file_duration(path)?,
                },
                _ => default_visual_duration,
            };
            snapshot.verify_current()?;
            Ok(MediaInfo::single_visual(
                source,
                snapshot,
                duration,
                kind,
                clamped_canvas(canvas_size),
            ))
        }
        FileKind::Visual(
            kind @ (VisualMediaKind::Image | VisualMediaKind::Svg | VisualMediaKind::Gif),
        ) => {
            use ika::media::{self, animation::Animation};
            let bytes = snapshot.read_bounded(media::MAX_SOURCE_BYTES)?;
            let (visual_kind, [width, height], duration, video_fps) =
                if let Some(mut animation) = Animation::probe(&bytes)? {
                    let actual = if animation.is_gif() {
                        VisualMediaKind::Gif
                    } else {
                        VisualMediaKind::AnimatedImage
                    };
                    if !matches!(
                        (kind, actual),
                        (VisualMediaKind::Gif, VisualMediaKind::Gif)
                            | (VisualMediaKind::Image, VisualMediaKind::AnimatedImage)
                    ) {
                        return Err(format!(
                            "{} contents do not match its image type",
                            path.display()
                        ));
                    }
                    animation.frame_at(Time::ZERO)?;
                    (
                        actual,
                        animation.dimensions(),
                        animation.duration,
                        Some(animation.average_frame_rate()),
                    )
                } else {
                    let prepared = media::prepare(&bytes)?;
                    if !matches!(
                        (kind, prepared.kind()),
                        (VisualMediaKind::Image, media::Kind::Bitmap)
                            | (VisualMediaKind::Svg, media::Kind::Svg)
                    ) {
                        return Err(format!(
                            "{} contents do not match its image type",
                            path.display()
                        ));
                    }
                    (kind, prepared.dimensions(), default_visual_duration, None)
                };
            snapshot.verify_current()?;
            let mut info = MediaInfo::single_visual(
                source,
                snapshot,
                duration,
                visual_kind,
                UVec2::new(width, height),
            );
            info.video_fps = video_fps;
            Ok(info)
        }
        FileKind::Visual(VisualMediaKind::Asciinema) => {
            let bytes = snapshot.read_bounded(ika::media::MAX_SOURCE_BYTES)?;
            let recording = ika::asciinema::Recording::parse(&bytes)?;
            let [w, h] =
                ika::asciinema::natural_size(&recording, &ika::asciinema::Style::default());
            let duration = Time {
                seconds: recording.duration_fraction(),
            };
            snapshot.verify_current()?;
            Ok(MediaInfo::single_visual(
                source,
                snapshot,
                duration,
                VisualMediaKind::Asciinema,
                UVec2::new(w.round().max(1.0) as u32, h.round().max(1.0) as u32),
            ))
        }
        FileKind::Visual(VisualMediaKind::Pdf) => {
            let pages = pdf_page_sizes(&snapshot)?;
            let first = *pages
                .first()
                .expect("PDF inspection requires at least one page");
            snapshot.verify_current()?;
            Ok(MediaInfo::single_visual(
                source,
                snapshot,
                default_visual_duration,
                VisualMediaKind::Pdf,
                first,
            ))
        }
        FileKind::Visual(VisualMediaKind::LayeredImage) => {
            let image = shrimply_layered_image_parser::load(&snapshot)?;
            let mut info = MediaInfo::single_visual(
                source,
                snapshot,
                default_visual_duration,
                VisualMediaKind::LayeredImage,
                UVec2::new(image.width, image.height),
            );
            if let Some(animation) = image.animation {
                info.duration = animation.duration();
                info.video_fps = Some(animation.fps());
            }
            info.layered_image_layers = image
                .entries
                .into_iter()
                .map(|entry| LayerVisibility {
                    id: uuid::Uuid::new_v4(),
                    path: entry.path,
                    visibility: None,
                    transform: None,
                })
                .collect();
            Ok(info)
        }
        FileKind::Visual(kind @ (VisualMediaKind::Obj | VisualMediaKind::Gaussian)) => {
            if kind == VisualMediaKind::Gaussian {
                shrimply_3dgs::RenderSession::load(&source)
                    .map_err(|error| format!("could not parse {}: {error}", path.display()))?;
                snapshot.verify_current()?;
            } else {
                ika_3d::load_model(&snapshot)?;
            }
            Ok(MediaInfo::single_visual(
                source,
                snapshot,
                default_visual_duration,
                kind,
                clamped_canvas(canvas_size),
            ))
        }
        _ => {
            let mut info = av::inspect(source, snapshot, file_kind)?;
            // A valid stream can lack both container and stream timestamps.
            if info.duration <= Time::ZERO {
                info.duration = default_visual_duration;
            }
            Ok(info)
        }
    }
}

pub fn import_range(project: &Project, start: Time, duration: Time) -> (Time, Time) {
    let step = project.frame_step();
    let start = start.max(Time::ZERO).snapped(step);
    let end = start
        .saturating_add(duration)
        .snapped(step)
        .max(start.saturating_add(step));
    (start, end)
}

pub fn apply_media_to_tracks(
    project: &mut Project,
    info: &MediaInfo,
    kind: TrackKind,
    track_indices: &[usize],
    start: Time,
) -> Result<ImportResult, String> {
    let (start, end) = import_range(project, start, info.duration);
    match kind {
        TrackKind::Caption if !info.caption_cues.is_empty() => {
            apply_vtt_cues_to_tracks(project, &info.caption_cues, track_indices, start)
        }
        TrackKind::Video => apply_video_to_tracks(project, info, track_indices, start, end),
        TrackKind::Audio => apply_audio_to_tracks(project, info, track_indices, start, end),
        TrackKind::Comment => {
            Err("visual and media files cannot be imported to comment tracks".to_string())
        }
        TrackKind::Caption => {
            Err("visual and media files cannot be imported to caption tracks".to_string())
        }
    }
}

pub fn apply_vtt_cues_to_tracks(
    project: &mut Project,
    cues: &[VttCue],
    track_indices: &[usize],
    start: Time,
) -> Result<ImportResult, String> {
    if cues.is_empty() {
        return Err("file has no VTT cues".into());
    }
    let step = project.frame_step();
    let start = start.max(Time::ZERO).snapped(step);
    let mut ranges = cues
        .iter()
        .map(|cue| {
            let cue_start = start.saturating_add(cue.start).snapped(step);
            let cue_end = start
                .saturating_add(cue.end)
                .snapped(step)
                .max(cue_start.saturating_add(step));
            (cue_start, cue_end, &cue.text)
        })
        .collect::<Vec<_>>();
    ranges.sort_by_key(|(start, end, _)| (*start, *end));
    if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err("VTT cues overlap on the project frame grid; a single caption track cannot contain overlapping cues".into());
    }

    for &track_index in track_indices {
        let Some(track) = project.caption_tracks.get(track_index) else {
            return Err(format!("caption track {} does not exist", track_index + 1));
        };
        for &(item_start, item_end, _) in &ranges {
            if timeline_search::collides(&track.items, item_start, item_end) {
                return Err(format!(
                    "VTT import collides with caption track {}",
                    track_index + 1
                ));
            }
        }
    }

    let mut selection = Vec::new();
    let group_id = (track_indices.len() > 1).then(|| next_group_id(project));
    for &track_index in track_indices {
        let Some(track) = project.caption_tracks.get_mut(track_index) else {
            continue;
        };
        for &(item_start, item_end, text) in &ranges {
            let mut item = CaptionItem::new(item_start, item_end, text.clone());
            item.group_id = group_id;
            let item_index = insert_sorted(&mut track.items, item);
            selection.push(ItemKey {
                kind: TrackKind::Caption,
                track_index,
                item_index,
            });
        }
    }

    Ok(ImportResult {
        selection,
        video: false,
        audio: false,
        captions: true,
    })
}

pub fn vtt_ranges(cues: &[VttCue]) -> Vec<(Time, Time)> {
    cues.iter().map(|cue| (cue.start, cue.end)).collect()
}

impl MediaInfo {
    pub fn video_item(
        &self,
        canvas: CanvasSize,
        stream: usize,
        range: std::ops::Range<Time>,
        group_id: Option<u64>,
    ) -> VideoItem {
        let mut item = VideoItem {
            start: range.start,
            end: range.end,
            source_duration: self.duration,
            repeat_strategy: repeat_strategy_for_import(self),
            modifiers: modifiers_for_import(self),
            content: video_content_for_import(self),
            group_id,
            track_id: stream as u32,
            file: self.source.clone(),
            ..Default::default()
        };
        configure_video_item(&mut item, canvas, self.video_sizes.get(stream).copied());
        item
    }

    pub fn audio_item(
        &self,
        stream: usize,
        range: std::ops::Range<Time>,
        group_id: Option<u64>,
    ) -> AudioItem {
        let mut builder = AudioItem::builder(range.start, range.end);
        if self.visual_kind == Some(VisualMediaKind::Ebi)
            && let VideoItemContent::Ebi(settings) = video_content_for_import(self)
        {
            builder = builder.source(shrimply_project_document::AudioSource::Ebi(settings));
        }
        builder
            .role(self.audio_role)
            .gain_db(0.0)
            .source_duration(self.duration)
            .repeat_strategy(repeat_strategy_for_import(self))
            .group_id(group_id)
            .track_id(stream as u32)
            .file(self.source.clone())
            .build()
    }
}

fn configure_video_item(item: &mut VideoItem, canvas: CanvasSize, size: Option<UVec2>) {
    let size = size.filter(|s| s.x > 0 && s.y > 0);
    item.set_initial_transform(match (&item.content, size) {
        (VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_), _) => {
            ResolvedTransform::IDENTITY
        }
        (_, Some(s)) => ResolvedTransform::natural_size(canvas, s.x, s.y),
        (_, None) => ResolvedTransform::fill(canvas),
    });
    if matches!(item.content, VideoItemContent::LayeredImage(_)) {
        item.sample_method =
            TimelineValue::new_const(shrimply_property_model::VideoSampleMethod::Nearest);
    }
    let size = size.unwrap_or_default();
    (item.source_width, item.source_height) = (size.x, size.y);
}

fn check_media_tracks<T, I: timeline_search::TimeSlice>(
    tracks: &[T],
    items: impl Fn(&T) -> &[I],
    track_indices: &[usize],
    streams: usize,
    source: &Asset,
    label: &str,
    range: std::ops::Range<Time>,
) -> Result<(), String> {
    if streams < track_indices.len() {
        return Err(format!(
            "{} has {streams} {label} stream(s), but {} {label} track(s) are selected",
            source.display(),
            track_indices.len()
        ));
    }
    for &i in track_indices {
        let track = tracks
            .get(i)
            .ok_or_else(|| format!("{label} track {} does not exist", i + 1))?;
        if timeline_search::collides(items(track), range.start, range.end) {
            return Err(format!(
                "media import collides with {label} track {}",
                i + 1
            ));
        }
    }
    Ok(())
}

fn apply_video_to_tracks(
    project: &mut Project,
    info: &MediaInfo,
    track_indices: &[usize],
    start: Time,
    end: Time,
) -> Result<ImportResult, String> {
    check_media_tracks(
        &project.video_tracks,
        |t| &t.items,
        track_indices,
        info.video_streams,
        &info.source,
        "video",
        start..end,
    )?;
    let group_id = (track_indices.len() > 1).then(|| next_group_id(project));
    let selection = track_indices
        .iter()
        .enumerate()
        .map(|(stream, &track_index)| {
            let item = info.video_item(project.canvas_size, stream, start..end, group_id);
            let item_index = insert_sorted(&mut project.video_tracks[track_index].items, item);
            ItemKey {
                kind: TrackKind::Video,
                track_index,
                item_index,
            }
        })
        .collect();
    Ok(ImportResult {
        selection,
        video: true,
        ..Default::default()
    })
}

fn apply_audio_to_tracks(
    project: &mut Project,
    info: &MediaInfo,
    track_indices: &[usize],
    start: Time,
    end: Time,
) -> Result<ImportResult, String> {
    check_media_tracks(
        &project.audio_tracks,
        |t| &t.items,
        track_indices,
        info.audio_streams,
        &info.source,
        "audio",
        start..end,
    )?;
    let group_id = (track_indices.len() > 1).then(|| next_group_id(project));
    let selection = track_indices
        .iter()
        .enumerate()
        .map(|(stream, &track_index)| {
            let item = info.audio_item(stream, start..end, group_id);
            let item_index = insert_sorted(&mut project.audio_tracks[track_index].items, item);
            ItemKey {
                kind: TrackKind::Audio,
                track_index,
                item_index,
            }
        })
        .collect();
    Ok(ImportResult {
        selection,
        audio: true,
        ..Default::default()
    })
}

pub fn video_content_for_import(info: &MediaInfo) -> VideoItemContent {
    if let Some(path) = &info.project_file {
        let mut settings = shrimply_project_document::project::EbiItem::default();
        settings.project_file = Some(path.clone());
        return VideoItemContent::Ebi(Box::new(settings));
    }
    let mut content = info
        .visual_kind
        .unwrap_or(VisualMediaKind::Video)
        .content(&info.layered_image_layers);
    if let VideoItemContent::LayeredImage(image) = &mut content
        && info.video_fps.is_some()
    {
        image.krita_mode = KritaMode::Video;
    }
    content
}

impl VisualMediaKind {
    fn content(self, layers: &[LayerVisibility]) -> VideoItemContent {
        match self {
            VisualMediaKind::Video => VideoItemContent::Media,
            VisualMediaKind::Image => VideoItemContent::Image,
            VisualMediaKind::Gif => VideoItemContent::Gif,
            VisualMediaKind::AnimatedImage => VideoItemContent::AnimatedImage,
            VisualMediaKind::Svg => VideoItemContent::Svg,
            VisualMediaKind::Asciinema => VideoItemContent::Asciinema(Box::default()),
            VisualMediaKind::Pdf => VideoItemContent::Pdf(Box::default()),
            VisualMediaKind::Manim => VideoItemContent::Manim(Box::default()),
            VisualMediaKind::Ebi => VideoItemContent::Ebi(Box::default()),
            VisualMediaKind::Blender => VideoItemContent::Blender(Box::default()),
            VisualMediaKind::LayeredImage => {
                VideoItemContent::LayeredImage(Box::new(LayeredImageItem {
                    layers: layers.to_vec(),
                    ..Default::default()
                }))
            }
            VisualMediaKind::Obj => VideoItemContent::Obj(Box::default()),
            VisualMediaKind::Gaussian => VideoItemContent::Gaussian(Box::default()),
        }
    }
}

fn modifiers_for_import(info: &MediaInfo) -> Vec<VisualModifier> {
    #[cfg(not(target_arch = "wasm32"))]
    if info.visual_kind == Some(VisualMediaKind::Video)
        && let Some(extension) = media_extension(info.source.path())
    {
        let braw = extension.eq_ignore_ascii_case("braw");
        if !braw && !extension.eq_ignore_ascii_case("r3d") {
            return Vec::new();
        }
        let mut modifiers = Vec::new();
        // RED and Blackmagic sidecars are developed by their SDKs.
        if braw
            && !ika::video::braw_uses_sdk_sidecar(&info.snapshot)
            && let Ok(mut reader) = info.snapshot.open_reader()
        {
            use ika::compositing::grading::{BrawInputTransform, read_braw_input_transform};
            use shrimply_visual_modifiers::color_grading::{
                ColorSpaceTransformModifier, LutModifier,
            };

            match read_braw_input_transform(&mut reader) {
                Ok(BrawInputTransform::Embedded) => {
                    modifiers.push(VisualModifier::new(ModifierEffect::raster(
                        RasterModifierEffect::Lut(LutModifier {
                            use_embedded_braw_lut: true,
                            ..Default::default()
                        }),
                    )));
                }
                Ok(BrawInputTransform::Convert { transfer, gamut }) => {
                    modifiers.push(VisualModifier::new(ModifierEffect::raster(
                        RasterModifierEffect::ColorSpaceTransform(ColorSpaceTransformModifier {
                            input_transfer: transfer,
                            input_gamut: gamut,
                            output_transfer: match transfer {
                                ColorGradingTransfer::Rec709 => transfer,
                                _ => ColorGradingTransfer::BmdExtendedVideo,
                            },
                            ..Default::default()
                        }),
                    )));
                }
                _ => {}
            }
        }
        modifiers.push(VisualModifier::new(ModifierEffect::raster(
            RasterModifierEffect::ColorGrading(Box::default()),
        )));
        return modifiers;
    }
    if info.visual_kind != Some(VisualMediaKind::Obj) {
        return Vec::new();
    }
    [
        Scene3dModifierEffect::Object(Box::new(
            shrimply_visual_modifiers::scene_3d::Object3dModifier::with_file(info.source.clone()),
        )),
        Scene3dModifierEffect::SunLight(Default::default()),
    ]
    .map(|effect| VisualModifier::new(ModifierEffect::scene_3d(effect)))
    .into()
}

fn repeat_strategy_for_import(info: &MediaInfo) -> RepeatStrategy {
    if matches!(
        info.visual_kind,
        Some(VisualMediaKind::Gif | VisualMediaKind::AnimatedImage)
    ) {
        RepeatStrategy::Repeat
    } else {
        RepeatStrategy::Hold
    }
}

#[derive(Clone)]
pub struct VttCue {
    start: Time,
    end: Time,
    text: String,
}

pub fn parse_vtt_contents(contents: &str) -> Vec<VttCue> {
    let mut lines = contents.trim_start_matches('\u{feff}').lines().peekable();
    if lines
        .peek()
        .is_some_and(|line| line.trim_start().starts_with("WEBVTT"))
    {
        lines.next();
    }

    let mut cues = Vec::new();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if matches!(line, "NOTE" | "STYLE" | "REGION") || line.starts_with("NOTE ") {
            skip_vtt_block(&mut lines);
            continue;
        }

        let timing = if line.contains("-->") {
            line
        } else {
            match lines.next().map(str::trim) {
                Some(next) if next.contains("-->") => next,
                _ => {
                    skip_vtt_block(&mut lines);
                    continue;
                }
            }
        };
        let Some((start, end)) = parse_vtt_timing(timing) else {
            skip_vtt_block(&mut lines);
            continue;
        };

        let mut text = String::new();
        for next in lines.by_ref() {
            if next.trim().is_empty() {
                break;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(next);
        }
        let trimmed = text.trim();
        if start < end && !trimmed.is_empty() {
            cues.push(VttCue {
                start,
                end,
                text: if trimmed.len() == text.len() {
                    text
                } else {
                    trimmed.to_owned()
                },
            });
        }
    }
    cues
}

fn skip_vtt_block(lines: &mut impl Iterator<Item = impl AsRef<str>>) {
    for line in lines {
        if line.as_ref().trim().is_empty() {
            break;
        }
    }
}

fn parse_vtt_timing(line: &str) -> Option<(Time, Time)> {
    let (start, rest) = line.split_once("-->")?;
    let end = rest.split_whitespace().next()?;
    Some((
        parse_vtt_timestamp(start.trim())?,
        parse_vtt_timestamp(end)?,
    ))
}

fn parse_vtt_timestamp(value: &str) -> Option<Time> {
    let (whole, fraction) = value
        .split_once('.')
        .or_else(|| value.split_once(','))
        .unwrap_or((value, ""));
    let mut parts = whole.split(':');
    let first: u64 = parts.next()?.parse().ok()?;
    let second: u64 = parts.next()?.parse().ok()?;
    let (hours, minutes, seconds) = match (parts.next(), parts.next()) {
        (None, _) => (0, first, second),
        (Some(third), None) => (first, second, third.parse().ok()?),
        _ => return None,
    };
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    let mut fraction_nanos = 0_u64;
    let mut scale = 100_000_000_u64;
    for digit in fraction.chars().take(9) {
        fraction_nanos = fraction_nanos.saturating_add(digit.to_digit(10)? as u64 * scale);
        scale /= 10;
    }
    let seconds_total = hours
        .saturating_mul(3600)
        .saturating_add(minutes.saturating_mul(60))
        .saturating_add(seconds);
    Some(Time::from_nanos(
        seconds_total
            .saturating_mul(1_000_000_000)
            .saturating_add(fraction_nanos),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub struct OwnedFile {
    path: PathBuf,
    keep: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl OwnedFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path, keep: false }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn keep(mut self) {
        self.keep = true;
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for OwnedFile {
    fn drop(&mut self) {
        if !self.keep
            && let Err(error) = fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(path = %self.path.display(), %error, "Could not remove abandoned external import file");
        }
    }
}
