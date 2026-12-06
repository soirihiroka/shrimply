use crate::VideoMode;
use crate::draw::Image;
use ebi_core::{Element, Fraction, Geometry, math::texture::Texture, media};
use std::sync::Arc;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub struct Frame {
    pub frame: Arc<ika::video::VideoFrame>,
    pub rotation: i32,
}

pub(crate) fn contains(element: &Element) -> bool {
    matches!(
        element.geometry.as_ref(),
        Geometry::Media { asset, .. } if asset.kind == media::Kind::Video
    ) || element
        .geometry
        .children()
        .is_some_and(|children| children.iter().any(contains))
}

#[derive(Clone, Copy)]
pub(crate) struct SampleTime {
    pub elapsed: Fraction,
    pub root: usize,
    pub mode: VideoMode,
}

#[derive(Default)]
pub(crate) struct Playback {
    #[cfg(target_arch = "wasm32")]
    decoder: ika::video::BrowserDecoder,
    #[cfg(not(target_arch = "wasm32"))]
    decoder: Option<ika::video::Decoder>,
    textures: std::collections::HashMap<u64, std::sync::Weak<Texture>>,
    #[cfg(not(target_arch = "wasm32"))]
    ready: Arc<std::sync::atomic::AtomicBool>,
    #[cfg(not(target_arch = "wasm32"))]
    wake: Option<Wake>,
    #[cfg(not(target_arch = "wasm32"))]
    backend: Option<ika::video::DecoderBackend>,
}

impl Playback {
    pub fn begin_frame(&mut self) {
        self.textures
            .retain(|_, texture| texture.strong_count() != 0);
        #[cfg(target_arch = "wasm32")]
        self.decoder.begin_frame();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.ready
                .store(false, std::sync::atomic::Ordering::Release);
            if let Some(decoder) = &self.decoder {
                decoder.begin_frame();
            }
        }
    }

    pub fn end_frame(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.decoder.end_frame();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(decoder) = &self.decoder {
            decoder.end_frame();
        }
    }

    pub fn pending(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.decoder.pending()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.decoder
                .as_ref()
                .is_some_and(ika::video::Decoder::pending)
        }
    }

    pub fn changed(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.ready.load(std::sync::atomic::Ordering::Acquire)
        }
        #[cfg(target_arch = "wasm32")]
        self.pending()
    }

    pub fn clear(&mut self) {
        self.textures.clear();
        #[cfg(target_arch = "wasm32")]
        self.decoder.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.decoder = None;
            self.ready
                .store(false, std::sync::atomic::Ordering::Release);
        }
    }

    pub fn set_waker(&mut self, wake: Option<Wake>) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.wake = wake;
            if let Some(decoder) = &self.decoder {
                decoder.set_waker(Some(self.notification()));
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = wake;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_backend(&mut self, backend: ika::video::DecoderBackend) {
        self.backend = Some(backend);
        self.clear();
    }

    #[cfg(target_arch = "wasm32")]
    pub fn set_webgpu(&mut self, device: wgpu::Device, queue: wgpu::Queue, enable_prores: bool) {
        self.decoder.set_webgpu(device, queue, enable_prores);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn missing_frame(&self) -> bool {
        self.decoder.missing_frame()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn notification(&self) -> Wake {
        let ready = self.ready.clone();
        let wake = self.wake.clone();
        Arc::new(move || {
            ready.store(true, std::sync::atomic::Ordering::Release);
            if let Some(wake) = &wake {
                wake();
            }
        })
    }

    pub fn sample(
        &mut self,
        element: &str,
        video: &media::Video,
        time: SampleTime,
    ) -> Result<Option<Image>, String> {
        let target = ebi_core::math::media::video_time(time.elapsed, video)?;
        let cursor = format!("{}:{element}", time.root);
        let source = video
            .source
            .as_ref()
            .ok_or("video source handle must be resolved by the host before rendering")?;
        let target = panko_core::Time { seconds: target };
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.decoder.is_none() {
                let decoder = ika::video::Decoder::new(
                    self.backend
                        .clone()
                        .unwrap_or(ika::video::DecoderBackend::Software),
                )?;
                decoder.set_waker(Some(self.notification()));
                decoder.begin_frame();
                self.decoder = Some(decoder);
            }
            let Some(sample) = self
                .decoder
                .as_ref()
                .expect("video decoder")
                .sample(source, &cursor, target, time.mode)?
            else {
                return Ok(None);
            };
            let Some(rgba) = sample.rgba else {
                return Ok(Some(Image::NativeVideo(Frame {
                    frame: sample.frame,
                    rotation: source.metadata().rotation,
                })));
            };
            self.bitmap(sample.frame.id(), source.metadata().display_size(), rgba)
                .map(Some)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Some(sample) = self.decoder.sample(source, &cursor, target, time.mode)? else {
                return Ok(None);
            };
            match sample {
                ika::video::BrowserSample::Hardware(frame) => Ok(Some(Image::WebVideo(frame))),
                ika::video::BrowserSample::Software { id, rgba } => self
                    .bitmap(u64::from(id), source.metadata().display_size(), rgba)
                    .map(Some),
            }
        }
    }

    fn bitmap(
        &mut self,
        id: u64,
        [width, height]: [u32; 2],
        rgba: Arc<[u8]>,
    ) -> Result<Image, String> {
        if let Some(texture) = self.textures.get(&id).and_then(std::sync::Weak::upgrade) {
            return Ok(Image::Bitmap(texture));
        }
        let texture = Arc::new(Texture::new(width, height, rgba)?);
        self.textures.insert(id, Arc::downgrade(&texture));
        Ok(Image::Bitmap(texture))
    }
}
