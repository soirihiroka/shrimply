use std::{path::PathBuf, sync::Arc};

use shrimply_resource_pipeline::process::ProcessTask;

#[cfg(not(target_arch = "wasm32"))]
use super::InspectorMedia;
use super::MediaInfoPresentation;

#[derive(Debug)]
pub struct Thumbnail {
    pub size: [u32; 2],
    pub pixels: Arc<[u8]>,
}

impl PartialEq for Thumbnail {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size && Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}

impl Thumbnail {
    #[cfg(not(target_arch = "wasm32"))]
    fn prepare(bytes: Vec<u8>) -> Result<Arc<Self>, String> {
        let source = ika::media::prepare(&bytes)?;
        let thumbnail = source.thumbnail(super::ARTWORK_PREVIEW_HEIGHT)?;
        Ok(Arc::new(Self {
            size: thumbnail.size(),
            pixels: thumbnail.rgba8()?,
        }))
    }
}

#[derive(Debug)]
pub struct CachedMetadata {
    pub presentation: MediaInfoPresentation,
    pub artwork: Option<Result<Arc<Thumbnail>, String>>,
    pub audio_stream_count: u32,
    pub video_stream_count: u32,
}

#[derive(Clone, Debug, Default)]
pub enum MetadataState {
    #[default]
    Loading,
    Ready(Arc<CachedMetadata>),
    Failed(String),
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    path: PathBuf,
    fingerprint: Option<String>,
    remote_generation: Option<u64>,
}

#[derive(Default)]
pub struct Metadata {
    active: Option<Key>,
    pending: Vec<(Key, ProcessTask<Arc<CachedMetadata>>)>,
    state: MetadataState,
    remote_generation: u64,
}

impl Metadata {
    pub fn remote_reconnected(&mut self) {
        self.remote_generation = self.remote_generation.wrapping_add(1);
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.pending.retain(|(key, task)| {
            let Some(result) = task.try_take() else {
                return true;
            };
            if self.active.as_ref() == Some(key) {
                self.state = match result {
                    Ok(info) => MetadataState::Ready(info),
                    Err(error) => MetadataState::Failed(error),
                };
                changed = true;
            }
            false
        });
        changed
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn request(
        &mut self,
        media: Option<&InspectorMedia>,
        format_date: fn(i64) -> Option<String>,
    ) -> Option<MetadataState> {
        let Some(media) = media else {
            self.active = None;
            self.state = MetadataState::Loading;
            return None;
        };
        let key = Key {
            path: media.asset.path().to_path_buf(),
            fingerprint: media.fingerprint.clone(),
            remote_generation: media
                .asset
                .has_bound_reader()
                .then_some(self.remote_generation),
        };
        if self.active.as_ref() != Some(&key) {
            self.active = Some(key.clone());
            self.state = MetadataState::Loading;
        }
        if matches!(self.state, MetadataState::Loading)
            && !self.pending.iter().any(|(pending, _)| pending == &key)
        {
            let asset = media.asset.clone();
            asset.retry_failed_inputs();
            let task = shrimply_dependency_queue::enqueue_setup("Inspect media", move |_| {
                shrimply_media_info::inspect(&asset).map(|info| {
                    let mut presentation = super::media_info_presentation(&info, format_date);
                    let artwork = presentation
                        .artwork
                        .take()
                        .map(|artwork| Thumbnail::prepare(artwork.data));
                    let stream_count = |kind| {
                        u32::try_from(
                            info.streams
                                .iter()
                                .filter(|stream| stream.kind == kind)
                                .count(),
                        )
                        .expect("media stream count must fit u32")
                    };
                    Arc::new(CachedMetadata {
                        presentation,
                        artwork,
                        audio_stream_count: stream_count("audio"),
                        video_stream_count: stream_count("video"),
                    })
                })
            });
            self.pending.push((key, task));
        }
        Some(self.state.clone())
    }
}
