mod av1;

use super::{Metadata, Mode};
use futures_channel::oneshot;
use js_sys::{Array, Object, Reflect, Uint8Array};
use panko_core::Time;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{ImageBitmap, MessageEvent, VideoFrame, Worker, WorkerOptions, WorkerType};
use wgpu::ExternalImageSource;

type Reply = Result<JsValue, String>;
type Requests = Rc<RefCell<HashMap<u32, oneshot::Sender<Reply>>>>;
pub const WORKER_LANES: usize = 2;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

thread_local! {
    static URL: RefCell<Option<String>> = const { RefCell::new(None) };
    static WORKERS: RefCell<[Option<Rc<Connection>>; WORKER_LANES]> = const { RefCell::new([None, None]) };
    static WAKERS: RefCell<HashMap<u32, Wake>> = RefCell::new(HashMap::new());
    static SESSION_LIMIT: Cell<usize> = const { Cell::new(4 * WORKER_LANES) };
    static SESSIONS: RefCell<VecDeque<(usize, Rc<str>)>> = const { RefCell::new(VecDeque::new()) };
    static NEXT_LANE: Cell<usize> = const { Cell::new(0) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

fn notify_wakers() {
    let wakers: Vec<Wake> = WAKERS.with_borrow(|wakers| wakers.values().cloned().collect());
    for wake in wakers {
        wake();
    }
}

fn next_id() -> u32 {
    NEXT.with(|next| {
        let id = next.get();
        next.set(id.checked_add(1).expect("Ika browser video ID exhausted"));
        id
    })
}

pub fn configure_worker(url: String) -> Result<(), String> {
    URL.with_borrow_mut(|current| {
        if current.as_ref().is_some_and(|old| *old != url) {
            return Err("Ika video worker URL was already configured".into());
        }
        *current = Some(url);
        Ok(())
    })
}

pub fn set_decoder_limit(limit: usize) {
    SESSION_LIMIT.set(limit.max(1));
    SESSIONS.with_borrow_mut(trim_sessions);
}

// Keep one LRU across both worker lanes. Eviction runs after queued samples
// so a small pool never cancels a frame needed by the current composition.
fn trim_sessions(sessions: &mut VecDeque<(usize, Rc<str>)>) {
    while sessions.len() > SESSION_LIMIT.get() {
        let (lane, cursor) = sessions.pop_front().unwrap();
        WORKERS.with_borrow(|workers| {
            if let Some(worker) = &workers[lane] {
                cursor_command(worker, &cursor, "evict");
            }
        });
    }
}

struct Connection {
    worker: Worker,
    cached_bytes: Rc<Cell<u32>>,
    pending: Requests,
    failure: Rc<RefCell<Option<String>>>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::ErrorEvent)>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}

fn connection(lane: usize) -> Result<Rc<Connection>, String> {
    WORKERS.with_borrow_mut(|workers| {
        let stored = &mut workers[lane];
        if let Some(connection) = stored {
            return Ok(connection.clone());
        }
        let url = URL
            .with_borrow(Clone::clone)
            .ok_or("Ika browser video worker URL is missing")?;
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(&url, &options).map_err(js_error)?;
        let pending = Requests::default();
        let cached_bytes = Rc::<Cell<u32>>::default();
        let message = {
            let cached_bytes = cached_bytes.clone();
            let pending = pending.clone();
            Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                let reply = event.data();
                if let Some(bytes) = reply.as_f64() {
                    cached_bytes.set(bytes as u32);
                    return;
                }
                if let Ok(id) = integer(&reply, "request")
                    && let Some(sender) = pending.borrow_mut().remove(&id)
                {
                    let reply = match get(&reply, "error")
                        .ok()
                        .and_then(|error| error.as_string())
                    {
                        Some(error) => Err(error),
                        None => Ok(reply),
                    };
                    if let Err(Ok(reply)) = sender.send(reply) {
                        close_reply_frame(&reply);
                    }
                    notify_wakers();
                } else {
                    close_reply_frame(&reply);
                }
            })
        };
        let failure = Rc::new(RefCell::new(None));
        let error = {
            let pending = pending.clone();
            let failure = failure.clone();
            Closure::<dyn FnMut(web_sys::ErrorEvent)>::new(move |event: web_sys::ErrorEvent| {
                let message = format!("Ika browser video worker failed: {}", event.message());
                *failure.borrow_mut() = Some(message.clone());
                for (_, sender) in pending.borrow_mut().drain() {
                    let _ = sender.send(Err(message.clone()));
                }
                notify_wakers();
            })
        };
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let connection = Rc::new(Connection {
            worker,
            cached_bytes,
            pending,
            failure,
            _message: message,
            _error: error,
        });
        *stored = Some(connection.clone());
        Ok(connection)
    })
}

fn js_error(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

fn get(value: &JsValue, key: &str) -> Result<JsValue, String> {
    Reflect::get(value, &key.into()).map_err(js_error)
}

fn integer(value: &JsValue, key: &str) -> Result<u32, String> {
    get(value, key)?
        .as_f64()
        .filter(|number| number.fract() == 0. && *number >= 0. && *number <= f64::from(u32::MAX))
        .map(|number| number as u32)
        .ok_or_else(|| format!("invalid video response field '{key}'"))
}

fn set(object: &Object, key: &str, value: &JsValue) -> Result<(), String> {
    Reflect::set(object, &key.into(), value).map_err(js_error)?;
    Ok(())
}

fn set_fields(object: &Object, fields: &[(&str, JsValue)]) -> Result<(), String> {
    for (key, value) in fields {
        set(object, key, value)?;
    }
    Ok(())
}

fn flag(value: &JsValue, key: &str) -> bool {
    integer(value, key).unwrap_or(0) != 0
}

fn close_reply_frame(reply: &JsValue) {
    if let Some(image) = external_image(reply) {
        close_external(&image);
    }
}

fn external_image(reply: &JsValue) -> Option<ExternalImageSource> {
    get(reply, "video")
        .ok()?
        .dyn_into::<VideoFrame>()
        .map(ExternalImageSource::VideoFrame)
        .or_else(|image| {
            image
                .dyn_into::<ImageBitmap>()
                .map(ExternalImageSource::ImageBitmap)
        })
        .ok()
}

fn close_external(image: &ExternalImageSource) {
    match image {
        ExternalImageSource::VideoFrame(frame) => frame.close(),
        ExternalImageSource::ImageBitmap(bitmap) => bitmap.close(),
        _ => {}
    }
}

#[derive(Default)]
struct VideoFrameSupport {
    copy: bool,
    import: bool,
}

fn video_frame_support(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    preview: bool,
) -> Option<VideoFrameSupport> {
    use web_sys::{VideoFrameBufferInit, VideoPixelFormat};

    let queue = queue.as_webgpu()?;
    let texture = ika_wgpu::texture_2d(
        device,
        "Ika VideoFrame copy probe",
        [1, 1],
        wgpu::TextureFormat::Rgba8Unorm,
        1,
        wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let destination = Object::new();
    set(&destination, "texture", texture.as_webgpu()?.as_ref()).ok()?;
    let extent = Object::new();
    set(&extent, "width", &1.into()).ok()?;
    let frame = VideoFrame::new_with_u8_array_and_video_frame_buffer_init(
        &Uint8Array::from(&[0_u8, 0, 0, 255][..]),
        &VideoFrameBufferInit::new(1, 1, VideoPixelFormat::Rgba, 0),
    )
    .ok()?;
    let source = Object::new();
    set(&source, "source", frame.as_ref()).ok()?;
    // The WebGPU IDL can reject a VideoFrame before any GPU command is queued.
    let copy = queue
        .copy_external_image_to_texture_with_gpu_extent_3d_dict(
            source.unchecked_ref(),
            destination.unchecked_ref(),
            extent.unchecked_ref(),
        )
        .is_ok();
    // Some browsers accept HTMLVideoElement but reject VideoFrame. Probe
    // once before calling wgpu, which treats an IDL rejection as fatal.
    let import = preview
        && device.as_webgpu().is_some_and(|device| {
            let Ok(method) = get(device.as_ref(), "importExternalTexture") else {
                return false;
            };
            method
                .dyn_ref::<js_sys::Function>()
                .is_some_and(|import| import.call1(device.as_ref(), &source).is_ok())
        });
    frame.close();
    Some(VideoFrameSupport { copy, import })
}

impl Connection {
    fn send(&self, id: u32, message: &Object) -> Result<oneshot::Receiver<Reply>, String> {
        if let Some(error) = self.failure.borrow().as_ref() {
            return Err(error.clone());
        }
        set(message, "request", &id.into())?;
        let (tx, rx) = oneshot::channel();
        self.pending.borrow_mut().insert(id, tx);
        if let Err(error) = self.worker.post_message(message) {
            self.pending.borrow_mut().remove(&id);
            return Err(js_error(error));
        }
        Ok(rx)
    }
}

fn message(kind: &str, source: u32) -> Result<Object, String> {
    let message = Object::new();
    set_fields(
        &message,
        &[("type", kind.into()), ("source", source.into())],
    )?;
    Ok(message)
}

#[derive(Clone, Debug)]
pub struct Source(Arc<OpenSource>);

#[derive(Debug)]
struct OpenSource {
    id: u32,
    lane: usize,
    key: String,
    metadata: Metadata,
    audio: bool,
    prores_depth: u32,
    braw: bool,
    lut: Result<Option<Arc<shrimply_braw::CubeLut>>, &'static str>,
    premultiplied: bool,
}

impl Drop for OpenSource {
    fn drop(&mut self) {
        let _ = WORKERS.try_with(|workers| {
            if let Some(worker) = &workers.borrow()[self.lane]
                && let Ok(message) = message("drop", self.id)
            {
                let _ = worker.worker.post_message(&message);
            }
        });
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

async fn braw_lut(input: &JsValue) -> Result<Option<Arc<shrimply_braw::CubeLut>>, &'static str> {
    use shrimply_braw::ClipIndex;
    let file = input
        .dyn_ref::<web_sys::Blob>()
        .ok_or("Missing BRAW file")?;
    let read = async |start: u64, end: u64| {
        let chunk = file
            .slice_with_f64_and_f64(start as f64, end as f64)
            .map_err(|_| "Invalid BRAW range")?;
        let data = js_sys::futures::JsFuture::from(chunk.array_buffer())
            .await
            .map_err(|_| "Cannot read BRAW metadata")?;
        Ok::<_, &str>(Uint8Array::new(&data).to_vec())
    };
    let len = file.size() as u64;
    let mut pos = 0;
    while pos + 8 <= len {
        let header = read(pos, (pos + 16).min(len)).await?;
        let (moov, range) = ClipIndex::atom(pos, len, &header)?;
        if moov {
            let data = read(pos, range.end).await?;
            let metadata = ClipIndex::parse(&mut std::io::Cursor::new(data))?.metadata;
            return metadata
                .embedded_lut
                .map(Arc::new)
                .map(Some)
                .ok_or("This BRAW clip has no embedded LUT");
        }
        pos = range.end;
    }
    Err("Missing moov box in BRAW container")
}

impl Source {
    pub fn embedded_lut(&self) -> Result<Option<Arc<shrimply_braw::CubeLut>>, String> {
        self.0.lut.clone().map_err(str::to_owned)
    }
    pub async fn probe(input: JsValue) -> Result<Self, String> {
        // Keep the decoder and demuxer for each source on one lane.
        let lane = NEXT_LANE.with(|next| next.replace((next.get() + 1) % WORKER_LANES));
        let worker = connection(lane)?;
        let id = next_id();
        let open = message("open", id)?;
        set(&open, "input", &input)?;
        let reply = match worker.send(id, &open)?.await {
            Ok(result) => result?,
            Err(_) => return Err("Ika stopped while probing video".into()),
        };
        let metadata = get(&reply, "metadata")?;
        let duration = get(&metadata, "duration")?
            .as_f64()
            .filter(|time| {
                time.is_finite()
                    && time.fract() == 0.
                    && *time > 0.
                    && *time <= f64::from(u32::MAX) * 1_000_000.
            })
            .ok_or("invalid video duration")? as i64;
        Ok(Self(Arc::new(OpenSource {
            id,
            lane,
            key: format!("browser-video:{id}"),
            metadata: Metadata {
                coded_size: [integer(&metadata, "width")?, integer(&metadata, "height")?],
                rotation: integer(&metadata, "rotation")? as i32,
                duration: Time::from_fraction(duration, 1_000_000),
            },
            audio: flag(&metadata, "audio"),
            prores_depth: integer(&metadata, "proresDepth").unwrap_or(0),
            braw: flag(&metadata, "braw"),
            lut: if flag(&metadata, "braw") {
                braw_lut(&input).await
            } else {
                Ok(None)
            },
            premultiplied: flag(&metadata, "premultiplied"),
        })))
    }

    pub fn revision(&self) -> &str {
        &self.0.key
    }

    pub fn has_audio(&self) -> bool {
        self.0.audio
    }

    pub fn metadata(&self) -> Metadata {
        self.0.metadata
    }
}

pub struct BrowserFrame {
    data: BrowserVideo,
    reduced: bool,
    imported: Option<wgpu::ExternalTexture>,
    id: u32,
    rotation: i32,
}

pub enum BrowserVideo {
    External(ExternalImageSource),
    Texture {
        view: wgpu::TextureView,
        premultiplied: bool,
    },
}

impl Drop for BrowserFrame {
    fn drop(&mut self) {
        if let BrowserVideo::External(image) = &self.data {
            close_external(image);
        }
    }
}

impl BrowserFrame {
    /// Preview, Inspect and RGB scopes share one import on the editor device.
    /// Closing the source VideoFrame expires its GPUExternalTexture.
    pub fn external_texture(&self) -> Option<&wgpu::ExternalTexture> {
        self.imported.as_ref()
    }

    pub fn data(&self) -> &BrowserVideo {
        &self.data
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn rotation(&self) -> i32 {
        self.rotation
    }
}

#[derive(Clone)]
pub enum BrowserSample {
    Hardware(Rc<BrowserFrame>),
    Software { id: u32, rgba: Arc<[u8]> },
}

impl BrowserSample {
    fn scrub_bytes(&self) -> Option<usize> {
        let (width, height, pixel_bytes) = match self {
            Self::Software { rgba, .. } => return Some(rgba.len()),
            Self::Hardware(frame) => match frame.data() {
                BrowserVideo::External(ExternalImageSource::VideoFrame(_)) => return None,
                BrowserVideo::External(image) => (image.width(), image.height(), 4),
                BrowserVideo::Texture { view, .. } => {
                    let texture = view.texture();
                    let size = texture.size();
                    (
                        size.width,
                        size.height,
                        texture.format().block_copy_size(None)?,
                    )
                }
            },
        };
        Some(width.checked_mul(height)?.checked_mul(pixel_bytes)? as usize)
    }
}

const SCRUB_CACHE_BYTES: usize = 64 * 1024 * 1024;
const SCRUB_CACHE_FRAMES: usize = 32;

struct CachedSample {
    source: u32,
    prores: bool,
    timestamp: f64,
    next_timestamp: f64,
    sample: BrowserSample,
    bytes: usize,
}

impl CachedSample {
    fn decoded(&self) -> DecodedSample {
        DecodedSample {
            timestamp: self.timestamp,
            next_timestamp: self.next_timestamp,
            frame: self.sample.clone(),
            requested_at: None,
        }
    }
}

#[derive(Default)]
struct ScrubCache {
    samples: VecDeque<CachedSample>,
    bytes: usize,
}

impl ScrubCache {
    fn exact(&mut self, source: u32, prores: bool, time: f64) -> Option<&CachedSample> {
        let index = self.samples.iter().rposition(|sample| {
            sample.source == source
                && sample.prores == prores
                && (sample.timestamp..sample.next_timestamp).contains(&time)
        })?;
        let sample = self.samples.remove(index)?;
        self.samples.push_back(sample);
        self.samples.back()
    }

    fn nearest(&self, source: u32, prores: bool, time: f64) -> Option<&CachedSample> {
        self.samples
            .iter()
            .filter(|sample| sample.source == source && sample.prores == prores)
            .min_by(|left, right| {
                (left.timestamp - time)
                    .abs()
                    .total_cmp(&(right.timestamp - time).abs())
            })
    }

    // Recycle only the frame this insertion would evict. A cursor or
    // current composition that can replay the old pixels holds another Rc.
    fn recycle(&mut self, size: [u32; 2], usage: wgpu::TextureUsages) -> Option<wgpu::TextureView> {
        let incoming = (size[0] as usize)
            .saturating_mul(size[1] as usize)
            .saturating_mul(4);
        let oldest = self.samples.front()?;
        if self.bytes + incoming <= SCRUB_CACHE_BYTES && self.samples.len() < SCRUB_CACHE_FRAMES {
            return None;
        }
        let BrowserSample::Hardware(frame) = &oldest.sample else {
            return None;
        };
        let BrowserVideo::Texture { view, .. } = frame.data() else {
            return None;
        };
        let texture = view.texture();
        if Rc::strong_count(frame) != 1
            || texture.format() != wgpu::TextureFormat::Rgba8Unorm
            || !texture.usage().contains(usage)
            || [texture.width(), texture.height()] != size
        {
            return None;
        }
        let view = view.clone();
        self.evict();
        Some(view)
    }

    fn evict(&mut self) {
        self.bytes -= self.samples.pop_front().expect("cached frame").bytes;
    }

    fn insert(&mut self, sample: CachedSample) {
        if sample.bytes > SCRUB_CACHE_BYTES || sample.timestamp >= sample.next_timestamp {
            return;
        }
        if let Some(index) = self.samples.iter().position(|previous| {
            previous.source == sample.source
                && previous.prores == sample.prores
                && previous.timestamp == sample.timestamp
        }) && let Some(previous) = self.samples.remove(index)
        {
            self.bytes -= previous.bytes;
        }
        self.bytes += sample.bytes;
        self.samples.push_back(sample);
        while self.bytes > SCRUB_CACHE_BYTES || self.samples.len() > SCRUB_CACHE_FRAMES {
            self.evict();
        }
    }
}

#[derive(Default)]
pub struct BrowserDecoder {
    id: u32,
    slots: HashMap<String, Cursor>,
    pixels: u64,
    missing: bool,
    gpu: Option<VideoGpu>,
    scrub_cache: ScrubCache,
    preview: bool,
    requires_copy_support: bool,
    /// Display pixel scale for the ImageBitmap playback fallback only.
    pub preview_scale: Option<f32>,
    /// Keep a composed frame together while the playback clock allows a retry.
    pub require_current: bool,
}

struct VideoGpu {
    support: Option<VideoFrameSupport>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    prores: Option<shrimply_prores::Decoder>,
    braw: shrimply_braw::Decoder,
    av1: Option<av1::Grain>,
    packet_scratch: Vec<u8>,
}

// The worker can finish between editor ticks. A seek or removed clip can
// then discard the receiver before its VideoFrame has been consumed.
struct PendingFrame(oneshot::Receiver<Reply>);

impl Drop for PendingFrame {
    fn drop(&mut self) {
        if let Ok(Some(Ok(reply))) = self.0.try_recv() {
            close_reply_frame(&reply);
        }
    }
}

#[derive(Default)]
struct Cursor {
    worker_key: Rc<str>,
    seen: bool,
    source: u32,
    lane: usize,
    target: Option<(f64, Mode)>,
    queued: Option<PendingFrame>,
    current: Option<DecodedSample>,
    lookahead: Option<DecodedSample>,
    ahead: Option<(f64, PendingFrame)>,
    playback_time: Option<f64>,
    last_error: Option<String>,
    prores_rejected: bool,
    approximate_at: Option<f64>,
    refining: bool,
}

struct DecodedSample {
    timestamp: f64,
    next_timestamp: f64,
    frame: BrowserSample,
    requested_at: Option<f64>,
}

impl BrowserDecoder {
    /// The editor can sample external textures directly in preview and export.
    /// Keep the previous frame visible during playback and cache GPU copies
    /// only for seeks. The default decoder also supports 3D video materials.
    pub fn for_preview() -> Self {
        let mut decoder = Self::default();
        decoder.preview = true;
        decoder
    }

    /// Depth layers cannot sample an external texture. Keep a copyable source
    /// available in mixed scenes even if the browser only supports import.
    pub fn for_scene() -> Self {
        let mut decoder = Self::for_preview();
        decoder.requires_copy_support = true;
        decoder
    }

    pub fn cached_bytes<'a>(decoders: impl IntoIterator<Item = &'a Self>) -> usize {
        WORKERS.with_borrow(|workers| {
            workers
                .iter()
                .flatten()
                .map(|worker| worker.cached_bytes.get() as usize)
                .sum::<usize>()
        }) + decoders
            .into_iter()
            .map(|decoder| decoder.scrub_cache.bytes)
            .sum::<usize>()
    }

    pub fn clear_cache<'a>(decoders: impl IntoIterator<Item = &'a mut Self>) -> Result<(), String> {
        for decoder in decoders {
            decoder.scrub_cache = ScrubCache::default();
        }
        WORKERS.with_borrow(|workers| {
            for worker in workers.iter().flatten() {
                worker
                    .worker
                    .post_message(message("clearCache", 0)?.as_ref())
                    .map_err(js_error)?;
            }
            Ok(())
        })
    }

    pub fn set_webgpu(&mut self, device: wgpu::Device, queue: wgpu::Queue, enable_prores: bool) {
        self.clear();
        self.gpu = Some(VideoGpu {
            support: None,
            prores: enable_prores
                .then(|| shrimply_prores::Decoder::new(device.clone(), queue.clone())),
            braw: shrimply_braw::Decoder::new(device.clone(), queue.clone()),
            av1: None,
            packet_scratch: Vec::new(),
            device,
            queue,
        });
    }

    pub fn begin_frame(&mut self) {
        self.pixels = 0;
        self.missing = false;
        for slot in self.slots.values_mut() {
            slot.seen = false;
        }
    }

    pub fn end_frame(&mut self) {
        self.retain(|slot| slot.seen);
    }

    pub fn clear(&mut self) {
        self.retain(|_| false);
        self.pixels = 0;
        self.missing = false;
        self.scrub_cache = ScrubCache::default();
    }

    pub fn set_waker(&mut self, wake: Option<Wake>) {
        if self.id == 0 {
            self.id = next_id();
        }
        WAKERS.with_borrow_mut(|wakers| {
            if let Some(wake) = wake {
                wakers.insert(self.id, wake);
            } else {
                wakers.remove(&self.id);
            }
        });
    }

    pub fn pending(&self) -> bool {
        self.slots
            .values()
            .any(|slot| slot.queued.is_some() || slot.approximate_at.is_some())
    }

    pub fn has_sample(&self, consumer: &str) -> bool {
        self.slots
            .get(consumer)
            .is_some_and(|slot| slot.current.is_some())
    }

    pub fn missing_frame(&self) -> bool {
        self.missing
    }

    pub fn sample(
        &mut self,
        source: &Source,
        consumer: &str,
        time: Time,
        next: Option<Time>,
        mode: Mode,
    ) -> Result<Option<BrowserSample>, String> {
        let frame = self.sample_cursor(source, consumer, time, next, mode)?;
        self.missing |= frame.is_none();
        Ok(frame)
    }

    pub fn prewarm(&mut self, source: &Source, consumer: &str, time: Time, next: Time) -> bool {
        if self.slots.get(consumer).is_some_and(|slot| slot.seen) {
            return true;
        }
        let mut pixels = self.pixels;
        if super::reserve_frame(&mut pixels, source.metadata()).is_err() {
            return true;
        }
        match self.sample_cursor(source, consumer, time, Some(next), Mode::Playback) {
            Ok(frame) => frame.is_some(),
            Err(_) => {
                if let Some(slot) = self.slots.get_mut(consumer) {
                    slot.target = None;
                    slot.last_error = None;
                }
                true
            }
        }
    }

    fn sample_cursor(
        &mut self,
        source: &Source,
        consumer: &str,
        time: Time,
        next: Option<Time>,
        mode: Mode,
    ) -> Result<Option<BrowserSample>, String> {
        let worker = connection(source.0.lane)?;
        if self.id == 0 {
            self.id = next_id();
        }
        if self
            .slots
            .get(consumer)
            .is_none_or(|slot| !slot.seen || slot.source != source.0.id)
        {
            super::reserve_frame(&mut self.pixels, source.metadata())?;
        }
        let id = self.id;
        let slot = match self.slots.get_mut(consumer) {
            Some(slot) => slot,
            None => self
                .slots
                .entry(consumer.to_owned())
                .or_insert_with(|| Cursor {
                    worker_key: format!("{id}:{consumer}").into(),
                    ..Default::default()
                }),
        };
        if slot.source != source.0.id {
            if slot.source != 0 {
                let old_worker = connection(slot.lane)?;
                cancel(&old_worker, &slot.worker_key, true);
            }
            let worker_key = std::mem::take(&mut slot.worker_key);
            *slot = Cursor {
                worker_key,
                source: source.0.id,
                lane: source.0.lane,
                ..Default::default()
            };
        }
        slot.seen = true;
        let micros = source_micros(time)?;
        let next_time = next;
        let next = next_time.map(source_micros).transpose()?;
        let playback = mode == Mode::Playback;
        if !playback {
            if slot.ahead.take().is_some() {
                cancel(&worker, &slot.worker_key, false);
                slot.queued = None;
                slot.target = None;
            }
            slot.lookahead = None;
        } else if (slot.playback_time.is_some_and(|previous| micros < previous)
            || slot.playback_time.is_none()
                && matches!(slot.target, Some((time, Mode::Scrub)) if time != micros))
            && slot.target != Some((micros, mode))
            && (slot.queued.take().is_some() || slot.ahead.is_some())
        {
            cancel(&worker, &slot.worker_key, false);
            slot.ahead = None;
            slot.target = None;
            slot.approximate_at = None;
            slot.refining = false;
        }
        if slot.ahead.as_ref().is_some_and(|(at, _)| *at == micros) {
            slot.queued = slot.ahead.take().map(|(_, reply)| reply);
            slot.target = Some((micros, mode));
            slot.lookahead = None;
        }
        let local_forward = |from: f64, to: f64| {
            (0.0..=(super::LOCAL_FORWARD_DECODE_SECONDS * 1_000_000) as f64).contains(&(to - from))
        };
        let advancing = playback && slot.playback_time.is_some_and(|time| time < micros);
        slot.playback_time = playback.then_some(micros);
        let mut late_frame = false;
        let mut use_prores = self.gpu.as_ref().is_some_and(|g| g.prores.is_some())
            && source.0.prores_depth != 0
            && !slot.prores_rejected;
        let use_braw = self.gpu.is_some() && source.0.braw;
        let gpu_packet_codec = use_prores || use_braw;
        if let Some(PendingFrame(pending)) = slot.queued.as_mut() {
            match pending.try_recv() {
                Ok(Some(reply)) => {
                    slot.queued = None;
                    let requested_mode = slot.target.map(|(_, mode)| mode);
                    let approximate = reply.as_ref().is_ok_and(|value| flag(value, "approximate"));
                    let cache_frame = !approximate
                        && (requested_mode == Some(Mode::Scrub)
                            || !self.preview && requested_mode == Some(Mode::Export));
                    let requested_at = slot.target.map(|(time, _)| time);
                    let speculative = playback
                        && requested_at != Some(micros)
                        && slot
                            .current
                            .as_ref()
                            .is_some_and(|frame| frame.covers(micros));
                    slot.approximate_at = None;
                    slot.refining = false;
                    slot.last_error = reply
                        .and_then(|reply| {
                            let mut decoded = DecodedSample::receive(
                                reply,
                                source,
                                self.gpu.as_mut(),
                                cache_frame.then_some((&mut self.scrub_cache, self.preview)),
                                slot.current.as_ref(),
                                if approximate { None } else { requested_at },
                            )?;
                            // During catch-up or keyframe-first scrub the worker can return
                            // an intermediate picture; never treat it as exact for target.
                            if approximate
                                || requested_at.is_some_and(|time| time >= decoded.next_timestamp)
                            {
                                decoded.requested_at = None;
                                slot.target = None;
                                if approximate && requested_at == Some(micros) {
                                    slot.approximate_at = Some(micros);
                                }
                            }
                            if speculative && !decoded.covers(micros) {
                                slot.lookahead = Some(decoded);
                            } else {
                                // A slow worker can stay a tick behind indefinitely. Present a
                                // newly arrived forward-playback frame once while catching up.
                                late_frame = !self.require_current
                                    && advancing
                                    && requested_mode == Some(Mode::Playback)
                                    && requested_at.is_some_and(|time| local_forward(time, micros))
                                    && decoded.timestamp <= micros;
                                slot.current = Some(decoded);
                            }
                            Ok(())
                        })
                        .err();
                    if slot.last_error.is_none()
                        && cache_frame
                        && let Some(frame) = &slot.current
                        && let Some(bytes) = frame.frame.scrub_bytes()
                    {
                        self.scrub_cache.insert(CachedSample {
                            source: slot.source,
                            prores: gpu_packet_codec,
                            timestamp: frame.timestamp,
                            next_timestamp: frame.next_timestamp,
                            sample: frame.frame.clone(),
                            bytes,
                        });
                    }
                    if speculative && slot.last_error.is_some() {
                        slot.last_error = None;
                        slot.target = None;
                    } else if use_prores && slot.last_error.is_some() {
                        // Retry the same timeline position with FFmpeg.
                        slot.prores_rejected = true;
                        slot.target = None;
                        slot.current = None;
                        use_prores = false;
                    }
                }
                Ok(None) => {}
                Err(_) => return Err("Ika video worker disconnected".into()),
            }
        }
        // A paused or exported frame must never inherit playback downsampling.
        if !playback
            && let Some(DecodedSample {
                frame: BrowserSample::Hardware(frame),
                ..
            }) = &slot.current
            && frame.reduced
        {
            slot.current = None;
        }
        if let Some(lookahead) = &slot.lookahead {
            if lookahead.covers(micros) {
                slot.current = slot.lookahead.take();
            } else if next.is_some_and(|next| !lookahead.covers(next)) {
                slot.lookahead = None;
            }
        }
        let mut exact = slot.last_error.is_none()
            && slot
                .current
                .as_ref()
                .is_some_and(|frame| frame.covers(micros));
        let mut request_time = micros;
        if playback {
            if (exact || late_frame) && slot.lookahead.is_none() && slot.queued.is_none() {
                let current = slot.current.as_ref().expect("current playback frame");
                // Target the next display sample. Source timestamps and playback
                // cadence may differ, so decoding only the following source frame can be too late.
                let next = next.unwrap_or(current.next_timestamp);
                if next.is_finite() && (exact || next > micros) && !current.covers(next) {
                    request_time = next;
                }
            }
        } else if slot.target != Some((micros, mode)) {
            if !exact
                && let Some(cached) = self
                    .scrub_cache
                    .exact(slot.source, gpu_packet_codec, micros)
            {
                slot.current = Some(cached.decoded());
                slot.last_error = None;
                exact = true;
            }
            if exact {
                if slot.queued.take().is_some() {
                    cancel(&worker, &slot.worker_key, false);
                }
                slot.refining = false;
                slot.approximate_at = None;
                slot.target = Some((micros, mode));
                return Ok(slot.current.as_ref().map(|frame| frame.frame.clone()));
            }
            if slot.queued.is_some() {
                // Reverse seeks often take longer than a pointer event. Let one
                // decode finish, then poll the latest position instead of
                // restarting at the keyframe on every move.
                if self.preview
                    && mode == Mode::Scrub
                    && !slot.refining
                    && matches!(slot.target, Some((_, Mode::Scrub)))
                {
                    return Ok(slot.current.as_ref().map(|frame| frame.frame.clone()));
                }
                slot.refining = false;
                cancel(&worker, &slot.worker_key, false);
            }
            if mode == Mode::Scrub
                && let Some(cached) =
                    self.scrub_cache
                        .nearest(slot.source, gpu_packet_codec, micros)
                && slot.current.as_ref().is_none_or(|current| {
                    (cached.timestamp - micros).abs() < (current.timestamp - micros).abs()
                })
            {
                slot.current = Some(cached.decoded());
            }
        }
        if slot.target != Some((request_time, mode))
            && (!playback || slot.queued.is_none() && (!exact || request_time != micros))
        {
            let accurate = mode != Mode::Scrub || slot.approximate_at == Some(request_time);
            slot.approximate_at = None;
            slot.refining = mode == Mode::Scrub && accurate;
            let sample = message("sample", slot.source)?;
            let mode_name = match mode {
                Mode::Scrub => "scrub",
                Mode::Playback => "playback",
                Mode::Export => "export",
            };
            set_fields(
                &sample,
                &[
                    ("cursor", slot.worker_key.as_ref().into()),
                    ("time", JsValue::from_f64(request_time)),
                    ("prores", JsValue::from_bool(use_prores)),
                    ("braw", JsValue::from_bool(use_braw)),
                    ("mode", mode_name.into()),
                    ("accurate", JsValue::from_bool(accurate)),
                ],
            )?;
            if !gpu_packet_codec {
                let av1 = self
                    .gpu
                    .as_ref()
                    .is_some_and(|g| g.queue.as_webgpu().is_some());
                set(&sample, "av1", &JsValue::from_bool(av1))?;
                let direct = self.gpu.as_mut().is_some_and(|gpu| {
                    let support = gpu.support.get_or_insert_with(|| {
                        video_frame_support(&gpu.device, &gpu.queue, self.preview)
                            .unwrap_or_default()
                    });
                    support.copy
                        || !self.requires_copy_support && mode != Mode::Scrub && support.import
                });
                if !direct {
                    let max = self
                        .gpu
                        .as_ref()
                        .map_or_else(wgpu::Limits::default, |g| g.device.limits())
                        .max_texture_dimension_2d;
                    let limits = Array::of2(
                        &max.into(),
                        &JsValue::from_f64(super::FRAME_PIXEL_BUDGET as f64),
                    );
                    set(&sample, "bitmapLimits", &limits)?;
                    if playback
                        && self.preview
                        && let Some(scale) = self.preview_scale
                        && scale > 0.
                        && scale < 1.
                    {
                        set(&sample, "previewScale", &scale.into())?;
                    }
                }
            }
            SESSIONS.with_borrow_mut(|sessions| {
                sessions.retain(|(_, key)| *key != slot.worker_key);
                sessions.push_back((slot.lane, slot.worker_key.clone()));
                trim_sessions(sessions);
            });
            // Keep one extra worker reply for sequential WebCodecs playback.
            // Promote it only for the exact requested timestamp. Dropping an
            // unused reply closes its transferable without a GPU import.
            slot.queued = Some(match slot.ahead.take() {
                Some((at, pending)) if at == request_time => pending,
                other => {
                    // Dropping a late reply closes the frame. Aborting an in-flight
                    // forward decode also forces a seek back to the keyframe.
                    if other.is_some_and(|(at, _)| !local_forward(at, request_time)) {
                        cancel(&worker, &slot.worker_key, false);
                    }
                    if let Some(previous) = &slot.current
                        && (!playback || !self.require_current || exact)
                    {
                        set(&sample, "previous", &JsValue::from_f64(previous.timestamp))?;
                    }
                    PendingFrame(worker.send(next_id(), &sample)?)
                }
            });
            slot.target = Some((request_time, mode));
            slot.last_error = None;
            if playback
                && self.require_current
                && exact
                && next == Some(request_time)
                && let Some(next) = next_time.filter(|next| *next > time)
                && let Some(DecodedSample {
                    frame: BrowserSample::Hardware(frame),
                    ..
                }) = &slot.current
                && matches!(frame.data(), BrowserVideo::External(_))
            {
                let after = next.saturating_add(next.saturating_sub(time));
                if after < source.metadata().duration {
                    let at = source_micros(after)?;
                    set(&sample, "time", &at.into())?;
                    // The next request may select a different frame for VFR media.
                    set(&sample, "previous", &JsValue::UNDEFINED)?;
                    if let Ok(reply) = worker.send(next_id(), &sample) {
                        slot.ahead = Some((at, PendingFrame(reply)));
                    }
                }
            }
        }
        if let Some(error) = &slot.last_error {
            return Err(error.clone());
        }
        if playback && !exact && (self.require_current || !self.preview && !late_frame)
            || mode == Mode::Export && slot.queued.is_some()
        {
            return Ok(None);
        }
        Ok(slot.current.as_ref().map(|frame| frame.frame.clone()))
    }

    fn retain(&mut self, keep: impl Fn(&Cursor) -> bool) {
        WORKERS.with_borrow(|workers| {
            self.slots.retain(|_, slot| {
                let keep = keep(slot);
                if !keep && let Some(worker) = &workers[slot.lane] {
                    cancel(worker, &slot.worker_key, true);
                }
                keep
            });
        });
    }
}

impl Drop for BrowserDecoder {
    fn drop(&mut self) {
        if self.id != 0 {
            let _ = WAKERS.try_with(|wakers| wakers.borrow_mut().remove(&self.id));
        }
        self.clear();
    }
}

fn source_micros(time: Time) -> Result<f64, String> {
    let (numerator, denominator) =
        panko_core::fraction_ratio_i128(time.seconds).ok_or("invalid source time")?;
    // Match FFmpeg's av_rescale_q rounding for packet and frame timestamps.
    // Truncation repeats the preceding frame at e.g. 2/30 seconds.
    let micros = (numerator * 1_000_000 + numerator.signum() * (denominator / 2)) / denominator;
    Ok(micros as f64)
}

fn cancel(worker: &Connection, cursor: &str, release: bool) {
    if release {
        SESSIONS.with_borrow_mut(|sessions| sessions.retain(|(_, key)| key.as_ref() != cursor));
    }
    cursor_command(worker, cursor, if release { "release" } else { "cancel" });
}

fn cursor_command(worker: &Connection, cursor: &str, command: &str) {
    let result = message(command, 0).and_then(|cancel| {
        set(&cancel, "cursor", &cursor.into())?;
        worker.worker.post_message(&cancel).map_err(js_error)
    });
    let _ = result;
}

impl DecodedSample {
    fn covers(&self, time: f64) -> bool {
        self.requested_at == Some(time) || (self.timestamp..self.next_timestamp).contains(&time)
    }

    fn receive(
        reply: JsValue,
        source: &Source,
        gpu: Option<&mut VideoGpu>,
        cache: Option<(&mut ScrubCache, bool)>,
        previous: Option<&Self>,
        requested_at: Option<f64>,
    ) -> Result<Self, String> {
        let timestamp = get(&reply, "time")?
            .as_f64()
            .ok_or("missing video frame timestamp")?;
        let next_timestamp = get(&reply, "next")?.as_f64().unwrap_or(timestamp);
        let mut imported = None;
        let video = if let Some(frame) = external_image(&reply) {
            let can_import = gpu
                .as_ref()
                .is_some_and(|gpu| gpu.support.as_ref().is_some_and(|s| s.import));
            // A one-frame cache duplicates the current cursor. Use the
            // decoder surface directly if a second RGBA frame cannot fit.
            let cacheable = timestamp < next_timestamp
                && u64::from(frame.width()) * u64::from(frame.height())
                    <= (SCRUB_CACHE_BYTES / 2 / 4) as u64;
            if let (ExternalImageSource::VideoFrame(_), Some(gpu), Some((cache, preview))) =
                (&frame, gpu.as_ref(), cache)
                && (!can_import || cacheable)
            {
                // Scrub history cannot retain decoder output surfaces.
                let _ = preview;
                let view = if cacheable
                    && let Some(view) = cache.recycle(
                        [frame.width(), frame.height()],
                        wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    ) {
                    ika_wgpu::update_external_rgba(&gpu.queue, view.texture(), &frame);
                    Ok(view)
                } else {
                    ika_wgpu::copy_external_rgba(&gpu.device, &gpu.queue, &frame)
                        .map(|texture| texture.create_view(&Default::default()))
                };
                close_external(&frame);
                Some(BrowserVideo::Texture {
                    view: view?,
                    premultiplied: false,
                })
            } else {
                if let ExternalImageSource::VideoFrame(video) = &frame
                    && let Some(gpu) = gpu
                    && can_import
                {
                    imported = gpu
                        .device
                        .import_external_texture(&wgpu::webgpu::ExternalTextureSource::VideoFrame(
                            Clone::clone(video),
                        ))
                        .ok();
                }
                Some(BrowserVideo::External(frame))
            }
        } else {
            let decoded_tex = if let Ok(data) = get(&reply, "av1")?.dyn_into::<Uint8Array>() {
                let gpu = gpu.ok_or("AV1 WebGPU device is missing")?;
                let size = source.metadata().coded_size;
                let recycled = cache.and_then(|(cache, _preview)| {
                    cache.recycle(
                        size,
                        wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                    )
                });
                Some((
                    av1::Grain::decode(
                        &mut gpu.av1,
                        &gpu.device,
                        &gpu.queue,
                        data,
                        size,
                        recycled,
                    )?,
                    false,
                ))
            } else if let Ok(packet) = get(&reply, "prores")?.dyn_into::<Uint8Array>() {
                let gpu = gpu.ok_or("ProRes WebGPU device is missing")?;
                let decoder = gpu
                    .prores
                    .as_mut()
                    .ok_or("ProRes WebGPU device is missing")?;
                gpu.packet_scratch.resize(packet.length() as usize, 0);
                packet.copy_to(&mut gpu.packet_scratch);
                Some((
                    decoder.decode(
                        &gpu.packet_scratch,
                        source.0.prores_depth,
                        source.metadata().coded_size,
                    )?,
                    source.0.premultiplied,
                ))
            } else if let Ok(packet) = get(&reply, "braw")?.dyn_into::<Uint8Array>() {
                let gpu = gpu.ok_or("BRAW WebGPU device is missing")?;
                gpu.packet_scratch.resize(packet.length() as usize, 0);
                packet.copy_to(&mut gpu.packet_scratch);
                Some((
                    gpu.braw.decode(
                        &gpu.packet_scratch,
                        &shrimply_braw::DevelopOptions::default(),
                    )?,
                    false,
                ))
            } else {
                None
            };
            decoded_tex.map(|(view, premultiplied)| BrowserVideo::Texture {
                view,
                premultiplied,
            })
        };
        let frame = if let Some(data) = video {
            BrowserSample::Hardware(Rc::new(BrowserFrame {
                data,
                reduced: flag(&reply, "reduced"),
                imported,
                id: next_id(),
                rotation: source.metadata().rotation,
            }))
        } else if let Ok(bytes) = get(&reply, "rgba")?.dyn_into::<Uint8Array>() {
            let mut rgba =
                unsafe { Arc::<[u8]>::new_zeroed_slice(bytes.length() as usize).assume_init() };
            bytes.copy_to(Arc::get_mut(&mut rgba).expect("unique RGBA buffer"));
            BrowserSample::Software {
                id: next_id(),
                rgba,
            }
        } else {
            previous
                .filter(|previous| previous.timestamp == timestamp)
                .ok_or("Ika video worker did not return the requested frame")?
                .frame
                .clone()
        };
        Ok(Self {
            timestamp,
            next_timestamp,
            frame,
            requested_at,
        })
    }
}
