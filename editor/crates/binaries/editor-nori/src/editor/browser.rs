//! Browser media sources for the shared Nori preview.
use super::*;
mod audio;
mod composition;
pub use composition::{Pass, Video};
use ika::{gpu::wgpu, video};
use panko_core::Time;
use shrimply_media_import::{self as import, FileKind, MediaInfo, VisualMediaKind};
use shrimply_project_document::project::{self, Project};
use std::{collections::HashMap, path::PathBuf};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{File, ImageBitmap};

pub struct Source {
    video: Option<video::Source>,
    image: Option<ImageBitmap>,
    texture: Option<wgpu::TextureView>,
    audio: Option<web_sys::AudioBuffer>,
    peaks: Option<(u32, waveform::Waveform)>,
    stream: Option<String>,
    soundtrack: Option<File>,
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

use shrimply_timeline_nori::audio::waveform;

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
            texture: None,
            audio: None,
            peaks: None,
            stream: None,
            soundtrack: None,
        };
        let mut duration = still;
        let mut size = None;
        let mut caption_cues = Vec::new();
        let mut asset = project::Asset::browser_file(&path, file.size() as u64);
        let visual_kind = match kind {
            FileKind::Visual(VisualMediaKind::Image | VisualMediaKind::Svg) => {
                let bitmap: ImageBitmap = JsFuture::from(
                    web_sys::window()
                        .unwrap()
                        .create_image_bitmap_with_blob(&file)
                        .map_err(error)?,
                )
                .await
                .map_err(error)?
                .unchecked_into();
                size = Some([bitmap.width(), bitmap.height()]);
                source.image = Some(bitmap);
                Some(VisualMediaKind::Image)
            }
            FileKind::Visual(
                VisualMediaKind::Video | VisualMediaKind::AnimatedImage | VisualMediaKind::Gif,
            )
            | FileKind::RemuxToMp4 => {
                let video = video::Source::probe(file.clone().into()).await?;
                duration = video.metadata().duration;
                size = Some(video.metadata().display_size());
                if video.has_audio() {
                    source.soundtrack = Some(file.clone());
                }
                asset.bind_browser_media(video.clone());
                source.video = Some(video);
                Some(VisualMediaKind::Video)
            }
            FileKind::Audio => {
                let data = JsFuture::from(file.array_buffer()).await.map_err(error)?;
                asset = project::Asset::from_bytes(&path, js_sys::Uint8Array::new(&data).to_vec());
                asset.browser_mime = Some(file.type_().into());
                let audio = audio::decode(data).await?;
                duration = Time::from_fraction(audio.length().into(), audio.sample_rate() as i64);
                source.audio = Some(audio);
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
        if source.audio.is_some() || source.soundtrack.is_some() {
            source.stream = Some(web_sys::Url::create_object_url_with_blob(&file).map_err(error)?);
        }
        let info = MediaInfo {
            snapshot: asset.snapshot()?,
            source: asset,
            project_file: None,
            duration,
            video_streams: usize::from(size.is_some()),
            audio_streams: usize::from(source.stream.is_some()),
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
        if let Some(url) = &self.stream {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}

#[derive(Default)]
pub struct Media {
    pub sources: Rc<std::cell::RefCell<HashMap<PathBuf, Source>>>,
    pub video: Video,
    playing: HashMap<project::ItemAddress, audio::Voice>,
    primed: HashMap<project::ItemAddress, web_sys::HtmlAudioElement>,
    output: Option<audio::Output>,
    decoding: Option<audio::Soundtrack>,
    audio_state: Option<player_state::Snapshot>,
}
