use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
};

use super::{InspectorMedia, MediaInfoPresentation};

/// Keep thumbnail pixels in memory for renderers that consume RGBA directly.
/// Native hosts that require a URL use a temporary PNG prepared on the worker.
#[derive(Debug)]
pub enum Thumbnail {
    File(tempfile::TempPath),
    Rgba { size: [u32; 2], pixels: Arc<[u8]> },
}

impl PartialEq for Thumbnail {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(a), Self::File(b)) => a.as_os_str() == b.as_os_str(),
            (Self::Rgba { pixels: a, .. }, Self::Rgba { pixels: b, .. }) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Thumbnail {
    pub fn path(&self) -> &Path {
        match self {
            Self::File(path) => path,
            Self::Rgba { .. } => panic!("an in-memory thumbnail has no file path"),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn prepare(bytes: Vec<u8>, in_memory: bool) -> Result<Arc<Self>, String> {
        let source = ika::media::prepare(&bytes)?;
        let thumbnail = source.thumbnail(super::ARTWORK_PREVIEW_HEIGHT)?;
        if in_memory {
            return Ok(Arc::new(Self::Rgba {
                size: thumbnail.size(),
                pixels: thumbnail.rgba8()?,
            }));
        }
        let [width, height] = thumbnail.size();
        Self::new(width, height, &thumbnail.rgba8()?)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new(width: u32, height: u32, pixels: &[u8]) -> Result<Arc<Self>, String> {
        let encoded = ika::image::encode_png(width, height, pixels)?;
        let directory = shrimply_path_core::cache_directory()?;
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let mut file = tempfile::Builder::new()
            .prefix("inspector-")
            .suffix(".png")
            .tempfile_in(directory)
            .map_err(|error| error.to_string())?;
        file.write_all(&encoded)
            .map_err(|error| error.to_string())?;
        Ok(Arc::new(Self::File(file.into_temp_path())))
    }
}

#[derive(Debug)]
pub struct CachedMetadata {
    pub presentation: MediaInfoPresentation,
    pub artwork: Option<Result<Arc<Thumbnail>, String>>,
    pub audio_stream_count: u32,
    pub video_stream_count: u32,
}

#[derive(Clone, Debug)]
pub enum MetadataState {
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

type Response = (Key, Result<Arc<CachedMetadata>, String>);

pub struct Metadata {
    sender: mpsc::Sender<Response>,
    receiver: mpsc::Receiver<Response>,
    active: Option<Key>,
    pending: Vec<Key>,
    state: MetadataState,
    remote_generation: u64,
    pub(crate) in_memory: bool,
}

impl Default for Metadata {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender,
            receiver,
            active: None,
            pending: Vec::new(),
            state: MetadataState::Loading,
            remote_generation: 0,
            in_memory: false,
        }
    }
}

impl Metadata {
    pub fn remote_reconnected(&mut self) {
        self.remote_generation = self.remote_generation.wrapping_add(1);
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((key, result)) = self.receiver.try_recv() {
            self.pending.retain(|pending| pending != &key);
            if self.active.as_ref() == Some(&key) {
                self.state = match result {
                    Ok(info) => MetadataState::Ready(info),
                    Err(error) => MetadataState::Failed(error),
                };
                changed = true;
            }
        }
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
        if matches!(self.state, MetadataState::Loading) && !self.pending.contains(&key) {
            self.pending.push(key.clone());
            let sender = self.sender.clone();
            let asset = media.asset.clone();
            let in_memory = self.in_memory;
            thread::spawn(move || {
                let result = shrimply_media_info::inspect(&asset).map(|info| {
                    let mut presentation = super::media_info_presentation(&info, format_date);
                    let artwork = presentation
                        .artwork
                        .take()
                        .map(|artwork| Thumbnail::prepare(artwork.data, in_memory));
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
                });
                let _ = sender.send((key, result));
            });
        }
        Some(self.state.clone())
    }
}
