use crate::{VideoMode, draw::Image};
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
    fn visit(element: &Element, depth: usize) -> bool {
        if depth > 4 {
            return false;
        }
        matches!(element.geometry.as_ref(), Geometry::Media { asset, .. } if matches!(asset.kind, media::Kind::Video | media::Kind::Asciinema | media::Kind::Inochi2D))
            || matches!(
                element.layout.plot.as_deref(),
                Some(ebi_core::math::projection::Plot::Scene(scene))
                    if scene.scene_textures().any(|st| visit(&st.content, depth + 1))
            )
            || element
                .geometry
                .children()
                .is_some_and(|children| children.iter().any(|c| visit(c, depth)))
    }
    visit(element, 0)
}

#[derive(Clone, Copy)]
pub(crate) struct SampleTime {
    pub elapsed: Fraction,
    #[cfg(target_arch = "wasm32")]
    pub next_elapsed: Option<Fraction>,
    pub root: usize,
    pub mode: VideoMode,
}

#[cfg(target_arch = "wasm32")]
pub(crate) struct Entry {
    birth: Fraction,
    cursor: String,
    video: Arc<media::Video>,
}

#[cfg(target_arch = "wasm32")]
impl Entry {
    pub fn collect(animation: &ebi_core::Animation) -> Vec<Self> {
        fn visit(element: &Element, root: usize, birth: Fraction, entries: &mut Vec<Entry>) {
            if let Geometry::Media { asset, .. } = element.geometry.as_ref()
                && let media::Source::Video(video) = asset.source()
            {
                entries.push(Entry {
                    birth,
                    cursor: cursor(root, &element.id),
                    video: video.clone(),
                });
            }
            if let Some(ebi_core::math::projection::Plot::Scene(scene)) =
                element.layout.plot.as_deref()
            {
                for st in scene.scene_textures() {
                    visit(&st.content, root, birth, entries);
                }
            }
            for child in element.geometry.children().into_iter().flatten() {
                visit(child, root, birth, entries);
            }
        }
        let mut entries = Vec::new();
        for (root, layer) in animation.layers.iter().enumerate() {
            if layer.cycle.is_none() {
                visit(&layer.element, root, layer.birth, &mut entries);
            }
        }
        entries.sort_by_key(|entry| entry.birth);
        entries
    }
}

fn cursor(root: usize, element: &str) -> String {
    format!("{root}:{element}")
}

#[derive(Default)]
pub(crate) struct Playback {
    #[cfg(not(target_arch = "wasm32"))]
    missing: bool,
    #[cfg(target_arch = "wasm32")]
    pub(super) decoder: ika::video::BrowserDecoder,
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

    pub fn sample(
        &mut self,
        element: &str,
        video: &media::Video,
        time: SampleTime,
        #[cfg(target_arch = "wasm32")] depth: bool,
    ) -> Result<Option<Image>, String> {
        let target = panko_core::Time {
            seconds: ebi_core::math::media::video_time(time.elapsed, video)?,
        };
        let cursor = cursor(time.root, element);
        let source = video
            .source
            .as_ref()
            .ok_or("video source handle must be resolved by the host before rendering")?;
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
                self.missing = true;
                return Ok(None);
            };
            match sample.rgba {
                Some(rgba) => self
                    .bitmap(sample.frame.id(), source.metadata().display_size(), rgba)
                    .map(Some),
                None => Ok(Some(Image::NativeVideo(Frame {
                    frame: sample.frame,
                    rotation: source.metadata().rotation,
                }))),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let next = time
                .next_elapsed
                .map(|e| ebi_core::math::media::video_time(e, video))
                .transpose()?
                .map(|seconds| panko_core::Time { seconds });
            let Some(sample) = self
                .decoder
                .sample(source, &cursor, target, next, time.mode)?
            else {
                return Ok(None);
            };
            match sample {
                ika::video::BrowserSample::Hardware(frame) => {
                    Ok(Some(Image::WebVideo { frame, depth }))
                }
                ika::video::BrowserSample::Software { id, rgba } => self
                    .bitmap(u64::from(id), source.metadata().display_size(), rgba)
                    .map(Some),
            }
        }
    }
}

impl Playback {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn missing_frame(&self) -> bool {
        self.missing
    }

    pub fn begin_frame(&mut self) {
        self.textures.retain(|_, t| t.strong_count() != 0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.missing = false;
            self.ready
                .store(false, std::sync::atomic::Ordering::Release);
            if let Some(decoder) = &self.decoder {
                decoder.begin_frame();
            }
        }
        #[cfg(target_arch = "wasm32")]
        self.decoder.begin_frame();
    }
    pub fn end_frame(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(decoder) = &self.decoder {
            decoder.end_frame();
        }
        #[cfg(target_arch = "wasm32")]
        self.decoder.end_frame();
    }
    pub fn pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .decoder
            .as_ref()
            .is_some_and(ika::video::Decoder::pending);
        #[cfg(target_arch = "wasm32")]
        self.decoder.pending()
    }
    pub fn changed(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.ready.load(std::sync::atomic::Ordering::Acquire);
        #[cfg(target_arch = "wasm32")]
        self.pending()
    }
    pub fn clear(&mut self) {
        self.textures.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.decoder = None;
            self.missing = false;
            self.ready
                .store(false, std::sync::atomic::Ordering::Release);
        }
        #[cfg(target_arch = "wasm32")]
        self.decoder.clear();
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
        self.decoder.set_waker(wake);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Playback {
    pub fn set_backend(&mut self, backend: ika::video::DecoderBackend) {
        self.backend = Some(backend);
        self.clear();
    }
    fn notification(&self) -> Wake {
        let (ready, wake) = (self.ready.clone(), self.wake.clone());
        Arc::new(move || {
            ready.store(true, std::sync::atomic::Ordering::Release);
            if let Some(wake) = &wake {
                wake();
            }
        })
    }
}

#[cfg(target_arch = "wasm32")]
impl Playback {
    pub fn set_webgpu(&mut self, device: wgpu::Device, queue: wgpu::Queue, enable_prores: bool) {
        self.decoder.set_webgpu(device, queue, enable_prores);
    }
    pub fn missing_frame(&self) -> bool {
        self.decoder.missing_frame()
    }
    pub fn prewarm(
        &mut self,
        scene: &crate::Scene,
        time: Fraction,
        starting: bool,
    ) -> Result<bool, String> {
        use ebi_core::math::{arithmetic, media::video_time};
        let lead = Fraction::new(1u64, 4u64);
        let animation = scene.animation();
        let loop_time =
            if starting || animation.indefinite || animation.duration <= Fraction::from(0) {
                None
            } else {
                let t = arithmetic("-", time, animation.duration)?;
                (t >= -lead).then_some(t)
            };
        let (mut ready, mut remaining, step) = (true, 2, animation.frame_time(1)?);
        for time in std::iter::once(time).chain(loop_time) {
            let start = arithmetic("-", time, lead)?;
            let end = if starting {
                time
            } else {
                arithmetic("+", time, lead)?
            };
            let first = scene.video_entries.partition_point(|e| e.birth < start);
            for entry in scene.video_entries[first..]
                .iter()
                .take_while(|e| e.birth <= end)
            {
                if remaining == 0 {
                    return Ok(ready);
                }
                let elapsed = arithmetic("-", time, entry.birth)?;
                let target = panko_core::Time {
                    seconds: video_time(elapsed.max(Fraction::from(0)), &entry.video)?,
                };
                let next = panko_core::Time {
                    seconds: video_time(
                        arithmetic("+", elapsed, step)?.max(Fraction::from(0)),
                        &entry.video,
                    )?,
                };
                if let Some(source) = &entry.video.source {
                    ready &= self.decoder.prewarm(source, &entry.cursor, target, next);
                    remaining -= 1;
                }
            }
        }
        Ok(ready)
    }
}
