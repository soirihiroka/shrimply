//! Browser media sources for the shared Nori preview.
use super::*;
mod audio;
pub(crate) use audio::{AudioMix, prepare_model};
mod composition;
pub use composition::{Pass, Video};
use ika::{
    gpu::{canvas::Bitmap, wgpu},
    image::codecs,
    svg::Svg,
    video,
};
use panko_core::Time;
use shrimply_media_import::{self as import, FileKind, MediaInfo, VisualMediaKind};
use shrimply_project_document::project::{self, Project};
use std::{collections::HashMap, path::PathBuf};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{File, ImageBitmap};

enum Still {
    Browser(ImageBitmap),
    Texture(wgpu::TextureView),
    Raster(Bitmap),
    Svg(Box<Svg>),
}

impl Still {
    async fn open(file: &File, svg: bool) -> Result<(Self, [u32; 2]), String> {
        if file.size() > codecs::MAX_SOURCE_BYTES as f64 {
            return Err("Image exceeds the decoder byte limit".into());
        }
        if !svg
            && let Ok(promise) = web_sys::window()
                .unwrap()
                .create_image_bitmap_with_blob(file)
            && let Ok(value) = JsFuture::from(promise).await
        {
            let bitmap: ImageBitmap = value.unchecked_into();
            let size = [bitmap.width(), bitmap.height()];
            if let Err(error) = codecs::validate_size(size, codecs::MAX_PIXELS) {
                bitmap.close();
                return Err(error);
            }
            return Ok((Self::Browser(bitmap), size));
        }
        let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
        let bytes = js_sys::Uint8Array::new(&data).to_vec();
        if svg {
            let svg = Svg::parse(&bytes)?;
            let size = svg.natural_pixel_size()?;
            return Ok((Self::Svg(Box::new(svg)), size));
        }
        let image = codecs::decode(&bytes, codecs::MAX_PIXELS)?
            .ok_or_else(|| format!("Cannot decode {}", file.name()))?;
        let size = image.size();
        Ok((Self::Raster(Bitmap::new(size, image.rgba8()?)?), size))
    }
}

pub struct Source {
    video: Option<video::Source>,
    image: Option<Still>,
    asciinema: Option<std::sync::Arc<ika::asciinema::Recording>>,
    sound: Sound,
    pub(crate) file: File,
}

#[derive(Default)]
struct Sound {
    audio: Option<web_sys::AudioBuffer>,
    beats: Option<shrimply_timeline::audio::beat::BeatState>,
    peaks: Option<(u32, waveform::Waveform)>,
    stream: Option<String>,
    soundtrack_pending: bool,
}

pub(crate) fn error(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into())
        .ok()
        .and_then(|message| message.as_string())
        .or_else(|| e.as_string())
        .filter(|message| !message.is_empty())
        .unwrap_or_else(|| "Browser operation failed".into())
}

thread_local! {
    static AUDIO:Result<web_sys::AudioContext,String>=web_sys::AudioContext::new().map_err(error);
}

use shrimply_timeline::audio::waveform;

impl Source {
    pub async fn open(file: File, path: PathBuf, still: Time) -> Result<(Self, MediaInfo), String> {
        let kind = if file.type_().starts_with("audio/") {
            FileKind::Audio
        } else {
            import::file_kind(&path).ok_or_else(|| format!("Unsupported media: {}", file.name()))?
        };
        let mut source = Self {
            video: None,
            image: None,
            asciinema: None,
            sound: Sound::default(),
            file: file.clone(),
        };
        let mut duration = still;
        let mut audio_role = project::AudioRole::Primary;
        let mut size = None;
        let mut caption_cues = Vec::new();
        let mut asset = project::Asset::browser_file(&path, file.size() as u64);
        let visual_kind = match kind {
            FileKind::Visual(VisualMediaKind::Asciinema) => {
                let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
                let bytes = js_sys::Uint8Array::new(&data).to_vec();
                let recording = std::sync::Arc::new(ika::asciinema::Recording::parse(&bytes)?);
                let [w, h] =
                    ika::asciinema::natural_size(&recording, &ika::asciinema::Style::default());
                duration = Time {
                    seconds: recording.duration_fraction(),
                };
                size = Some([w.round().max(1.0) as u32, h.round().max(1.0) as u32]);
                asset = project::Asset::from_bytes(&path, bytes);
                source.asciinema = Some(recording);
                Some(VisualMediaKind::Asciinema)
            }
            FileKind::Visual(kind @ (VisualMediaKind::Image | VisualMediaKind::Svg)) => {
                let (image, dimensions) = Still::open(&file, kind == VisualMediaKind::Svg).await?;
                size = Some(dimensions);
                source.image = Some(image);
                Some(kind)
            }
            FileKind::Visual(
                kind @ (VisualMediaKind::Video
                | VisualMediaKind::AnimatedImage
                | VisualMediaKind::Gif),
            ) => {
                let video = video::Source::probe(file.clone().into()).await?;
                duration = video.metadata().duration;
                size = Some(video.metadata().display_size());
                source.sound.soundtrack_pending = video.has_audio();
                asset.bind_browser_media(video.clone());
                source.video = Some(video);
                Some(kind)
            }
            FileKind::Audio => {
                let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
                asset = project::Asset::from_bytes(&path, js_sys::Uint8Array::new(&data).to_vec());
                asset.browser_mime = Some(file.type_().into());
                audio_role = import::inspect_audio_role(&asset);
                let audio = audio::decode(data).await?;
                duration = Time::from_fraction(audio.length().into(), audio.sample_rate() as i64);
                source.sound.audio = Some(audio);
                None
            }
            FileKind::Vtt => {
                let text = JsFuture::from(file.text())
                    .await
                    .map_err(error)?
                    .as_string()
                    .ok_or("Invalid subtitle text")?;
                caption_cues = import::parse_vtt_contents(&text);
                if caption_cues.is_empty() {
                    return Err("No caption cues".into());
                }
                None
            }
            _ => return Err(format!("Unsupported browser source: {}", file.name())),
        };
        if source.sound.audio.is_some() || source.sound.soundtrack_pending {
            source.sound.stream =
                Some(web_sys::Url::create_object_url_with_blob(&file).map_err(error)?);
        }
        let info = MediaInfo {
            snapshot: asset.snapshot()?,
            source: asset,
            project_file: None,
            duration,
            video_streams: usize::from(size.is_some()),
            audio_streams: usize::from(source.sound.stream.is_some()),
            audio_role,
            visual_kind,
            video_sizes: size.into_iter().map(panko::UVec2::from_array).collect(),
            video_fps: None,
            layered_image_layers: Vec::new(),
            caption_cues,
        };
        Ok((source, info))
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(url) = &self.sound.stream {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}

#[derive(Default)]
pub struct SourceMap {
    pub files: HashMap<PathBuf, Source>,
    prepared: Option<js_sys::Map>,
    generated: HashMap<uuid::Uuid, (Box<project::AudioGenerator>, Sound)>,
}

pub type Sources = Rc<std::cell::RefCell<SourceMap>>;

#[derive(Default)]
pub struct Media {
    pub sources: Sources,
    pub video: Video,
    playing: HashMap<project::ItemAddress, audio::Voice>,
    primed: HashMap<project::ItemAddress, web_sys::HtmlAudioElement>,
    output: Option<audio::Output>,
    mixed: Option<audio::Playback>,
    decoding: Option<audio::Soundtrack>,
    sequence_wave: Option<Box<audio::SequenceWave>>,
    audio_state: Option<playback_state::Snapshot>,
}
